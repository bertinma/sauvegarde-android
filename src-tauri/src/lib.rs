mod adb;
mod backup;
mod catalog;
mod commands;
mod error;
mod setup;
mod state;
mod thumbs;
mod watch;

use tauri::{Manager, RunEvent};

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .manage(state::AppState::default())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .invoke_handler(tauri::generate_handler![
            commands::setup_status,
            commands::install_tools,
            commands::platform,
            commands::start_watch,
            commands::current_devices,
            commands::scan_categories,
            commands::list_dir,
            commands::get_thumbnail,
            commands::destination_info,
            commands::set_phone_name,
            commands::prepare_backup,
            commands::start_backup,
            commands::cancel_backup,
            commands::retry_failed,
        ])
        .build(tauri::generate_context!())
        .expect("erreur au lancement de l'application")
        .run(|app, event| {
            // Le serveur adb lancé par l'app s'arrête avec elle.
            if let RunEvent::Exit = event
                && let Some(server) = app.state::<state::AppState>().server.get()
            {
                server.kill();
            }
        });
}
