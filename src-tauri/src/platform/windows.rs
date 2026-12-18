use crate::model::*;
use std::{
    ffi::OsStr,
    mem::{size_of, zeroed},
    os::windows::ffi::OsStrExt,
    ptr::null_mut,
};
use windows_sys::Win32::{
    Foundation::{
        CloseHandle, GlobalFree, LocalFree, FILETIME, HANDLE, HWND, INVALID_HANDLE_VALUE, LPARAM,
    },
    Security::{
        Authorization::ConvertSidToStringSidW, GetTokenInformation, TokenElevation, TokenUser,
        TOKEN_ELEVATION, TOKEN_QUERY, TOKEN_USER,
    },
    System::{
        DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData},
        Diagnostics::ToolHelp::{
            CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
            TH32CS_SNAPPROCESS,
        },
        Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE},
        Threading::{
            GetCurrentProcess, GetExitCodeProcess, GetProcessTimes, IsProcessCritical, OpenProcess,
            OpenProcessToken, QueryFullProcessImageNameW, TerminateProcess, WaitForSingleObject,
            PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE, PROCESS_TERMINATE,
        },
    },
    UI::{
        Shell::{ShellExecuteExW, SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW},
        WindowsAndMessaging::{
            EnumWindows, GetWindowThreadProcessId, PostMessageW, SW_HIDE, WM_CLOSE,
        },
    },
};

struct OwnedHandle(HANDLE);
impl OwnedHandle {
    fn new(raw: HANDLE) -> AppResult<Self> {
        if raw.is_null() || raw == INVALID_HANDLE_VALUE {
            Err(last_error(
                "process_unavailable",
                "프로세스 핸들을 열 수 없습니다",
            ))
        } else {
            Ok(Self(raw))
        }
    }
}
impl Drop for OwnedHandle {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.0);
        }
    }
}
fn last_error(code: &str, message: &str) -> AppError {
    let error = std::io::Error::last_os_error();
    AppError::new(
        if error.raw_os_error() == Some(5) {
            "permission_denied"
        } else {
            code
        },
        format!("{message}: {error}"),
    )
}
fn wide(text: &OsStr) -> Vec<u16> {
    text.encode_wide().chain(Some(0)).collect()
}
fn filetime(time: FILETIME) -> u64 {
    ((time.dwHighDateTime as u64) << 32) | time.dwLowDateTime as u64
}

fn creation_time(handle: HANDLE) -> AppResult<u64> {
    let (mut created, mut exited, mut kernel, mut user): (FILETIME, FILETIME, FILETIME, FILETIME) =
        unsafe { zeroed() };
    if unsafe { GetProcessTimes(handle, &mut created, &mut exited, &mut kernel, &mut user) } == 0 {
        return Err(last_error(
            "process_unavailable",
            "프로세스 시작 시각을 확인할 수 없습니다",
        ));
    }
    Ok(filetime(created))
}

fn owner_sid(handle: HANDLE) -> AppResult<String> {
    let mut token = null_mut();
    if unsafe { OpenProcessToken(handle, TOKEN_QUERY, &mut token) } == 0 {
        return Err(last_error(
            "permission_denied",
            "소유자를 확인할 수 없습니다",
        ));
    }
    let token = OwnedHandle::new(token)?;
    let mut size = 0;
    unsafe {
        GetTokenInformation(token.0, TokenUser, null_mut(), 0, &mut size);
    }
    if size == 0 {
        return Err(last_error(
            "permission_denied",
            "소유자를 확인할 수 없습니다",
        ));
    }
    // u64 storage satisfies TOKEN_USER's pointer alignment.
    let mut data = vec![0u64; (size as usize).div_ceil(8)];
    if unsafe {
        GetTokenInformation(
            token.0,
            TokenUser,
            data.as_mut_ptr().cast(),
            size,
            &mut size,
        )
    } == 0
    {
        return Err(last_error(
            "permission_denied",
            "소유자를 확인할 수 없습니다",
        ));
    }
    let user = unsafe { &*data.as_ptr().cast::<TOKEN_USER>() };
    let mut sid = null_mut();
    if unsafe { ConvertSidToStringSidW(user.User.Sid, &mut sid) } == 0 {
        return Err(last_error(
            "permission_denied",
            "소유자를 확인할 수 없습니다",
        ));
    }
    let mut len = 0;
    unsafe {
        while *sid.add(len) != 0 {
            len += 1;
        }
    }
    let result = String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(sid, len) });
    unsafe {
        LocalFree(sid.cast());
    }
    Ok(result)
}

pub fn process_info(pid: u32) -> AppResult<ProcessInfo> {
    let handle =
        OwnedHandle::new(unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) })?;
    let started = creation_time(handle.0)?;
    let mut path = vec![0u16; 32768];
    let mut length = path.len() as u32;
    if unsafe { QueryFullProcessImageNameW(handle.0, 0, path.as_mut_ptr(), &mut length) } == 0 {
        return Err(last_error(
            "process_unavailable",
            "실행 파일을 확인할 수 없습니다",
        ));
    }
    let path = String::from_utf16_lossy(&path[..length as usize]);
    let name = std::path::Path::new(&path)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let owner = owner_sid(handle.0).unwrap_or_else(|_| "unknown".into());
    let current_owner = owner_sid(unsafe { GetCurrentProcess() }).unwrap_or_default();
    Ok(ProcessInfo {
        identity: ProcessIdentity {
            pid,
            started_at: started.to_string(),
        },
        name,
        executable_path: path,
        is_current_user: owner != "unknown" && owner == current_owner,
        owner_id: owner,
        parent_pid: 0,
        created_at_ms: started.saturating_sub(116_444_736_000_000_000) / 10_000,
    })
}

pub fn parent_pid(pid: u32) -> Option<u32> {
    let snapshot =
        OwnedHandle::new(unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }).ok()?;
    let mut entry: PROCESSENTRY32W = unsafe { zeroed() };
    entry.dwSize = size_of::<PROCESSENTRY32W>() as u32;
    let mut ok = unsafe { Process32FirstW(snapshot.0, &mut entry) };
    while ok != 0 {
        if entry.th32ProcessID == pid {
            return Some(entry.th32ParentProcessID);
        }
        ok = unsafe { Process32NextW(snapshot.0, &mut entry) };
    }
    None
}

pub fn is_elevated() -> bool {
    let mut token = null_mut();
    if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) } == 0 {
        return false;
    }
    let Ok(token) = OwnedHandle::new(token) else {
        return false;
    };
    let mut elevation: TOKEN_ELEVATION = unsafe { zeroed() };
    let mut size = 0;
    unsafe {
        GetTokenInformation(
            token.0,
            TokenElevation,
            (&mut elevation as *mut TOKEN_ELEVATION).cast(),
            size_of::<TOKEN_ELEVATION>() as u32,
            &mut size,
        ) != 0
            && elevation.TokenIsElevated != 0
    }
}

pub fn same_process_running(identity: &ProcessIdentity) -> AppResult<bool> {
    let handle = unsafe {
        OpenProcess(
            PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE,
            0,
            identity.pid,
        )
    };
    if handle.is_null() && std::io::Error::last_os_error().raw_os_error() == Some(87) {
        return Ok(false);
    }
    let handle = OwnedHandle::new(handle)?;
    if unsafe { WaitForSingleObject(handle.0, 0) } == 0 {
        return Ok(false);
    }
    Ok(creation_time(handle.0)?.to_string() == identity.started_at)
}

pub fn protected_path(path: &str) -> bool {
    let path = path.replace('/', "\\").to_lowercase();
    let root = std::env::var("SystemRoot")
        .unwrap_or_else(|_| "C:\\Windows".into())
        .to_lowercase();
    path.starts_with(&format!("{root}\\system32\\"))
        || path.starts_with(&format!("{root}\\syswow64\\"))
}

pub fn collect_sockets() -> AppResult<(Vec<SocketRow>, Vec<String>)> {
    use netstat2::*;
    let sockets = get_sockets_info(
        AddressFamilyFlags::IPV4 | AddressFamilyFlags::IPV6,
        ProtocolFlags::TCP | ProtocolFlags::UDP,
    )
    .map_err(|e| {
        AppError::new(
            "collection_failed",
            format!("Windows 네트워크 테이블 조회 실패: {e}"),
        )
    })?;
    let mut rows = Vec::new();
    for socket in sockets {
        let (protocol, addr, port) = match socket.protocol_socket_info {
            ProtocolSocketInfo::Tcp(tcp) if tcp.state == TcpState::Listen => {
                ("tcp", tcp.local_addr, tcp.local_port)
            }
            ProtocolSocketInfo::Udp(udp) => ("udp", udp.local_addr, udp.local_port),
            _ => continue,
        };
        if port == 0 {
            continue;
        }
        let pids = if socket.associated_pids.is_empty() {
            vec![None]
        } else {
            socket.associated_pids.into_iter().map(Some).collect()
        };
        for pid in pids {
            rows.push(SocketRow {
                pid,
                protocol: protocol.into(),
                family: if addr.is_ipv4() { "ipv4" } else { "ipv6" }.into(),
                local_address: addr.to_string(),
                local_port: port,
            });
        }
    }
    rows.sort_by_key(SocketRow::key);
    rows.dedup();
    Ok((
        rows,
        vec!["Windows에서 보호된 프로세스의 상세 정보는 권한에 따라 제한될 수 있습니다.".into()],
    ))
}

struct WindowSearch {
    pid: u32,
    windows: Vec<HWND>,
}
unsafe extern "system" fn find_window(window: HWND, param: LPARAM) -> i32 {
    // SAFETY: EnumWindows invokes this synchronously with our live WindowSearch pointer.
    let search = unsafe { &mut *(param as *mut WindowSearch) };
    let mut pid = 0;
    unsafe {
        GetWindowThreadProcessId(window, &mut pid);
    }
    if pid == search.pid {
        search.windows.push(window);
    }
    1
}

pub fn signal(request: &TerminationRequest) -> AppResult<bool> {
    let rights = PROCESS_QUERY_LIMITED_INFORMATION
        | PROCESS_SYNCHRONIZE
        | if request.mode == TerminationMode::Force {
            PROCESS_TERMINATE
        } else {
            0
        };
    let handle = OwnedHandle::new(unsafe { OpenProcess(rights, 0, request.target.identity.pid) })?;
    if creation_time(handle.0)?.to_string() != request.target.identity.started_at {
        return Err(AppError::new("stale_process", "프로세스가 변경되었습니다."));
    }
    let mut critical = 0;
    if unsafe { IsProcessCritical(handle.0, &mut critical) } == 0 {
        return Err(last_error(
            "process_unavailable",
            "프로세스의 시스템 보호 여부를 확인할 수 없습니다",
        ));
    }
    if critical != 0 {
        return Err(AppError::new(
            "protected",
            "중요 시스템 프로세스는 종료할 수 없습니다.",
        ));
    }
    if request.mode == TerminationMode::Force {
        if unsafe { TerminateProcess(handle.0, 1) } == 0 {
            return Err(last_error("signal_failed", "프로세스를 종료할 수 없습니다"));
        }
    } else {
        let mut search = WindowSearch {
            pid: request.target.identity.pid,
            windows: Vec::new(),
        };
        if unsafe {
            EnumWindows(
                Some(find_window),
                (&mut search as *mut WindowSearch) as LPARAM,
            )
        } == 0
        {
            return Err(last_error(
                "signal_failed",
                "프로세스 창을 조회할 수 없습니다",
            ));
        }
        if search.windows.is_empty() {
            return Ok(false);
        }
        let mut sent = false;
        for window in search.windows {
            if unsafe { PostMessageW(window, WM_CLOSE, 0, 0) } != 0 {
                sent = true;
            }
        }
        if !sent {
            return Err(last_error(
                "permission_denied",
                "정상 종료 요청을 전달할 수 없습니다",
            ));
        }
    }
    // Keep the validated handle alive until the request has been delivered.
    Ok(true)
}

pub fn launch_elevated(payload: &str) -> AppResult<i32> {
    let exe =
        std::env::current_exe().map_err(|e| AppError::new("elevation_failed", e.to_string()))?;
    let file = wide(exe.as_os_str());
    let verb = wide(OsStr::new("runas"));
    let parameters = wide(OsStr::new(&format!("--elevated-terminate {payload}")));
    let mut info: SHELLEXECUTEINFOW = unsafe { zeroed() };
    info.cbSize = size_of::<SHELLEXECUTEINFOW>() as u32;
    info.fMask = SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC;
    info.lpVerb = verb.as_ptr();
    info.lpFile = file.as_ptr();
    info.lpParameters = parameters.as_ptr();
    info.nShow = SW_HIDE;
    if unsafe { ShellExecuteExW(&mut info) } == 0 {
        if std::io::Error::last_os_error().raw_os_error() == Some(1223) {
            return Err(AppError::new("cancelled", "관리자 승인을 취소했습니다."));
        }
        return Err(last_error(
            "elevation_failed",
            "관리자 작업을 실행하지 못했습니다",
        ));
    }
    let handle = OwnedHandle::new(info.hProcess)?;
    if unsafe { WaitForSingleObject(handle.0, 30_000) } != 0 {
        return Err(AppError::new(
            "elevation_failed",
            "관리자 작업 결과를 확인하지 못했습니다. 목록을 새로고침해 주세요.",
        ));
    }
    let mut code = 0;
    if unsafe { GetExitCodeProcess(handle.0, &mut code) } == 0 {
        return Err(last_error(
            "elevation_failed",
            "관리자 결과를 읽지 못했습니다",
        ));
    }
    Ok(code as i32)
}

pub fn copy_text(text: &str) -> AppResult<()> {
    let encoded = wide(OsStr::new(text));
    if unsafe { OpenClipboard(null_mut()) } == 0 {
        return Err(last_error("clipboard_failed", "클립보드를 열 수 없습니다"));
    }
    struct Clipboard;
    impl Drop for Clipboard {
        fn drop(&mut self) {
            unsafe {
                CloseClipboard();
            }
        }
    }
    let _clipboard = Clipboard;
    let memory = unsafe { GlobalAlloc(GMEM_MOVEABLE, encoded.len() * 2) };
    if memory.is_null() {
        return Err(last_error(
            "clipboard_failed",
            "클립보드 메모리를 할당하지 못했습니다",
        ));
    }
    let pointer = unsafe { GlobalLock(memory) };
    if pointer.is_null() {
        unsafe {
            GlobalFree(memory);
        }
        return Err(last_error(
            "clipboard_failed",
            "클립보드 메모리를 열지 못했습니다",
        ));
    }
    unsafe {
        std::ptr::copy_nonoverlapping(encoded.as_ptr(), pointer.cast::<u16>(), encoded.len());
        GlobalUnlock(memory);
    }
    if unsafe { EmptyClipboard() } == 0 || unsafe { SetClipboardData(13, memory) }.is_null() {
        unsafe {
            GlobalFree(memory);
        }
        return Err(last_error(
            "clipboard_failed",
            "클립보드에 복사하지 못했습니다",
        ));
    }
    Ok(())
}
