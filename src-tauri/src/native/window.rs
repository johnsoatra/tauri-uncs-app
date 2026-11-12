//! The main application window.

use tauri::{
    AppHandle, Manager, WebviewWindow, WebviewWindowBuilder, webview::NewWindowResponse,
};

use super::links;

/// Label of the main window (see `app.windows` in tauri.conf.json).
pub const MAIN_WINDOW: &str = "main";

pub fn main_window(app: &AppHandle) -> Option<WebviewWindow> {
    app.get_webview_window(MAIN_WINDOW)
}

/// Bring the main window to the front (restore it if minimized / hidden).
pub fn focus_main_window(app: &AppHandle) {
    if let Some(window) = main_window(app) {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

/// Create the main window from its `tauri.conf.json` entry (which has
/// `"create": false`) so we can hook new-window requests.
///
/// Links with `target="_blank"` and `window.open(...)` would otherwise do
/// nothing inside the webview. Our own domains (see `links.rs`) load in this
/// window; any other site opens in the default browser.
pub fn create_main_window(app: &AppHandle) -> tauri::Result<()> {
    let config = app
        .config()
        .app
        .windows
        .iter()
        .find(|window| window.label == MAIN_WINDOW)
        .cloned()
        .expect("main window missing from tauri.conf.json");

    let new_window_app = app.clone();
    WebviewWindowBuilder::from_config(app, &config)?
        // target="_blank" / window.open: our own pages load in this window
        // (a separate window would have no access to the notification
        // bridge); everything else opens in the default browser.
        .on_new_window(move |url, _features| {
            if links::is_app_url(&url) {
                if let Some(window) = main_window(&new_window_app) {
                    let _ = window.navigate(url);
                }
            } else {
                links::open_externally(&url);
            }
            NewWindowResponse::Deny
        })
        // Plain links / redirects away from our domains must not replace the
        // app; send them to the browser instead.
        .on_navigation(|url| {
            if links::is_app_url(url) {
                true
            } else {
                links::open_externally(url);
                false
            }
        })
        .build()?;
    Ok(())
}
