//! Title bar color (Windows 11+; silently ignored on older Windows and on
//! other platforms).

use tauri::AppHandle;

/// Title bar background, `0x00BBGGRR` (COLORREF). This is #1a1a1a.
const CAPTION_COLOR: u32 = 0x001A_1A1A;
/// Title bar text, `0x00BBGGRR` (COLORREF). White.
const TEXT_COLOR: u32 = 0x00FF_FFFF;

/// Apply the app's title bar colors to the main window.
pub fn apply(app: &AppHandle) {
    #[cfg(windows)]
    if let Some(window) = crate::native::window::main_window(app) {
        windows_impl::set_colors(&window, CAPTION_COLOR, TEXT_COLOR);
    }

    #[cfg(not(windows))]
    let _ = app;
}

#[cfg(windows)]
mod windows_impl {
    use std::ffi::c_void;

    #[link(name = "dwmapi")]
    unsafe extern "system" {
        fn DwmSetWindowAttribute(
            hwnd: *mut c_void,
            attribute: u32,
            value: *const c_void,
            size: u32,
        ) -> i32;
    }

    const DWMWA_USE_IMMERSIVE_DARK_MODE: u32 = 20;
    const DWMWA_CAPTION_COLOR: u32 = 35;
    const DWMWA_TEXT_COLOR: u32 = 36;

    fn set_attribute(hwnd: *mut c_void, attribute: u32, value: u32) {
        unsafe {
            DwmSetWindowAttribute(hwnd, attribute, &value as *const u32 as *const c_void, 4);
        }
    }

    pub fn set_colors(window: &tauri::WebviewWindow, caption: u32, text: u32) {
        let Ok(hwnd) = window.hwnd() else { return };
        let hwnd = hwnd.0 as *mut c_void;
        // Light window buttons / icons on the dark bar, without changing the
        // page's own prefers-color-scheme.
        set_attribute(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, 1);
        set_attribute(hwnd, DWMWA_CAPTION_COLOR, caption);
        set_attribute(hwnd, DWMWA_TEXT_COLOR, text);
    }
}
