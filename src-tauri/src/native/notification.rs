//! Native notifications for the website.
//!
//! - [`show_notification`] is the Tauri command that shows a toast and, when it
//!   is clicked, focuses the window and hands the notification `data` back to
//!   the page. It must be listed in `build.rs` and allowed in
//!   `capabilities/default.json` (`allow-show-notification`), because the
//!   website is a remote origin.
//! - [`bridge_plugin`] injects `notification_bridge.js` into every page so the
//!   site's `registration.showNotification` calls go through the command.

use tauri::{AppHandle, Wry, plugin::TauriPlugin};

use super::{permissions, window};

/// JavaScript injected into every page.
const BRIDGE_SCRIPT: &str = include_str!("notification_bridge.js");

/// Plugin that injects the notification bridge script.
pub fn bridge_plugin() -> TauriPlugin<Wry> {
    tauri::plugin::Builder::<Wry, ()>::new("sw-notification-bridge")
        .js_init_script(BRIDGE_SCRIPT.to_string())
        .build()
}

/// Show a native notification. When it is clicked, focus the window and call
/// `window.__uncsNotificationClick(data)` in the page, mirroring what the
/// website's service worker does on `notificationclick`.
#[tauri::command]
pub fn show_notification(
    app: AppHandle,
    title: String,
    body: Option<String>,
    data: Option<serde_json::Value>,
) -> Result<(), String> {
    if !permissions::notifications_enabled() {
        return Ok(());
    }
    #[cfg(windows)]
    {
        use tauri_winrt_notification::Toast;

        let app_id = if tauri::is_dev() {
            Toast::POWERSHELL_APP_ID.to_string()
        } else {
            app.config().identifier.clone()
        };

        let click_app = app.clone();
        let mut toast = Toast::new(&app_id).title(&title).on_activated(move |_| {
            window::focus_main_window(&click_app);
            if let Some(main) = window::main_window(&click_app) {
                let payload = data.clone().unwrap_or(serde_json::Value::Null);
                let _ = main.eval(format!(
                    "window.__uncsNotificationClick && window.__uncsNotificationClick({payload});"
                ));
            }
            Ok(())
        });
        if let Some(body) = body.as_deref() {
            toast = toast.text1(body);
        }
        toast.show().map_err(|e| e.to_string())
    }

    #[cfg(not(windows))]
    {
        use tauri_plugin_notification::NotificationExt;

        let _ = (&data, window::focus_main_window);
        let mut builder = app.notification().builder().title(title);
        if let Some(body) = body {
            builder = builder.body(body);
        }
        builder.show().map_err(|e| e.to_string())
    }
}
