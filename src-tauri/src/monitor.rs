use crate::{descriptions, model::*, platform, storage::Store};
use std::{collections::HashMap, path::PathBuf};
use uuid::Uuid;

pub fn collect_snapshot(settings: &Settings) -> AppResult<Snapshot> {
    let started = now_ms();
    let (mut rows, mut warnings) = platform::collect_sockets()?;
    let elevated = platform::is_elevated();
    rows.sort_by(|a, b| {
        (
            a.local_port,
            &a.protocol,
            &a.family,
            &a.local_address,
            a.pid,
        )
            .cmp(&(
                b.local_port,
                &b.protocol,
                &b.family,
                &b.local_address,
                b.pid,
            ))
    });
    let mut processes = HashMap::new();
    let mut entries = Vec::new();
    for row in rows {
        let process = row
            .pid
            .and_then(|pid| {
                processes
                    .entry(pid)
                    .or_insert_with(|| platform::process_info(pid).ok())
                    .clone()
            })
            .filter(|p| p.created_at_ms <= started);
        let termination = match process.as_ref() {
            Some(info) if platform::protected(info) => "protected",
            Some(info) if info.is_current_user || elevated => "allowed",
            Some(_) => "requires-admin",
            None => "unavailable",
        }
        .to_string();
        let name = process.as_ref().map(|p| p.name.as_str());
        let note_key = format!(
            "{}:{}:{}",
            row.protocol,
            row.local_port,
            name.unwrap_or("unknown").to_lowercase()
        );
        let descriptions = descriptions::describe(
            name,
            &row.protocol,
            row.local_port,
            settings.notes.get(&note_key),
        );
        entries.push(PortEntry {
            key: format!(
                "{}:{}",
                row.key(),
                process
                    .as_ref()
                    .map(|p| p.identity.started_at.as_str())
                    .unwrap_or("unknown")
            ),
            scope: row.scope().into(),
            state: if row.protocol == "tcp" {
                "listening"
            } else {
                "bound"
            }
            .into(),
            socket: row,
            process,
            descriptions,
            termination,
            note_key,
        });
    }
    let inaccessible = entries.iter().filter(|e| e.process.is_none()).count();
    if inaccessible > 0 {
        warnings.push(format!(
            "{inaccessible}개 항목의 프로세스 상세 정보를 확인할 수 없습니다."
        ));
    }
    Ok(Snapshot {
        id: Uuid::new_v4().to_string(),
        observed_at: now_ms(),
        platform: std::env::consts::OS.into(),
        elevated,
        warnings,
        entries,
    })
}

pub struct Monitor {
    pub store: Store,
    snapshot: Option<Snapshot>,
    healthy: bool,
    plans: HashMap<String, (TerminationPlan, TerminationRequest)>,
}
impl Monitor {
    pub fn new(directory: PathBuf) -> Self {
        Self {
            store: Store::new(directory),
            snapshot: None,
            healthy: false,
            plans: HashMap::new(),
        }
    }
    pub fn refresh(&mut self) -> AppResult<Snapshot> {
        let settings = self.store.settings().unwrap_or_default();
        match collect_snapshot(&settings) {
            Ok(snapshot) => {
                self.healthy = true;
                self.snapshot = Some(snapshot.clone());
                Ok(snapshot)
            }
            Err(error) => {
                self.healthy = false;
                self.plans.clear();
                Err(error)
            }
        }
    }
    pub fn prepare(
        &mut self,
        snapshot_id: &str,
        key: &str,
        mode: TerminationMode,
    ) -> AppResult<TerminationPlan> {
        self.plans.retain(|_, (p, _)| p.expires_at > now_ms());
        if !self.healthy {
            return Err(AppError::new(
                "stale_snapshot",
                "최신 포트 정보를 먼저 조회해 주세요.",
            ));
        }
        let snapshot = self
            .snapshot
            .as_ref()
            .ok_or_else(|| AppError::new("stale_snapshot", "목록을 먼저 조회해 주세요."))?;
        if snapshot.id != snapshot_id || now_ms().saturating_sub(snapshot.observed_at) > 15_000 {
            return Err(AppError::new(
                "stale_snapshot",
                "목록이 변경되었거나 오래되었습니다. 다시 선택해 주세요.",
            ));
        }
        let entry = snapshot
            .entries
            .iter()
            .find(|e| e.key == key)
            .ok_or_else(|| AppError::new("stale_socket", "선택한 항목이 사라졌습니다."))?
            .clone();
        let target = entry.process.ok_or_else(|| {
            AppError::new(
                "process_unavailable",
                "프로세스 식별 정보를 확인할 수 없어 종료할 수 없습니다.",
            )
        })?;
        let requester = platform::process_info(std::process::id())?.identity;
        let request = TerminationRequest {
            target: target.clone(),
            anchor: entry.socket.clone(),
            requester,
            mode,
            issued_at: now_ms(),
        };
        platform::validate_target(&request)?;
        let (rows, _) = platform::collect_sockets()?;
        let plan = TerminationPlan {
            token: Uuid::new_v4().to_string(),
            expires_at: now_ms() + 30_000,
            requires_admin: !target.is_current_user && !platform::is_elevated(),
            process: target,
            mode,
            affected: rows
                .into_iter()
                .filter(|r| r.pid == request.anchor.pid)
                .collect(),
            warning: if cfg!(target_os = "windows") && mode == TerminationMode::Graceful {
                Some("Windows에서는 창에 닫기 요청을 보냅니다. 콘솔·백그라운드 프로세스는 정상 종료를 지원하지 않을 수 있습니다.".into())
            } else {
                None
            },
        };
        self.plans.clear();
        self.plans
            .insert(plan.token.clone(), (plan.clone(), request));
        Ok(plan)
    }
    pub fn terminate(&mut self, token: &str, elevate: bool) -> AppResult<TerminationOutcome> {
        // Taking a plan consumes the token even on failure; retries require fresh confirmation.
        let (plan, mut request) = self.plans.remove(token).ok_or_else(|| {
            AppError::new(
                "expired",
                "이미 사용했거나 만료된 확인입니다. 다시 시도해 주세요.",
            )
        })?;
        if now_ms() > plan.expires_at {
            return Err(AppError::new(
                "expired",
                "확인 시간이 만료되었습니다. 다시 시도해 주세요.",
            ));
        }
        request.issued_at = now_ms();
        let result = if elevate && !platform::is_elevated() {
            platform::validate_target(&request).and_then(|_| crate::termination::elevate(&request))
        } else {
            crate::termination::execute(&request)
        };
        let record = Activity {
            at: now_ms(),
            pid: request.target.identity.pid,
            process_name: request.target.name.clone(),
            mode: request.mode,
            elevated: elevate || platform::is_elevated(),
            status: result
                .as_ref()
                .map(|r| r.status.clone())
                .unwrap_or_else(|e| e.code.clone()),
            message: result
                .as_ref()
                .map(|r| r.message.clone())
                .unwrap_or_else(|e| e.message.clone()),
        };
        let log_result = self.store.record(record);
        result.map(|mut outcome| {
            if let Err(error) = log_result {
                outcome.warnings.push(error.message);
            }
            outcome
        })
    }
}
