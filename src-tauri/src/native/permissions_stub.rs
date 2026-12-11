//! Non-Windows stand-in for `permissions.rs`, which depends on WebView2.
//! WKWebView on macOS prompts for camera/microphone itself, and notifications
//! are always enabled.

use tauri::{AppHandle, Wry, menu::{Menu, MenuEvent}};

pub fn notifications_enabled() -> bool {
    true
}

pub fn menu(app: &AppHandle) -> tauri::Result<Menu<Wry>> {
    // Standard macOS menu (app, Edit, Window...) so Cmd+C/V/Q etc. work.
    Menu::default(app)
}

pub fn on_menu_event(_app: &AppHandle, _event: MenuEvent) {}

pub fn apply_saved_sound(_app: &AppHandle) {}

pub fn watch_after_request(_app: &AppHandle) {}

pub fn refresh(_app: &AppHandle) {}
