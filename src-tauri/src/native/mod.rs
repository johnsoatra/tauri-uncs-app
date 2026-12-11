//! Native desktop integrations for the website.

pub mod links;
#[cfg(target_os = "macos")]
mod mac_notify;
pub mod notification;
#[cfg(windows)]
pub mod permissions;
#[cfg(not(windows))]
#[path = "permissions_stub.rs"]
pub mod permissions;
pub mod updater;
pub mod window;
