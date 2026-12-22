#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod commands;
mod update_dialog;
use apex_legacy_core::config::Store;
use tauri::Manager;

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            // Explicit override for isolated QA / portable data. Never obtained from IPC.
            let root = std::env::var_os("APEX_LEGACY_DATA_DIR")
                .map(std::path::PathBuf::from)
                .unwrap_or(app.path().app_local_data_dir()?);
            let store = Store::open(&root)?;
            let logs = apex_legacy_core::storage::directory(&store.root, "logs")?;
            let appender = tracing_appender::rolling::Builder::new()
                .rotation(tracing_appender::rolling::Rotation::DAILY)
                .filename_prefix("apex-legacy")
                .max_log_files(7)
                .build(logs)?;
            let (writer, guard) = tracing_appender::non_blocking(appender);
            tracing_subscriber::fmt()
                .with_ansi(false)
                .with_writer(writer)
                .with_max_level(tracing::Level::INFO)
                .init();
            app.manage(guard);
            app.manage(store);
            tracing::info!("application_started");
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::snapshot,
            commands::pack_tracker,
            commands::detect_games,
            commands::select_detected,
            commands::choose_game,
            commands::import_intro,
            commands::import_catalog,
            commands::prepare_season,
            commands::download_season,
            commands::open_catalog_link,
            commands::check_updates,
            commands::download_update,
            commands::install_intro,
            commands::restore_backup,
            commands::verify_backup,
            commands::remove_intro,
            commands::choose_cover,
            commands::cover_data,
            commands::save_preferences,
            commands::set_favorite,
            commands::choose_storage,
            commands::recover,
            commands::launch,
            commands::read_log
        ])
        .run(tauri::generate_context!())
        .expect("Apex Legacy could not start");
}
