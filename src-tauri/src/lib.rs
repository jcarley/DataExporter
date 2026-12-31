mod applog;
pub mod commands;
pub mod db;
pub mod error;
pub mod guard;
pub mod model;
pub mod refresh;
pub mod runlog;
pub mod settings;
pub mod script;
pub mod sqlpackage;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    applog::init();
    applog::report_panics();
    match tauri::webview_version() {
        Ok(v) => log::info!("webview version {v}"),
        Err(e) => log::error!("webview not found: {e}"),
    }
    log::info!("starting Tauri");
    tauri::Builder::default()
        .on_page_load(|_, page| {
            if page.event() == tauri::webview::PageLoadEvent::Finished {
                applog::page_loaded();
            }
        })
        .plugin(tauri_plugin_opener::init())
        .manage(commands::Session::default())
        .invoke_handler(tauri::generate_handler![
            commands::check_sqlpackage,
            commands::connections_exist,
            commands::unlock_setups,
            commands::save_setups,
            commands::reset_connections,
            commands::load_unticked,
            commands::save_unticked,
            commands::test_connection,
            commands::list_tables,
            commands::check_destination,
            commands::start_refresh,
            commands::list_logs,
            commands::read_log,
            commands::delete_log,
            commands::open_logs_folder,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
