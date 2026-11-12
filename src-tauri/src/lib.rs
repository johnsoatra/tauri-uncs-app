// Learn more about Tauri commands at https://tauri.app/develop/calling-rust/
#[tauri::command]
fn greet(name: &str) -> String {
    format!("Hello, {}! You've been greeted from Rust!", name)
}

// Inside the desktop app, route the website's service-worker notifications
// (`registration.showNotification`) to native Windows notifications via the
// notification plugin. The website code stays unchanged and still uses the
// service worker in normal browsers.
const SW_NOTIFICATION_BRIDGE: &str = r#"
(function () {
  if (!window.__TAURI_INTERNALS__ || !window.ServiceWorkerRegistration) return;
  var proto = window.ServiceWorkerRegistration.prototype;
  proto.showNotification = function (title, options) {
    options = options || {};
    return window.__TAURI_INTERNALS__
      .invoke('plugin:notification|notify', {
        options: { title: String(title), body: options.body ? String(options.body) : undefined }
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
        .invoke_handler(tauri::generate_handler![greet])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
