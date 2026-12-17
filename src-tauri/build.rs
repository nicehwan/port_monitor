fn main() {
    #[cfg(feature = "desktop")]
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(
        tauri_build::AppManifest::new().commands(&[
            "refresh_snapshot",
            "prepare_termination",
            "terminate_process",
            "load_settings",
            "save_settings",
            "get_activity",
            "copy_text",
        ]),
    ))
    .expect("Tauri build configuration failed");
}
