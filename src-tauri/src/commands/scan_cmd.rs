use crate::core::compare::ComparePipeline;
use crate::error::AppError;
use crate::models::{CompareOptions, CompareResult};
use crate::state::SessionManager;
use std::path::PathBuf;
use std::sync::Arc;
use tauri::{Emitter, State, Window};

#[tauri::command]
pub async fn compare_directories(
    dir_a: String,
    dir_b: String,
    request_id: u64,
    options: CompareOptions,
    window: Window,
    session: State<'_, Arc<SessionManager>>,
) -> Result<CompareResult, AppError> {
    let cancel_token = session.new_token();
    let mft_store = session.mft_store();
    let win = window.clone();

    tokio::task::spawn_blocking(move || {
        let path_a = PathBuf::from(&dir_a);
        let path_b = PathBuf::from(&dir_b);

        ComparePipeline::execute(
            &path_a,
            &path_b,
            request_id,
            &options,
            mft_store,
            cancel_token,
            move |payload| {
                let _ = win.emit("compare-progress", payload);
            },
        )
    })
    .await
    .map_err(|e| AppError::TaskExecution(e.to_string()))?
}

#[tauri::command]
pub fn cancel_comparison(session: State<'_, Arc<SessionManager>>) {
    session.cancel_current();
}
