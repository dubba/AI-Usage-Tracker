use super::*;
use crate::providers::google_ai_studio::SOURCE_MODELS_ONLY;

/// `super::refresh_account_with`, never told to stop.
async fn refresh_account_with<Run, RunFuture>(
    app: Arc<AppState>,
    account_id: &str,
    wait: Duration,
    run: Run,
) -> Result<Account, String>
where
    Run: FnOnce(Arc<AppState>, Account, ProviderSecret) -> RunFuture + Send + 'static,
    RunFuture: Future<Output = RefreshOutcome> + Send + 'static,
{
    super::refresh_account_with(app, account_id, wait, StopSignal::default(), run).await
}

/// `super::refresh_accounts_with`, never told to stop.
async fn refresh_accounts_with<Run, RunFuture>(
    app: Arc<AppState>,
    scope: RefreshScope,
    run: Run,
) -> usize
where
    Run: Fn(Arc<AppState>, Account, ProviderSecret) -> RunFuture + Send + Sync + Clone + 'static,
    RunFuture: Future<Output = RefreshOutcome> + Send + 'static,
{
    super::refresh_accounts_with(app, scope, StopSignal::default(), run).await
}

fn account(provider: Provider, source: &str, auth_required: bool) -> Account {
    let now = now_rfc3339();
    Account {
        id: "account".into(),
        label: "Account".into(),
        provider,
        created_at: now.clone(),
        updated_at: now.clone(),
        last_usage: Some(UsageSnapshot {
            fetched_at: now,
            source: source.into(),
            ..UsageSnapshot::for_test()
        }),
        auth_required,
        ..Account::for_test()
    }
}

/// The frontend asks when the window comes back into view; nothing is refreshed until some
/// account is a whole refresh interval old (the rule itself is tested in `usage_core::health`).
#[tokio::test]
async fn refresh_if_due_waits_for_the_refresh_interval() {
    let temp = tempfile::tempdir().unwrap();
    let app = Arc::new(AppState::new(temp.path().to_path_buf()).unwrap());
    let account = account(Provider::Openai, "wham", false);
    let fetched_at =
        chrono::DateTime::parse_from_rfc3339(&account.last_usage.as_ref().unwrap().fetched_at)
            .unwrap()
            .with_timezone(&chrono::Utc);
    app.store.upsert(account).unwrap();
    let interval = chrono::TimeDelta::minutes(app.settings.account_refresh_minutes() as i64);

    assert_eq!(
        refresh_due(
            app.clone(),
            fetched_at + interval - chrono::TimeDelta::seconds(1)
        )
        .await,
        0
    );
    assert!(app.store.get("account").unwrap().last_error.is_none());

    assert_eq!(refresh_due(app.clone(), fetched_at + interval).await, 1);
    // It has no saved sign-in, so the refresh that ran recorded a failure.
    assert!(app.store.get("account").unwrap().last_error.is_some());
    // The failure counts as a try: the schedule waits a whole interval before the next.
    assert_eq!(refresh_due(app.clone(), fetched_at + interval).await, 0);
}

/// Launch, resume and the timer refresh only the accounts that are due: one fetched a minute ago
/// is left alone although another is an hour old.
#[tokio::test]
async fn a_due_refresh_leaves_fresh_accounts_alone() {
    let temp = tempfile::tempdir().unwrap();
    let app = Arc::new(AppState::new(temp.path().to_path_buf()).unwrap());
    let now = chrono::Utc::now();
    for (id, age) in [("old", 60), ("fresh", 1)] {
        let mut account = account(Provider::Openai, "wham", false);
        account.id = id.into();
        account.last_usage.as_mut().unwrap().fetched_at =
            (now - chrono::TimeDelta::minutes(age)).to_rfc3339();
        app.store
            .persist_account(account, &openai_secret())
            .unwrap();
    }
    let refreshed = Arc::new(parking_lot::Mutex::new(Vec::new()));
    let seen = refreshed.clone();
    let count = refresh_accounts_with(
        app.clone(),
        RefreshScope::DueAt(now),
        move |_, account, _| {
            seen.lock().push(account.id.clone());
            async { Err(ProviderError::Transient("offline".into())) }
        },
    )
    .await;
    assert_eq!(count, 1);
    assert_eq!(*refreshed.lock(), ["old"]);
    assert_eq!(accounts_due(&app, now), Vec::<String>::new());
}

/// The phone's background run asks a little ahead (`BACKGROUND_DUE_SLACK`), so an account a few
/// seconds short of due is not left for a whole extra period.
#[tokio::test]
async fn the_background_run_counts_an_account_just_short_of_due() {
    let temp = tempfile::tempdir().unwrap();
    let app = Arc::new(AppState::new(temp.path().to_path_buf()).unwrap());
    let interval = chrono::TimeDelta::minutes(app.settings.account_refresh_minutes() as i64);
    let now = chrono::Utc::now();
    let mut account = account(Provider::Openai, "wham", false);
    account.last_usage.as_mut().unwrap().fetched_at =
        (now - interval + chrono::TimeDelta::minutes(1)).to_rfc3339();
    app.store.upsert(account).unwrap();
    let slack = chrono::TimeDelta::from_std(crate::refresh_loop::BACKGROUND_DUE_SLACK).unwrap();
    assert!(accounts_due(&app, now).is_empty());
    assert_eq!(accounts_due(&app, now + slack), ["account"]);
}

#[test]
fn account_refresh_deadline_and_wait_are_bounded() {
    assert_eq!(ACCOUNT_REFRESH_DEADLINE, Duration::from_secs(45));
    assert!(ACCOUNT_REFRESH_WAIT > ACCOUNT_REFRESH_DEADLINE);
    assert!(ACCOUNT_REFRESH_WAIT <= Duration::from_secs(120));
}

#[tokio::test]
async fn refresh_all_runs_without_panicking_on_empty_or_skipped() {
    let temp = tempfile::tempdir().unwrap();
    let app = Arc::new(AppState::new(temp.path().to_path_buf()).unwrap());

    let mut account1 = account(Provider::Openai, "test", true);
    account1.id = "account1".into();
    let mut account2 = account(Provider::GoogleAiStudio, SOURCE_MODELS_ONLY, false);
    account2.id = "account2".into();
    app.store.upsert(account1).unwrap();
    app.store.upsert(account2).unwrap();

    let list = refresh_all(app.clone()).await;
    assert_eq!(list.len(), 2);
}

#[tokio::test]
async fn refresh_account_aborts_cleanly_if_account_is_missing() {
    let temp = tempfile::tempdir().unwrap();
    let app = Arc::new(AppState::new(temp.path().to_path_buf()).unwrap());

    let result = refresh_account(app.clone(), "nonexistent").await;
    assert!(result.is_err());
    assert_eq!(result.unwrap_err(), "Account not found.");
}

fn openai_secret() -> ProviderSecret {
    ProviderSecret::Openai(crate::model::OAuthSecret {
        access_token: "access".into(),
        refresh_token: "refresh".into(),
        id_token: None,
        expires_at: i64::MAX,
    })
}

fn rotated_openai_secret() -> ProviderSecret {
    ProviderSecret::Openai(crate::model::OAuthSecret {
        access_token: "access-2".into(),
        refresh_token: "refresh-2".into(),
        id_token: None,
        expires_at: i64::MAX,
    })
}

fn usage_with_one_window() -> ProviderUsage {
    ProviderUsage {
        plan: None,
        email: None,
        provider_account_id: None,
        windows: vec![crate::model::UsageWindow {
            id: "session".into(),
            label: "Session".into(),
            used_percent: Some(10.0),
            remaining_percent: Some(90.0),
            resets_at: None,
            window_seconds: None,
            kind: None,
        }],
        credits_usd: None,
        unlimited_credits: false,
        source: "test".into(),
        limit_resets: Vec::new(),
    }
}

fn test_app_with_account(id: &str) -> Arc<AppState> {
    let temp = tempfile::tempdir().unwrap();
    let app = Arc::new(AppState::new(temp.path().to_path_buf()).unwrap());
    // The temp dir must outlive the app for the whole test.
    std::mem::forget(temp);
    let mut openai = account(Provider::Openai, "wham", false);
    openai.id = id.into();
    app.store.persist_account(openai, &openai_secret()).unwrap();
    app
}

async fn wait_for_lock(app: &AppState, id: &str) -> tokio::sync::OwnedMutexGuard<()> {
    tokio::time::timeout(Duration::from_secs(2), app.account_lock(id).lock_owned())
        .await
        .expect("lock is released once the task finishes")
}

#[tokio::test]
async fn a_refresh_the_caller_stops_waiting_for_keeps_its_slot_and_lock_and_saves_once() {
    let id = "usage-timeout-lock";
    let app = test_app_with_account(id);
    let (release, wait) = tokio::sync::oneshot::channel::<()>();
    let calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let counted = calls.clone();

    let result = refresh_account_with(
        app.clone(),
        id,
        Duration::from_millis(50),
        move |_, _, _| async move {
            counted.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            let _ = wait.await;
            Err(ProviderError::Transient("late".into()))
        },
    )
    .await;
    assert_eq!(result.unwrap_err(), STILL_REFRESHING);
    // Nothing was saved yet: the outcome belongs to the task.
    assert!(app.store.get(id).unwrap().last_error.is_none());

    // The provider task still runs with the account lock and its refresh slot.
    assert!(app.account_lock(id).try_lock().is_err());
    assert_eq!(
        app.refresh_permits.available_permits(),
        crate::state::MAX_CONCURRENT_REFRESHES - 1
    );

    // A second caller joins the running refresh instead of starting another.
    let joiner = tokio::spawn({
        let app = app.clone();
        async move {
            refresh_account_with(app, id, Duration::from_secs(5), |_, _, _| async {
                panic!("a joined caller must not call the provider")
            })
            .await
        }
    });
    tokio::time::sleep(Duration::from_millis(20)).await;

    release.send(()).unwrap();
    let joined = joiner.await.unwrap().unwrap();
    assert_eq!(joined.last_error.as_deref(), Some("late"));
    let _guard = wait_for_lock(&app, id).await;
    assert_eq!(
        app.refresh_permits.available_permits(),
        crate::state::MAX_CONCURRENT_REFRESHES
    );
    assert_eq!(
        app.store.get(id).unwrap().last_error.as_deref(),
        Some("late")
    );
    assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 1);
}

#[tokio::test]
async fn a_late_answer_saves_both_the_rotated_secret_and_the_usage() {
    let id = "usage-timeout-rotation";
    let app = test_app_with_account(id);
    let (release, wait) = tokio::sync::oneshot::channel::<()>();

    let result = refresh_account_with(
        app.clone(),
        id,
        Duration::from_millis(50),
        move |_, _, _| async move {
            let _ = wait.await;
            Ok((usage_with_one_window(), rotated_openai_secret()))
        },
    )
    .await;
    assert_eq!(result.unwrap_err(), STILL_REFRESHING);

    // The provider answers after we stopped waiting, having already
    // revoked the old refresh token. Its replacement must still be kept,
    // and so must the usage it returned.
    release.send(()).unwrap();
    let _guard = wait_for_lock(&app, id).await;
    match load_provider_secret(id).unwrap() {
        ProviderSecret::Openai(secret) => assert_eq!(secret.refresh_token, "refresh-2"),
        _ => panic!("unexpected provider secret"),
    }
    let account = app.store.get(id).unwrap();
    assert!(account.last_error.is_none());
    assert_eq!(account.last_usage.unwrap().freshness, UsageFreshness::Live);
}

#[tokio::test]
async fn a_refresh_waiting_for_a_locked_account_holds_no_slot() {
    let busy = "usage-locked-elsewhere";
    let app = test_app_with_account(busy);
    let mut other = account(Provider::Openai, "wham", false);
    other.id = "usage-free".into();
    app.store.persist_account(other, &openai_secret()).unwrap();

    // Something else (a sign-in, say) holds the first account's lock.
    let held = app.account_lock(busy).lock_owned().await;
    let waiting = tokio::spawn({
        let app = app.clone();
        async move {
            refresh_account_with(
                app,
                busy,
                Duration::from_secs(5),
                |_, _, secret| async move { Ok((usage_with_one_window(), secret)) },
            )
            .await
        }
    });
    tokio::time::sleep(Duration::from_millis(30)).await;
    assert_eq!(
        app.refresh_permits.available_permits(),
        crate::state::MAX_CONCURRENT_REFRESHES,
        "no slot is tied up behind the locked account"
    );

    // Every slot is free for the other accounts meanwhile.
    let free = refresh_account_with(
        app.clone(),
        "usage-free",
        Duration::from_secs(5),
        |_, _, secret| async move { Ok((usage_with_one_window(), secret)) },
    )
    .await
    .unwrap();
    assert!(free.last_error.is_none());

    drop(held);
    let refreshed = waiting.await.unwrap().unwrap();
    assert!(refreshed.last_error.is_none());
}

#[tokio::test]
async fn the_provider_runs_inside_the_refresh_deadline() {
    let id = "usage-deadline";
    let app = test_app_with_account(id);
    refresh_account_with(
        app.clone(),
        id,
        Duration::from_secs(5),
        |_, _, secret| async move {
            let deadline = crate::usage::refresh_deadline().expect("a deadline is set");
            assert!(deadline > Instant::now());
            assert!(deadline <= Instant::now() + ACCOUNT_REFRESH_DEADLINE);
            Ok((usage_with_one_window(), secret))
        },
    )
    .await
    .unwrap();
}

#[tokio::test]
async fn refresh_does_not_resurrect_credentials_of_a_removed_account() {
    let id = "usage-removed-during-refresh";
    let app = test_app_with_account(id);
    let remover = app.clone();
    let result = refresh_account_with(
        app.clone(),
        id,
        Duration::from_secs(5),
        move |_, _, _| async move {
            remover.store.remove(id).unwrap();
            Ok((usage_with_one_window(), rotated_openai_secret()))
        },
    )
    .await;
    assert_eq!(result.unwrap_err(), "Account removed during refresh.");
    assert!(load_provider_secret(id).is_err());
}

#[tokio::test]
async fn finished_refresh_releases_the_account_lock() {
    let id = "usage-finished-lock";
    let app = test_app_with_account(id);
    let result = refresh_account_with(app.clone(), id, Duration::from_secs(5), |_, _, _| async {
        Err(ProviderError::Transient("boom".into()))
    })
    .await
    .unwrap();
    assert_eq!(result.last_error.as_deref(), Some("boom"));
    assert!(app.account_lock(id).try_lock().is_ok());
}

#[tokio::test]
async fn panicking_provider_task_is_reported_as_a_transient_failure() {
    let id = "usage-panic-lock";
    let app = test_app_with_account(id);
    let result = refresh_account_with(app.clone(), id, Duration::from_secs(5), |_, _, _| async {
        panic!("provider bug")
    })
    .await
    .unwrap();
    assert_eq!(
        result.last_error.as_deref(),
        Some("Account refresh stopped unexpectedly.")
    );
    assert!(!result.auth_required);
    assert!(app.account_lock(id).try_lock().is_ok());
}

#[tokio::test]
async fn rate_limit_hint_defers_only_automatic_refreshes() {
    let id = "usage-rate-limited";
    let app = test_app_with_account(id);
    refresh_account_with(app.clone(), id, Duration::from_secs(5), |_, _, _| async {
        Err(ProviderError::RateLimited {
            message: "OpenAI rate-limited the usage request.".into(),
            retry_after: Some(Duration::from_secs(1800)),
        })
    })
    .await
    .unwrap();
    assert!(app.refresh_backoff.lock().is_deferred(id, Instant::now()));

    // The scheduled pass leaves the account alone however overdue it is (no network involved).
    let before = app.store.get(id).unwrap().updated_at;
    let far_future = chrono::Utc::now() + chrono::TimeDelta::days(365);
    assert_eq!(refresh_due(app.clone(), far_future).await, 0);
    assert_eq!(app.store.get(id).unwrap().updated_at, before);
}

#[tokio::test]
async fn success_and_auth_failure_clear_backoff() {
    let id = "usage-backoff-clear";
    let app = test_app_with_account(id);
    app.refresh_backoff.lock().record_failure(
        id,
        Some(Duration::from_secs(1800)),
        Instant::now(),
        chrono::Utc::now(),
        0.0,
    );
    let usage = usage_with_one_window();
    refresh_account_with(
        app.clone(),
        id,
        Duration::from_secs(5),
        move |_, _, secret| async move { Ok((usage, secret)) },
    )
    .await
    .unwrap();
    assert!(!app.refresh_backoff.lock().is_deferred(id, Instant::now()));

    app.refresh_backoff.lock().record_failure(
        id,
        Some(Duration::from_secs(1800)),
        Instant::now(),
        chrono::Utc::now(),
        0.0,
    );
    refresh_account_with(app.clone(), id, Duration::from_secs(5), |_, _, _| async {
        Err(ProviderError::Auth)
    })
    .await
    .unwrap();
    assert!(!app.refresh_backoff.lock().is_deferred(id, Instant::now()));
}

#[tokio::test]
async fn refresh_slots_are_capped() {
    let app = test_app_with_account("usage-permits");
    let mut held = Vec::new();
    for _ in 0..crate::state::MAX_CONCURRENT_REFRESHES {
        held.push(app.refresh_permits.clone().acquire_owned().await.unwrap());
    }
    assert!(app.refresh_permits.clone().try_acquire_owned().is_err());
    held.pop();
    assert!(app.refresh_permits.clone().try_acquire_owned().is_ok());
}

#[tokio::test]
async fn concurrent_refresh_all_awaits_in_flight_refreshes_without_duplicate_provider_calls() {
    use std::sync::atomic::{AtomicUsize, Ordering};

    let temp = tempfile::tempdir().unwrap();
    let app = Arc::new(AppState::new(temp.path().to_path_buf()).unwrap());
    std::mem::forget(temp);

    let mut account1 = account(Provider::Openai, "wham", false);
    account1.id = "acc1".into();
    app.store
        .persist_account(account1, &openai_secret())
        .unwrap();

    let mut account2 = account(Provider::Openai, "wham", false);
    account2.id = "acc2".into();
    app.store
        .persist_account(account2, &openai_secret())
        .unwrap();

    let provider_calls = Arc::new(AtomicUsize::new(0));
    let calls_clone = provider_calls.clone();

    let (entered_tx, entered_rx) = tokio::sync::watch::channel(0usize);
    let (release_tx, release_rx) = tokio::sync::watch::channel(false);

    let runner = move |_, _, secret: ProviderSecret| {
        let calls = calls_clone.clone();
        let entered_tx = entered_tx.clone();
        let mut release_rx = release_rx.clone();
        async move {
            calls.fetch_add(1, Ordering::SeqCst);
            entered_tx.send_modify(|c| *c += 1);
            let _ = release_rx.wait_for(|unpause| *unpause).await;
            Ok((usage_with_one_window(), secret))
        }
    };

    let app_auto = app.clone();
    let runner_auto = runner.clone();
    let auto_task = tokio::spawn(async move {
        let far_future = chrono::Utc::now() + chrono::TimeDelta::days(365);
        refresh_accounts_with(app_auto, RefreshScope::DueAt(far_future), runner_auto).await
    });

    let mut entered_waiter = entered_rx.clone();
    let _ = entered_waiter.wait_for(|count| *count == 2).await;
    assert_eq!(provider_calls.load(Ordering::SeqCst), 2);

    let app_manual = app.clone();
    let runner_manual = runner.clone();
    let manual_task = tokio::spawn(async move {
        refresh_accounts_with(app_manual, RefreshScope::Everything, runner_manual).await
    });

    tokio::time::sleep(Duration::from_millis(50)).await;
    let _ = release_tx.send(true);

    let (res_auto, res_manual) = tokio::join!(auto_task, manual_task);
    assert_eq!(res_auto.unwrap(), 2);
    assert_eq!(res_manual.unwrap(), 2);

    assert_eq!(provider_calls.load(Ordering::SeqCst), 2);
}

/// When a phone ends the background run, accounts still waiting for a slot are left alone, and the
/// ones already asking their provider finish and save (a token may just have been rotated).
#[tokio::test]
async fn a_stopped_wave_starts_nothing_more_and_lets_running_refreshes_finish() {
    let temp = tempfile::tempdir().unwrap();
    let app = Arc::new(AppState::new(temp.path().to_path_buf()).unwrap());
    let slots = crate::state::MAX_CONCURRENT_REFRESHES;
    let ids: Vec<String> = (0..slots + 3).map(|n| format!("stop-wave-{n}")).collect();
    for id in &ids {
        let mut account = account(Provider::Openai, "wham", false);
        account.id = id.clone();
        app.store
            .persist_account(account, &openai_secret())
            .unwrap();
    }
    let stop = StopSignal::default();
    let (entered_tx, mut entered) = tokio::sync::watch::channel(0usize);
    let (release, released) = tokio::sync::watch::channel(false);
    let wave = tokio::spawn({
        let (app, stop) = (app.clone(), stop.clone());
        async move {
            let run = move |_, _, _| {
                let (entered, mut released) = (entered_tx.clone(), released.clone());
                async move {
                    entered.send_modify(|count| *count += 1);
                    let _ = released.wait_for(|released| *released).await;
                    Ok((usage_with_one_window(), rotated_openai_secret()))
                }
            };
            super::refresh_accounts_with(app, RefreshScope::Everything, stop, run).await
        }
    });
    let _ = entered.wait_for(|count| *count == slots).await;

    // The person taps Refresh on an account that is still queued in that wave.
    let started: Vec<&String> = ids
        .iter()
        .filter(|id| app.account_lock(id).try_lock().is_err())
        .collect();
    assert_eq!(started.len(), slots);
    let queued = ids.iter().find(|id| !started.contains(id)).unwrap().clone();
    let tapped = tokio::spawn({
        let (app, queued) = (app.clone(), queued.clone());
        async move {
            refresh_account_with(app, &queued, Duration::from_secs(5), |_, _, _| async {
                Ok((usage_with_one_window(), rotated_openai_secret()))
            })
            .await
        }
    });
    tokio::time::sleep(Duration::from_millis(20)).await;

    stop.stop();
    release.send(true).unwrap();
    tokio::time::timeout(Duration::from_secs(5), wave)
        .await
        .expect("the wave ends with the running refreshes")
        .unwrap();
    assert_eq!(*entered.borrow(), slots, "nothing queued was started");

    // Refreshed by the tap, not failed because the wave it had joined was stopped.
    let tapped = tapped.await.unwrap().unwrap();
    assert!(tapped.last_error.is_none());
    let refreshed = |id: &str| {
        app.store.get(id).unwrap().last_usage.unwrap().source == usage_with_one_window().source
    };
    for id in &ids {
        let expected = started.contains(&id) || *id == queued;
        assert_eq!(refreshed(id), expected, "{id}");
        // A refresh that never began is not a failure.
        assert!(app.store.get(id).unwrap().last_error.is_none());
    }
}

#[test]
fn test_sanitize_error_message() {
    assert_eq!(
        sanitize_error_message("OpenAI rate-limited the usage request."),
        "OpenAI rate-limited the usage request."
    );
    assert_eq!(
        sanitize_error_message("Invalid authorization header: Bearer abcdef123456"),
        "A provider error occurred while processing the request."
    );
    assert_eq!(
        sanitize_error_message("Failed with response: {\"error\": \"invalid_client\"}"),
        "A provider error occurred while processing the request."
    );
    assert_eq!(
        sanitize_error_message("   "),
        "An unknown provider error occurred."
    );
    let long_message = "word ".repeat(60);
    let sanitized = sanitize_error_message(&long_message);
    assert_eq!(sanitized.len(), 200);
    assert!(sanitized.ends_with("..."));
}

#[test]
fn sanitize_error_message_keeps_only_plain_prose() {
    // Every message the providers build passes unchanged.
    for message in [
        "OpenAI rate-limited the usage request. Retry after 30 seconds.",
        "Antigravity endpoint /v1internal:retrieveUserQuota returned 503 Service Unavailable.",
        "Anthropic usage request failed: the request timed out.",
        "Google Cloud denied Monitoring access. Confirm the project ID, enable the Cloud Monitoring API.",
        "Select no more than 8 Google models.",
    ] {
        assert_eq!(sanitize_error_message(message), message);
    }
    // Shapes that could carry secrets or raw responses are dropped.
    for message in [
        "request failed for https://api.example.com/usage?key=abc123",
        "Bad key sk-proj-AbCdEfGhIjKlMnOpQrStUvWxYz0123456789",
        "eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjM0NTY3ODkwIn0.dBjftJeZ4CVPmB92K27uhbUJU1p1r",
        "cookie: session=abc; other=def",
        "<html>challenge</html>",
        "user someone@example.com denied",
    ] {
        assert_eq!(
            sanitize_error_message(message),
            "A provider error occurred while processing the request.",
            "{message}"
        );
    }
}

#[test]
fn sanitize_error_message_never_splits_a_multibyte_character() {
    // 3-byte characters: byte 197 is inside one, which used to panic.
    let long_message = "界 ".repeat(150);
    let sanitized = sanitize_error_message(&long_message);
    assert_eq!(sanitized.chars().count(), 200);
    assert!(sanitized.ends_with("..."));

    // Exactly at the limit is returned untouched, multi-byte or not.
    let at_limit = "界 ".repeat(100).trim().to_string();
    assert_eq!(sanitize_error_message(&at_limit), at_limit);
}

fn usage_with_weekly_window(used: f64) -> ProviderUsage {
    let mut usage = usage_with_one_window();
    usage.windows = vec![crate::model::UsageWindow {
        id: "weekly".into(),
        label: "Weekly".into(),
        used_percent: Some(used),
        remaining_percent: Some(100.0 - used),
        resets_at: Some((chrono::Utc::now() + chrono::Duration::days(3)).to_rfc3339()),
        window_seconds: Some(crate::model::WEEKLY_WINDOW_SECONDS),
        kind: None,
    }];
    usage
}

fn history_of(app: &AppState, account_id: &str) -> Vec<crate::history::Reading> {
    let key = crate::history::tracker_key(account_id, "weekly");
    app.history
        .readings(std::slice::from_ref(&key), 0)
        .remove(&key)
        .unwrap_or_default()
}

fn app_with_bare_account(id: &str, data_dir: &std::path::Path) -> Arc<AppState> {
    let app = Arc::new(AppState::new(data_dir.to_path_buf()).unwrap());
    let mut openai = account(Provider::Openai, "wham", false);
    openai.id = id.into();
    app.store.upsert(openai).unwrap();
    app
}

#[test]
fn a_live_refresh_records_the_weekly_reading_and_a_failed_one_does_not() {
    let temp = tempfile::tempdir().unwrap();
    let id = "usage-history-live";
    let app = app_with_bare_account(id, temp.path());

    let saved = save_success(&app, id, usage_with_weekly_window(12.5)).unwrap();
    assert_eq!(
        saved.last_usage.as_ref().unwrap().windows[0].used_percent,
        Some(12.5)
    );
    let readings = history_of(&app, id);
    assert_eq!(readings.len(), 1);
    assert_eq!(readings[0].u, 12.5);
    assert!(readings[0].r.is_some());

    // The stale snapshot a failed refresh leaves behind is not a new observation.
    save_failure(
        &app,
        id,
        ProviderError::Transient("The provider is down.".into()),
    )
    .unwrap();
    save_failure(&app, id, ProviderError::Auth).unwrap();
    assert_eq!(history_of(&app, id).len(), 1);
}

#[test]
fn a_refresh_without_a_weekly_window_records_nothing() {
    let temp = tempfile::tempdir().unwrap();
    let id = "usage-history-none";
    let app = app_with_bare_account(id, temp.path());
    save_success(&app, id, usage_with_one_window()).unwrap();
    assert!(history_of(&app, id).is_empty());
    assert_eq!(
        std::fs::read_dir(temp.path().join("activity-history"))
            .unwrap()
            .count(),
        0
    );
}

#[test]
fn a_history_folder_that_cannot_be_written_never_fails_the_refresh() {
    let temp = tempfile::tempdir().unwrap();
    // A file where the folder belongs: loading must survive it and every write must fail.
    std::fs::write(temp.path().join("activity-history"), "in the way").unwrap();
    let id = "usage-history-blocked";
    let app = app_with_bare_account(id, temp.path());

    let saved = save_success(&app, id, usage_with_weekly_window(30.0)).unwrap();

    let usage = saved.last_usage.as_ref().unwrap();
    assert_eq!(usage.freshness, UsageFreshness::Live);
    assert_eq!(usage.windows[0].used_percent, Some(30.0));
    assert!(saved.last_error.is_none() && !saved.auth_required);
    assert!(!app.refresh_backoff.lock().is_deferred(id, Instant::now()));
}

#[test]
fn too_many_usage_windows_leave_the_previous_snapshot() {
    let temp = tempfile::tempdir().unwrap();
    let id = "usage-window-cap";
    let app = app_with_bare_account(id, temp.path());
    save_success(&app, id, usage_with_one_window()).unwrap();

    let mut huge = usage_with_one_window();
    huge.windows[0].used_percent = Some(99.0);
    huge.windows = vec![huge.windows[0].clone(); MAX_REFRESH_USAGE_WINDOWS + 1];
    let saved = save_success(&app, id, huge).unwrap();

    let usage = saved.last_usage.as_ref().unwrap();
    assert_eq!(usage.windows.len(), 1);
    assert_eq!(usage.windows[0].used_percent, Some(10.0));
    assert_eq!(usage.freshness, UsageFreshness::Stale);
    assert_eq!(
        saved.last_error.as_deref(),
        Some(
            "The provider returned more usage windows than this app can store. Cached usage is being kept."
        )
    );
}

#[tokio::test]
async fn an_oversized_usage_body_leaves_the_previous_snapshot() {
    let id = "usage-body-cap";
    let app = test_app_with_account(id);
    app.store
        .mutate(id, |account| {
            let usage = account.last_usage.as_mut().unwrap();
            usage.windows = usage_with_one_window().windows;
            usage.freshness = UsageFreshness::Live;
        })
        .unwrap();

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/usage", listener.local_addr().unwrap());
    let declared = crate::providers::MAX_PROVIDER_BODY_BYTES as u64 + 1;
    tokio::spawn(async move {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let (mut socket, _) = listener.accept().await.unwrap();
        let mut buf = [0u8; 2048];
        let mut received = 0usize;
        loop {
            let n = socket.read(&mut buf[received..]).await.unwrap();
            if n == 0 {
                return;
            }
            received += n;
            if buf[..received]
                .windows(4)
                .any(|window| window == b"\r\n\r\n")
            {
                break;
            }
        }
        let header =
            format!("HTTP/1.1 200 OK\r\nContent-Length: {declared}\r\nConnection: close\r\n\r\n");
        let _ = socket.write_all(header.as_bytes()).await;
    });

    let saved = refresh_account_with(
        app,
        id,
        Duration::from_secs(5),
        move |app, _, _| async move {
            let response = app.client.get(url).send().await.unwrap();
            match crate::providers::read_capped_bytes(
                response,
                crate::providers::MAX_PROVIDER_BODY_BYTES,
            )
            .await
            {
                Err(crate::providers::CappedBodyError::TooLarge) => {
                    Err(crate::providers::body_too_large("OpenAI"))
                }
                other => panic!("expected the body cap, got {other:?}"),
            }
        },
    )
    .await
    .unwrap();

    let usage = saved.last_usage.as_ref().unwrap();
    assert_eq!(usage.windows.len(), 1);
    assert_eq!(usage.windows[0].used_percent, Some(10.0));
    assert_eq!(usage.freshness, UsageFreshness::Stale);
    assert_eq!(
        saved.last_error.as_deref(),
        Some("OpenAI returned a response that is too large. Cached usage is being kept.")
    );
    assert!(!saved.auth_required);
}

#[tokio::test]
async fn use_limit_reset_rejects_ids_before_any_request() {
    let app = test_app_with_account("acct-reset-ids");
    let oversized = "a".repeat(129);
    for grant_id in ["", "bad id", oversized.as_str(), "grant/1"] {
        let error = use_limit_reset(app.clone(), "acct-reset-ids", grant_id)
            .await
            .unwrap_err();
        assert_eq!(error, "That limit reset is no longer available.");
        assert!(!error.contains(&oversized));
    }
    let missing = use_limit_reset(app.clone(), "../accounts", "grant-1")
        .await
        .unwrap_err();
    assert_eq!(missing, "Account not found.");
    let unknown = use_limit_reset(app, "missing-account", "grant-1")
        .await
        .unwrap_err();
    assert_eq!(unknown, "Account not found.");
}

#[tokio::test]
async fn use_limit_reset_rejects_a_grant_that_is_not_saved() {
    let app = test_app_with_account("acct-reset-unknown-grant");
    let error = use_limit_reset(app, "acct-reset-unknown-grant", "grant-1")
        .await
        .unwrap_err();
    assert_eq!(error, "That limit reset is no longer available.");
}

#[tokio::test]
async fn use_limit_reset_refuses_a_display_only_grant_before_loading_credentials() {
    let app = test_app_with_account("acct-display-only");
    app.store
        .mutate("acct-display-only", |account| {
            account.last_usage.as_mut().unwrap().limit_resets = vec![crate::model::LimitReset {
                id: "shown-1".into(),
                label: "Limit reset".into(),
                detail: "Clears the 7-day limit".into(),
                expires_at: None,
                usable: false,
                clears: Vec::new(),
                remaining: 1,
            }];
        })
        .unwrap();
    let error = use_limit_reset(app, "acct-display-only", "shown-1")
        .await
        .unwrap_err();
    assert_eq!(error, "Use that limit reset on grok.com.");
    assert!(!error.contains("shown-1"));
}

#[test]
fn a_second_use_is_refused_while_the_first_grant_is_in_flight() {
    let first = InFlightGrant::try_begin("acct-flight", "grant-flight").unwrap();
    let second = InFlightGrant::try_begin("acct-flight", "grant-flight");
    assert_eq!(
        second.unwrap_err(),
        "That limit reset is already being used."
    );
    drop(first);
    let again = InFlightGrant::try_begin("acct-flight", "grant-flight").unwrap();
    drop(again);
}

// L-78: provider free text that repeats a credential must never be stored.

const ECHO_ACCESS: &str =
    "eyJhbGciOiJSUzI1NiJ9.eyJzdWIiOiJsLTc4LWVjaG8tYWNjZXNzIn0.bC03OC1hY2Nlc3Mtc2lnbmF0dXJl";
const ECHO_REFRESH: &str = "rt_l78-echo-refresh-token-0123456789abcdefghij";
const ECHO_ROTATED_ACCESS: &str =
    "eyJhbGciOiJSUzI1NiJ9.eyJzdWIiOiJsLTc4LXJvdGF0ZWQifQ.bC03OC1yb3RhdGVkLXNpZ25hdHVyZQ";

fn echo_secret(provider: &Provider, access: &str, refresh: &str) -> ProviderSecret {
    let oauth = crate::model::OAuthSecret {
        access_token: access.into(),
        refresh_token: refresh.into(),
        id_token: None,
        expires_at: i64::MAX,
    };
    match provider {
        Provider::Openai => ProviderSecret::Openai(oauth),
        Provider::Anthropic => ProviderSecret::Anthropic(oauth),
        Provider::Antigravity => ProviderSecret::Antigravity(oauth),
        other => panic!("no OAuth secret for {other:?}"),
    }
}

/// An account with a live snapshot, saved with a full-length credential.
fn echo_app(id: &str, provider: Provider) -> (Arc<AppState>, std::path::PathBuf) {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path().to_path_buf();
    let app = Arc::new(AppState::new(dir.clone()).unwrap());
    std::mem::forget(temp);
    let mut saved = account(provider.clone(), "previous-source", false);
    saved.id = id.into();
    saved.plan = Some("Pro".into());
    saved.email = Some("person@example.com".into());
    saved.last_usage.as_mut().unwrap().windows = usage_with_one_window().windows;
    app.store
        .persist_account(saved, &echo_secret(&provider, ECHO_ACCESS, ECHO_REFRESH))
        .unwrap();
    (app, dir)
}

fn assert_marker_nowhere(app: &AppState, dir: &std::path::Path, account: &Account, marker: &str) {
    let fragment = &marker[10..30];
    let ipc = serde_json::to_string(account).unwrap();
    assert!(
        !ipc.contains(fragment),
        "credential reached the IPC account"
    );
    let file = std::fs::read_to_string(dir.join("accounts.json")).unwrap();
    assert!(!file.contains(fragment), "credential reached accounts.json");
    let listed = serde_json::to_string(&app.store.list()).unwrap();
    assert!(
        !listed.contains(fragment),
        "credential reached the account list"
    );
}

fn assert_kept_stale(account: &Account) {
    assert_eq!(account.last_error.as_deref(), Some(USAGE_ECHO_MESSAGE));
    assert!(!account.auth_required);
    assert_eq!(account.plan.as_deref(), Some("Pro"));
    assert_eq!(account.email.as_deref(), Some("person@example.com"));
    let usage = account.last_usage.as_ref().unwrap();
    assert_eq!(usage.freshness, UsageFreshness::Stale);
    assert_eq!(usage.source, "previous-source");
    assert_eq!(usage.windows.len(), 1);
}

#[tokio::test]
async fn provider_text_echoing_a_credential_is_refused_for_each_oauth_provider() {
    type Echo = fn(&mut ProviderUsage, String);
    let fields: [(&str, Echo); 3] = [
        ("plan", |usage, text| usage.plan = Some(text)),
        ("email", |usage, text| usage.email = Some(text)),
        ("account id", |usage, text| {
            usage.provider_account_id = Some(text)
        }),
    ];
    for provider in [Provider::Openai, Provider::Anthropic, Provider::Antigravity] {
        for (field, echo) in fields {
            for marker in [ECHO_ACCESS, ECHO_REFRESH] {
                let id = "usage-secret-echo";
                let (app, dir) = echo_app(id, provider.clone());
                let mut usage = usage_with_one_window();
                // Part of the token inside ordinary text, as a provider bug would echo it.
                echo(&mut usage, format!("plan {} x", &marker[5..40]));
                let secret = echo_secret(&provider, ECHO_ACCESS, ECHO_REFRESH);
                let result = refresh_account_with(
                    app.clone(),
                    id,
                    Duration::from_secs(5),
                    move |_, _, _| async move { Ok((usage, secret)) },
                )
                .await
                .unwrap_or_else(|_| panic!("{provider:?} {field}: refresh failed"));
                assert_kept_stale(&result);
                assert_marker_nowhere(&app, &dir, &result, marker);
            }
        }
    }
}

#[tokio::test]
async fn an_echo_of_the_rotated_token_is_refused_and_the_rotation_is_still_saved() {
    let id = "usage-secret-echo-rotated";
    let (app, dir) = echo_app(id, Provider::Openai);
    let mut usage = usage_with_one_window();
    usage.email = Some(format!("{ECHO_ROTATED_ACCESS}@example.com"));
    let rotated = echo_secret(
        &Provider::Openai,
        ECHO_ROTATED_ACCESS,
        "rt_rotated-refresh-token-0123456789",
    );
    let result = refresh_account_with(
        app.clone(),
        id,
        Duration::from_secs(5),
        move |_, _, _| async move { Ok((usage, rotated)) },
    )
    .await
    .unwrap();
    assert_kept_stale(&result);
    assert_marker_nowhere(&app, &dir, &result, ECHO_ROTATED_ACCESS);
    match load_provider_secret(id).unwrap() {
        ProviderSecret::Openai(secret) => {
            assert_eq!(secret.access_token, ECHO_ROTATED_ACCESS)
        }
        _ => panic!("unexpected provider secret"),
    }
}

#[tokio::test]
async fn ordinary_provider_text_is_still_saved_with_full_length_credentials() {
    let id = "usage-secret-echo-clean";
    let (app, _dir) = echo_app(id, Provider::Anthropic);
    let mut usage = usage_with_one_window();
    usage.plan = Some("Max".into());
    usage.email = Some("someone.else@example.com".into());
    let secret = echo_secret(&Provider::Anthropic, ECHO_ACCESS, ECHO_REFRESH);
    let result = refresh_account_with(
        app.clone(),
        id,
        Duration::from_secs(5),
        move |_, _, _| async move { Ok((usage, secret)) },
    )
    .await
    .unwrap();
    assert_eq!(result.last_error, None);
    assert_eq!(result.plan.as_deref(), Some("Max"));
    assert_eq!(
        result.last_usage.as_ref().unwrap().freshness,
        UsageFreshness::Live
    );
}

/// Refreshing ids that name no account leaves no lock entries behind (L-111).
#[tokio::test]
async fn refreshing_unknown_account_ids_leaves_no_lock_entries() {
    let app = test_app_with_account("usage-l111-known");
    let before = app.account_lock_count();
    for index in 0..50 {
        let error = refresh_account_with(
            app.clone(),
            &format!("usage-l111-missing-{index}"),
            Duration::from_secs(5),
            // Reaching the provider would end in Ok with this error saved.
            |_, _, _| async { Err(ProviderError::Transient("reached the provider".into())) },
        )
        .await
        .unwrap_err();
        assert_eq!(error, "Account not found.");
    }
    assert_eq!(app.account_lock_count(), before);
}

/// An account removed while its refresh waited for the lock has its lock
/// entry dropped once that refresh gives up (L-111).
#[tokio::test]
async fn a_refresh_that_finds_its_account_removed_drops_the_lock_entry() {
    let id = "usage-l111-removed";
    let app = test_app_with_account(id);
    let lock = app.account_lock(id);
    let guard = lock.clone().lock_owned().await;
    let refresh = tokio::spawn({
        let app = app.clone();
        async move {
            refresh_account_with(app, id, Duration::from_secs(5), |_, _, _| async {
                Err(ProviderError::Transient("reached the provider".into()))
            })
            .await
        }
    });
    tokio::time::sleep(Duration::from_millis(50)).await;
    app.store.remove(id).unwrap();
    drop(guard);
    drop(lock);
    assert_eq!(refresh.await.unwrap().unwrap_err(), "Account not found.");
    assert_eq!(app.account_lock_count(), 0);
}

/// A provider reply is bounded before it is stored, like a pairing peer's (SEC-10): long or
/// control-laden text is cut and cleaned, and a number that is not finite is dropped.
#[tokio::test]
async fn a_refresh_result_is_bounded_before_it_is_stored() {
    let id = "usage-bounded-result";
    let app = test_app_with_account(id);
    let mut usage = usage_with_one_window();
    usage.plan = Some(format!("Pro\n\u{1b}[2J{}", "p".repeat(5000)));
    usage.email = Some(format!("{}@example.com", "e".repeat(5000)));
    usage.provider_account_id = Some(" \u{0} ".into());
    usage.source = "s".repeat(5000);
    usage.credits_usd = Some(f64::NAN);
    usage.windows[0].label = format!("Session\r\n{}", "l".repeat(5000));
    let saved = refresh_account_with(
        app.clone(),
        id,
        Duration::from_secs(5),
        move |_, _, secret| async move { Ok((usage, secret)) },
    )
    .await
    .unwrap();
    let stored = app.store.get(id).unwrap();
    for account in [&saved, &stored] {
        let plan = account.plan.as_deref().unwrap();
        assert!(!plan.chars().any(char::is_control));
        assert!(plan.chars().count() <= limits::MAX_IDENTITY_CHARS);
        assert!(account.email.as_deref().unwrap().chars().count() <= limits::MAX_EMAIL_CHARS);
        let usage = account.last_usage.as_ref().unwrap();
        assert!(usage.source.chars().count() <= limits::MAX_IDENTITY_CHARS);
        assert_eq!(usage.credits_usd, None);
        let label = &usage.windows[0].label;
        assert!(!label.chars().any(char::is_control));
        assert!(label.chars().count() <= limits::MAX_WINDOW_TEXT_CHARS);
    }
    // An id left empty by the cleaning does not replace the stored one.
    assert_eq!(stored.provider_account_id, saved.provider_account_id);
}
