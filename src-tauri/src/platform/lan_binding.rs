//! Android-only helper: binds the process to the Wi-Fi network while a
//! pairing session is active so that VPN/DNS-based ad blockers do not swallow
//! the LAN traffic pairing relies on.

#[cfg(target_os = "android")]
use crate::platform::android_context::{call_explained, Arg};

#[cfg(target_os = "android")]
pub fn set_pairing_lan_binding(enabled: bool) -> Result<(), String> {
    call_explained(
        "Unable to configure pairing network",
        "setPairingLanBinding",
        "(Z)V",
        &[Arg::Bool(enabled)],
    )
}

/// Keeps the pairing tie to Wi-Fi when `interface` is the Wi-Fi network's, and drops it
/// otherwise (see `PairingNetwork.routePairingTo`).
#[cfg(target_os = "android")]
fn route_pairing_to(interface: &str) -> Result<(), String> {
    call_explained(
        "Unable to route the pairing connection",
        "routePairingTo",
        "(Ljava/lang/String;)V",
        &[Arg::Str(interface)],
    )
}

/// Before a joiner connects to `peer`: while pairing, the process is tied to the Wi-Fi network
/// (`set_pairing_lan_binding`), but a phone sharing its hotspot reaches a peer on that hotspot
/// through the hotspot interface, which the tie would bypass. So the tie stays only when the peer
/// is on the Wi-Fi network's subnet. A peer on no local subnet leaves the tie as it is. Other
/// platforms do nothing.
pub async fn route_pairing_connection(peer: std::net::IpAddr) {
    #[cfg(target_os = "android")]
    {
        let _ = tokio::task::spawn_blocking(move || {
            let Some(interface) = crate::pairing::transport::lan::local_interface_for_peer(peer)
            else {
                crate::pairing::sync_log::note(
                    "link code: connecting to the other device, which is on no local subnet of this device",
                );
                return;
            };
            crate::pairing::sync_log::note(&format!(
                "link code: connecting to the other device through interface {interface}"
            ));
            if let Err(error) = route_pairing_to(&interface) {
                crate::diagnostics::warn(&error);
            }
        })
        .await;
    }
    #[cfg(not(target_os = "android"))]
    let _ = peer;
}

/// Posts a usage alert notification whose full text stays readable when the
/// notification is expanded on Android (the Tauri notification plugin only
/// sets the collapsed content text).
#[cfg(target_os = "android")]
pub fn post_expandable_notification(title: &str, body: &str) -> Result<(), String> {
    call_explained(
        "Unable to post notification",
        "postExpandableNotification",
        "(Ljava/lang/String;Ljava/lang/String;)V",
        &[Arg::Str(title), Arg::Str(body)],
    )
}

/// Whether Android shows usage alerts: notifications are allowed for the app and the alerts
/// channel is on.
#[cfg(target_os = "android")]
pub fn alerts_allowed() -> Result<bool, String> {
    call_explained(
        "Unable to check notification settings",
        "alertNotificationsAllowed",
        "()Z",
        &[],
    )
}

/// Opens Android's settings page for this app's notifications.
#[cfg(target_os = "android")]
pub fn open_alert_settings() -> Result<(), String> {
    call_explained(
        "Unable to open notification settings",
        "openAlertNotificationSettings",
        "()V",
        &[],
    )
}

#[cfg(not(target_os = "android"))]
pub fn set_pairing_lan_binding(_enabled: bool) -> Result<(), String> {
    Ok(())
}

/// Like [`set_pairing_lan_binding`] but detached on a background thread on
/// Android, so a misbehaving JNI/VPN call can never block pairing commands.
pub fn configure_pairing_network(bind: bool) {
    #[cfg(target_os = "android")]
    std::thread::spawn(move || {
        let _ = set_pairing_lan_binding(bind);
    });
    #[cfg(not(target_os = "android"))]
    {
        let _ = set_pairing_lan_binding(bind);
    }
}

/// Advertises the pairing host through Android's native `NsdManager` (RFC 6762/6763),
/// which responds to Apple `mDNSResponder` QU unicast queries and sends clean goodbye packets.
#[cfg(target_os = "android")]
pub fn register_nsd_service(
    instance: &str,
    port: u16,
    session_id: &str,
    nonce: &str,
    version: &str,
) -> Result<(), String> {
    const FAILED: &str = "Unable to advertise pairing service via Android NSD";
    let registered = call_explained(
        FAILED,
        "registerMdnsService",
        "(Ljava/lang/String;ILjava/lang/String;Ljava/lang/String;Ljava/lang/String;)Z",
        &[
            Arg::Str(instance),
            Arg::Int(i32::from(port)),
            Arg::Str(session_id),
            Arg::Str(nonce),
            Arg::Str(version),
        ],
    )?;
    if registered {
        Ok(())
    } else {
        Err(format!("{FAILED}: registration failed"))
    }
}

/// Withdraws the active Android `NsdManager` pairing advertisement, if any.
#[cfg(target_os = "android")]
pub fn unregister_nsd_service() {
    let _ = call_explained::<()>(
        "Unable to stop Android NSD advertisement",
        "unregisterMdnsService",
        "()V",
        &[],
    );
}

/// Ensures Android's Wi-Fi binding and `MulticastLock` are active before mDNS
/// sockets open, with a short timeout so a slow JNI call can never hang pairing.
pub async fn prepare_pairing_network() {
    #[cfg(target_os = "android")]
    {
        let _ = tokio::time::timeout(
            std::time::Duration::from_millis(1500),
            tokio::task::spawn_blocking(|| {
                let _ = set_pairing_lan_binding(true);
            }),
        )
        .await;
    }
}
