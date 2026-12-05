pub mod analytics;
pub mod audio;
pub mod calendar;
pub mod commands;
pub mod connectors;
pub mod db;
pub mod detector;
pub mod domain;
pub mod error;
pub mod inference;
pub mod llm;
pub mod secrets;
pub mod tray;

use std::path::PathBuf;
use std::sync::Arc;

use tauri::Manager;

use crate::commands::AppState;
use crate::db::Database;
use crate::secrets::{OsKeychainStore, SecretStore};

/// Entry point for the Tauri v2 desktop application.
pub fn run() {
    let _ = tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .try_init();

    tauri::Builder::default()
        .setup(|app| {
            let db_path = resolve_db_path(app)?;
            let db = Database::open(&db_path)?;
            let recovered = db.repository().recover_interrupted_meetings()?;
            if !recovered.is_empty() {
                tracing::warn!(
                    count = recovered.len(),
                    "recovered interrupted meetings into FAILED state on startup"
                );
            }

            let secrets: Arc<dyn SecretStore> = Arc::new(OsKeychainStore::new());
            let state = AppState::new(db_path, db, secrets, app.handle().clone());
            app.manage(state);

            tray::setup_tray(app)?;
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_app_snapshot,
            commands::start_meeting,
            commands::stop_meeting,
            commands::retry_meeting,
            commands::update_manual_notes,
            commands::update_insights,
            commands::list_meetings,
            commands::search_meetings,
            commands::get_meeting_detail,
            commands::save_connector,
            commands::delete_connector,
            commands::test_connector,
            commands::dispatch_meeting,
            commands::get_settings,
            commands::save_settings,
            commands::save_secret,
            commands::test_audio_capture,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Helpy");
}

fn resolve_db_path(app: &tauri::App) -> Result<PathBuf, Box<dyn std::error::Error>> {
    if let Ok(custom_path) = std::env::var("HELPY_DB_PATH") {
        let trimmed = custom_path.trim();
        if !trimmed.is_empty() {
            return Ok(PathBuf::from(trimmed));
        }
    }
    let data_dir = app
        .path()
        .app_data_dir()
        .or_else(|_| app.path().app_local_data_dir())?;
    std::fs::create_dir_all(&data_dir)?;
    Ok(data_dir.join("helpy.db"))
}
