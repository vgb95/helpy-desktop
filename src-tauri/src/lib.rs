pub mod analytics;
pub mod audio;
pub mod auth;
pub mod calendar;
pub mod commands;
pub mod connectors;
pub mod contacts;
pub mod db;
pub mod detector;
pub mod domain;
pub mod error;
pub mod inference;
pub mod llm;
pub mod memory;
pub mod runtime;
pub mod secrets;
pub mod simulator;
pub mod tray;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use tauri::{Emitter, Manager};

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
            let resource_dir = app.path().resource_dir().ok();
            let state = AppState::new(db_path, db, secrets, app.handle().clone())
                .with_resource_dir(resource_dir);
            app.manage(state);

            let detector_handle = app.handle().clone();
            std::thread::Builder::new()
                .name("helpy-call-detector".to_string())
                .spawn(move || loop {
                    std::thread::sleep(Duration::from_secs(15));
                    let app_state = detector_handle.state::<AppState>();
                    if let Ok(Some(evt)) = commands::poll_call_detector_tick(&app_state) {
                        let _ = detector_handle.emit(commands::EVENT_CALL_DETECTED, &evt);
                    }
                })
                .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))?;

            tray::setup_tray(app)?;
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_app_snapshot,
            commands::start_meeting,
            commands::stop_meeting,
            commands::retry_meeting,
            commands::update_manual_notes,
            commands::update_meeting_title,
            commands::delete_meeting,
            commands::delete_transcript_segment,
            commands::clear_transcript,
            commands::clear_meeting_insights,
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
            commands::get_model_presets,
            commands::test_llm_connection,
            commands::get_upcoming_calendar_events,
            commands::get_pre_meeting_brief,
            commands::check_active_call,
            commands::dismiss_detected_call,
            commands::get_workspace_analytics,
            commands::export_telemetry_summary,
            commands::get_auth_session,
            commands::sign_in,
            commands::refresh_auth_session,
            commands::sign_out,
            commands::run_simulated_meeting,
            commands::get_team_admin_overview,
            commands::get_local_runtime_status,
            commands::provision_local_runtime,
            commands::uninstall_local_ai_runtime,
            commands::sync_telemetry_to_webapp,
            commands::publish_shareable_summary,
            commands::ask_helpy_companion,
            commands::create_solo_note,
            commands::start_note_dictation,
            commands::stop_note_dictation,
            commands::generate_note_insights,
            commands::factory_reset_workspace,
            commands::get_meeting_memory,
            commands::execute_action_card,
            commands::set_meeting_project,
            commands::search_contacts,
            commands::save_contact,
            commands::sync_macos_contacts,
            commands::get_macos_permissions_status,
            commands::request_macos_permission,
            commands::execute_email_action,
            commands::execute_calendar_action,
            commands::execute_reminder_action,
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
