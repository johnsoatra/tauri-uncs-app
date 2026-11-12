mod native;

use native::{notification, title_bar, window};

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(notification::bridge_plugin())
        .setup(|app| {
            window::create_main_window(app.handle())?;
            title_bar::apply(app.handle());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![notification::show_notification])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
