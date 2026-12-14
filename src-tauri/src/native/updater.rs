use std::{
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::Duration,
};

use tauri::{
    AppHandle, Manager, Wry,
    menu::{MenuEvent, MenuItem},
};
use tauri_plugin_updater::{Update, UpdaterExt};

const UPDATE: &str = "update-install";
const CHECK_INTERVAL: Duration = Duration::from_secs(60 * 60);

static INSTALLING: AtomicBool = AtomicBool::new(false);

#[derive(Default)]
struct Pending {
    update: Mutex<Option<Update>>,
    item: Mutex<Option<MenuItem<Wry>>>,
}

pub fn start(app: &AppHandle) {
    app.manage(Pending::default());
    let app = app.clone();
    thread::spawn(move || {
        loop {
            tauri::async_runtime::block_on(check(&app));
            thread::sleep(CHECK_INTERVAL);
        }
    });
}

pub fn on_menu_event(app: &AppHandle, event: &MenuEvent) {
    if event.id().as_ref() == UPDATE && !INSTALLING.swap(true, Ordering::SeqCst) {
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            install(&app).await;
            INSTALLING.store(false, Ordering::SeqCst);
        });
    }
}

async fn check(app: &AppHandle) {
    if INSTALLING.load(Ordering::SeqCst) {
        return;
    }
    let Ok(updater) = app.updater() else { return };
    let Ok(Some(update)) = updater.check().await else { return };
    let label = format!("Update to v{}", update.version);
    let pending = app.state::<Pending>();
    *pending.update.lock().unwrap() = Some(update);
    let mut slot = pending.item.lock().unwrap();
    if let Some(item) = slot.as_ref() {
        let _ = item.set_text(label);
        return;
    }
    #[cfg(target_os = "macos")]
    let menu = app.menu();
    #[cfg(not(target_os = "macos"))]
    let menu = super::window::main_window(app).and_then(|window| window.menu());
    let Some(menu) = menu else { return };
    let Ok(item) = MenuItem::with_id(app, UPDATE, label, true, None::<&str>) else { return };
    #[cfg(target_os = "macos")]
    let _ = menu
        .items()
        .ok()
        .and_then(|items| items.iter().find_map(|kind| kind.as_submenu().cloned()))
        .map(|app_menu| app_menu.insert(&item, 1));
    #[cfg(not(target_os = "macos"))]
    let _ = menu.append(&item);
    *slot = Some(item);
}

async fn install(app: &AppHandle) {
    let pending = app.state::<Pending>();
    let update = pending.update.lock().unwrap().clone();
    let item = pending.item.lock().unwrap().clone();
    let (Some(update), Some(item)) = (update, item) else { return };
    let _ = item.set_text("Downloading update…");
    let mut received = 0u64;
    let mut shown = 0u64;
    let result = update
        .download_and_install(
            |chunk, total| {
                received += chunk as u64;
                if let Some(total) = total.filter(|total| *total > 0) {
                    let percent = received * 100 / total;
                    if percent != shown {
                        shown = percent;
                        let _ = item.set_text(format!("Downloading update {percent}%"));
                    }
                }
            },
            || {
                let _ = item.set_text("Installing update…");
            },
        )
        .await;
    match result {
        Ok(()) => app.restart(),
        Err(_) => {
            let _ = item.set_text("Update failed, click to retry");
        }
    }
}
