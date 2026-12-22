fn github_release(
    version: &str,
    body: Option<&str>,
    published_at: Option<&str>,
) -> GitHubLatestRelease {
    GitHubLatestRelease {
        version: version.to_string(),
        tag: format!("v{version}"),
        published_at: published_at.map(str::to_string),
        body: body.map(str::to_string),
        apk_url: None,
        apk_sha256_url: None,
    }
}

#[test]
fn notes_from_the_manifest_are_kept() {
    let release = github_release("0.4.6", Some("From GitHub"), Some("2026-10-17T03:41:55Z"));
    let (body, date) = notes_for_update(
        Some("From the manifest".into()),
        Some("2026-10-17 3:51:37.748 +00:00:00".into()),
        "0.4.6",
        Some(&release),
    );
    assert_eq!(body.as_deref(), Some("From the manifest"));
    assert_eq!(date.as_deref(), Some("2026-10-17 3:51:37.748 +00:00:00"));
}

#[test]
fn empty_manifest_notes_use_the_matching_github_release() {
    let release = github_release(
        "0.4.6",
        Some("## v0.4.6\n\n- A change."),
        Some("2026-10-17T03:41:55Z"),
    );
    for empty in [None, Some(String::new()), Some("  \n".to_string())] {
        let (body, date) = notes_for_update(
            empty,
            Some("2026-10-17 3:51:37.748 +00:00:00".into()),
            "v0.4.6",
            Some(&release),
        );
        assert_eq!(body.as_deref(), Some("## v0.4.6\n\n- A change."));
        assert_eq!(date.as_deref(), Some("2026-10-17T03:41:55Z"));
    }
}

#[test]
fn another_versions_notes_are_never_used() {
    let release = github_release("0.4.7", Some("Newer notes"), Some("2026-10-18T00:00:00Z"));
    let (body, date) = notes_for_update(
        Some(String::new()),
        Some("2026-10-17 3:51:37.748 +00:00:00".into()),
        "0.4.6",
        Some(&release),
    );
    assert_eq!(body.as_deref(), Some(""));
    assert_eq!(date.as_deref(), Some("2026-10-17 3:51:37.748 +00:00:00"));
}

#[test]
fn missing_github_data_leaves_the_manifest_values() {
    let (body, date) = notes_for_update(
        None,
        Some("2026-10-17 3:51:37.748 +00:00:00".into()),
        "0.4.6",
        None,
    );
    assert_eq!(body, None);
    assert_eq!(date.as_deref(), Some("2026-10-17 3:51:37.748 +00:00:00"));

    let no_body = github_release("0.4.6", None, Some("2026-10-17T03:41:55Z"));
    let (body, date) = notes_for_update(
        None,
        Some("2026-10-17 3:51:37.748 +00:00:00".into()),
        "0.4.6",
        Some(&no_body),
    );
    assert_eq!(body, None);
    assert_eq!(date.as_deref(), Some("2026-10-17 3:51:37.748 +00:00:00"));
}

use super::*;

#[test]
fn beta_listing_picks_the_newest_release_and_skips_drafts() {
    let listing = serde_json::json!([
        { "tag_name": "v0.3.11-beta.1", "draft": true },
        { "tag_name": "v0.3.10-beta.1", "prerelease": true },
        { "tag_name": "v0.3.9", "prerelease": false },
        { "tag_name": "v0.3.10-beta.2", "prerelease": true }
    ]);
    let newest = newest_release_in_listing(&listing, None).unwrap();
    assert_eq!(newest["tag_name"], "v0.3.10-beta.2");

    let stable_wins = serde_json::json!([
        { "tag_name": "v0.3.10-beta.2" },
        { "tag_name": "v0.3.10" }
    ]);
    assert_eq!(
        newest_release_in_listing(&stable_wins, None).unwrap()["tag_name"],
        "v0.3.10"
    );
    assert!(newest_release_in_listing(&serde_json::json!([]), None).is_none());
}

#[test]
fn beta_listing_can_require_a_desktop_updater_manifest() {
    let listing = serde_json::json!([
        { "tag_name": "v0.3.10-beta.1", "assets": [{ "name": "app.apk" }] },
        { "tag_name": "v0.3.9", "assets": [{ "name": "latest.json" }, { "name": "app.apk" }] }
    ]);
    assert_eq!(
        newest_release_in_listing(&listing, Some("latest.json")).unwrap()["tag_name"],
        "v0.3.9"
    );
    assert_eq!(
        newest_release_in_listing(&listing, None).unwrap()["tag_name"],
        "v0.3.10-beta.1"
    );
    assert!(newest_release_in_listing(&listing, Some("missing.json")).is_none());
}

#[test]
fn version_comparison_detects_newer_versions() {
    assert!(is_newer_version("0.3.3", "0.3.2"));
    assert!(is_newer_version("v0.3.3", "0.3.2"));
    assert!(is_newer_version("1.0.0", "0.9.9"));
    assert!(is_newer_version("0.4.0", "0.3.9"));
    assert!(is_newer_version("0.3.3.1", "0.3.3"));

    assert!(!is_newer_version("0.3.2", "0.3.3"));
    assert!(!is_newer_version("0.3.3", "0.3.3"));
    assert!(!is_newer_version("v0.3.3", "v0.3.3"));
    assert!(!is_newer_version("0.2.9", "0.3.0"));

    assert!(is_newer_version("0.3.6", "0.3.6-unrel"));
    assert!(is_newer_version("0.3.6", "0.3.6 unrel"));
    assert!(is_newer_version("0.3.7", "0.3.6-unrel"));
    assert!(is_newer_version("0.3.7-unrel", "0.3.6"));
    assert!(!is_newer_version("0.3.6", "0.3.7-unrel"));
    assert!(!is_newer_version("0.3.6-unrel", "0.3.6"));
    assert!(!is_newer_version("0.3.6-unrel", "0.3.6-unrel"));
    assert!(is_newer_version("0.3.7-unrel.2", "0.3.7-unrel.1"));
    assert!(is_newer_version("0.3.7-unrel.10", "0.3.7-unrel.2"));
    assert!(!is_newer_version("0.3.7-unrel.2", "0.3.7-unrel.10"));
    assert!(is_newer_version("V0.3.6", "0.3.6-unrel"));
}

#[test]
fn expected_apk_asset_names_match_this_app() {
    assert!(is_expected_apk_name("AI Usage Tracker_0.3.6.apk"));
    assert!(is_expected_apk_name("ai-usage-tracker-0.3.6.apk"));
    assert!(is_expected_apk_name("AI.Usage.Tracker_0.3.8.apk"));
    assert!(!is_expected_apk_name("other-app.apk"));
    assert!(!is_expected_apk_name("AI Usage Tracker_0.3.6-unsigned.apk"));
    assert!(!is_expected_apk_name("AI Usage Tracker_0.3.6.apk.sha256"));
}

#[test]
fn sha256_digest_parses_common_checksum_files() {
    assert_eq!(
        parse_sha256_digest(
            "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef  AI Usage Tracker_0.3.6.apk\n"
        )
        .as_deref(),
        Some("0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef")
    );
    assert!(parse_sha256_digest("not-a-hash").is_none());
}

#[cfg(any(test, desktop))]
#[test]
fn updater_errors_containing_not_found_are_not_all_up_to_date() {
    use tauri_plugin_updater::Error;

    assert!(updater_error_is_no_release(&Error::ReleaseNotFound));
    assert!(!updater_error_is_no_release(&Error::TargetNotFound(
        "darwin-aarch64".into()
    )));
    assert!(!updater_error_is_no_release(&Error::TargetsNotFound(vec![
        "darwin-aarch64".into()
    ])));
    assert!(!updater_error_is_no_release(&Error::Network(
        "404 not found".into()
    )));
    assert!(!updater_error_is_no_release(&Error::TempDirNotFound));
    assert!(!updater_error_is_no_release(
        &Error::BinaryNotFoundInArchive
    ));
}

#[test]
fn github_inaccessible_statuses_are_not_treated_as_success() {
    assert!(github_latest_http_is_inaccessible(
        reqwest::StatusCode::NOT_FOUND
    ));
    assert!(github_latest_http_is_inaccessible(
        reqwest::StatusCode::FORBIDDEN
    ));
    assert!(github_latest_http_is_inaccessible(
        reqwest::StatusCode::UNAUTHORIZED
    ));
    assert!(!github_latest_http_is_inaccessible(
        reqwest::StatusCode::INTERNAL_SERVER_ERROR
    ));
    assert!(!github_latest_http_is_inaccessible(reqwest::StatusCode::OK));
    assert!(!github_latest_http_is_inaccessible(
        reqwest::StatusCode::NO_CONTENT
    ));
}

#[test]
fn update_download_percent_scales_and_handles_unknown_total() {
    assert_eq!(super::update_download_percent(0, Some(100)), Some(0));
    assert_eq!(super::update_download_percent(50, Some(100)), Some(50));
    assert_eq!(super::update_download_percent(100, Some(100)), Some(100));
    assert_eq!(super::update_download_percent(12, None), None);
    assert_eq!(super::update_download_percent(1, Some(0)), None);
}

#[test]
fn apk_url_prefers_unadorned_apk_asset() {
    let json = serde_json::json!({
        "assets": [
            {
                "name": "AI.Usage.Tracker_0.3.5_aarch64.app.tar.gz",
                "browser_download_url": "https://github.com/dubba/AI-Usage-Tracker/releases/download/v0.3.5/app.tar.gz"
            },
            {
                "name": "AI.Usage.Tracker_0.3.5.apk",
                "browser_download_url": "https://github.com/dubba/AI-Usage-Tracker/releases/download/v0.3.5/app.apk"
            }
        ]
    });
    assert_eq!(
        super::apk_assets_from_github(&json).0.as_deref(),
        Some("https://github.com/dubba/AI-Usage-Tracker/releases/download/v0.3.5/app.apk")
    );
}

#[test]
fn apk_assets_match_github_dotted_release_names_and_checksum() {
    let json = serde_json::json!({
        "assets": [
            {
                "name": "AI.Usage.Tracker_0.3.8.apk",
                "browser_download_url": "https://github.com/dubba/AI-Usage-Tracker/releases/download/v0.3.8/AI.Usage.Tracker_0.3.8.apk"
            },
            {
                "name": "AI.Usage.Tracker_0.3.8.apk.sha256",
                "browser_download_url": "https://github.com/dubba/AI-Usage-Tracker/releases/download/v0.3.8/AI.Usage.Tracker_0.3.8.apk.sha256"
            }
        ]
    });
    let (apk, sha) = super::apk_assets_from_github(&json);
    assert_eq!(
        apk.as_deref(),
        Some("https://github.com/dubba/AI-Usage-Tracker/releases/download/v0.3.8/AI.Usage.Tracker_0.3.8.apk")
    );
    assert_eq!(
        sha.as_deref(),
        Some("https://github.com/dubba/AI-Usage-Tracker/releases/download/v0.3.8/AI.Usage.Tracker_0.3.8.apk.sha256")
    );
}

#[test]
fn release_asset_urls_must_be_this_repos_github_releases() {
    let ok = "https://github.com/dubba/AI-Usage-Tracker/releases/download/v0.4.1/AI.Usage.Tracker_0.4.1.apk";
    assert!(super::is_repo_release_asset_url(ok));
    for bad in [
        "http://github.com/dubba/AI-Usage-Tracker/releases/download/v0.4.1/app.apk",
        "https://evil.example/dubba/AI-Usage-Tracker/releases/download/v0.4.1/app.apk",
        "https://github.com.evil.example/dubba/AI-Usage-Tracker/releases/download/v0.4.1/app.apk",
        "https://evil@github.com/dubba/AI-Usage-Tracker/releases/download/v0.4.1/app.apk",
        "https://github.com:8443/dubba/AI-Usage-Tracker/releases/download/v0.4.1/app.apk",
        "https://github.com/someone/else/releases/download/v0.4.1/app.apk",
        "https://github.com/dubba/AI-Usage-Tracker/releases/download/../../../someone/else/app.apk",
        "https://objects.githubusercontent.com/app.apk",
        "not a url",
    ] {
        assert!(!super::is_repo_release_asset_url(bad), "{bad}");
    }
}

#[test]
fn apk_assets_hosted_elsewhere_are_ignored() {
    let json = serde_json::json!({
        "assets": [
            {
                "name": "AI.Usage.Tracker_0.4.1.apk",
                "browser_download_url": "https://evil.example/AI.Usage.Tracker_0.4.1.apk"
            },
            {
                "name": "AI.Usage.Tracker_0.4.1.apk.sha256",
                "browser_download_url": "https://evil.example/AI.Usage.Tracker_0.4.1.apk.sha256"
            }
        ]
    });
    assert_eq!(super::apk_assets_from_github(&json), (None, None));
}

#[test]
fn update_redirects_stay_on_github_download_hosts() {
    for ok in [
        "https://github.com/dubba/AI-Usage-Tracker/releases/download/v1/a.apk",
        "https://objects.githubusercontent.com/github-production-release-asset/1",
        "https://release-assets.githubusercontent.com/github-production-release-asset/1",
    ] {
        assert!(
            super::is_release_download_host(&ok.parse().unwrap()),
            "{ok}"
        );
    }
    for bad in [
        "http://objects.githubusercontent.com/a.apk",
        "https://evil.example/a.apk",
        "https://objects.githubusercontent.com.evil.example/a.apk",
        "https://release-assets.githubusercontent.com:8443/a.apk",
    ] {
        assert!(
            !super::is_release_download_host(&bad.parse().unwrap()),
            "{bad}"
        );
    }
}

#[tokio::test]
async fn update_download_client_refuses_a_redirect_off_github() {
    use axum::{response::Redirect, routing::get, Router};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let router = Router::new().route(
        "/",
        get(|| async { Redirect::temporary("https://evil.example/app.apk") }),
    );
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });

    let client = crate::http::client_builder()
        .redirect(super::release_download_redirects())
        .build()
        .unwrap();
    let error = client
        .get(format!("http://{address}/"))
        .send()
        .await
        .expect_err("a redirect to another host must fail the download");
    assert!(error.is_redirect(), "{error}");
}

#[cfg(desktop)]
#[tokio::test]
async fn desktop_update_client_refuses_a_redirect_off_github() {
    use axum::{response::Redirect, routing::get, Router};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let router = Router::new().route(
        "/",
        get(|| async { Redirect::temporary("https://evil.example/app.tar.gz") }),
    );
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });

    // Built the way the updater plugin builds its client, with the policy the
    // desktop updater hands it (`configure_client`). The plugin installs this
    // crypto provider itself before building a client.
    let _ = rustls::crypto::ring::default_provider().install_default();
    let client = super::desktop::updater_client_for_tests();
    let error = client
        .get(format!("http://{address}/"))
        .send()
        .await
        .expect_err("a redirect to another host must fail the download");
    assert!(error.is_redirect(), "{error}");
}

#[test]
fn desktop_update_packages_only_come_from_this_repos_releases() {
    for ok in [
        "https://github.com/dubba/AI-Usage-Tracker/releases/download/v0.6.4/app.tar.gz",
        "https://github.com/dubba/AI-Usage-Tracker/releases/download/v0.6.4/AI.Usage.Tracker_0.6.4_x64-setup.exe",
        // The form the published latest.json uses today.
        "https://api.github.com/repos/dubba/AI-Usage-Tracker/releases/assets/761063220",
    ] {
        assert!(super::update_download_allowed(&ok.parse().unwrap()), "{ok}");
    }
    for bad in [
        "http://github.com/dubba/AI-Usage-Tracker/releases/download/v1/a.tar.gz",
        "https://github.com/other/repo/releases/download/v1/a.tar.gz",
        "https://github.com/dubba/AI-Usage-Tracker/releases/download/../../../x/a.tar.gz",
        "https://evil.example/dubba/AI-Usage-Tracker/releases/download/v1/a.tar.gz",
        "https://objects.githubusercontent.com/github-production-release-asset/1",
        "https://user@github.com/dubba/AI-Usage-Tracker/releases/download/v1/a.tar.gz",
        "https://api.github.com/repos/other/repo/releases/assets/761063220",
        "https://api.github.com/repos/dubba/AI-Usage-Tracker/releases/assets/",
        "https://api.github.com/repos/dubba/AI-Usage-Tracker/releases/assets/12%2F..%2F34",
        "https://api.github.com/repos/dubba/AI-Usage-Tracker/releases/assets/12?x=1",
        "https://api.github.com/repos/dubba/AI-Usage-Tracker/contents/x",
        "http://api.github.com/repos/dubba/AI-Usage-Tracker/releases/assets/12",
        "https://api.github.com:8443/repos/dubba/AI-Usage-Tracker/releases/assets/12",
    ] {
        assert!(
            !super::update_download_allowed(&bad.parse().unwrap()),
            "{bad}"
        );
    }
}

#[tokio::test]
async fn a_desktop_update_download_is_stopped_when_it_passes_the_size_cap() {
    use std::time::Duration;
    let max = super::MAX_DESKTOP_UPDATE_BYTES;
    async fn stops(cap: &super::DownloadCap) -> bool {
        tokio::time::timeout(Duration::from_millis(50), cap.exceeded())
            .await
            .is_ok()
    }

    // Within the cap, whatever the number of chunks, it keeps going.
    let cap = super::DownloadCap::new();
    assert_eq!(cap.record(1024, Some(2048)), 1024);
    assert_eq!(cap.record(1024, Some(2048)), 2048);
    assert!(!stops(&cap).await);
    assert_eq!(cap.record(max as usize - 2048, Some(max)), max);
    assert!(!stops(&cap).await, "exactly at the cap is allowed");

    // The announced size alone is enough, before any body arrives.
    let cap = super::DownloadCap::new();
    cap.record(10, Some(max + 1));
    assert!(stops(&cap).await);

    // Without an announced size, what actually arrives counts.
    let cap = super::DownloadCap::new();
    cap.record(max as usize, None);
    assert!(!stops(&cap).await);
    cap.record(1, None);
    assert!(stops(&cap).await);
}

#[test]
fn updater_network_reads_are_capped() {
    // Every body the updater reads goes through `read_capped_text` (release
    // JSON, checksum) or is streamed against a limit (the APK); none is read
    // whole with `.json()`, `.text()` or `.bytes()`.
    for (name, source) in [
        ("github.rs", include_str!("github.rs")),
        ("android.rs", include_str!("android.rs")),
        ("desktop.rs", include_str!("desktop.rs")),
        ("mod.rs", include_str!("mod.rs")),
    ] {
        let code = source.split("#[cfg(test)]").next().unwrap();
        for call in [
            ".json::<",
            ".json().await",
            ".text().await",
            ".bytes().await",
        ] {
            assert!(
                !code.contains(call),
                "{name} reads a body without a cap: {call}"
            );
        }
    }
    const { assert!(super::MAX_RELEASE_JSON_BYTES >= 1024 * 1024) };
    const { assert!(super::MAX_CHECKSUM_BYTES >= 128 && super::MAX_CHECKSUM_BYTES <= 64 * 1024) };
}

#[test]
fn release_tags_are_checked_before_they_go_into_urls() {
    for ok in ["v0.4.1", "v0.4.2-beta.1", "0.4.0", "v1_2"] {
        assert!(super::is_safe_release_tag(ok), "{ok}");
    }
    for bad in [
        "",
        "v1/../../other",
        "v1/latest.json",
        "v1?x=1",
        "v1#x",
        "v1%2Fx",
        "..",
        "v1 2",
        "v1\\x",
        &"v".repeat(65),
    ] {
        assert!(!super::is_safe_release_tag(bad), "{bad}");
    }
}

#[test]
fn desktop_updates_require_a_signature_for_the_announced_version() {
    // The manifest is not signed. Without this flag the plugin accepts a signature
    // that carries no version, so a changed listing can pair a new version number
    // with an older signed installer.
    let config: serde_json::Value =
        serde_json::from_str(include_str!("../../tauri.conf.json")).expect("tauri.conf.json");
    assert_eq!(
        config["plugins"]["updater"]["requireSignedVersion"].as_bool(),
        Some(true)
    );
}

#[test]
fn update_notice_accepts_only_version_shaped_values() {
    for ok in ["0.4.1", "v0.4.1", "0.4.2-beta.1", "10.20.30-rc1"] {
        assert!(super::is_update_notice_version(ok), "{ok}");
    }
    for bad in [
        "",
        "0.4",
        "0.4.1.2",
        "0.4.x",
        "v",
        "0.4.1-",
        "0.4.1-beta 1",
        "0.4.1\nWhat changed",
        "Click here to log in again",
        "0.4.1-<b>beta</b>",
        &format!("0.4.1-{}", "a".repeat(40)),
    ] {
        assert!(!super::is_update_notice_version(bad), "{bad:?}");
    }
}

fn click_extras(
    kind: &str,
    version: serde_json::Value,
) -> std::collections::HashMap<String, serde_json::Value> {
    [
        ("kind".to_string(), serde_json::json!(kind)),
        ("version".to_string(), version),
    ]
    .into_iter()
    .collect()
}

#[test]
fn clicking_the_update_notification_opens_the_notes_for_its_version() {
    let extras = click_extras("update-available", serde_json::json!("0.4.9"));
    assert_eq!(
        super::update_notice_for_click("tap", &extras, None, None).as_deref(),
        Some("0.4.9")
    );
}

#[test]
fn the_whats_new_button_opens_the_notes_too() {
    let extras = click_extras("update-available", serde_json::json!("0.4.9"));
    assert_eq!(
        super::update_notice_for_click("open-notes", &extras, None, None).as_deref(),
        Some("0.4.9")
    );
}

#[test]
fn other_clicks_and_notifications_do_not_open_the_update_notes() {
    let update = click_extras("update-available", serde_json::json!("0.4.9"));
    // A dismissal or another button is not a click on the notification or its button.
    assert_eq!(
        super::update_notice_for_click("dismiss", &update, None, None),
        None
    );
    assert_eq!(
        super::update_notice_for_click("snooze", &update, None, None),
        None
    );
    // The usage-alert notifications carry no marker.
    assert_eq!(
        super::update_notice_for_click("tap", &Default::default(), None, None),
        None
    );
    let other = click_extras("usage-alert", serde_json::json!("0.4.9"));
    assert_eq!(
        super::update_notice_for_click("tap", &other, None, None),
        None
    );
    // The version is shown in the update window, so only a version-shaped value is accepted.
    for bad in [
        serde_json::json!("Click here to log in again"),
        serde_json::json!("0.4.9\nWhat changed"),
        serde_json::json!(5),
        serde_json::Value::Null,
    ] {
        let extras = click_extras("update-available", bad.clone());
        assert_eq!(
            super::update_notice_for_click("tap", &extras, None, None),
            None,
            "{bad}"
        );
    }
}

#[test]
fn a_click_reported_by_the_notification_plugin_carries_the_update_extras() {
    // The shape the plugin reports a tap in, on desktop and iOS alike.
    let performed: tauri_plugin_notification::ActionPerformed =
        serde_json::from_value(serde_json::json!({
            "actionId": "tap",
            "inputValue": null,
            "notification": {
                "id": 1,
                "title": "AI Usage Tracker update available",
                "body": "Version 0.4.9 is ready to install.",
                "extra": { "kind": "update-available", "version": "0.4.9" }
            }
        }))
        .unwrap();
    let extra = performed.notification().unwrap().extra();
    assert_eq!(
        super::update_notice_for_click(
            performed.action_id(),
            extra,
            performed.notification().unwrap().title(),
            performed.notification().unwrap().body(),
        )
        .as_deref(),
        Some("0.4.9")
    );
}

#[test]
fn a_tap_without_extras_is_recognised_by_the_notifications_own_text() {
    // iOS reports only the title and body of the tapped notification, never its extras.
    let body = super::update_notification_body("0.4.9", "download");
    let none = Default::default();
    assert_eq!(
        super::update_notice_for_click(
            "tap",
            &none,
            Some(super::UPDATE_NOTIFICATION_TITLE),
            Some(&body)
        )
        .as_deref(),
        Some("0.4.9")
    );
    // Other notifications, such as a usage alert, are not matched.
    assert_eq!(
        super::update_notice_for_click("tap", &none, Some("Usage alert"), Some(&body)),
        None
    );
    for bad_body in [
        "Version  is ready to install.",
        "Version Click here to log in again is ready to install.",
        "Your Codex limit is almost used.",
    ] {
        assert_eq!(
            super::update_notice_for_click(
                "tap",
                &none,
                Some(super::UPDATE_NOTIFICATION_TITLE),
                Some(bad_body)
            ),
            None,
            "{bad_body}"
        );
    }
    assert_eq!(
        super::update_notice_for_click("tap", &none, Some(super::UPDATE_NOTIFICATION_TITLE), None),
        None
    );
}

#[test]
fn vendored_notification_plugin_keeps_the_ios_crash_fix() {
    // tauri-plugin-notification force-unwrapped its in-memory notification map, so tapping a
    // notification after iOS terminated the app crashed it (tauri-apps/plugins-workspace#3533).
    // The app builds a patched copy; drop both once a released plugin has the fix
    // (src-tauri/vendor/tauri-plugin-notification/VENDORED.md).
    let swift = include_str!(
        "../../vendor/tauri-plugin-notification/ios/Sources/NotificationHandler.swift"
    );
    assert!(
        !swift.contains("notificationsMap[request.identifier]!"),
        "the vendored plugin force-unwraps the notification map again"
    );
    assert!(swift.contains("notificationRequest?.sound"));
    let manifest = include_str!("../../Cargo.toml");
    assert!(
        manifest.contains(
            "tauri-plugin-notification = { path = \"vendor/tauri-plugin-notification\" }"
        ),
        "src-tauri/Cargo.toml no longer patches in the vendored notification plugin"
    );
}

#[tokio::test]
async fn android_apk_download_size_and_zip_magic_guards() {
    use axum::{
        body::{Body, Bytes},
        http::header,
        response::Response,
        routing::get,
        Router,
    };
    use sha2::{Digest, Sha256};

    let router = Router::new()
        .route(
            "/oversized-content-length",
            get(|| async {
                Response::builder()
                    .header(
                        header::CONTENT_LENGTH,
                        (super::android::MAX_APK_BYTES + 1).to_string(),
                    )
                    .body(Body::from_stream(futures_util::stream::pending::<
                        Result<Bytes, std::io::Error>,
                    >()))
                    .unwrap()
            }),
        )
        .route(
            "/oversized-stream",
            get(|| async {
                let chunks = (0..33).map(|i| {
                    if i == 0 {
                        let mut first = vec![0u8; 8 * 1024 * 1024];
                        first[0..4].copy_from_slice(b"PK\x03\x04");
                        Ok::<_, std::io::Error>(Bytes::from(first))
                    } else {
                        Ok(Bytes::from(vec![0u8; 8 * 1024 * 1024]))
                    }
                });
                Body::from_stream(futures_util::stream::iter(chunks))
            }),
        )
        .route("/not-a-zip", get(|| async { Body::from(vec![b'X'; 2048]) }))
        .route(
            "/short-zip",
            get(|| async {
                let mut short = vec![0u8; 500];
                short[0..4].copy_from_slice(b"PK\x03\x04");
                Body::from(short)
            }),
        )
        .route(
            "/valid-apk",
            get(|| async {
                let mut valid = vec![0x33u8; 2048];
                valid[0..4].copy_from_slice(b"PK\x03\x04");
                Body::from(valid)
            }),
        );

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });

    let temp = tempfile::tempdir().unwrap();
    let client = crate::http::client_builder().build().unwrap();

    // 1. Content-Length > MAX_APK_BYTES (250 MiB)
    let dest = temp.path().join("oversized-len.apk");
    let resp = client
        .get(format!("http://{addr}/oversized-content-length"))
        .send()
        .await
        .unwrap();
    let err = super::android::download_android_apk_from_response(None, resp, &dest)
        .await
        .expect_err("oversized content-length must fail");
    assert_eq!(err, "The update package is larger than expected.");
    assert!(!dest.exists(), "partial file must be removed");

    // 2. Stream exceeding MAX_APK_BYTES without content-length
    let dest = temp.path().join("oversized-stream.apk");
    let resp = client
        .get(format!("http://{addr}/oversized-stream"))
        .send()
        .await
        .unwrap();
    let err = super::android::download_android_apk_from_response(None, resp, &dest)
        .await
        .expect_err("oversized stream must fail");
    assert_eq!(err, "The update package is larger than expected.");
    assert!(!dest.exists(), "partial file must be removed");

    // 3. Header missing PK magic
    let dest = temp.path().join("not-a-zip.apk");
    let resp = client
        .get(format!("http://{addr}/not-a-zip"))
        .send()
        .await
        .unwrap();
    let err = super::android::download_android_apk_from_response(None, resp, &dest)
        .await
        .expect_err("non-ZIP body must fail");
    assert_eq!(err, "Downloaded update is not a valid Android package.");
    assert!(!dest.exists(), "partial file must be removed");

    // 4. File < 1024 bytes (even with PK)
    let dest = temp.path().join("short.apk");
    let resp = client
        .get(format!("http://{addr}/short-zip"))
        .send()
        .await
        .unwrap();
    let err = super::android::download_android_apk_from_response(None, resp, &dest)
        .await
        .expect_err("short APK must fail");
    assert_eq!(err, "Downloaded update is not a valid Android package.");
    assert!(!dest.exists(), "partial file must be removed");

    // 5. Valid APK: succeeds, writes to disk, and matches expected SHA256
    let dest = temp.path().join("valid.apk");
    let resp = client
        .get(format!("http://{addr}/valid-apk"))
        .send()
        .await
        .unwrap();
    let digest = super::android::download_android_apk_from_response(None, resp, &dest)
        .await
        .expect("valid APK must succeed");
    let mut valid_bytes = vec![0x33u8; 2048];
    valid_bytes[0..4].copy_from_slice(b"PK\x03\x04");
    let mut hasher = Sha256::new();
    hasher.update(&valid_bytes);
    let expected = hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>();
    assert_eq!(digest, expected);
    assert!(dest.exists(), "downloaded APK file must exist");
}

#[tokio::test]
async fn android_apk_missing_checksum_fails_closed() {
    let temp = tempfile::tempdir().unwrap();
    let dest = temp.path().join("unverified.apk");

    // apk_sha256_url: None fails closed and removes the downloaded APK
    tokio::fs::write(&dest, b"downloaded-apk-content")
        .await
        .unwrap();
    assert!(dest.exists());

    let release_no_sha = GitHubLatestRelease {
        version: "0.5.6".into(),
        tag: "v0.5.6".into(),
        published_at: None,
        body: None,
        apk_url: Some(
            "https://github.com/dubba/AI-Usage-Tracker/releases/download/v0.5.6/app.apk".into(),
        ),
        apk_sha256_url: None,
    };

    let err = super::android::verify_android_apk_checksum(&release_no_sha, "any-digest", &dest)
        .await
        .expect_err("release missing sha256 url must fail closed");
    assert_eq!(
        err,
        "The latest release does not include a checksum for the update package."
    );
    assert!(!dest.exists(), "unconfirmed APK must be deleted from disk");
}

fn listing_release(tag: &str, body: &str, prerelease: bool) -> serde_json::Value {
    serde_json::json!({
        "tag_name": tag,
        "draft": false,
        "prerelease": prerelease,
        "body": body,
        "published_at": format!("{tag}-published"),
    })
}

#[test]
fn notes_since_joins_every_missed_release_newest_first() {
    let listing = serde_json::json!([
        listing_release("v0.6.7", "## v0.6.7\n\n- seven", false),
        listing_release("v0.6.6", "## v0.6.6\n\n- six", false),
        listing_release("v0.6.6-beta.1", "## beta", true),
        listing_release("v0.6.5", "## v0.6.5\n\n- five", false),
        listing_release("v0.6.4", "## v0.6.4\n\n- four", false),
    ]);
    let (body, date) = notes_since(&listing, "0.6.4", "0.6.7", false).unwrap();
    assert_eq!(
        body,
        "## v0.6.7\n\n- seven\n\n## v0.6.6\n\n- six\n\n## v0.6.5\n\n- five"
    );
    assert_eq!(date.as_deref(), Some("v0.6.7-published"));

    // One version behind: only that release.
    let (body, _) = notes_since(&listing, "0.6.6", "v0.6.7", false).unwrap();
    assert_eq!(body, "## v0.6.7\n\n- seven");

    // The beta opt-in brings pre-releases in range along.
    let (body, _) = notes_since(&listing, "0.6.5", "0.6.7", true).unwrap();
    assert!(body.contains("## beta"));
}

#[test]
fn notes_since_skips_drafts_and_releases_past_the_target() {
    let mut draft = listing_release("v0.6.6", "## draft", false);
    draft["draft"] = serde_json::json!(true);
    let listing = serde_json::json!([
        listing_release("v0.6.8", "## v0.6.8", false),
        listing_release("v0.6.7", "## v0.6.7", false),
        draft,
    ]);
    let (body, _) = notes_since(&listing, "0.6.5", "0.6.7", false).unwrap();
    assert_eq!(body, "## v0.6.7");
}

#[test]
fn notes_since_is_none_without_the_target_release() {
    let listing = serde_json::json!([listing_release("v0.6.6", "## v0.6.6", false)]);
    assert!(notes_since(&listing, "0.6.5", "0.6.7", false).is_none());
    let empty = serde_json::json!([listing_release("v0.6.7", "  ", false)]);
    assert!(notes_since(&empty, "0.6.5", "0.6.7", false).is_none());
}

#[test]
fn notes_since_shows_at_most_the_ten_newest_releases() {
    let listing = serde_json::Value::Array(
        (1..=15)
            .rev()
            .map(|patch| {
                listing_release(&format!("v0.7.{patch}"), &format!("## v0.7.{patch}"), false)
            })
            .collect(),
    );
    let (body, date) = notes_since(&listing, "0.7.0", "0.7.15", false).unwrap();
    let headings: Vec<&str> = body.split("\n\n").collect();
    assert_eq!(headings.len(), MAX_MISSED_RELEASE_NOTES);
    assert_eq!(headings.first(), Some(&"## v0.7.15"));
    assert_eq!(headings.last(), Some(&"## v0.7.6"));
    assert_eq!(date.as_deref(), Some("v0.7.15-published"));
}

#[test]
fn a_fetched_release_listing_is_reused_for_one_minute_only() {
    let fetched = std::time::Instant::now();
    let listing = Arc::new(serde_json::json!([{ "tag_name": "v1.0.0" }]));
    let cached = Some((fetched, listing.clone()));

    let soon = reusable_listing(&cached, fetched + Duration::from_secs(59));
    assert!(soon.is_some_and(|reused| Arc::ptr_eq(&reused, &listing)));
    assert!(reusable_listing(&cached, fetched + Duration::from_secs(60)).is_none());
    assert!(reusable_listing(&None, fetched).is_none());
}

#[tokio::test]
async fn release_lookup_refuses_a_redirect_to_plain_http() {
    use axum::{response::Redirect, routing::get, Router};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let router = Router::new()
        .route(
            "/",
            get(move || async move { Redirect::temporary(&format!("http://{address}/listing")) }),
        )
        // Following the redirect would succeed: the target is a valid listing.
        .route("/listing", get(|| async { "[]" }));
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });

    let error = fetch_github_json(&format!("http://{address}/"))
        .await
        .expect_err("a redirect to plain HTTP must fail the release lookup");
    assert!(error.starts_with("Unable to check for updates"), "{error}");
}
