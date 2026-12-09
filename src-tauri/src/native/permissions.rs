use std::{
    fs, thread,
    time::Duration,
    sync::atomic::{AtomicBool, Ordering},
};

use serde::{Deserialize, Serialize};
use tauri::{
    AppHandle, Manager, Wry,
    image::Image,
    menu::{IconMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu},
};
use webview2_com::{
    GetNonDefaultPermissionSettingsCompletedHandler, SetPermissionStateCompletedHandler,
    Microsoft::Web::WebView2::Win32::{
        COREWEBVIEW2_PERMISSION_KIND, COREWEBVIEW2_PERMISSION_KIND_CAMERA,
        COREWEBVIEW2_PERMISSION_KIND_MICROPHONE, COREWEBVIEW2_PERMISSION_STATE,
        COREWEBVIEW2_PERMISSION_STATE_ALLOW, COREWEBVIEW2_PERMISSION_STATE_DEFAULT,
        COREWEBVIEW2_PERMISSION_STATE_DENY, ICoreWebView2, ICoreWebView2Profile4,
        ICoreWebView2_8, ICoreWebView2_13,
    },
    take_pwstr,
};
use windows_core::{HSTRING, Interface, PWSTR};

use super::window::main_window;

const CAMERA: &str = "permissions-camera";
const MICROPHONE: &str = "permissions-microphone";
const NOTIFICATIONS: &str = "permissions-notifications";
const SOUND: &str = "permissions-sound";
const RESET: &str = "permissions-reset";
const SETTINGS_FILE: &str = "permissions.json";
const WATCH_STEPS: u32 = 40;
const WATCH_INTERVAL: Duration = Duration::from_millis(750);

static WATCHING: AtomicBool = AtomicBool::new(false);
static NOTIFICATIONS_ON: AtomicBool = AtomicBool::new(true);

struct Toggle {
    item: IconMenuItem<Wry>,
    label: &'static str,
    enabled: AtomicBool,
}

impl Toggle {
    fn new(
        app: &AppHandle,
        id: &str,
        label: &'static str,
        icon: &[u8],
        enabled: bool,
    ) -> tauri::Result<Self> {
        let icon = Image::from_bytes(icon)?;
        let item =
            IconMenuItem::with_id(app, id, Self::text(label, enabled), true, Some(icon), None::<&str>)?;
        Ok(Self { item, label, enabled: AtomicBool::new(enabled) })
    }

    fn text(label: &str, enabled: bool) -> String {
        if enabled { format!("{label}\t✓") } else { label.to_string() }
    }

    fn get(&self) -> bool {
        self.enabled.load(Ordering::SeqCst)
    }

    fn set(&self, enabled: bool) {
        if self.enabled.swap(enabled, Ordering::SeqCst) != enabled {
            let _ = self.item.set_text(Self::text(self.label, enabled));
        }
    }

    fn toggle(&self) -> bool {
        let next = !self.get();
        self.set(next);
        next
    }
}

struct MenuItems {
    camera: Toggle,
    microphone: Toggle,
    notifications: Toggle,
    sound: Toggle,
}

#[derive(Serialize, Deserialize)]
#[serde(default)]
struct Settings {
    muted: bool,
    notifications: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self { muted: false, notifications: true }
    }
}

fn load_settings(app: &AppHandle) -> Settings {
    app.path()
        .app_config_dir()
        .ok()
        .and_then(|dir| fs::read_to_string(dir.join(SETTINGS_FILE)).ok())
        .and_then(|text| serde_json::from_str::<Settings>(&text).ok())
        .unwrap_or_default()
}

fn save_settings(app: &AppHandle, settings: &Settings) {
    let Ok(dir) = app.path().app_config_dir() else { return };
    let _ = fs::create_dir_all(&dir);
    if let Ok(text) = serde_json::to_string(settings) {
        let _ = fs::write(dir.join(SETTINGS_FILE), text);
    }
}

pub fn notifications_enabled() -> bool {
    NOTIFICATIONS_ON.load(Ordering::SeqCst)
}

pub fn menu(app: &AppHandle) -> tauri::Result<Menu<Wry>> {
    let settings = load_settings(app);
    NOTIFICATIONS_ON.store(settings.notifications, Ordering::SeqCst);
    let camera = Toggle::new(
        app,
        CAMERA,
        "Camera",
        include_bytes!("../../icons/menu/camera.png"),
        false,
    )?;
    let microphone = Toggle::new(
        app,
        MICROPHONE,
        "Microphone",
        include_bytes!("../../icons/menu/microphone.png"),
        false,
    )?;
    let notifications = Toggle::new(
        app,
        NOTIFICATIONS,
        "Notifications",
        include_bytes!("../../icons/menu/notifications.png"),
        settings.notifications,
    )?;
    let sound = Toggle::new(
        app,
        SOUND,
        "Sound",
        include_bytes!("../../icons/menu/sound.png"),
        !settings.muted,
    )?;
    let reset = MenuItem::with_id(app, RESET, "Reset permissions", true, None::<&str>)?;
    let separator = PredefinedMenuItem::separator(app)?;
    let permissions = Submenu::with_items(
        app,
        "Permissions",
        true,
        &[&notifications.item, &camera.item, &microphone.item, &sound.item, &separator, &reset],
    )?;
    app.manage(MenuItems { camera, microphone, notifications, sound });
    Menu::with_items(app, &[&permissions])
}

pub fn on_menu_event(app: &AppHandle, event: MenuEvent) {
    let items = app.state::<MenuItems>();
    match event.id().as_ref() {
        CAMERA => set_permission(app, COREWEBVIEW2_PERMISSION_KIND_CAMERA, items.camera.toggle()),
        MICROPHONE => {
            set_permission(app, COREWEBVIEW2_PERMISSION_KIND_MICROPHONE, items.microphone.toggle())
        }
        NOTIFICATIONS => set_notifications(app, items.notifications.toggle()),
        SOUND => set_muted(app, !items.sound.toggle()),
        RESET => reset(app),
        _ => {}
    }
}

pub fn apply_saved_sound(app: &AppHandle) {
    if load_settings(app).muted {
        set_muted(app, true);
    }
}

pub fn watch_after_request(app: &AppHandle) {
    if WATCHING.swap(true, Ordering::SeqCst) {
        return;
    }
    let app = app.clone();
    thread::spawn(move || {
        for _ in 0..WATCH_STEPS {
            thread::sleep(WATCH_INTERVAL);
            refresh(&app);
        }
        WATCHING.store(false, Ordering::SeqCst);
    });
}

fn current_origin(app: &AppHandle) -> Option<String> {
    let url = main_window(app)?.url().ok()?;
    Some(url.origin().ascii_serialization())
}

fn same_origin(a: &str, b: &str) -> bool {
    a.trim_end_matches('/').eq_ignore_ascii_case(b.trim_end_matches('/'))
}

fn with_core(app: &AppHandle, f: impl FnOnce(ICoreWebView2) + Send + 'static) {
    let Some(window) = main_window(app) else { return };
    let _ = window.with_webview(move |webview| unsafe {
        if let Ok(core) = webview.controller().CoreWebView2() {
            f(core);
        }
    });
}

fn profile_of(core: &ICoreWebView2) -> Option<ICoreWebView2Profile4> {
    unsafe { core.cast::<ICoreWebView2_13>().ok()?.Profile().ok()?.cast().ok() }
}

fn set_notifications(app: &AppHandle, enabled: bool) {
    NOTIFICATIONS_ON.store(enabled, Ordering::SeqCst);
    let mut settings = load_settings(app);
    settings.notifications = enabled;
    save_settings(app, &settings);
}

fn set_muted(app: &AppHandle, muted: bool) {
    let mut settings = load_settings(app);
    settings.muted = muted;
    save_settings(app, &settings);
    with_core(app, move |core| unsafe {
        if let Ok(core) = core.cast::<ICoreWebView2_8>() {
            let _ = core.SetIsMuted(muted);
        }
    });
}

fn set_permission(app: &AppHandle, kind: COREWEBVIEW2_PERMISSION_KIND, allow: bool) {
    let Some(origin) = current_origin(app) else { return };
    let state = if allow {
        COREWEBVIEW2_PERMISSION_STATE_ALLOW
    } else {
        COREWEBVIEW2_PERMISSION_STATE_DENY
    };
    let done = app.clone();
    with_core(app, move |core| unsafe {
        let Some(profile) = profile_of(&core) else { return };
        let handler = SetPermissionStateCompletedHandler::create(Box::new(move |_| {
            refresh(&done);
            Ok(())
        }));
        let _ = profile.SetPermissionState(kind, &HSTRING::from(origin), state, &handler);
    });
}

fn reset(app: &AppHandle) {
    set_muted(app, false);
    set_notifications(app, true);
    if let Some(items) = app.try_state::<MenuItems>() {
        items.sound.set(true);
        items.notifications.set(true);
    }
    let done = app.clone();
    with_core(app, move |core| unsafe {
        let Some(profile) = profile_of(&core) else { return };
        let writer = profile.clone();
        let handler = GetNonDefaultPermissionSettingsCompletedHandler::create(Box::new(
            move |result, collection| {
                result?;
                if let Some(collection) = collection {
                    let mut count = 0;
                    collection.Count(&mut count)?;
                    for index in 0..count {
                        let setting = collection.GetValueAtIndex(index)?;
                        let mut kind = COREWEBVIEW2_PERMISSION_KIND::default();
                        setting.PermissionKind(&mut kind)?;
                        let mut raw = PWSTR::null();
                        setting.PermissionOrigin(&mut raw)?;
                        let origin = take_pwstr(raw);
                        let finished = done.clone();
                        let noop = SetPermissionStateCompletedHandler::create(Box::new(
                            move |_| {
                                refresh(&finished);
                                Ok(())
                            },
                        ));
                        let _ = writer.SetPermissionState(
                            kind,
                            &HSTRING::from(origin),
                            COREWEBVIEW2_PERMISSION_STATE_DEFAULT,
                            &noop,
                        );
                    }
                }
                refresh(&done);
                Ok(())
            },
        ));
        let _ = profile.GetNonDefaultPermissionSettings(&handler);
    });
}

pub fn refresh(app: &AppHandle) {
    let Some(origin) = current_origin(app) else { return };
    let app = app.clone();
    with_core(&app.clone(), move |core| unsafe {
        let Some(profile) = profile_of(&core) else { return };
        let handler = GetNonDefaultPermissionSettingsCompletedHandler::create(Box::new(
            move |result, collection| {
                result?;
                let mut camera = false;
                let mut microphone = false;
                if let Some(collection) = collection {
                    let mut count = 0;
                    collection.Count(&mut count)?;
                    for index in 0..count {
                        let setting = collection.GetValueAtIndex(index)?;
                        let mut kind = COREWEBVIEW2_PERMISSION_KIND::default();
                        setting.PermissionKind(&mut kind)?;
                        let mut state = COREWEBVIEW2_PERMISSION_STATE::default();
                        setting.PermissionState(&mut state)?;
                        let mut raw = PWSTR::null();
                        setting.PermissionOrigin(&mut raw)?;
                        if state == COREWEBVIEW2_PERMISSION_STATE_ALLOW
                            && same_origin(&take_pwstr(raw), &origin)
                        {
                            if kind == COREWEBVIEW2_PERMISSION_KIND_CAMERA {
                                camera = true;
                            } else if kind == COREWEBVIEW2_PERMISSION_KIND_MICROPHONE {
                                microphone = true;
                            }
                        }
                    }
                }
                if let Some(items) = app.try_state::<MenuItems>() {
                    items.camera.set(camera);
                    items.microphone.set(microphone);
                }
                Ok(())
            },
        ));
        let _ = profile.GetNonDefaultPermissionSettings(&handler);
    });
}
