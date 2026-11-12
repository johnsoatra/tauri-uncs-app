use tauri::{AppHandle, Manager};

// Learn more about Tauri commands at https://tauri.app/develop/calling-rust/
#[tauri::command]
fn greet(name: &str) -> String {
    format!("Hello, {}! You've been greeted from Rust!", name)
}

/// Bring the main window to the front (restore it if minimized / hidden).
fn focus_main_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

/// Show a native notification. When it is clicked, focus the window and hand
/// the notification's `data` back to the page (`window.__uncsNotificationClick`),
/// mirroring what the website's service worker does on `notificationclick`.
#[tauri::command]
fn show_notification(
    app: AppHandle,
    title: String,
    body: Option<String>,
    data: Option<serde_json::Value>,
) -> Result<(), String> {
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
            focus_main_window(&click_app);
            if let Some(window) = click_app.get_webview_window("main") {
                let payload = data.clone().unwrap_or(serde_json::Value::Null);
                let _ = window.eval(format!(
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

        let _ = data;
        let mut builder = app.notification().builder().title(title);
        if let Some(body) = body {
            builder = builder.body(body);
        }
        builder.show().map_err(|e| e.to_string())
    }
}

// Inside the desktop app, route the website's service-worker notifications
// (`registration.showNotification`) to native Windows notifications. The
// website code stays unchanged and still uses the service worker in normal
// browsers. Clicking a notification focuses the window and dispatches the
// notification `data` as a `message` event on `navigator.serviceWorker`, which
// is exactly what the site's service worker `notificationclick` handler posts.
const SW_NOTIFICATION_BRIDGE: &str = r#"
(function () {
  if (!window.__TAURI_INTERNALS__ || !window.ServiceWorkerRegistration) return;

  window.__uncsNotificationClick = function (data) {
    if (!navigator.serviceWorker) return;
    navigator.serviceWorker.dispatchEvent(new MessageEvent('message', { data: data }));
  };

  var proto = window.ServiceWorkerRegistration.prototype;
  proto.showNotification = function (title, options) {
    options = options || {};
    var data = null;
    try {
      data = options.data === undefined ? null : JSON.parse(JSON.stringify(options.data));
    } catch (e) {}
    return window.__TAURI_INTERNALS__
      .invoke('show_notification', {
        title: String(title),
        body: options.body ? String(options.body) : null,
        data: data
      })
      .then(function () { return undefined; });
  };
  // Native notifications can't be listed from the page; return none so
  // code that closes old notifications keeps working.
  proto.getNotifications = function () { return Promise.resolve([]); };
})();
"#;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(
            tauri::plugin::Builder::<tauri::Wry, ()>::new("sw-notification-bridge")
                .js_init_script(SW_NOTIFICATION_BRIDGE.to_string())
                .build(),
        )
        .invoke_handler(tauri::generate_handler![greet, show_notification])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
