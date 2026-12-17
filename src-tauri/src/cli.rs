fn main() {
    if let Some(code) = port_monitor::termination::handle_elevated_args() {
        std::process::exit(code);
    }
    if std::env::args().nth(1).as_deref() != Some("snapshot") {
        eprintln!("Usage: port-monitor-cli snapshot\nRead-only JSON snapshot. Use the desktop app to manage processes.");
        std::process::exit(2);
    }
    match port_monitor::monitor::collect_snapshot(&Default::default()) {
        Ok(snapshot) => println!(
            "{}",
            serde_json::to_string_pretty(&snapshot).expect("serializable snapshot")
        ),
        Err(error) => {
            eprintln!("{error}");
            std::process::exit(1);
        }
    }
}
