#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
fn main() {
    if let Some(code) = port_monitor::termination::handle_elevated_args() {
        std::process::exit(code);
    }
    port_monitor::run();
}
