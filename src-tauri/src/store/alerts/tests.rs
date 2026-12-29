use super::*;
use crate::model::{now_rfc3339, Provider, UsageSnapshot, UsageWindow};

fn account_with_weekly(remaining: f64) -> Account {
    let now = now_rfc3339();
    Account {
        id: "account-1".into(),
        label: "Test account".into(),
        provider: Provider::Openai,
        created_at: now.clone(),
        updated_at: now.clone(),
        last_usage: Some(UsageSnapshot {
            windows: vec![UsageWindow::from_used(
                "weekly",
                "Weekly",
                Some(100.0 - remaining),
                Some("2026-07-20T00:00:00Z".into()),
                Some(604_800),
            )
            .classified()],
            fetched_at: now,
            ..UsageSnapshot::for_test()
        }),
        ..Account::for_test()
    }
}

/// An alert for a window that falls to `threshold_percent` left.
fn alert(window_id: &str, threshold_percent: u8) -> UsageAlertSetting {
    UsageAlertSetting {
        window_id: window_id.into(),
        enabled: true,
        threshold_percent,
    }
}

/// The new readings of an account's first window.
fn set_first_window(account: &mut Account, remaining: f64) -> &mut UsageSnapshot {
    let usage = account.last_usage.as_mut().unwrap();
    usage.windows[0].remaining_percent = Some(remaining);
    usage.windows[0].used_percent = Some(100.0 - remaining);
    usage
}

/// A store in its own folder.
fn new_store() -> (tempfile::TempDir, AlertStore) {
    let directory = tempfile::tempdir().unwrap();
    let store = AlertStore::load(directory.path()).unwrap();
    (directory, store)
}

#[test]
fn notifies_once_per_period_below_threshold() {
    let (_directory, store) = new_store();
    store.save("account-1", vec![alert("weekly", 20)]).unwrap();
    let account = account_with_weekly(18.0);
    assert_eq!(store.evaluate(&account).len(), 1);
    assert!(store.evaluate(&account).is_empty());
}

#[test]
fn rejects_unknown_windows() {
    let (_directory, store) = new_store();
    assert!(store.save("account-1", vec![alert("daily", 20)],).is_err());
}

#[test]
fn antigravity_multi_window_evaluation_triggers_alert_for_depleted_window() {
    let (_directory, store) = new_store();
    store
        .save(
            "antigravity-1",
            vec![alert("five_hour", 20), alert("weekly", 20)],
        )
        .unwrap();

    let mut account = Account {
        id: "antigravity-1".into(),
        label: "Work Antigravity".into(),
        provider: Provider::Antigravity,
        last_usage: Some(UsageSnapshot {
            windows: vec![
                UsageWindow::from_used(
                    "five_hour_1",
                    "Claude models · 5-Hour Limit",
                    Some(5.0),
                    Some("2026-09-05T06:00:00Z".into()),
                    Some(18_000),
                )
                .classified(),
                UsageWindow::from_used(
                    "weekly_1",
                    "Claude models · Weekly Limit",
                    Some(10.0),
                    Some("2026-09-12T00:00:00Z".into()),
                    Some(604_800),
                )
                .classified(),
                UsageWindow::from_used(
                    "five_hour_2",
                    "Gemini models · 5-Hour Limit",
                    Some(85.0),
                    Some("2026-09-05T07:00:00Z".into()),
                    Some(18_000),
                )
                .classified(),
                UsageWindow::from_used(
                    "weekly_2",
                    "Gemini models · Weekly Limit",
                    Some(92.0),
                    Some("2026-09-12T00:00:00Z".into()),
                    Some(604_800),
                )
                .classified(),
            ],
            fetched_at: now_rfc3339(),
            source: "antigravity".into(),
            ..UsageSnapshot::for_test()
        }),
        ..Account::for_test()
    };

    // First evaluation: Gemini 5h and Gemini weekly are below 20%
    let alerts = store.evaluate(&account);
    assert_eq!(alerts.len(), 2);
    assert!(alerts
        .iter()
        .any(|a| a.window_label == "5 hour (Gemini models)" && a.remaining_percent == 15));
    assert!(alerts
        .iter()
        .any(|a| a.window_label == "Weekly (Gemini models)" && a.remaining_percent == 8));

    // Second evaluation with identical usage: no duplicate alerts
    let alerts_second = store.evaluate(&account);
    assert!(alerts_second.is_empty());

    // Now Claude 5h also drops below threshold (to 10%)
    set_first_window(&mut account, 10.0);

    let alerts_third = store.evaluate(&account);
    assert_eq!(alerts_third.len(), 1);
    assert_eq!(alerts_third[0].window_label, "5 hour (Claude models)");
    assert_eq!(alerts_third[0].remaining_percent, 10);
}

#[test]
fn thirty_day_alert_triggers_and_formats_label() {
    let (_directory, store) = new_store();
    store.save("openai-1", vec![alert("monthly", 20)]).unwrap();

    let account = Account {
        id: "openai-1".into(),
        label: "Free ChatGPT".into(),
        provider: Provider::Openai,
        last_usage: Some(UsageSnapshot {
            windows: vec![UsageWindow::from_used(
                "monthly",
                "GPT · 30-Day Limit",
                Some(85.0),
                Some("2026-10-01T00:00:00Z".into()),
                Some(2_592_000),
            )
            .classified()],
            fetched_at: now_rfc3339(),
            source: "wham".into(),
            ..UsageSnapshot::for_test()
        }),
        ..Account::for_test()
    };

    let alerts = store.evaluate(&account);
    assert_eq!(alerts.len(), 1);
    assert_eq!(alerts[0].window_label, "30-day (GPT)");
    assert_eq!(alerts[0].remaining_percent, 15);
    assert_eq!(alerts[0].threshold_percent, 20);

    // Deduplication
    assert!(store.evaluate(&account).is_empty());
}

#[test]
fn a_window_is_alerted_under_its_kind() {
    let weekly =
        UsageWindow::from_used("weekly_2", "Gemini models · 7-Day Limit", None, None, None);
    assert_eq!(
        usage_core::alerts::window_id(&weekly),
        None,
        "not classified yet"
    );
    assert_eq!(
        usage_core::alerts::window_id(&weekly.classified()),
        Some("weekly")
    );
}

#[test]
fn window_without_reset_time_notifies_once_and_does_not_repeat_on_subsequent_refreshes() {
    let (_directory, store) = new_store();
    store
        .save("account-no-reset", vec![alert("five_hour", 20)])
        .unwrap();

    let mut account = Account {
        id: "account-no-reset".into(),
        label: "Account without reset".into(),
        provider: Provider::Openai,
        created_at: "2026-11-01T00:00:00Z".into(),
        updated_at: "2026-11-01T00:00:00Z".into(),
        last_usage: Some(UsageSnapshot {
            windows: vec![UsageWindow::from_used(
                "five_hour",
                "5-Hour Limit",
                Some(85.0),
                None,
                Some(18_000),
            )
            .classified()],
            fetched_at: "2026-11-01T12:00:00Z".into(),
            ..UsageSnapshot::for_test()
        }),
        ..Account::for_test()
    };

    // First evaluation: remaining is 15% <= 20% -> triggers alert
    let alerts = store.evaluate(&account);
    assert_eq!(alerts.len(), 1);
    assert_eq!(alerts[0].remaining_percent, 15);

    // Second evaluation with a new fetched_at (simulating periodic refresh) but same usage:
    // Should NOT re-trigger because window has already notified for this threshold.
    if let Some(usage) = account.last_usage.as_mut() {
        usage.fetched_at = "2026-11-01T12:05:00Z".into();
    }
    assert!(store.evaluate(&account).is_empty());

    // Third evaluation: usage recovers above threshold (80% remaining)
    set_first_window(&mut account, 80.0).fetched_at = "2026-11-01T12:10:00Z".into();
    assert!(store.evaluate(&account).is_empty());

    // Fourth evaluation: usage drops below threshold again -> triggers again
    set_first_window(&mut account, 10.0).fetched_at = "2026-11-01T12:15:00Z".into();
    let alerts_recovered = store.evaluate(&account);
    assert_eq!(alerts_recovered.len(), 1);
    assert_eq!(alerts_recovered[0].remaining_percent, 10);
}

#[test]
fn persists_milestone_alerts_across_reload_and_ignores_reset_jitter() {
    let (directory, store) = new_store();
    store.save("account-1", vec![alert("weekly", 20)]).unwrap();

    let mut account = account_with_weekly(19.0);
    assert_eq!(store.evaluate(&account).len(), 1);

    // Reload from disk and jitter resets_at while above 15%: no alert.
    let reloaded = AlertStore::load(directory.path()).unwrap();
    set_first_window(&mut account, 16.0).windows[0].resets_at = Some("2026-07-20T00:00:08Z".into());
    assert!(reloaded.evaluate(&account).is_empty());

    // Reaching 15%, 5%, and 0% each emit one alert; 11%, 10%, 1% do not.
    for (pct, reset, expected) in [
        (15.0, "2026-07-20T00:00:12Z", 1),
        (11.0, "2026-07-20T00:00:15Z", 0),
        (10.0, "2026-07-20T00:00:18Z", 0),
        (5.0, "2026-07-20T00:00:22Z", 1),
        (1.0, "2026-07-20T00:00:25Z", 0),
        (0.0, "2026-07-20T00:00:30Z", 1),
        (0.0, "2026-07-20T00:00:35Z", 0),
    ] {
        set_first_window(&mut account, pct).windows[0].resets_at = Some(reset.into());
        assert_eq!(
            reloaded.evaluate(&account).len(),
            expected,
            "unexpected alert count at {pct}%"
        );
    }
}

/// A directory where the file goes makes every save fail.
fn block_the_file(directory: &std::path::Path) -> std::path::PathBuf {
    let path = directory.join(ALERTS_FILE_NAME);
    let _ = std::fs::remove_file(&path);
    std::fs::create_dir(&path).unwrap();
    path
}

#[test]
fn an_alert_is_sent_even_when_its_record_cannot_be_saved_and_the_record_is_saved_later() {
    let (directory, store) = new_store();
    store.save("account-1", vec![alert("weekly", 20)]).unwrap();
    let blocked = block_the_file(directory.path());

    let account = account_with_weekly(18.0);
    assert_eq!(store.evaluate(&account).len(), 1, "sent although unsaved");
    assert!(store.evaluate(&account).is_empty(), "not sent twice");

    std::fs::remove_dir(&blocked).unwrap();
    // Nothing new to send, but the record left unsaved is written now.
    assert!(store.evaluate(&account).is_empty());
    let reloaded = AlertStore::load(directory.path()).unwrap();
    assert!(reloaded.evaluate(&account).is_empty());
}

#[test]
fn a_settings_change_that_cannot_be_saved_changes_nothing() {
    let (directory, store) = new_store();
    store.save("account-1", vec![alert("weekly", 20)]).unwrap();
    let blocked = block_the_file(directory.path());

    assert!(store.save("account-1", vec![alert("weekly", 50)]).is_err());
    assert_eq!(store.get("account-1")[0].threshold_percent, 20);
    assert!(store.remove("account-1").is_err());
    assert_eq!(store.get("account-1").len(), 1);
    assert!(store.clear().is_err());
    assert_eq!(store.export_all().len(), 1);

    std::fs::remove_dir(&blocked).unwrap();
    store.remove("account-1").unwrap();
    assert!(AlertStore::load(directory.path())
        .unwrap()
        .get("account-1")
        .is_empty());
}

#[test]
fn saving_settings_keeps_what_was_already_notified() {
    let (_directory, store) = new_store();
    store.save("account-1", vec![alert("weekly", 20)]).unwrap();
    let account = account_with_weekly(18.0);
    assert_eq!(store.evaluate(&account).len(), 1);
    // Saving the same settings again (the page does on every edit) must not forget the alert.
    store.save("account-1", vec![alert("weekly", 20)]).unwrap();
    assert!(store.evaluate(&account).is_empty());
}
