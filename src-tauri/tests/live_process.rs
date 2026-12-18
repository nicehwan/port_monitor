use port_monitor::{model::*, monitor::Monitor, platform};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    net::{TcpListener, UdpSocket},
    path::Path,
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

#[derive(Serialize, Deserialize)]
struct FixtureInfo {
    pid: u32,
    tcp: u16,
    udp: u16,
}
struct Fixture(Child, FixtureInfo);
impl Fixture {
    fn start(directory: &Path, ignore_term: bool) -> Self {
        let ready = directory.join("fixture.json");
        let mut command = Command::new(std::env::current_exe().unwrap());
        command
            .args(["--ignored", "--exact", "fixture_server", "--nocapture"])
            .env("PM_TEST_READY", &ready)
            .env("PM_TEST_IGNORE_TERM", if ignore_term { "1" } else { "0" })
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            // Reproduce a background server with no GUI or console window.
            command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        }
        let mut fixture = Self(
            command.spawn().unwrap(),
            FixtureInfo {
                pid: 0,
                tcp: 0,
                udp: 0,
            },
        );
        let until = Instant::now() + Duration::from_secs(10);
        loop {
            if let Ok(data) = fs::read(&ready) {
                if let Ok(info) = serde_json::from_slice(&data) {
                    fixture.1 = info;
                    return fixture;
                }
            }
            if Instant::now() >= until {
                panic!("fixture failed to bind sockets");
            }
            std::thread::sleep(Duration::from_millis(30));
        }
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        if self.0.try_wait().ok().flatten().is_none() {
            let _ = self.0.kill();
        }
        let _ = self.0.wait();
    }
}

#[test]
#[ignore = "spawned only by the integration tests"]
fn fixture_server() {
    let path = std::env::var_os("PM_TEST_READY").expect("fixture requires a private ready path");
    #[cfg(target_os = "macos")]
    if std::env::var("PM_TEST_IGNORE_TERM").as_deref() == Ok("1") {
        unsafe {
            libc::signal(libc::SIGTERM, libc::SIG_IGN);
        }
    }
    let tcp = TcpListener::bind("127.0.0.1:0").unwrap();
    let udp = UdpSocket::bind("127.0.0.1:0").unwrap();
    let info = FixtureInfo {
        pid: std::process::id(),
        tcp: tcp.local_addr().unwrap().port(),
        udp: udp.local_addr().unwrap().port(),
    };
    fs::write(path, serde_json::to_vec(&info).unwrap()).unwrap();
    loop {
        std::thread::sleep(Duration::from_secs(1));
        std::hint::black_box((&tcp, &udp));
    }
}

#[test]
fn observes_real_tcp_udp_revalidates_and_terminates_only_its_fixture() {
    let directory = tempfile::tempdir().unwrap();
    let fixture = Fixture::start(directory.path(), false);
    let mut monitor = Monitor::new(directory.path().join("settings"));
    let snapshot = monitor.refresh().unwrap();
    let entry = snapshot
        .entries
        .iter()
        .find(|e| {
            e.socket.pid == Some(fixture.1.pid)
                && e.socket.local_port == fixture.1.tcp
                && e.socket.protocol == "tcp"
        })
        .expect("TCP fixture must be visible");
    assert!(snapshot
        .entries
        .iter()
        .any(|e| e.socket.pid == Some(fixture.1.pid)
            && e.socket.local_port == fixture.1.udp
            && e.socket.protocol == "udp"));
    assert_eq!(entry.scope, "loopback");
    let mut request = TerminationRequest {
        target: entry.process.clone().unwrap(),
        anchor: entry.socket.clone(),
        requester: platform::process_info(std::process::id()).unwrap().identity,
        mode: TerminationMode::Force,
        issued_at: now_ms(),
    };
    request.target.identity.started_at.push_str("-reused");
    assert_eq!(
        platform::validate_target(&request).unwrap_err().code,
        "stale_process"
    );
    request.target = entry.process.clone().unwrap();
    request.anchor.local_port = 0;
    assert_eq!(
        platform::validate_target(&request).unwrap_err().code,
        "stale_socket"
    );
    assert!(platform::same_process_running(&request.target.identity).unwrap());

    let plan = monitor
        .prepare(&snapshot.id, &entry.key, TerminationMode::Graceful)
        .unwrap();
    assert!(plan.affected.iter().any(|e| e.local_port == fixture.1.tcp));
    assert!(plan.affected.iter().any(|e| e.local_port == fixture.1.udp));
    let result = monitor.terminate(&plan.token, false).unwrap();
    #[cfg(target_os = "macos")]
    assert_eq!(result.status, "terminated");
    #[cfg(target_os = "windows")]
    {
        assert_eq!(result.status, "unsupported");
        let fresh = monitor.refresh().unwrap();
        let entry = fresh
            .entries
            .iter()
            .find(|e| e.socket.pid == Some(fixture.1.pid) && e.socket.protocol == "tcp")
            .unwrap();
        let force = monitor
            .prepare(&fresh.id, &entry.key, TerminationMode::Force)
            .unwrap();
        assert_eq!(
            monitor.terminate(&force.token, false).unwrap().status,
            "terminated"
        );
    }
    assert_eq!(
        monitor.terminate(&plan.token, false).unwrap_err().code,
        "expired"
    );
    assert!(!platform::same_process_running(&request.target.identity).unwrap());
    let history = monitor.store.activity().unwrap();
    assert!(history
        .iter()
        .any(|e| e.pid == fixture.1.pid && e.status == "terminated"));
    let fresh = monitor.refresh().unwrap();
    assert!(!fresh
        .entries
        .iter()
        .any(|e| e.socket.pid == Some(fixture.1.pid)));
}

#[test]
#[cfg(target_os = "macos")]
fn graceful_timeout_requires_a_new_confirmation_for_force() {
    let directory = tempfile::tempdir().unwrap();
    let fixture = Fixture::start(directory.path(), true);
    let mut monitor = Monitor::new(directory.path().join("settings"));
    let snapshot = monitor.refresh().unwrap();
    let entry = snapshot
        .entries
        .iter()
        .find(|e| e.socket.pid == Some(fixture.1.pid) && e.socket.protocol == "tcp")
        .unwrap();
    let identity = entry.process.as_ref().unwrap().identity.clone();
    let plan = monitor
        .prepare(&snapshot.id, &entry.key, TerminationMode::Graceful)
        .unwrap();
    assert_eq!(
        monitor.terminate(&plan.token, false).unwrap().status,
        "still-running"
    );
    assert!(platform::same_process_running(&identity).unwrap());
    let snapshot = monitor.refresh().unwrap();
    let entry = snapshot
        .entries
        .iter()
        .find(|e| e.socket.pid == Some(fixture.1.pid) && e.socket.protocol == "tcp")
        .unwrap();
    let plan = monitor
        .prepare(&snapshot.id, &entry.key, TerminationMode::Force)
        .unwrap();
    assert_eq!(
        monitor.terminate(&plan.token, false).unwrap().status,
        "terminated"
    );
}

#[test]
#[cfg(target_os = "windows")]
fn force_terminates_a_windowless_server_and_releases_tcp_and_udp() {
    let directory = tempfile::tempdir().unwrap();
    let mut fixture = Fixture::start(directory.path(), false);
    let mut monitor = Monitor::new(directory.path().join("settings"));
    let snapshot = monitor.refresh().unwrap();
    let entry = snapshot
        .entries
        .iter()
        .find(|e| e.socket.pid == Some(fixture.1.pid) && e.socket.protocol == "udp")
        .expect("UDP fixture must be visible");
    let identity = entry.process.as_ref().unwrap().identity.clone();
    let mut stale = TerminationRequest {
        target: entry.process.clone().unwrap(),
        anchor: entry.socket.clone(),
        requester: platform::process_info(std::process::id()).unwrap().identity,
        mode: TerminationMode::Force,
        issued_at: now_ms(),
    };
    stale.target.identity.started_at.push_str("-reused");
    assert_eq!(platform::signal(&stale).unwrap_err().code, "stale_process");
    assert!(platform::same_process_running(&identity).unwrap());

    let plan = monitor
        .prepare(&snapshot.id, &entry.key, TerminationMode::Force)
        .unwrap();
    assert!(plan.affected.iter().any(|s| s.local_port == fixture.1.tcp));
    assert!(plan.affected.iter().any(|s| s.local_port == fixture.1.udp));
    assert_eq!(
        monitor.terminate(&plan.token, false).unwrap().status,
        "terminated"
    );
    assert!(!platform::same_process_running(&identity).unwrap());
    fixture.0.wait().unwrap();
    let _tcp = TcpListener::bind(("127.0.0.1", fixture.1.tcp)).expect("TCP port must be reusable");
    let _udp = UdpSocket::bind(("127.0.0.1", fixture.1.udp)).expect("UDP port must be reusable");
}

#[test]
fn refuses_self_and_a_replayed_snapshot() {
    let directory = tempfile::tempdir().unwrap();
    let info = platform::process_info(std::process::id()).unwrap();
    assert!(platform::protected(&info));
    let mut monitor = Monitor::new(directory.path().into());
    assert_eq!(
        monitor
            .prepare("none", "none", TerminationMode::Force)
            .unwrap_err()
            .code,
        "stale_snapshot"
    );
    let fixture = Fixture::start(directory.path(), false);
    let snapshot = monitor.refresh().unwrap();
    let entry = snapshot
        .entries
        .iter()
        .find(|e| e.socket.pid == Some(fixture.1.pid))
        .unwrap();
    monitor.refresh().unwrap();
    assert_eq!(
        monitor
            .prepare(&snapshot.id, &entry.key, TerminationMode::Force)
            .unwrap_err()
            .code,
        "stale_snapshot"
    );
}
