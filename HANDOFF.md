# UNCS desktop app: handoff for the next session

Read this first. It records what exists, why it is built that way, what the owner has rejected, and how to test. Facts were verified in the previous session unless marked **unverified**.

## 1. What this project is

- Tauri 2 desktop shell (Rust, `src-tauri/`) that loads the remote chat site in a single WebView2 window. Config URL is currently `https://uncs.info/` (it was `test.uncs.info` while testing). `src-tauri/tauri.conf.json` has `"create": false`, so the window is built in code.
- Windows and macOS. `permissions.rs` (WebView2) is compiled on Windows only; other platforms use `permissions_stub.rs` (plain default menu, notifications always on). See section 8 for macOS.
- App identifier `info.uncs.app`. It also names the data folders `%APPDATA%\info.uncs.app` and `%LOCALAPPDATA%\info.uncs.app`. The "ends with .app" build warning is known and **intentionally ignored**: renaming would reset users' saved window state, permissions and WebView2 profile.
- Installer: NSIS only (`bundle.targets = ["nsis"]`). `npx tauri build` produces `src-tauri/target/release/bundle/nsis/UNCS_1.0.0_x64-setup.exe`. `bundle.targets` is `["nsis", "dmg"]` and the Release workflow has a macOS job (universal DMG). A DMG can only be built on a Mac.
- The website source is the owner's own repo, WSL path `\\wsl$\Ubuntu-22.04\home\soatra\VSCode_Actions\uncs\apps\uncs-web`. **Read-only reference, do not edit it.** Relevant files: `src/utils/window.ts` (`browserNotify`, `base64Avatar`), `src/hooks/useNotify.ts`.

## 2. Code map (`src-tauri/src/`)

| File | Role |
|---|---|
| `lib.rs` | Builder. Plugin order matters: `tauri_plugin_single_instance` first, then window-state, notification, opener, notification bridge. `setup` calls `window::create_main_window`. |
| `native/window.rs` | Creates the main window, restores saved position, sets theme, attaches the permissions menu, `focus_main_window`, `use_light_webview`, `menu_bar_height`. |
| `native/permissions.rs` | The "Permissions" menu (Windows-only). |
| `native/notification.rs` | `show_notification` command: toast, icon download/cache, taskbar flash. |
| `native/notification_bridge.js` | Injected into every page; replaces `ServiceWorkerRegistration.prototype.showNotification`. |
| `native/updater.rs` | Self-update: checks GitHub Releases and adds an "Update to vX.Y.Z" item to the menu bar. |
| `native/links.rs` | Own-domain links open in the same window; everything else opens in the default browser. |
| `build.rs` | Declares the `show_notification` command (`AppManifest`). New app commands must be added here and to `capabilities/default.json`. |
| `../.github/workflows/release.yml` | Manual "Release" workflow that builds, signs and publishes the installer and `latest.json` to GitHub Releases. |
| `capabilities/default.json` | Remote URLs allowed to call commands: `test.uncs.info`, `test.uncs.vip`, `uncs.info`, `uncs.vip`. |
| `icons/menu/*.png` | 16x16 white glyphs for the menu items (notifications, camera, microphone, sound). |

## 3. How the important features work

**Window position and startup colour.** The window-state plugin (`skip_initial_state` for the main window; POSITION, SIZE and MAXIMIZED flags) writes `%APPDATA%\info.uncs.app\.window-state.json`. `window.rs` reads that file *before* building and applies x/y/size/maximized to the config, so the window is created in the right place (no jump, no hidden window). The title bar is dark from the first frame because the window theme is `Dark`. The page stays light because `use_light_webview` sets WebView2's preferred colour scheme to LIGHT through `with_webview`. There is only ONE webview. `backgroundColor` in `tauri.conf.json` is the colour shown before the page paints (currently `#fff`; it was lavender `#f0eef5` to fix a white-black-white flicker).

**Menu bar height.** A menu bar added after creation takes about 20 px (`SM_CYMENU`) of client height. `menu_bar_height(scale)` is added to the config height so the window does not shrink on each launch. Verified stable over relaunches.

**Permissions menu** (`permissions.rs`). Order: Notifications, Camera, Microphone, Sound, separator, Reset permissions.
- Items are `IconMenuItem`s. State is shown by a right-aligned tick: the label text is `"Camera\t✓"` when on and plain when off (native check marks cannot be combined with icons).
- Camera and Microphone call WebView2 `ICoreWebView2Profile4::SetPermissionState` (ALLOW or DENY) for the current origin. Their ticks are refreshed on page load and by `watch_after_request`, which polls for about 30 s after a site permission prompt. The first-time prompt is still WebView2's own native prompt.
- Sound mutes the page with `ICoreWebView2_8::SetIsMuted`.
- Notifications is a flag that makes `show_notification` return early. The same flag also suppresses the taskbar flash.
- Reset permissions unmutes, turns notifications on, and sets **every** saved WebView2 site permission back to default (not only camera and mic).
- Sound and notification choices persist in `%APPDATA%\info.uncs.app\permissions.json` as `{"muted":bool,"notifications":bool}`.

**Notifications** (`notification.rs`, `notification_bridge.js`).
- The site calls `registration.showNotification(title, {body, icon, data})`. The bridge forwards title, body, data and icon to the `show_notification` command. Clicking a toast focuses the window and calls `window.__uncsNotificationClick(data)`.
- Windows toasts accept **only local image files**. An https URL is silently ignored, and relative paths or `data:` URIs make Windows drop the whole toast text. So Rust accepts only: `http(s)` URLs (downloaded once with `curl.exe` into `%LOCALAPPDATA%\info.uncs.app\notification-icons\<hash>.png|jpg`, magic-byte checked) and `data:image/png;base64`. Anything else is ignored and the toast uses the app icon.
- The site's letter avatars are SVG data URIs. The bridge's `toPng` draws them to a 128 px PNG through a canvas first.
- The icon work happens on a background thread. The toast and the flash are then created on the main thread, with `request_user_attention(Critical)` flashing the taskbar button until the window gets focus (Windows tints it from the icon, so red for this logo).
- Debug builds use the PowerShell AppID, so the toast header says "Windows PowerShell". An installed build says "UNCS".

**Single instance.** `tauri-plugin-single-instance` is registered first in `lib.rs`; its callback calls `focus_main_window` (show, unminimize, focus). Verified: a second launch exits and the first window comes to the front. While the installed app runs, a debug build will just focus it and quit (same identifier).

**Self-update** (`updater.rs`, `tauri-plugin-updater`).
- Config: `plugins.updater.pubkey` (public half only) and endpoint `https://github.com/johnsoatra/tauri-uncs-app/releases/latest/download/latest.json` in `tauri.conf.json`; `bundle.createUpdaterArtifacts` is true. The repo is public, which the updater needs because it downloads anonymously.
- Flow: a thread checks immediately at startup (the owner removed the original 15 s delay) and then every hour. If a newer version exists, an "Update to vX.Y.Z" item is appended to the window's menu bar. Clicking it downloads, shows "Downloading update N%" in the item text, verifies the signature, runs the NSIS installer and restarts. A failure sets the text to "Update failed, click to retry". The updater is driven from Rust only. No JS or capability grants it to the remote site.
- **The private signing key is not in the repo and must never be.** It lives in the owner's possession and in the GitHub secrets `TAURI_SIGNING_PRIVATE_KEY` and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`. Losing it means installed apps can never update again. (The owner pasted an encrypted private key into the chat once. If you are asked about key hygiene, suggest regenerating with `npx tauri signer generate -w <file>` before the first release; only the `pubkey` line changes.)
- **Release steps:** bump `version` in `tauri.conf.json`, commit and push, then run the "Release" workflow from the GitHub Actions tab. The release tag comes from that version (`v__VERSION__`), so the config is the single source of truth.
- Because `createUpdaterArtifacts` is on, a local `npx tauri build` now fails unless `TAURI_SIGNING_PRIVATE_KEY` (and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`) are set in the shell.
- Apps installed before this code was released contain no updater. The first release made with it must be installed by hand once; later releases then update themselves.
- Dev builds also run the check, so a debug exe can show the button once a newer release exists. It is harmless unless clicked.

## 4. Decisions already made. Do not redo or re-propose

- **No custom title bar.** `title_bar.rs` and DWM caption colours were removed on purpose. Do not restore them. The title bar is the native dark one.
- **No hidden or delayed window.** `visible` stays true, with no `visible(false)` tricks, no delays, and no second webview.
- Do not change the window theme or structure beyond what is asked. The theme line in `window.rs` is `.theme(Some(tauri::Theme::Dark))`. The owner flips it to Light by hand when testing.
- **The menu bar colour is not customised.** The strip under the title bar is `#2b2b2b`, hard-coded in the menu library (muda), and the title bar is Windows' own tint. The owner chose to leave it.
- **The dropdown follows the OS app theme, not the window theme.** Forcing it needs undocumented `uxtheme` ordinals and a second set of dark icons. That attempt was rejected. Known consequence: on a Windows PC set to light mode the dropdown is white and the white icons are hard to see. It is accepted for now.
- Keep `info.uncs.app` as the identifier (see section 1).

## 5. How the owner likes to work (learned behaviour)

- **Code style:** no comments in new code (existing doc comments stay) and no unnecessary blank lines. Keep it minimal. Several drafts were rejected for too many helper functions or unrequested structure. Pass values straight through (for example `options.icon` is forwarded as it is, with no `new URL`).
- **Read rejection reasons literally.** Edits are often rejected with a short reason that *is* the instruction. "check again" or "checks" means verify with a real test, not argue.
- **"Just answer, no actions"** means no file edits and no builds. A pure question gets a pure answer.
- **Do not overclaim.** Two earlier statements were wrong (dropdown theme and flash colour) because they were not tested first. Test, then say what was and was not verified, in plain short language.
- Prefer evidence: screenshots or recordings, with measured results. For big or heavy options (new dependency, vendored crate), give a recommendation and ask once. The owner usually picks the simplest.
- The owner edits files while the session runs. If a file changed on disk, treat that as current. Do not revert it. Re-read before editing.
- Do not commit or push unless asked. Commit messages should end with the attribution line given in the system reminder.

## 6. Known gaps and backlog

- **Red badge overlay** on the taskbar icon (count or dot, cleared on focus). Explicitly postponed ("wait for later"). The taskbar flash is already done.
- **macOS and Linux:** wrap `permissions.rs`, the WebView2 parts of `window.rs`, and the Windows toast code in `#[cfg(windows)]`, and hide camera, mic and sound items elsewhere. Real WKWebView versions are a bigger job. Single-instance should work there but is untested. A `.dmg` needs a Mac plus signing and notarisation.
- **Unverified:** an installed build (`npx tauri build`) end to end; a real chat message producing a toast with the avatar; clicking a toast after the thread change; the Notifications toggle suppressing toast and flash.
- **Updater, unverified:** a real signed release (the GitHub workflow has never run), `latest.json` generation, and the actual download, install, replace and relaunch on a real machine. Verified locally against a fake server: the check, the menu button appearing, the progress text, rejection of a bad signature, retry, and no button when no newer version exists. To verify the install for real: publish 1.0.1, install it by hand, publish 1.0.2, and click the button.
- The icon cache in `%LOCALAPPDATA%\info.uncs.app\notification-icons` is never pruned.
- Uncommitted at the time of writing: the single-instance plugin, the whole updater (`updater.rs`, `lib.rs`, `window.rs` hook, `Cargo.toml`, `Cargo.lock`, `tauri.conf.json`, the workflow file) and this file. The owner still has to add the two GitHub secrets before the workflow can succeed.
- Optional later: a "Check for updates" menu item, and a taskbar flash or toast when an update is found (today the button just appears).

## 7. Build and test recipes

- Dev build: `cd src-tauri; cargo build` gives `target/debug/tauri-app.exe`. Release: `npx tauri build` gives `target/release/UNCS.exe` plus the installer.
- **Stop any running instance first** (`Get-Process tauri-app | Stop-Process -Force`), because of single-instance and the shared WebView2 profile.
- The debug exe is console-subsystem. Launch from PowerShell with `ProcessStartInfo` (`UseShellExecute=$false`, `CreateNoWindow=$true`). `-WindowStyle Hidden` would hide the app window.
- **Drive the page without the site UI:** launch with the env var `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=9222`. A small Node 22 script can then call the DevTools `Runtime.evaluate` method with `ServiceWorkerRegistration.prototype.showNotification.call(null, 'title', {body:'x', icon:'<url or data URI>'})`.
- **Screenshots:** `ffmpeg-static` installed with npm in a scratch folder, then `gdigrab` crops. Toasts appear in the bottom-right for about 5 s. Check the taskbar by cropping the bottom 56 px.
- **Menu automation:** `PostMessage(hwnd, WM_SYSCOMMAND 0x112, SC_KEYMENU 0xF100, 0)` then `SendKeys {DOWN}` and `{ENTER}`. Minimise with `SendMessage(WM_SYSCOMMAND, SC_MINIMIZE 0xF020)`, because `ShowWindow` from another process did not work. To focus from a script, send an Alt key first, then `SetForegroundWindow`.
- **Updater test without a release:** build a throwaway exe with `TAURI_CONFIG='{"plugins":{"updater":{"endpoints":["http://127.0.0.1:8099/latest.json"],"dangerousInsecureTransportProtocol":true}}}' cargo build`, and serve a `latest.json` from a tiny Node server. Its `version` must be higher than the app's, its `signature` fake (so the install is rejected and nothing runs), and its installer URL slow-streaming so progress shows. Then **rebuild without `TAURI_CONFIG`** so the exe stops pointing at localhost. Read the button state without any focus by calling `GetMenu`, `GetMenuStringW(..., MF_BYPOSITION)` and `GetMenuItemID` on the app's window, and click it with `PostMessage(hwnd, WM_COMMAND 0x111, id, 0)`.
- **Never send keystrokes or mouse input unless the app is verified to be the foreground window** (`GetForegroundWindow` equals the app, and `WindowFromPoint`'s root equals the app). The owner works in VS Code at the same time, and a blind `SendKeys` once risked landing in their editor. Prefer posting messages straight to the window handle.
- Environment quirks: Python is not installed. Wildcard `Remove-Item` in the scratchpad is blocked, so use fresh folders. `curl.exe` and Node 22 are available. Do not toggle camera or microphone in tests, because that changes the owner's real site permissions. Test Notifications or Sound and restore them.

## 8. macOS

- Fast loop: `npx tauri build --debug --bundles app --config '{"bundle":{"createUpdaterArtifacts":false}}'` gives `src-tauri/target/debug/bundle/macos/UNCS.app`. The first build takes about 3 minutes, later ones about 30 seconds. Release builds with LTO take about 4 minutes, so avoid them for testing.
- DMG: `CI=true TAURI_SIGNING_PRIVATE_KEY="" npx tauri build --bundles dmg`. `CI=true` skips the Finder AppleScript step, which times out when Finder automation is not allowed. Without Apple signing the app is blocked on first launch (System Settings, Privacy & Security, Open Anyway).
- Measured in a debug build on macOS 26: WKWebView has `Notification` (permission `granted`), `ServiceWorkerRegistration`, `navigator.serviceWorker` (1 registration) and the `notification-owner` lock, so `notification_bridge.js` works unchanged. An earlier theory that WKWebView lacks service workers was wrong; do not add a fake one.
- Delivery on macOS is `native/mac_notify.rs`, using `UNUserNotificationCenter` (crate `objc2-user-notifications`). The old path (`tauri-plugin-notification` to `notify-rust` to `mac-notification-sys`, deprecated `NSUserNotificationCenter`) never registered the app: UNCS did not appear in System Settings, Notifications and no banner showed, although `show()` returned Ok. Linux still uses the plugin path.
- **Signing is required for notifications.** A completely unsigned app gets `UNErrorDomain error 1` (notifications not allowed) with no prompt. An ad-hoc signature is enough: macOS then shows the "UNCS Notifications" permission prompt (buttons appear on hover), and after Allow a banner is delivered and UNCS is listed in Settings. `bundle.macOS.signingIdentity` is `"-"` for this. Verified with `codesign -dv`: `Signature=adhoc`. **Unverified:** the CI macOS job, where `APPLE_SIGNING_IDENTITY` is passed from a secret that may be empty and might override `"-"`.
- Verified by eye on macOS 26 (Intel): banner shown while another app was in front. While UNCS is the front app (this includes Cmd+M minimised, which keeps the app active), macOS accepts the request with no error but shows no banner unless the delegate implements `willPresentNotification`. `mac_notify.rs` implements it: it returns no options (no banner) when the main window is focused and not minimized, and Banner, List and Sound otherwise. Verified: without the handler 25 accepted notifications gave no banner; with it, focused gave no banner, while minimised, another app in front and visible-but-unfocused all showed one. Opening System Settings to toggle the permission made UNCS no longer front, which is why toggling seemed to fix it. An earlier belief here that front apps got banners without a handler was wrong; the id bug below had confounded it.
- `screencapture` does capture banners and permission prompts when the display is awake (an earlier "cannot capture banners" conclusion was wrong; the app simply had no permission).
- If another copy of UNCS is already running, a test build with the same identifier quits at once (single-instance). Build the test copy with `--config '{"identifier":"info.uncs.devtest", ...}'` or quit the installed one. Never kill the user's own running copy.
- To re-test: add a temporary `#[cfg(debug_assertions)]` hook in `lib.rs` that calls `main_window(...).eval("ServiceWorkerRegistration.prototype.showNotification.call(null,'t',{body:'b'})")` after about 14 seconds, bring another app to the front, and look at the top-right. Remove the hook afterwards.
- Click to open the chat (macOS): `mac_notify.rs` defines a `UNUserNotificationCenterDelegate` (set in `setup` via `notification::init`). `show` keeps the notification `data` JSON in an in-memory map keyed by the notification id (the data holds full `user` and `group` objects, so it is not put in `userInfo`). On click the delegate focuses the window and calls `window.__uncsNotificationClick(data)`, as the Windows toast does; the site's `useServiceWorkerListeners` then navigates to `data.nextUrl`. Verified in a test build: a click returned the exact `data` that was sent. **Unverified:** that it opens the right chat with real messages. Known limits: a click that cold-starts the app has no data (the map is empty and the page is not loaded yet), and the map is cleared at 100 entries.
- macOS banner avatar: `show_notification` reuses `icon_file` (download or `data:image/png`, cached under the app cache dir, `curl` on macOS) and `mac_notify::show` attaches a temporary copy of the image as a `UNNotificationAttachment` (macOS moves the attached file, so the cached copy is not used directly). macOS cannot replace the left app icon, so the avatar appears as a thumbnail on the right of the banner. Verified by screenshot with the site's SVG letter avatar (converted to PNG by the bridge): pink "M" circle on the right. Also verified with real https URLs: a PNG logo and a JPEG photo both show as the thumbnail; a 404 URL and a relative path show a banner without a thumbnail. If an attachment fails, the banner shows without it. The site source is at `/Users/infinity/Desktop/mony/uncs` (`apps/uncs-web/src/workers/index.js`, `hooks/useNotify.ts`); read-only.
- `mac_notify::show` and `init` do nothing when the process is not inside an `.app` bundle (plain `cargo run`), because `UNUserNotificationCenter` crashes there.
- Login lives in `~/Library/WebKit/info.uncs.app`, `~/Library/Application Support/info.uncs.app` and `~/Library/Caches/info.uncs.app`. Uninstalling the app does not remove them.
- Screenshots: `screencapture -x -R x,y,w,h file.png` uses points (1440x900 on this Mac), not pixels. Captures fail with "could not create image from display" while the screen is asleep.
- Run the app for a test with `open -n --env NAME=value --stderr file UNCS.app` so LaunchServices registers the bundle. Running the binary directly from the build folder is not registered for notifications. A temporary `#[cfg(debug_assertions)]` hook in `lib.rs` that calls `main_window(...).eval(...)` after about 12 seconds replaces the Windows DevTools `Runtime.evaluate` step. Remove it afterwards.
- **Notification ids must be unique per launch.** Re-adding a request with the id of a notification still in Notification Center replaces it silently with no banner. A counter that restarts at 0 on every launch (`uncs-0`, `uncs-1`) therefore dropped banners after the app was relaunched (it looked like "worked once, then stopped after reinstall"). `mac_notify::show` now uses `uncs-<start nanos>-<counter>`. When testing, run the app several times in a row and check banners still appear.
