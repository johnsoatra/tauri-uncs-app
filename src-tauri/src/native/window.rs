//! The main application window.

use std::{collections::HashMap, fs};

use serde::Deserialize;
use tauri::{
    AppHandle, Manager, WebviewWindow, WebviewWindowBuilder, utils::config::WindowConfig,
    webview::{NewWindowResponse, PageLoadEvent, PermissionResponse},
};

use super::{links, permissions, updater};

/// Label of the main window (see `app.windows` in tauri.conf.json).
pub const MAIN_WINDOW: &str = "main";

#[derive(Deserialize)]
struct SavedState {
    width: u32,
    height: u32,
    x: i32,
    y: i32,
    maximized: bool,
}

fn apply_saved_state(app: &AppHandle, config: &mut WindowConfig) {
    let Ok(dir) = app.path().app_config_dir() else { return };
    let Ok(text) = fs::read_to_string(dir.join(tauri_plugin_window_state::DEFAULT_FILENAME))
    else {
        return;
    };
    let Ok(mut states) = serde_json::from_str::<HashMap<String, SavedState>>(&text) else {
        return;
    };
    let Some(state) = states.remove(MAIN_WINDOW) else { return };
    if state.width == 0 || state.height == 0 {
        return;
    }
    let Ok(monitors) = app.available_monitors() else { return };
    let Some(monitor) = monitors.iter().find(|monitor| {
        let origin = monitor.position();
        let size = monitor.size();
        state.x < origin.x + size.width as i32
            && state.x + state.width as i32 > origin.x
            && state.y < origin.y + size.height as i32
            && state.y + state.height as i32 > origin.y
    }) else {
        return;
    };
    let scale = monitor.scale_factor();
    config.x = Some(f64::from(state.x) / scale);
    config.y = Some(f64::from(state.y) / scale);
    config.width = f64::from(state.width) / scale;
    config.height = f64::from(state.height) / scale;
    config.maximized = state.maximized;
}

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
    let mut config = app
        .config()
        .app
        .windows
        .iter()
        .find(|window| window.label == MAIN_WINDOW)
        .cloned()
        .expect("main window missing from tauri.conf.json");
    apply_saved_state(app, &mut config);
    let scale = app
        .primary_monitor()
        .ok()
        .flatten()
        .map_or(1.0, |monitor| monitor.scale_factor());
    config.height += menu_bar_height(scale);
    let new_window_app = app.clone();
    let window = WebviewWindowBuilder::from_config(app, &config)?
        .theme(if cfg!(windows) { Some(tauri::Theme::Dark) } else { None })
        .menu(permissions::menu(app)?)
        .on_menu_event(|window, event| {
            let app = window.app_handle();
            updater::on_menu_event(app, &event);
            permissions::on_menu_event(app, event);
        })
        .on_permission_request(|webview, _kind| {
            permissions::watch_after_request(webview.app_handle());
            PermissionResponse::Default
        })
        .on_page_load(|window, payload| {
            if matches!(payload.event(), PageLoadEvent::Finished) {
                permissions::refresh(window.app_handle());
            }
        })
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
    #[cfg(windows)]
    use_light_webview(&window);
    permissions::apply_saved_sound(app);
    Ok(())
}

#[cfg(windows)]
fn menu_bar_height(scale: f64) -> f64 {
    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetSystemMetricsForDpi(index: i32, dpi: u32) -> i32;
    }
    const SM_CYMENU: i32 = 15;
    let dpi = (96.0 * scale).round() as u32;
    f64::from(unsafe { GetSystemMetricsForDpi(SM_CYMENU, dpi) }) / scale
}

#[cfg(not(windows))]
fn menu_bar_height(_scale: f64) -> f64 {
    0.0
}

#[cfg(windows)]
fn use_light_webview(window: &WebviewWindow) {
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        COREWEBVIEW2_PREFERRED_COLOR_SCHEME_LIGHT, ICoreWebView2_13,
    };
    use windows_core::Interface;
    let _ = window.with_webview(|webview| unsafe {
        let Ok(core) = webview.controller().CoreWebView2() else { return };
        let Ok(core) = core.cast::<ICoreWebView2_13>() else { return };
        let Ok(profile) = core.Profile() else { return };
        let _ = profile.SetPreferredColorScheme(COREWEBVIEW2_PREFERRED_COLOR_SCHEME_LIGHT);
    });
}
