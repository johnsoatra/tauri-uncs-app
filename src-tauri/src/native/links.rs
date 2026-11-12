//! Which URLs belong inside the app and which open in the default browser.

use tauri::Url;

/// Domains that stay inside the app (and their subdomains).
/// Keep in sync with `remote.urls` in capabilities/default.json.
const APP_DOMAINS: &[&str] = &["uncs.info", "uncs.vip"];

/// Origins the webview itself uses for bundled content.
const INTERNAL_HOSTS: &[&str] = &["tauri.localhost", "localhost", "127.0.0.1"];

fn is_app_domain(host: &str) -> bool {
    APP_DOMAINS
        .iter()
        .any(|domain| host == *domain || host.ends_with(&format!(".{domain}")))
}

/// True when the URL should load inside the app window.
pub fn is_app_url(url: &Url) -> bool {
    match url.scheme() {
        "tauri" | "about" | "blob" | "data" => true,
        "http" | "https" => url
            .host_str()
            .is_some_and(|host| is_app_domain(host) || INTERNAL_HOSTS.contains(&host)),
        _ => false,
    }
}

/// Open the URL in the user's default application (browser, mail client...).
/// Only web, mail and phone links are ever handed to the OS.
pub fn open_externally(url: &Url) {
    if matches!(url.scheme(), "http" | "https" | "mailto" | "tel") {
        let _ = tauri_plugin_opener::open_url(url.as_str(), None::<&str>);
    }
}
