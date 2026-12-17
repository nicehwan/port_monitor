use crate::model::*;
use std::{
    ffi::c_void,
    io::Read,
    mem::size_of,
    process::{Command, Stdio},
    time::Duration,
};
use wait_timeout::ChildExt;

// Layout from Apple's <sys/proc_info.h>, PROC_PIDTBSDINFO.
#[repr(C)]
#[derive(Default)]
struct ProcBsdInfo {
    flags: u32,
    status: u32,
    xstatus: u32,
    pid: u32,
    ppid: u32,
    uid: u32,
    gid: u32,
    ruid: u32,
    rgid: u32,
    svuid: u32,
    svgid: u32,
    reserved: u32,
    comm: [u8; 16],
    name: [u8; 32],
    nfiles: u32,
    pgid: u32,
    jobc: u32,
    tdev: u32,
    tpgid: u32,
    nice: i32,
    start_sec: u64,
    start_usec: u64,
}
#[link(name = "proc")]
unsafe extern "C" {
    fn proc_pidinfo(pid: i32, flavor: i32, arg: u64, buffer: *mut c_void, buffersize: i32) -> i32;
    fn proc_pidpath(pid: i32, buffer: *mut c_void, buffersize: u32) -> i32;
}

pub fn process_info(pid: u32) -> AppResult<ProcessInfo> {
    if pid > i32::MAX as u32 {
        return Err(AppError::new("invalid_pid", "잘못된 PID입니다."));
    }
    let mut bsd = ProcBsdInfo::default();
    // SAFETY: bsd has the C ABI layout and its exact size is passed to libproc.
    let read = unsafe {
        proc_pidinfo(
            pid as i32,
            3,
            0,
            (&mut bsd as *mut ProcBsdInfo).cast(),
            size_of::<ProcBsdInfo>() as i32,
        )
    };
    if read != size_of::<ProcBsdInfo>() as i32 || bsd.start_sec == 0 {
        return Err(AppError::new(
            "process_unavailable",
            "프로세스가 종료되었거나 정보를 읽을 권한이 없습니다.",
        ));
    }
    let mut path = [0u8; 4096];
    // SAFETY: path is a writable buffer of the supplied size.
    let len = unsafe { proc_pidpath(pid as i32, path.as_mut_ptr().cast(), path.len() as u32) };
    if len <= 0 {
        return Err(AppError::new(
            "process_unavailable",
            "실행 파일 정보를 확인할 수 없습니다.",
        ));
    }
    let path = c_string(&path);
    let name = std::path::Path::new(&path)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| c_string(&bsd.comm));
    Ok(ProcessInfo {
        identity: ProcessIdentity {
            pid,
            started_at: format!("{}:{:06}", bsd.start_sec, bsd.start_usec),
        },
        name,
        executable_path: path,
        owner_id: bsd.uid.to_string(),
        // SAFETY: getuid/geteuid have no memory preconditions.
        is_current_user: bsd.uid == unsafe { libc::getuid() },
        parent_pid: bsd.ppid,
        created_at_ms: bsd.start_sec * 1000 + bsd.start_usec / 1000,
    })
}

fn c_string(bytes: &[u8]) -> String {
    String::from_utf8_lossy(&bytes[..bytes.iter().position(|c| *c == 0).unwrap_or(bytes.len())])
        .into_owned()
}

pub fn is_elevated() -> bool {
    unsafe { libc::geteuid() == 0 }
}
pub fn parent_pid(pid: u32) -> Option<u32> {
    process_info(pid).ok().map(|p| p.parent_pid)
}
pub fn same_process_running(identity: &ProcessIdentity) -> AppResult<bool> {
    let mut bsd = ProcBsdInfo::default();
    let read = unsafe {
        proc_pidinfo(
            identity.pid as i32,
            3,
            0,
            (&mut bsd as *mut ProcBsdInfo).cast(),
            size_of::<ProcBsdInfo>() as i32,
        )
    };
    if read == size_of::<ProcBsdInfo>() as i32 {
        return Ok(bsd.status != 5
            && format!("{}:{:06}", bsd.start_sec, bsd.start_usec) == identity.started_at);
    }
    // libproc reports ESRCH for a zombie even while kill(pid, 0) still succeeds.
    if std::io::Error::last_os_error().raw_os_error() == Some(libc::ESRCH) {
        return Ok(false);
    }
    if unsafe { libc::kill(identity.pid as i32, 0) } != 0
        && std::io::Error::last_os_error().raw_os_error() == Some(libc::ESRCH)
    {
        return Ok(false);
    }
    Err(AppError::new(
        "observation_failed",
        "프로세스 상태를 확인할 수 없습니다.",
    ))
}
pub fn protected_path(path: &str) -> bool {
    path.starts_with("/System/")
        || path.starts_with("/usr/libexec/")
        || path.starts_with("/sbin/")
        || path.starts_with("/usr/sbin/")
}

pub fn collect_sockets() -> AppResult<(Vec<SocketRow>, Vec<String>)> {
    let mut command = Command::new("/usr/sbin/lsof");
    command.args(["-nP", "-iTCP", "-iUDP", "-F0pcuftPnT"]);
    let (status, stdout, stderr) = output_with_timeout(command, Duration::from_secs(6))?;
    if !status.success() && !(status.code() == Some(1) && stdout.is_empty() && stderr.is_empty()) {
        return Err(AppError::new(
            "collection_failed",
            "포트 정보를 수집하지 못했습니다. lsof와 조회 권한을 확인해 주세요.",
        ));
    }
    let mut warnings =
        vec!["조회 권한에 따라 일부 시스템 프로세스와 소켓은 표시되지 않을 수 있습니다.".into()];
    if !stderr.is_empty() {
        warnings.push("수집 도구에서 경고를 반환했습니다. 일부 정보가 제한될 수 있습니다.".into());
    }
    Ok((parse_lsof(&stdout)?, warnings))
}

pub fn output_with_timeout(
    mut command: Command,
    timeout: Duration,
) -> AppResult<(std::process::ExitStatus, Vec<u8>, Vec<u8>)> {
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| AppError::new("command_failed", format!("시스템 도구 실행 실패: {e}")))?;
    let stdout = child.stdout.take().expect("stdout piped");
    let stderr = child.stderr.take().expect("stderr piped");
    let read = |stream: Box<dyn Read + Send>| {
        std::thread::spawn(move || {
            let mut data = Vec::new();
            stream
                .take(8 * 1024 * 1024 + 1)
                .read_to_end(&mut data)
                .map(|_| data)
        })
    };
    let out = read(Box::new(stdout));
    let err = read(Box::new(stderr));
    let status = child.wait_timeout(timeout);
    if !matches!(status, Ok(Some(_))) {
        let _ = child.kill();
        let _ = child.wait();
    }
    let stdout = out
        .join()
        .map_err(|_| AppError::new("read_failed", "출력을 읽지 못했습니다."))?
        .map_err(|e| AppError::new("read_failed", e.to_string()))?;
    let stderr = err
        .join()
        .map_err(|_| AppError::new("read_failed", "출력을 읽지 못했습니다."))?
        .map_err(|e| AppError::new("read_failed", e.to_string()))?;
    let status = status
        .map_err(|e| AppError::new("command_failed", e.to_string()))?
        .ok_or_else(|| {
            AppError::new(
                "timeout",
                "포트 조회 시간이 초과되었습니다. 다시 시도해 주세요.",
            )
        })?;
    if stdout.len() > 8 * 1024 * 1024 || stderr.len() > 8 * 1024 * 1024 {
        return Err(AppError::new(
            "output_limit",
            "수집 결과가 허용 크기를 초과했습니다.",
        ));
    }
    Ok((status, stdout, stderr))
}

#[derive(Default)]
struct FileRecord {
    family: String,
    protocol: String,
    address: String,
    state: String,
}

pub fn parse_lsof(bytes: &[u8]) -> AppResult<Vec<SocketRow>> {
    let text = std::str::from_utf8(bytes)
        .map_err(|_| AppError::new("parse_failed", "수집 결과의 문자 인코딩을 읽지 못했습니다."))?;
    let mut rows = Vec::new();
    let mut pid = None;
    let mut file = FileRecord::default();
    let mut files_seen = 0;
    fn commit(rows: &mut Vec<SocketRow>, pid: Option<u32>, file: &FileRecord) {
        if !["TCP", "UDP"].contains(&file.protocol.as_str())
            || !["IPv4", "IPv6"].contains(&file.family.as_str())
        {
            return;
        }
        if file.protocol == "TCP" && file.state != "LISTEN" {
            return;
        }
        let local = file.address.split("->").next().unwrap_or_default();
        let Some((address, port)) = local.rsplit_once(':') else {
            return;
        };
        let Ok(port) = port.parse::<u16>() else {
            return;
        };
        if port == 0 {
            return;
        }
        let address = address.trim_start_matches('[').trim_end_matches(']');
        let address = if address == "*" {
            if file.family == "IPv6" {
                "::"
            } else {
                "0.0.0.0"
            }
        } else {
            address
        };
        if address
            .split('%')
            .next()
            .unwrap_or_default()
            .parse::<std::net::IpAddr>()
            .is_err()
        {
            return;
        }
        rows.push(SocketRow {
            pid,
            protocol: file.protocol.to_lowercase(),
            family: file.family.to_lowercase(),
            local_address: address.into(),
            local_port: port,
        });
    }
    for field in text.split(['\0', '\n']).filter(|f| !f.is_empty()) {
        let (tag, value) = field.split_at(1);
        match tag {
            "p" => {
                commit(&mut rows, pid, &file);
                file = FileRecord::default();
                pid = value.parse().ok();
            }
            "f" => {
                commit(&mut rows, pid, &file);
                file = FileRecord::default();
                files_seen += 1;
            }
            "t" => file.family = value.into(),
            "P" => file.protocol = value.into(),
            "n" => file.address = value.into(),
            "T" if value.starts_with("ST=") => file.state = value[3..].into(),
            _ => {}
        }
    }
    commit(&mut rows, pid, &file);
    if !text.is_empty() && files_seen == 0 {
        return Err(AppError::new(
            "parse_failed",
            "지원하지 않는 포트 수집 출력 형식입니다.",
        ));
    }
    rows.sort_by_key(SocketRow::key);
    rows.dedup();
    Ok(rows)
}

pub fn signal(request: &TerminationRequest) -> AppResult<bool> {
    let current = process_info(request.target.identity.pid)?;
    if current.identity != request.target.identity {
        return Err(AppError::new("stale_process", "프로세스가 변경되었습니다."));
    }
    let signal = if request.mode == TerminationMode::Graceful {
        libc::SIGTERM
    } else {
        libc::SIGKILL
    };
    // SAFETY: the positive PID and identity have been verified; never signal a process group.
    if unsafe { libc::kill(current.identity.pid as i32, signal) } != 0 {
        let error = std::io::Error::last_os_error();
        return Err(AppError::new(
            if error.raw_os_error() == Some(libc::EPERM) {
                "permission_denied"
            } else {
                "signal_failed"
            },
            format!("종료 요청 실패: {error}"),
        ));
    }
    Ok(true)
}

pub fn launch_elevated(payload: &str) -> AppResult<i32> {
    let exe =
        std::env::current_exe().map_err(|e| AppError::new("elevation_failed", e.to_string()))?;
    fn quote(text: &str) -> String {
        format!("'{}'", text.replace('\'', "'\\''"))
    }
    let command = format!(
        "{} --elevated-terminate {}; result=$?; printf '%s' \"$result\"",
        quote(&exe.to_string_lossy()),
        quote(payload)
    );
    let literal = command.replace('\\', "\\\\").replace('"', "\\\"");
    let script = format!("do shell script \"{literal}\" with administrator privileges");
    // OS authentication owns the password UI. No credentials enter this application.
    let output = Command::new("/usr/bin/osascript")
        .args(["-e", &script])
        .stdin(Stdio::null())
        .output()
        .map_err(|e| AppError::new("elevation_failed", e.to_string()))?;
    if !output.status.success() {
        let cancelled = String::from_utf8_lossy(&output.stderr).contains("-128");
        return Err(AppError::new(
            if cancelled {
                "cancelled"
            } else {
                "elevation_failed"
            },
            if cancelled {
                "관리자 인증을 취소했습니다."
            } else {
                "관리자 인증 또는 실행에 실패했습니다."
            },
        ));
    }
    String::from_utf8_lossy(&output.stdout)
        .trim()
        .parse()
        .map_err(|_| {
            AppError::new(
                "elevation_failed",
                "관리자 작업의 결과를 확인하지 못했습니다.",
            )
        })
}

pub fn copy_text(text: &str) -> AppResult<()> {
    use std::io::Write;
    let mut child = Command::new("/usr/bin/pbcopy")
        .stdin(Stdio::piped())
        .spawn()
        .map_err(|e| AppError::new("clipboard_failed", e.to_string()))?;
    child
        .stdin
        .take()
        .expect("stdin piped")
        .write_all(text.as_bytes())
        .map_err(|e| AppError::new("clipboard_failed", e.to_string()))?;
    if !child
        .wait()
        .map_err(|e| AppError::new("clipboard_failed", e.to_string()))?
        .success()
    {
        return Err(AppError::new("clipboard_failed", "복사하지 못했습니다."));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parses_ipv6_udp_duplicates_and_rejects_connected_tcp() {
        let data = b"p123\0cnode\0\nf1\0tIPv6\0PTCP\0n[::1]:3000\0TST=LISTEN\0\nf2\0tIPv6\0PTCP\0n[::1]:3000\0TST=LISTEN\0\nf3\0tIPv4\0PUDP\0n*:5353\0\nf4\0tIPv4\0PUDP\0n127.0.0.1:49000->1.1.1.1:53\0\nf5\0tIPv4\0PTCP\0n127.0.0.1:40000->1.1.1.1:443\0TST=ESTABLISHED\0\np124\0f4\0tIPv6\0PTCP\0n*:443\0TST=LISTEN\0";
        let rows = parse_lsof(data).unwrap();
        assert_eq!(rows.len(), 4);
        assert!(rows
            .iter()
            .any(|r| r.local_address == "::1" && r.local_port == 3000));
        assert!(rows
            .iter()
            .any(|r| r.local_address == "0.0.0.0" && r.local_port == 5353));
        assert!(rows
            .iter()
            .any(|r| r.local_address == "::" && r.pid == Some(124)));
    }
    #[test]
    fn native_process_identity_is_precise_and_repeatable() {
        assert_eq!(size_of::<ProcBsdInfo>(), 136);
        let a = process_info(std::process::id()).unwrap();
        assert_eq!(
            a.identity,
            process_info(std::process::id()).unwrap().identity
        );
        assert!(a.identity.started_at.contains(':'));
        assert!(a.created_at_ms <= now_ms());
    }
}
