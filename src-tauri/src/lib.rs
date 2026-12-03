pub mod db;
pub mod domain;
pub mod error;

/// Entry point for the Tauri v2 desktop application.
pub fn run() {
    tauri::Builder::default()
        .run(tauri::generate_context!())
        .expect("error while running Helpy");
}
