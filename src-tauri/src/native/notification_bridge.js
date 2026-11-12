// Injected into every page of the desktop app (see notification.rs).
//
// Routes the website's service-worker notifications
// (`registration.showNotification`) to native notifications. The website code
// stays unchanged and still uses the service worker in normal browsers.
// Clicking a notification focuses the window and dispatches the notification
// `data` as a `message` event on `navigator.serviceWorker`, which is exactly
// what the site's service worker `notificationclick` handler posts.
(function () {
  if (!window.__TAURI_INTERNALS__ || !window.ServiceWorkerRegistration) return;

  // Called from Rust when a native notification is clicked.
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
