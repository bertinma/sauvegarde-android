mod adb;
mod catalog;
mod commands;
mod error;
mod setup;
mod state;
mod watch;

use tauri::{Manager, RunEvent};

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .manage(state::AppState::default())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![
            commands::setup_status,
            commands::install_tools,
            commands::platform,
            commands::start_watch,
            commands::current_devices,
            commands::scan_categories,
        ])
        .build(tauri::generate_context!())
        .expect("erreur au lancement de l'application")
        .run(|app, event| {
            // Le serveur adb lancé par l'app s'arrête avec elle.
            if let RunEvent::Exit = event {
                if let Some(server) = app.state::<state::AppState>().server.get() {
                    server.kill();
                }
            }
        });
}
