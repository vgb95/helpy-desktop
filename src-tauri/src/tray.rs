use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{App, AppHandle, Emitter, Manager};

use crate::commands;
use crate::error::{HelpyError, HelpyResult};

pub const TRAY_ID: &str = "helpy-tray";
pub const MENU_START_MEETING: &str = "tray_start_meeting";
pub const MENU_STOP_MEETING: &str = "tray_stop_meeting";
pub const MENU_OPEN_HELPY: &str = "tray_open_helpy";
pub const MENU_QUIT: &str = "tray_quit";

/// Configures the Helpy system tray icon and menu (`Start Meeting`, `Stop Meeting`, `Open Helpy`, `Quit`).
pub fn setup_tray(app: &App) -> HelpyResult<()> {
    // Remove auto-created tray icon from tauri.conf.json if present so only one tray icon exists.
    let _ = app.remove_tray_by_id("main");

    let start_item = MenuItem::with_id(app, MENU_START_MEETING, "Start Meeting", true, None::<&str>)
        .map_err(|e| HelpyError::Validation(format!("failed to create tray Start item: {e}")))?;
    let stop_item = MenuItem::with_id(app, MENU_STOP_MEETING, "Stop Meeting", true, None::<&str>)
        .map_err(|e| HelpyError::Validation(format!("failed to create tray Stop item: {e}")))?;
    let sep1 = PredefinedMenuItem::separator(app)
        .map_err(|e| HelpyError::Validation(format!("failed to create tray separator: {e}")))?;
    let open_item = MenuItem::with_id(app, MENU_OPEN_HELPY, "Open Helpy", true, None::<&str>)
        .map_err(|e| HelpyError::Validation(format!("failed to create tray Open item: {e}")))?;
    let sep2 = PredefinedMenuItem::separator(app)
        .map_err(|e| HelpyError::Validation(format!("failed to create tray separator: {e}")))?;
    let quit_item = MenuItem::with_id(app, MENU_QUIT, "Quit", true, None::<&str>)
        .map_err(|e| HelpyError::Validation(format!("failed to create tray Quit item: {e}")))?;

    let menu = Menu::with_items(
        app,
        &[
            &start_item,
            &stop_item,
            &sep1,
            &open_item,
            &sep2,
            &quit_item,
        ],
    )
    .map_err(|e| HelpyError::Validation(format!("failed to build tray menu: {e}")))?;

    let mut builder = TrayIconBuilder::with_id(TRAY_ID)
        .menu(&menu)
        .tooltip("Helpy — Local Meeting Assistant")
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| {
            handle_menu_event(app, event.id().as_ref());
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                toggle_main_window(tray.app_handle());
            }
        });

    if let Some(icon) = app.default_window_icon().cloned() {
        builder = builder.icon(icon);
    }

    builder
        .build(app)
        .map_err(|e| HelpyError::Validation(format!("failed to build system tray icon: {e}")))?;

    Ok(())
}

/// Shows, unminimizes, and focuses the main Helpy window, or hides it if already visible and focused.
pub fn toggle_main_window(app: &AppHandle) {
    let Some(window) = app.get_webview_window("main") else {
        return;
    };

    let visible = window.is_visible().unwrap_or(false);
    let focused = window.is_focused().unwrap_or(false);
    if visible && focused {
        let _ = window.hide();
    } else {
        show_main_window(app);
    }
}

/// Ensures the main Helpy window is visible and focused.
pub fn show_main_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}

fn handle_menu_event(app: &AppHandle, menu_id: &str) {
    match menu_id {
        MENU_START_MEETING => {
            let _ = app.emit("tray:start_meeting", ());
            let handle = app.clone();
            tauri::async_runtime::spawn_blocking(move || {
                if let Err(err) = commands::trigger_start_from_tray(&handle) {
                    tracing::warn!("tray start meeting failed: {err}");
                    let _ = handle.emit("tray:error", err.to_string());
                }
            });
            show_main_window(app);
        }
        MENU_STOP_MEETING => {
            let _ = app.emit("tray:stop_meeting", ());
            let handle = app.clone();
            tauri::async_runtime::spawn_blocking(move || {
                if let Err(err) = commands::trigger_stop_from_tray(&handle) {
                    tracing::warn!("tray stop meeting failed: {err}");
                    let _ = handle.emit("tray:error", err.to_string());
                }
            });
        }
        MENU_OPEN_HELPY => {
            toggle_main_window(app);
        }
        MENU_QUIT => {
            app.exit(0);
        }
        _ => {}
    }
}
