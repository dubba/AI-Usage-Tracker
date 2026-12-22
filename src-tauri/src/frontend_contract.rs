//! Values the Rust backend and the TypeScript frontend each spell out. A change on one side
//! alone would only show up as wrong behavior at run time, so these tests read the frontend
//! files and check that both sides agree. (`lib.rs` does the same for the command list.)

use crate::{
    model::Provider,
    providers::grok::GROK_BOT_WINDOW_ID,
    store::settings::{DEFAULT_ACCOUNT_REFRESH_MINUTES, OFFERED_REFRESH_MINUTES},
};
use std::{collections::BTreeMap, str::FromStr};

const USAGE_SOURCES_TS: &str = include_str!("../../src/shared/lib/usage-sources.ts");
const EVENTS_TS: &str = include_str!("../../src/shared/lib/events.ts");
const CONSTANTS_TS: &str = include_str!("../../src/shared/lib/constants.ts");
const PROVIDERS_TS: &str = include_str!("../../src/shared/lib/providers.ts");
const GENERAL_SECTION_TSX: &str = include_str!("../../src/features/settings/GeneralSection.tsx");

/// The text of `export const <name> = ...;` up to the closing `;`.
fn ts_const<'a>(source: &'a str, name: &str) -> &'a str {
    let marker = format!("export const {name}");
    let start = source
        .find(&marker)
        .unwrap_or_else(|| panic!("`{name}` is not exported by the frontend file"));
    let rest = &source[start..];
    // A `;` inside the value (a string or an object) would end it early; none of these have one.
    let end = rest
        .find("};")
        .map(|index| index + 1)
        .or_else(|| rest.find(';'))
        .unwrap_or_else(|| panic!("`{name}` has no end"));
    &rest[..end]
}

fn ts_string(source: &str, name: &str) -> String {
    let text = ts_const(source, name);
    let first = text
        .find('"')
        .unwrap_or_else(|| panic!("`{name}` is not a string"));
    let rest = &text[first + 1..];
    rest[..rest.find('"').expect("closing quote")].to_string()
}

fn ts_number(source: &str, name: &str) -> u64 {
    let text = ts_const(source, name);
    let value = text
        .split('=')
        .nth(1)
        .unwrap_or_else(|| panic!("`{name}` has no value"))
        .trim()
        .trim_end_matches(';')
        .replace('_', "");
    value
        .parse()
        .unwrap_or_else(|_| panic!("`{name}` is not a plain number: {value}"))
}

#[test]
fn grok_bot_window_id_matches_the_frontend() {
    assert_eq!(
        ts_string(USAGE_SOURCES_TS, "GROK_BOT_WINDOW_ID"),
        GROK_BOT_WINDOW_ID
    );
}

#[test]
fn page_event_names_match_the_frontend() {
    use crate::page_events::{LOGIN_STATUS_CHANGED, PAIRING_STATUS, SNAPSHOT_CHANGED};
    for (name, event) in [
        ("SNAPSHOT_CHANGED_EVENT", SNAPSHOT_CHANGED),
        ("LOGIN_STATUS_CHANGED_EVENT", LOGIN_STATUS_CHANGED),
        ("PAIRING_STATUS_EVENT", PAIRING_STATUS),
    ] {
        assert_eq!(ts_string(EVENTS_TS, name), event);
    }
}

#[test]
fn default_refresh_interval_matches_the_frontend() {
    assert_eq!(
        ts_number(CONSTANTS_TS, "DEFAULT_ACCOUNT_REFRESH_MINUTES"),
        DEFAULT_ACCOUNT_REFRESH_MINUTES
    );
}

/// Every provider, listed so that adding a variant to `Provider` stops compiling here until the
/// new one is added (the match has no wildcard).
fn all_providers() -> Vec<Provider> {
    let all = vec![
        Provider::Openai,
        Provider::Anthropic,
        Provider::Antigravity,
        Provider::GoogleAiStudio,
        Provider::Grok,
        Provider::OpencodeGo,
    ];
    for provider in &all {
        match provider {
            Provider::Openai
            | Provider::Anthropic
            | Provider::Antigravity
            | Provider::GoogleAiStudio
            | Provider::Grok
            | Provider::OpencodeGo => {}
        }
    }
    all
}

/// Provider id -> short display name from `PROVIDER_META` in `providers.ts`.
fn ts_provider_names() -> BTreeMap<String, String> {
    let text = ts_const(
        PROVIDERS_TS,
        "PROVIDER_META: Record<Provider, ProviderMeta>",
    );
    let mut names = BTreeMap::new();
    let mut current: Option<String> = None;
    for line in text.lines() {
        let trimmed = line.trim();
        if let Some(id) = trimmed.strip_suffix(": {") {
            current = Some(id.to_string());
        } else if let (Some(id), Some(rest)) = (&current, trimmed.strip_prefix("name: \"")) {
            names.insert(id.clone(), rest[..rest.find('"').unwrap()].to_string());
            current = None;
        }
    }
    names
}

#[test]
fn provider_display_names_match_the_frontend() {
    let ts = ts_provider_names();
    let rust: BTreeMap<String, String> = all_providers()
        .into_iter()
        .map(|provider| {
            (
                provider.id().to_string(),
                provider.display_name().to_string(),
            )
        })
        .collect();
    assert_eq!(
        ts, rust,
        "src/shared/lib/providers.ts PROVIDER_META names and model.rs Provider::display_name disagree"
    );
    for id in rust.keys() {
        assert_eq!(Provider::from_str(id).unwrap().id(), id);
    }
}

#[test]
fn the_extractors_read_what_they_should() {
    // A guard against the helpers above quietly matching nothing.
    assert_eq!(
        ts_string(USAGE_SOURCES_TS, "GROK_BOT_WINDOW_ID"),
        "grok_bot"
    );
    assert_eq!(ts_provider_names().len(), 6);
    assert_eq!(
        ts_number(CONSTANTS_TS, "DEFAULT_ACCOUNT_REFRESH_MINUTES"),
        15
    );
}

#[test]
fn refresh_interval_choices_match_the_settings_page() {
    let marker = "const ACCOUNT_REFRESH_OPTIONS = [";
    let start = GENERAL_SECTION_TSX.find(marker).expect("options list") + marker.len();
    let list = &GENERAL_SECTION_TSX[start..];
    let list = &list[..list.find(']').unwrap()];
    let offered: Vec<u64> = list
        .split(',')
        .filter_map(|value| value.trim().parse().ok())
        .collect();
    assert_eq!(offered, OFFERED_REFRESH_MINUTES);
}

/// The iOS background refresh names its task, and its data folder, in the Rust source;
/// the app's configuration and `Info.ios.plist` spell the same values. A mismatch
/// would fail only on a phone: iOS refuses an identifier the plist does not list,
/// and a wrong folder would read an empty copy of the app's data.
#[test]
fn ios_background_refresh_matches_the_app_configuration() {
    const SOURCE: &str = include_str!("platform/ios_background.rs");
    const CONFIG: &str = include_str!("../tauri.conf.json");
    const PLIST: &str = include_str!("../Info.ios.plist");
    let config: serde_json::Value = serde_json::from_str(CONFIG).unwrap();
    let bundle_id = config["identifier"].as_str().unwrap();
    let task_id = format!("{bundle_id}.refresh");
    assert!(SOURCE.contains(&format!("BUNDLE_IDENTIFIER: &str = \"{bundle_id}\"")));
    assert!(SOURCE.contains(&format!("TASK_IDENTIFIER: &str = \"{task_id}\"")));
    assert!(PLIST.contains(&format!("<string>{task_id}</string>")));
    assert!(PLIST.contains("<key>BGTaskSchedulerPermittedIdentifiers</key>"));
    assert!(
        PLIST.contains("<key>UIBackgroundModes</key>") && PLIST.contains("<string>fetch</string>")
    );
}

/// Sync Devices no longer scans QR codes, so nothing in the app may ask for the camera: no
/// permission in the Android manifest, no usage string or entitlement on Apple platforms, and a
/// Permissions-Policy that denies it to every page, the app's own included.
#[test]
fn no_platform_grants_or_asks_for_the_camera() {
    for (file, source) in [
        (
            "AndroidManifest.xml",
            include_str!("../gen/android/app/src/main/AndroidManifest.xml"),
        ),
        ("Info.plist", include_str!("../Info.plist")),
        ("Info.ios.plist", include_str!("../Info.ios.plist")),
        (
            "gen/apple Info.plist",
            include_str!("../gen/apple/ai-usage-tracker_iOS/Info.plist"),
        ),
        ("Entitlements.plist", include_str!("../Entitlements.plist")),
    ] {
        for needle in [
            "android.permission.CAMERA",
            "android.hardware.camera",
            "NSCameraUsageDescription",
            "com.apple.security.device.camera",
        ] {
            assert!(!source.contains(needle), "{file} still has {needle}");
        }
    }
    let config: serde_json::Value =
        serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
    let policy = config["app"]["security"]["headers"]["Permissions-Policy"]
        .as_str()
        .expect("Permissions-Policy header");
    assert!(
        policy.split(", ").any(|rule| rule == "camera=()"),
        "{policy}"
    );
    // The camera preview was the only media; media falls back to `default-src 'self'`.
    let csp = config["app"]["security"]["csp"].as_str().expect("csp");
    assert!(
        !csp.contains("mediastream:") && !csp.contains("media-src"),
        "{csp}"
    );
}
