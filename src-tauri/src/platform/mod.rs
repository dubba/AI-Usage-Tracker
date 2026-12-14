//! Code tied to one operating system or to the device: Android and macOS integration, the tray, autostart, Wi-Fi and the local network.

#[cfg(target_os = "android")]
pub(crate) mod android_context;
#[cfg(target_os = "android")]
pub(crate) mod android_files;
#[cfg(target_os = "android")]
pub(crate) mod android_keystore;
#[cfg(target_os = "android")]
pub(crate) mod apk_install;
pub(crate) mod autostart;
pub(crate) mod camera_permission;
pub(crate) mod capture_protection;
pub(crate) mod clipboard;
pub(crate) mod fs_util;
#[cfg(target_os = "ios")]
pub(crate) mod ios_background;
#[cfg(any(target_os = "ios", test))]
pub(crate) mod ios_backup;
#[cfg(any(target_os = "ios", target_os = "macos", test))]
pub(crate) mod ios_files;
pub(crate) mod lan_binding;
#[cfg(target_os = "macos")]
pub(crate) mod macos_notifications;
pub(crate) mod share_sheet;
pub(crate) mod tray;
pub(crate) mod wifi;
