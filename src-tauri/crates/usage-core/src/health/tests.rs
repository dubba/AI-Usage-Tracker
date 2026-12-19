use super::*;
use serde_json::{Map, Value};

const FIXTURE: &str = include_str!("../../../../../src/shared/lib/account-health.fixture.json");

fn merged(base: &Value, overrides: &Value) -> Value {
    let mut object: Map<String, Value> = base.as_object().expect("base is an object").clone();
    for (key, value) in overrides.as_object().expect("overrides are an object") {
        object.insert(key.clone(), value.clone());
    }
    Value::Object(object)
}

/// The frontend shows what these say (`account-health.test.ts` checks its chips and alerts
/// against the same cases), so the two cannot drift apart.
#[test]
fn health_matches_the_shared_fixture() {
    let fixture: Value = serde_json::from_str(FIXTURE).unwrap();
    let cases = fixture["cases"].as_array().unwrap();
    assert!(cases.len() >= 20);
    for case in cases {
        let name = case["name"].as_str().unwrap();
        let mut account = merged(&fixture["baseAccount"], &case["account"]);
        account["lastUsage"] = match &case["usage"] {
            Value::Null => Value::Null,
            usage => merged(&fixture["baseUsage"], usage),
        };
        let account: Account = serde_json::from_value(account).unwrap();
        let health = serde_json::to_value(AccountHealth::of(&account)).unwrap();
        let google = serde_json::to_value(GoogleSetup::of(&account)).unwrap();
        assert_eq!(health, case["health"], "health of {name}");
        assert_eq!(google, case["googleSetup"], "Google setup of {name}");
        let serialized = serde_json::to_value(&account).unwrap();
        assert_eq!(
            serialized["health"], case["health"],
            "serialized health of {name}"
        );
        assert_eq!(
            serialized["googleSetup"], case["googleSetup"],
            "serialized setup of {name}"
        );
    }
}

#[test]
fn derived_values_are_not_read_back() {
    let fixture: Value = serde_json::from_str(FIXTURE).unwrap();
    let mut account = merged(&fixture["baseAccount"], &Value::Object(Map::new()));
    account["lastUsage"] = Value::Null;
    account["health"] = "live".into();
    account["googleSetup"] = "ready".into();
    let account: Account = serde_json::from_value(account).unwrap();
    let serialized = serde_json::to_value(&account).unwrap();
    assert_eq!(serialized["health"], "inactive");
    assert_eq!(serialized["googleSetup"], Value::Null);
}

#[test]
fn every_stored_field_is_still_serialized() {
    let fixture: Value = serde_json::from_str(FIXTURE).unwrap();
    let mut stored = merged(&fixture["baseAccount"], &Value::Object(Map::new()));
    stored["lastUsage"] = fixture["baseUsage"].clone();
    let account: Account = serde_json::from_value(stored.clone()).unwrap();
    let mut serialized = serde_json::to_value(&account).unwrap();
    let object = serialized.as_object_mut().unwrap();
    assert!(object.remove("health").is_some());
    assert!(object.remove("googleSetup").is_some());
    assert!(object.remove("autoRefresh").is_some());
    assert!(object.remove("headline").is_some());
    assert!(object.remove("planDisplay").is_some());
    assert_eq!(serialized, stored);
}

/// The account file stores exactly what `Account` reads back, and none of the values worked out
/// from it.
#[test]
fn the_stored_form_holds_only_the_stored_fields() {
    let fixture: Value = serde_json::from_str(FIXTURE).unwrap();
    let mut stored = merged(&fixture["baseAccount"], &Value::Object(Map::new()));
    stored["lastUsage"] = fixture["baseUsage"].clone();
    let account: Account = serde_json::from_value(stored.clone()).unwrap();
    assert_eq!(serde_json::to_value(account.stored()).unwrap(), stored);
}

const NOW: &str = "2026-09-03T12:00:00Z";

fn now() -> DateTime<Utc> {
    DateTime::parse_from_rfc3339(NOW)
        .unwrap()
        .with_timezone(&Utc)
}

/// The fixture's base account with live usage fetched at `NOW`, changed by `change`.
fn scheduled_account(change: impl FnOnce(&mut Value)) -> Account {
    let fixture: Value = serde_json::from_str(FIXTURE).unwrap();
    let mut account = merged(&fixture["baseAccount"], &Value::Object(Map::new()));
    account["lastUsage"] = fixture["baseUsage"].clone();
    account["lastUsage"]["fetchedAt"] = NOW.into();
    change(&mut account);
    serde_json::from_value(account).unwrap()
}

fn minutes(minutes: i64) -> TimeDelta {
    TimeDelta::minutes(minutes)
}

/// Whether a scheduled refresh at `at` refreshes anything, with no failures recorded.
fn any_due(accounts: &[Account], at: DateTime<Utc>) -> bool {
    !accounts_due_for_refresh(accounts, minutes(15), at, |_| None).is_empty()
}

fn ids(accounts: Vec<&Account>) -> Vec<&str> {
    accounts
        .into_iter()
        .map(|account| account.id.as_str())
        .collect()
}

fn fetched_minutes_after_now(id: &str, offset: i64) -> Account {
    let fetched = (now() + minutes(offset)).to_rfc3339();
    scheduled_account(|account| {
        account["id"] = id.into();
        account["lastUsage"]["fetchedAt"] = fetched.into();
    })
}

#[test]
fn an_account_is_due_once_it_is_a_whole_interval_old() {
    let accounts = [scheduled_account(|_| {})];
    assert!(!any_due(&accounts, now() + minutes(14)));
    assert!(any_due(&accounts, now() + minutes(15)));
    assert!(!any_due(&[], now() + minutes(60)));
}

#[test]
fn an_account_never_fetched_or_with_an_unreadable_time_is_due_at_once() {
    let never = scheduled_account(|account| account["lastUsage"] = Value::Null);
    let unreadable = scheduled_account(|account| account["lastUsage"]["fetchedAt"] = "nope".into());
    assert!(any_due(std::slice::from_ref(&never), now()));
    assert!(any_due(std::slice::from_ref(&unreadable), now()));
    assert_eq!(refresh_due_at(&never, minutes(15), None), None);
    // A failed try counts as the last refresh: it is due one interval after that.
    let failed = Some(now());
    assert_eq!(
        refresh_due_at(&never, minutes(15), failed),
        Some(now() + minutes(15))
    );
    assert_eq!(
        refresh_due_at(&unreadable, minutes(15), failed),
        Some(now() + minutes(15))
    );
}

#[test]
fn a_fresh_account_is_not_refreshed_because_another_is_due() {
    // `old` is due; `fresh` was fetched ten minutes later and is five minutes from due.
    let old = fetched_minutes_after_now("old", 0);
    let fresh = fetched_minutes_after_now("fresh", 10);
    let accounts = [old, fresh];
    assert_eq!(
        ids(accounts_due_for_refresh(
            &accounts,
            minutes(15),
            now() + minutes(15),
            |_| None
        )),
        ["old"]
    );
    // And a fresh account never wakes the schedule on its own.
    assert!(!any_due(&accounts[1..], now() + minutes(15)));
}

#[test]
fn accounts_nearly_due_join_the_wave_of_one_that_is_due() {
    // Ninety seconds apart: inside the two-minute slack, so both refresh together.
    let first = fetched_minutes_after_now("first", 0);
    let second = scheduled_account(|account| {
        account["id"] = "second".into();
        account["lastUsage"]["fetchedAt"] = (now() + TimeDelta::seconds(90)).to_rfc3339().into();
    });
    let accounts = [first, second];
    assert_eq!(
        ids(accounts_due_for_refresh(
            &accounts,
            minutes(15),
            now() + minutes(15),
            |_| None
        )),
        ["first", "second"]
    );
    // Nothing is due a minute early, so the slack alone starts no wave.
    assert!(!any_due(&accounts, now() + minutes(14)));
    assert_eq!(refresh_wave_slack(minutes(15)), minutes(2));
    assert_eq!(refresh_wave_slack(minutes(4)), minutes(1));
}

#[test]
fn a_failed_refresh_waits_a_whole_interval_before_the_schedule_tries_again() {
    // Last fetched long ago, so it is due; it just failed, so it is not due again until
    // an interval after the failure.
    let account = fetched_minutes_after_now("a", -60);
    let failed_at = now();
    let failed = |id: &str| (id == "a").then_some(failed_at);
    let accounts = [account];
    assert!(
        accounts_due_for_refresh(&accounts, minutes(15), now() + minutes(1), failed).is_empty()
    );
    assert_eq!(
        ids(accounts_due_for_refresh(
            &accounts,
            minutes(15),
            now() + minutes(15),
            failed
        )),
        ["a"]
    );
}

#[test]
fn the_schedule_skips_accounts_that_must_sign_in_again_and_google_keys_without_cloud_usage() {
    let signed_out = scheduled_account(|account| {
        account["authRequired"] = true.into();
        account["lastUsage"] = Value::Null;
    });
    let key_only = scheduled_account(|account| {
        account["provider"] = "google_ai_studio".into();
        account["lastUsage"]["source"] = SOURCE_MODELS_ONLY.into();
    });
    let waiting = scheduled_account(|account| {
        account["provider"] = "google_ai_studio".into();
        account["lastUsage"]["source"] = SOURCE_MONITORING_WAITING.into();
    });
    let connected = scheduled_account(|account| {
        account["provider"] = "google_ai_studio".into();
        account["lastUsage"]["source"] = SOURCE_MONITORING.into();
    });
    assert!(!refreshes_on_schedule(&signed_out));
    assert!(!refreshes_on_schedule(&key_only));
    assert!(refreshes_on_schedule(&waiting));
    assert!(refreshes_on_schedule(&connected));
    let an_hour_later = now() + minutes(60);
    assert!(!any_due(
        &[signed_out.clone(), key_only.clone()],
        an_hour_later
    ));
    assert!(any_due(&[signed_out, key_only, connected], an_hour_later));
    // Only the stored sign-in flag counts: usage that says to sign in again is still retried.
    let stale_sign_in =
        scheduled_account(|account| account["lastUsage"]["freshness"] = "auth_required".into());
    assert!(refreshes_on_schedule(&stale_sign_in));
}

#[test]
fn accounts_carry_whether_the_schedule_includes_them() {
    let included = serde_json::to_value(scheduled_account(|_| {})).unwrap();
    let skipped = serde_json::to_value(scheduled_account(|account| {
        account["authRequired"] = true.into()
    }))
    .unwrap();
    assert_eq!(included["autoRefresh"], true);
    assert_eq!(skipped["autoRefresh"], false);
}
