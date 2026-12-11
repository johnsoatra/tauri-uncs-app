//! Native notifications for the website.
//!
//! - [`show_notification`] is the Tauri command that shows a toast and, when it
//!   is clicked, focuses the window and hands the notification `data` back to
//!   the page. It must be listed in `build.rs` and allowed in
//!   `capabilities/default.json` (`allow-show-notification`), because the
//!   website is a remote origin.
//! - [`bridge_plugin`] injects `notification_bridge.js` into every page so the
//!   site's `registration.showNotification` calls go through the command.

#[cfg(any(windows, target_os = "macos"))]
use std::path::PathBuf;
#[cfg(windows)]
use std::path::Path;

use tauri::{AppHandle, Manager, Wry, plugin::TauriPlugin};

use super::{permissions, window};

/// JavaScript injected into every page.
const BRIDGE_SCRIPT: &str = include_str!("notification_bridge.js");

/// Plugin that injects the notification bridge script.
pub fn bridge_plugin() -> TauriPlugin<Wry> {
    tauri::plugin::Builder::<Wry, ()>::new("sw-notification-bridge")
        .js_init_script(BRIDGE_SCRIPT.to_string())
        .build()
}

#[cfg(target_os = "macos")]
pub fn init(app: &AppHandle) {
    super::mac_notify::init(app);
}

#[cfg(any(windows, target_os = "macos"))]
fn icon_file(app: &AppHandle, url: &str) -> Option<PathBuf> {
    use base64::{Engine, engine::general_purpose::STANDARD};
    use std::{
        collections::hash_map::DefaultHasher,
        fs,
        hash::{Hash, Hasher},
        process::Command,
    };
    #[cfg(windows)]
    use std::os::windows::process::CommandExt;
    let dir = app.path().app_cache_dir().ok()?.join("notification-icons");
    let mut hasher = DefaultHasher::new();
    url.hash(&mut hasher);
    let key = hasher.finish();
    for extension in ["png", "jpg"] {
        let path = dir.join(format!("{key:016x}.{extension}"));
        if path.exists() {
            return Some(path);
        }
    }
    let bytes = if let Some(encoded) = url.strip_prefix("data:image/png;base64,") {
        STANDARD.decode(encoded).ok()?
    } else if url.starts_with("https://") || url.starts_with("http://") {
        let mut curl = Command::new(if cfg!(windows) { "curl.exe" } else { "curl" });
        curl.args(["-sSLf", "--max-time", "10", "--max-filesize", "5000000", url]);
        #[cfg(windows)]
        curl.creation_flags(0x0800_0000);
        let output = curl.output().ok()?;
        if !output.status.success() {
            return None;
        }
        output.stdout
    } else {
        return None;
    };
    let extension = if bytes.starts_with(&[0x89, b'P', b'N', b'G']) {
        "png"
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        "jpg"
    } else {
        return None;
    };
    fs::create_dir_all(&dir).ok()?;
    let path = dir.join(format!("{key:016x}.{extension}"));
    fs::write(&path, bytes).ok()?;
    Some(path)
}

#[cfg(windows)]
fn toast(
    app: &AppHandle,
    title: &str,
    body: Option<&str>,
    data: Option<serde_json::Value>,
    icon: Option<&Path>,
) -> Result<(), String> {
    use tauri_winrt_notification::{IconCrop, Toast};
    let app_id = if tauri::is_dev() {
        Toast::POWERSHELL_APP_ID.to_string()
    } else {
        app.config().identifier.clone()
    };
    let click_app = app.clone();
    let mut toast = Toast::new(&app_id).title(title).on_activated(move |_| {
        window::focus_main_window(&click_app);
        if let Some(main) = window::main_window(&click_app) {
            let payload = data.clone().unwrap_or(serde_json::Value::Null);
            let _ = main.eval(format!(
                "window.__uncsNotificationClick && window.__uncsNotificationClick({payload});"
            ));
        }
        Ok(())
    });
    if let Some(body) = body {
        toast = toast.text1(body);
    }
    if let Some(icon) = icon {
        toast = toast.icon(icon, IconCrop::Circular, title);
    }
    toast.show().map_err(|e| e.to_string())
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
    icon: Option<String>,
) -> Result<(), String> {
    if !permissions::notifications_enabled() {
        return Ok(());
    }
    #[cfg(windows)]
    {
        std::thread::spawn(move || {
            let icon = icon.and_then(|url| icon_file(&app, &url));
            let shown = app.clone();
            let _ = app.run_on_main_thread(move || {
                let _ = toast(&shown, &title, body.as_deref(), data, icon.as_deref());
                if let Some(main) = window::main_window(&shown) {
                    let _ = main.request_user_attention(Some(tauri::UserAttentionType::Critical));
                }
            });
        });
        Ok(())
    }

    #[cfg(target_os = "macos")]
    {
        std::thread::spawn(move || {
            let icon = icon.and_then(|url| icon_file(&app, &url));
            super::mac_notify::show(&title, body.as_deref(), data.as_ref(), icon.as_deref());
        });
        Ok(())
    }

    #[cfg(not(any(windows, target_os = "macos")))]
    {
        use tauri_plugin_notification::NotificationExt;

        let _ = (&data, &icon, window::focus_main_window);
        let mut builder = app.notification().builder().title(title);
        if let Some(body) = body {
            builder = builder.body(body);
        }
        builder.show().map_err(|e| e.to_string())
    }
}
