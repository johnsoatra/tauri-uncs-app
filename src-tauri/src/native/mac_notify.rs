use std::{
    collections::HashMap,
    path::Path,
    sync::{
        Mutex, OnceLock,
        atomic::{AtomicU64, Ordering},
    },
    time::{SystemTime, UNIX_EPOCH},
};

use block2::{DynBlock, RcBlock};
use objc2::{
    AnyThread, define_class, msg_send,
    rc::Retained,
    runtime::{Bool, ProtocolObject},
};
use objc2_foundation::{NSArray, NSBundle, NSError, NSObject, NSObjectProtocol, NSString, NSURL};
use objc2_user_notifications::{
    UNAuthorizationOptions, UNMutableNotificationContent, UNNotification, UNNotificationAttachment,
    UNNotificationPresentationOptions, UNNotificationRequest, UNNotificationResponse,
    UNNotificationSound, UNUserNotificationCenter, UNUserNotificationCenterDelegate,
};
use tauri::AppHandle;

use super::window;

const MAX_PENDING: usize = 100;

static NEXT_ID: AtomicU64 = AtomicU64::new(0);
static APP: OnceLock<AppHandle> = OnceLock::new();
static PENDING: Mutex<Option<HashMap<String, String>>> = Mutex::new(None);

define_class!(
    #[unsafe(super(NSObject))]
    #[name = "UncsNotificationDelegate"]
    struct Delegate;

    unsafe impl NSObjectProtocol for Delegate {}

    unsafe impl UNUserNotificationCenterDelegate for Delegate {
        #[unsafe(method(userNotificationCenter:willPresentNotification:withCompletionHandler:))]
        fn will_present(
            &self,
            _center: &UNUserNotificationCenter,
            _notification: &UNNotification,
            handler: &DynBlock<dyn Fn(UNNotificationPresentationOptions)>,
        ) {
            let in_use = APP.get().and_then(window::main_window).is_some_and(|main| {
                main.is_focused().unwrap_or(false) && !main.is_minimized().unwrap_or(false)
            });
            let options = if in_use {
                UNNotificationPresentationOptions::empty()
            } else {
                UNNotificationPresentationOptions::Banner
                    | UNNotificationPresentationOptions::List
                    | UNNotificationPresentationOptions::Sound
            };
            handler.call((options,));
        }

        #[unsafe(method(userNotificationCenter:didReceiveNotificationResponse:withCompletionHandler:))]
        fn did_receive(
            &self,
            _center: &UNUserNotificationCenter,
            response: &UNNotificationResponse,
            handler: &DynBlock<dyn Fn()>,
        ) {
            let id = response.notification().request().identifier().to_string();
            let data = PENDING.lock().ok().and_then(|mut pending| pending.as_mut()?.remove(&id));
            if let Some(app) = APP.get() {
                let app = app.clone();
                let handle = app.clone();
                let _ = handle.run_on_main_thread(move || {
                    window::focus_main_window(&app);
                    if let Some(main) = window::main_window(&app) {
                        let payload = data.as_deref().unwrap_or("null");
                        let _ = main.eval(format!(
                            "window.__uncsNotificationClick && window.__uncsNotificationClick({payload});"
                        ));
                    }
                });
            }
            handler.call(());
        }
    }
);

fn bundled() -> bool {
    NSBundle::mainBundle().bundleIdentifier().is_some()
}

pub fn init(app: &AppHandle) {
    if !bundled() {
        return;
    }
    let _ = APP.set(app.clone());
    let delegate: Retained<Delegate> = unsafe { msg_send![super(Delegate::alloc().set_ivars(())), init] };
    UNUserNotificationCenter::currentNotificationCenter()
        .setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
    std::mem::forget(delegate);
}

pub fn show(
    title: &str,
    body: Option<&str>,
    data: Option<&serde_json::Value>,
    icon: Option<&Path>,
) {
    if !bundled() {
        return;
    }
    let center = UNUserNotificationCenter::currentNotificationCenter();
    let title = NSString::from_str(title);
    let body = body.map(NSString::from_str);
    let started = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    let id = format!("uncs-{started}-{}", NEXT_ID.fetch_add(1, Ordering::Relaxed));
    if let (Some(data), Ok(mut pending)) = (data, PENDING.lock()) {
        let pending = pending.get_or_insert_with(HashMap::new);
        if pending.len() >= MAX_PENDING {
            pending.clear();
        }
        pending.insert(id.clone(), data.to_string());
    }
    let sender = center.clone();
    let avatar = icon.and_then(|path| {
        let copy = std::env::temp_dir().join(format!("{id}.{}", path.extension()?.to_str()?));
        std::fs::copy(path, &copy).ok()?;
        let url = NSURL::fileURLWithPath(&NSString::from_str(copy.to_str()?));
        unsafe {
            UNNotificationAttachment::attachmentWithIdentifier_URL_options_error(
                &NSString::from_str("avatar"),
                &url,
                None,
            )
        }
        .ok()
    });
    let id = NSString::from_str(&id);
    let on_authorized = RcBlock::new(move |granted: Bool, _error: *mut NSError| {
        if !granted.as_bool() {
            return;
        }
        let content = UNMutableNotificationContent::new();
        content.setTitle(&title);
        if let Some(body) = &body {
            content.setBody(body);
        }
        if let Some(avatar) = &avatar {
            content.setAttachments(&NSArray::from_retained_slice(&[avatar.clone()]));
        }
        content.setSound(Some(&UNNotificationSound::defaultSound()));
        let request =
            UNNotificationRequest::requestWithIdentifier_content_trigger(&id, &content, None);
        sender.addNotificationRequest_withCompletionHandler(&request, None);
    });
    center.requestAuthorizationWithOptions_completionHandler(
        UNAuthorizationOptions::Alert | UNAuthorizationOptions::Sound,
        &on_authorized,
    );
}
