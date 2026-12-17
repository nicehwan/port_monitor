use crate::{model::*, platform};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use std::time::{Duration, Instant};

pub fn execute(request: &TerminationRequest) -> AppResult<TerminationOutcome> {
    platform::validate_target(request)?;
    let sent = platform::signal(request)?;
    if !sent {
        return Ok(outcome("unsupported", "이 프로세스는 정상 종료 요청을 지원하지 않습니다. 필요하면 별도로 강제 종료를 선택해 주세요."));
    }
    let until = Instant::now() + Duration::from_secs(5);
    loop {
        match platform::same_process_running(&request.target.identity) {
            Ok(false) => {
                return Ok(outcome(
                    "terminated",
                    "프로세스가 종료되었습니다. 포트 목록을 다시 확인합니다.",
                ))
            }
            Ok(true) => {}
            Err(_) => {
                return Ok(outcome(
                    "unconfirmed",
                    "종료 요청을 보냈지만 결과를 확인할 수 없습니다. 목록을 새로고침해 주세요.",
                ))
            }
        }
        if Instant::now() >= until {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    Ok(outcome(
        "still-running",
        "종료 요청을 보냈지만 아직 실행 중입니다. 필요하면 별도로 강제 종료를 선택해 주세요.",
    ))
}

fn outcome(status: &str, message: &str) -> TerminationOutcome {
    TerminationOutcome {
        status: status.into(),
        message: message.into(),
        warnings: Vec::new(),
    }
}

pub fn elevate(request: &TerminationRequest) -> AppResult<TerminationOutcome> {
    let bytes = serde_json::to_vec(request)
        .map_err(|e| AppError::new("elevation_failed", e.to_string()))?;
    let code = platform::launch_elevated(&URL_SAFE_NO_PAD.encode(bytes))?;
    match code {
        0 => Ok(outcome(
            "terminated",
            "관리자 권한으로 프로세스를 종료했습니다.",
        )),
        10 => Ok(outcome(
            "still-running",
            "관리자 종료 요청 후에도 프로세스가 실행 중입니다.",
        )),
        11 => Ok(outcome(
            "unsupported",
            "정상 종료를 지원하지 않는 프로세스입니다. 필요하면 강제 종료를 선택해 주세요.",
        )),
        12 => Ok(outcome(
            "unconfirmed",
            "종료 요청을 보냈지만 결과를 확인할 수 없습니다.",
        )),
        20 => Err(AppError::new(
            "stale_process",
            "프로세스 또는 포트 상태가 변경되었습니다. 다시 확인해 주세요.",
        )),
        21 => Err(AppError::new(
            "protected",
            "보호된 프로세스는 종료할 수 없습니다.",
        )),
        22 => Err(AppError::new(
            "permission_denied",
            "운영체제에서 관리자 종료 요청을 거부했습니다.",
        )),
        _ => Err(AppError::new(
            "elevation_failed",
            "관리자 작업을 완료하지 못했습니다.",
        )),
    }
}

/// An invocation-scoped helper: immutable argv payload, no privileged file writes or listener.
/// The native entry point runs this before initializing any desktop/WebView code.
pub fn handle_elevated_args() -> Option<i32> {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) != Some("--elevated-terminate") {
        return None;
    }
    if args.len() != 3 || args[2].len() > 16_000 || !platform::is_elevated() {
        return Some(22);
    }
    let result = URL_SAFE_NO_PAD
        .decode(&args[2])
        .ok()
        .and_then(|bytes| serde_json::from_slice::<TerminationRequest>(&bytes).ok())
        .ok_or_else(|| AppError::new("invalid_request", "잘못된 관리자 요청입니다."))
        .and_then(|request| execute(&request));
    Some(match result {
        Ok(result) => match result.status.as_str() {
            "terminated" => 0,
            "still-running" => 10,
            "unsupported" => 11,
            _ => 12,
        },
        Err(error) => match error.code.as_str() {
            "stale_process" | "stale_socket" | "expired" | "process_unavailable" => 20,
            "protected" => 21,
            "permission_denied" => 22,
            _ => 23,
        },
    })
}
