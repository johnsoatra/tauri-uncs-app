mod native;

use native::{notification, updater, window};

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default();
    #[cfg(desktop)]
    let builder = builder
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            window::focus_main_window(app);
        }))
        .plugin(
            tauri_plugin_window_state::Builder::default()
                .skip_initial_state(window::MAIN_WINDOW)
                .with_state_flags(
                    tauri_plugin_window_state::StateFlags::POSITION
                        | tauri_plugin_window_state::StateFlags::SIZE
                        | tauri_plugin_window_state::StateFlags::MAXIMIZED,
                )
                .build(),
        )
        .plugin(tauri_plugin_updater::Builder::new().build());
    builder
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(notification::bridge_plugin())
        .setup(|app| {
            window::create_main_window(app.handle())?;
            updater::start(app.handle());
            #[cfg(target_os = "macos")]
            notification::init(app.handle());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![notification::show_notification])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
