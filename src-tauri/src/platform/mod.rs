#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
pub use macos::*;
#[cfg(target_os = "windows")]
mod windows;
#[cfg(target_os = "windows")]
pub use windows::*;
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
compile_error!("Port Monitor currently supports macOS and Windows.");

use crate::model::*;

pub fn protected(info: &ProcessInfo) -> bool {
    if info.identity.pid <= 4 || info.identity.pid == std::process::id() {
        return true;
    }
    let name = info.name.to_lowercase();
    if [
        "kernel_task",
        "launchd",
        "windowserver",
        "loginwindow",
        "mdnsresponder",
        "securityd",
        "system",
        "registry",
        "smss.exe",
        "csrss.exe",
        "wininit.exe",
        "services.exe",
        "lsass.exe",
        "winlogon.exe",
        "svchost.exe",
        "port-monitor",
        "port-monitor.exe",
    ]
    .contains(&name.as_str())
    {
        return true;
    }
    protected_path(&info.executable_path)
}

pub fn validate_target(request: &TerminationRequest) -> AppResult<ProcessInfo> {
    if request.issued_at > now_ms() + 2000 || now_ms().saturating_sub(request.issued_at) > 120_000 {
        return Err(AppError::new(
            "expired",
            "종료 요청이 만료되었습니다. 다시 확인해 주세요.",
        ));
    }
    let requester = process_info(request.requester.pid)?;
    if requester.identity != request.requester {
        return Err(AppError::new(
            "stale_process",
            "요청한 앱이 변경되었거나 종료되었습니다.",
        ));
    }
    let current = process_info(request.target.identity.pid)?;
    if current.identity != request.target.identity
        || current.executable_path != request.target.executable_path
        || (request.target.owner_id != "unknown" && current.owner_id != request.target.owner_id)
    {
        return Err(AppError::new(
            "stale_process",
            "프로세스가 변경되었습니다. 목록을 새로고침해 주세요.",
        ));
    }
    if protected(&current) || is_ancestor(current.identity.pid, requester.identity.pid) {
        return Err(AppError::new(
            "protected",
            "보호된 프로세스 또는 앱을 실행한 상위 프로세스는 종료할 수 없습니다.",
        ));
    }
    let (sockets, _) = collect_sockets()?;
    if !sockets.contains(&request.anchor) {
        return Err(AppError::new(
            "stale_socket",
            "이 프로세스가 더 이상 선택한 포트를 사용하지 않습니다.",
        ));
    }
    Ok(current)
}

fn is_ancestor(target: u32, mut pid: u32) -> bool {
    for _ in 0..128 {
        if target == pid {
            return true;
        }
        let Some(parent) = parent_pid(pid) else {
            break;
        };
        if parent == 0 || parent == pid {
            break;
        }
        pid = parent;
    }
    false
}
