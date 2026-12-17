use crate::{model::*, monitor::Monitor, platform};
use std::sync::{Arc, Mutex};
use tauri::{Manager, State};

type Shared = Arc<Mutex<Monitor>>;
async fn work<T: Send + 'static>(
    state: Shared,
    task: impl FnOnce(&mut Monitor) -> AppResult<T> + Send + 'static,
) -> AppResult<T> {
    tauri::async_runtime::spawn_blocking(move || {
        let mut monitor = state.lock().map_err(|_| {
            AppError::new(
                "internal",
                "앱 상태를 읽지 못했습니다. 앱을 다시 시작해 주세요.",
            )
        })?;
        task(&mut monitor)
    })
    .await
    .map_err(|_| AppError::new("internal", "백그라운드 작업을 완료하지 못했습니다."))?
}
#[tauri::command]
async fn refresh_snapshot(state: State<'_, Shared>) -> AppResult<Snapshot> {
    work(state.inner().clone(), |monitor| monitor.refresh()).await
}
#[tauri::command]
async fn prepare_termination(
    state: State<'_, Shared>,
    snapshot_id: String,
    entry_key: String,
    mode: TerminationMode,
) -> AppResult<TerminationPlan> {
    work(state.inner().clone(), move |monitor| {
        monitor.prepare(&snapshot_id, &entry_key, mode)
    })
    .await
}
#[tauri::command]
async fn terminate_process(
    state: State<'_, Shared>,
    token: String,
    elevate: bool,
) -> AppResult<TerminationOutcome> {
    work(state.inner().clone(), move |monitor| {
        monitor.terminate(&token, elevate)
    })
    .await
}
#[tauri::command]
async fn load_settings(state: State<'_, Shared>) -> AppResult<Settings> {
    work(state.inner().clone(), |monitor| monitor.store.settings()).await
}
#[tauri::command]
async fn save_settings(state: State<'_, Shared>, settings: Settings) -> AppResult<()> {
    work(state.inner().clone(), move |monitor| {
        monitor.store.save_settings(&settings)
    })
    .await
}
#[tauri::command]
async fn get_activity(state: State<'_, Shared>) -> AppResult<Vec<Activity>> {
    work(state.inner().clone(), |monitor| monitor.store.activity()).await
}
#[tauri::command]
async fn copy_text(text: String) -> AppResult<()> {
    if text.len() > 8192 {
        return Err(AppError::new("invalid_request", "복사할 값이 너무 깁니다."));
    }
    tauri::async_runtime::spawn_blocking(move || platform::copy_text(&text))
        .await
        .map_err(|_| AppError::new("clipboard_failed", "복사를 완료하지 못했습니다."))?
}

pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            app.manage(Arc::new(Mutex::new(Monitor::new(
                app.path().app_data_dir()?,
            ))));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            refresh_snapshot,
            prepare_termination,
            terminate_process,
            load_settings,
            save_settings,
            get_activity,
            copy_text
        ])
        .run(tauri::generate_context!())
        .expect("Port Monitor could not start");
}
