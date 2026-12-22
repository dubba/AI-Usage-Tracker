use crate::{
    health, limits,
    model::{now_rfc3339, Account, Provider, ProviderSecret, UsageFreshness, UsageSnapshot},
    providers::{self, ProviderError, ProviderUsage},
    secret_echo::{SecretEcho, USAGE_ECHO_MESSAGE},
    state::AppState,
    store::{load_provider_secret, save_provider_secret},
};
use chrono::{DateTime, TimeDelta, Utc};
use std::{
    future::Future,
    sync::Arc,
    time::{Duration, Instant},
};
use tauri::Emitter;
use tauri_plugin_notification::NotificationExt;
use zeroize::Zeroizing;

/// How long a refresh may keep starting new requests (see `deadline`).
const ACCOUNT_REFRESH_DEADLINE: Duration = Duration::from_secs(45);

/// How long a caller waits for a refresh once it has started (taken its account lock and a
/// refresh slot). A refresh still running then keeps its slot and lock, saves its result when it
/// finishes, which the page is told of; the caller gets a "still refreshing" error. Longer than
/// the deadline, so only a refresh stuck inside a single request gets here.
const ACCOUNT_REFRESH_WAIT: Duration = Duration::from_secs(90);

/// What the caller hears when it stops waiting for a refresh that is still running.
pub(crate) const STILL_REFRESHING: &str =
    "This account is taking longer than usual to refresh. Its usage will appear when it finishes.";

/// What someone waiting for a refresh hears when the phone's background run ended before its turn.
/// Not saved on the account: nothing was asked of the provider.
const REFRESH_STOPPED: &str = "The refresh was stopped before it began. Try again.";

/// Most windows one refresh may store. Google AI Studio can return four quota
/// windows for each of 200 selected models. A longer list is not stored: the
/// refresh fails and the previous snapshot stays. Pairing import still keeps
/// only `MAX_USAGE_WINDOWS` (32).
pub(crate) const MAX_REFRESH_USAGE_WINDOWS: usize = 1024;

/// A full Google model selection, at one window per quota kind, fits in one refresh.
const _: () = assert!(
    MAX_REFRESH_USAGE_WINDOWS
        >= crate::providers::google_ai_studio::MAX_SELECTED_MODELS
            * crate::providers::google_ai_studio::MAX_QUOTA_WINDOWS_PER_MODEL
);

pub async fn refresh_account(app: Arc<AppState>, account_id: &str) -> Result<Account, String> {
    refresh_account_with(
        app,
        account_id,
        ACCOUNT_REFRESH_WAIT,
        StopSignal::default(),
        |app, account, secret| async move { providers::refresh(app, &account, secret).await },
    )
    .await
}

type RefreshOutcome = Result<(ProviderUsage, ProviderSecret), ProviderError>;

async fn wait_for_in_flight(
    app: &AppState,
    account_id: &str,
    mut rx: crate::state::InFlightRefreshReceiver,
) -> Result<Account, String> {
    match rx.wait_for(|val| val.is_some()).await {
        Ok(borrow) => borrow.as_ref().cloned().unwrap_or_else(|| {
            app.store
                .get(account_id)
                .ok_or_else(|| "Account not found.".to_string())
        }),
        Err(_) => app
            .store
            .get(account_id)
            .ok_or_else(|| "Account refresh stopped unexpectedly.".to_string()),
    }
}

/// `refresh_account` with the provider call and the caller's wait injectable for tests.
///
/// The whole refresh runs on its own task, which owns everything it needs until the provider
/// has really finished: the account lock, one of the refresh slots, the in-flight entry other
/// callers join, and saving the outcome. The caller only waits for it, up to `wait` once it has
/// started. A caller that stops waiting leaves nothing half done: the task keeps its slot (so
/// at most `MAX_CONCURRENT_REFRESHES` refreshes really run) and its lock (so a removal, re-login
/// or second refresh cannot interleave), saves the late result exactly once, and tells the page.
///
/// The task is never aborted: dropping the provider call mid-request could lose a refresh token
/// the provider has just rotated. It is bounded by a deadline the providers check between
/// requests (`deadline`) and by each request's own timeout. `stop` ends a refresh that is still
/// waiting for its turn, and has a running one start no further request.
async fn refresh_account_with<Run, RunFuture>(
    app: Arc<AppState>,
    account_id: &str,
    wait: Duration,
    stop: StopSignal,
    run: Run,
) -> Result<Account, String>
where
    Run: FnOnce(Arc<AppState>, Account, ProviderSecret) -> RunFuture + Send + 'static,
    RunFuture: Future<Output = RefreshOutcome> + Send + 'static,
{
    // An id that names no account gets no refresh or lock state at all: each
    // unknown id would otherwise leave a lock entry behind for good (L-111).
    if app.store.get(account_id).is_none() {
        return Err("Account not found.".into());
    }
    let in_flight_guard = loop {
        match app.join_or_lead_refresh(account_id) {
            crate::state::InFlightRefresh::Joined(rx) => {
                let joined = wait_for_in_flight(&app, account_id, rx).await;
                let was_stopped = joined.as_ref().is_err_and(|error| error == REFRESH_STOPPED);
                if was_stopped && !stop.is_stopped() {
                    // The background run it waited behind has ended; refresh it here instead.
                    continue;
                }
                return joined;
            }
            crate::state::InFlightRefresh::Leader(guard) => break guard,
        }
    };

    let (started_tx, started_rx) = tokio::sync::oneshot::channel();
    let task = tokio::spawn(run_refresh(
        app.clone(),
        account_id.to_string(),
        in_flight_guard,
        started_tx,
        stop,
        run,
    ));
    // Waiting for the lock and a slot is not part of `wait`: a wave of many accounts queues for
    // the slots. (A task that ends before starting drops the sender, which also ends this.)
    let _ = started_rx.await;

    match tokio::time::timeout(wait, task).await {
        Ok(Ok(outcome)) => outcome,
        Ok(Err(_join_error)) => {
            // The task panicked; its in-flight entry already told any joined caller, and its
            // lock was released as it unwound.
            if app.store.get(account_id).is_none() {
                return Err("Account removed during refresh.".into());
            }
            save_failure(
                &app,
                account_id,
                ProviderError::Transient("Account refresh stopped unexpectedly.".into()),
            )
        }
        // The page hears of the result when it is saved, like any other change (`page_events`).
        Err(_elapsed) => Err(STILL_REFRESHING.into()),
    }
}

/// Takes the account lock and a refresh slot without holding either while waiting for the other:
/// a slot is never tied up behind an account that something else has locked (a sign-in, another
/// refresh), and a queued wave does not lock every account while it waits for a slot.
async fn lock_and_slot(
    app: &AppState,
    account_id: &str,
) -> Result<
    (
        tokio::sync::OwnedMutexGuard<()>,
        tokio::sync::OwnedSemaphorePermit,
    ),
    String,
> {
    let lock = app.account_lock(account_id);
    loop {
        let permit = app
            .refresh_permits
            .clone()
            .acquire_owned()
            .await
            .map_err(|_| "Refresh permit queue closed.".to_string())?;
        if let Ok(guard) = lock.clone().try_lock_owned() {
            return Ok((guard, permit));
        }
        drop(permit);
        let guard = lock.clone().lock_owned().await;
        if let Ok(permit) = app.refresh_permits.clone().try_acquire_owned() {
            return Ok((guard, permit));
        }
        drop(guard);
    }
}

async fn run_refresh<Run, RunFuture>(
    app: Arc<AppState>,
    account_id: String,
    in_flight_guard: crate::state::InFlightRefreshGuard,
    started: tokio::sync::oneshot::Sender<()>,
    stop: StopSignal,
    run: Run,
) -> Result<Account, String>
where
    Run: FnOnce(Arc<AppState>, Account, ProviderSecret) -> RunFuture + Send + 'static,
    RunFuture: Future<Output = RefreshOutcome> + Send + 'static,
{
    let turn = tokio::select! {
        biased;
        () = stop.stopped() => Err(REFRESH_STOPPED.to_string()),
        held = lock_and_slot(&app, &account_id) => held,
    };
    let (guard, _permit) = match turn {
        Ok(held) => held,
        Err(error) => {
            in_flight_guard.finish(Err(error.clone()));
            return Err(error);
        }
    };
    let _ = started.send(());
    let outcome = refresh_holding_lock(&app, &account_id, stop, run).await;
    if outcome.is_err() && app.store.get(&account_id).is_none() {
        // Removed while this refresh waited or ran. The removal could not drop the lock entry
        // while this refresh held it, so drop it here.
        drop(guard);
        app.forget_account_lock(&account_id);
    } else {
        drop(guard);
    }
    in_flight_guard.finish(outcome.clone());
    outcome
}

/// Loads the account and its secret, runs the provider under the refresh deadline, and saves
/// the outcome. Runs with the account lock and a refresh slot held.
async fn refresh_holding_lock<Run, RunFuture>(
    app: &Arc<AppState>,
    account_id: &str,
    stop: StopSignal,
    run: Run,
) -> Result<Account, String>
where
    Run: FnOnce(Arc<AppState>, Account, ProviderSecret) -> RunFuture + Send + 'static,
    RunFuture: Future<Output = RefreshOutcome> + Send + 'static,
{
    let Some(mut account) = app.store.get(account_id) else {
        return Err("Account not found.".into());
    };
    let secret = match load_provider_secret(account_id) {
        Ok(secret) if secret.provider() == account.provider => secret,
        Ok(secret)
            if secret.provider() == Provider::GoogleAiStudio
                && account.provider == Provider::Antigravity
                && account
                    .provider_account_id
                    .as_deref()
                    .is_some_and(|value| value.starts_with("google-ai-studio:")) =>
        {
            account = app
                .store
                .mutate(account_id, |account| {
                    account.provider = Provider::GoogleAiStudio;
                    account.plan = Some("Google AI Studio".into());
                })
                .map_err(|error| error.to_string())?;
            secret
        }
        Ok(_) => return save_failure(app, account_id, ProviderError::Auth),
        Err(_) => {
            return save_credential_failure(
                app,
                account_id,
                "Unable to load provider credentials.".into(),
            )
        }
    };

    // A rotated secret is saved as soon as the provider hands it back, before anything else:
    // the next refresh must present the token the provider now expects.
    //
    // Before anything the provider said is kept, its free text is compared with the
    // credentials sent and received (L-78). An echo is refused as a transient failure, so the
    // last good snapshot stays, marked stale; the rotated secret is still saved, since the
    // provider already issued it.
    let sent_secret = Zeroizing::new(secret.clone());
    let deadline = Instant::now() + ACCOUNT_REFRESH_DEADLINE;
    let provider = run(app.clone(), account, secret);
    let result = deadline::with_refresh_deadline(deadline, stop, provider).await;
    let result = match result {
        Ok((usage, refreshed_secret)) => {
            let usage = reject_secret_echo(usage, &sent_secret, &refreshed_secret);
            // A removed account must not get its credential written back.
            if app.store.get(account_id).is_some() {
                save_provider_secret(account_id, &refreshed_secret)
                    .map(|()| usage)
                    .map_err(|_| "Unable to save refreshed credentials.".to_string())
            } else {
                Ok(usage)
            }
        }
        Err(error) => Ok(Err(error)),
    };

    if app.store.get(account_id).is_none() {
        return Err("Account removed during refresh.".into());
    }
    match result {
        Ok(Ok(usage)) => save_success(app, account_id, usage),
        Ok(Err(error)) => save_failure(app, account_id, error),
        Err(save_error) => Err(save_error),
    }
}

/// The provider's answer, or a transient failure when any of its free text
/// contains part of a credential. Neither the text nor the credential is
/// logged.
fn reject_secret_echo(
    usage: ProviderUsage,
    sent: &ProviderSecret,
    refreshed: &ProviderSecret,
) -> Result<ProviderUsage, ProviderError> {
    if SecretEcho::new(&[sent, refreshed]).usage_echoes(&usage) {
        crate::diagnostics::warn(
            "A provider answer repeated part of a credential in its account details; the refresh was not saved.",
        );
        return Err(ProviderError::Transient(USAGE_ECHO_MESSAGE.into()));
    }
    Ok(usage)
}

/// Which accounts a refresh pass takes. Neither takes an account the schedule leaves out
/// (`health::refreshes_on_schedule`).
#[derive(Clone, Copy, Debug)]
pub(crate) enum RefreshScope {
    /// Every account, failure backoff ignored: the person asked ("Refresh all").
    Everything,
    /// The accounts due at this time (`health::accounts_due_for_refresh`) that are not backing off
    /// after repeated failures or a provider `Retry-After`: launch, resume, the timer, the phone's
    /// background run.
    DueAt(DateTime<Utc>),
}

/// Refreshes every eligible account now (the "Refresh all" button). Ignores
/// failure backoff: the user asked for it.
pub async fn refresh_all(app: Arc<AppState>) -> Vec<Account> {
    refresh_accounts(app.clone(), RefreshScope::Everything, StopSignal::default()).await;
    app.store.list()
}

/// Refreshes the accounts due at `at` that are not backing off. Returns how many it refreshed.
pub async fn refresh_due(app: Arc<AppState>, at: DateTime<Utc>) -> usize {
    refresh_accounts(app, RefreshScope::DueAt(at), StopSignal::default()).await
}

/// `refresh_due` for a phone's background run, which `stop` can end early: accounts still waiting
/// for their turn are left for the next run, and this returns once the running ones have finished.
#[cfg(any(target_os = "android", target_os = "ios"))]
pub(crate) async fn refresh_due_until(
    app: Arc<AppState>,
    at: DateTime<Utc>,
    stop: StopSignal,
) -> usize {
    refresh_accounts(app, RefreshScope::DueAt(at), stop).await
}

/// The ids of the accounts [`refresh_due`] would refresh at `at`.
#[cfg(any(target_os = "android", target_os = "ios", test))]
pub(crate) fn accounts_due(app: &AppState, at: DateTime<Utc>) -> Vec<String> {
    select_accounts(app, &app.store.list(), RefreshScope::DueAt(at))
        .into_iter()
        .map(|account| account.id.clone())
        .collect()
}

/// The refresh interval in Settings.
fn refresh_interval(app: &AppState) -> TimeDelta {
    let minutes = i64::try_from(app.settings.account_refresh_minutes()).unwrap_or(i64::MAX);
    TimeDelta::try_minutes(minutes).unwrap_or(TimeDelta::MAX)
}

fn select_accounts<'a>(
    app: &AppState,
    accounts: &'a [Account],
    scope: RefreshScope,
) -> Vec<&'a Account> {
    match scope {
        RefreshScope::Everything => accounts
            .iter()
            .filter(|account| health::refreshes_on_schedule(account))
            .collect(),
        RefreshScope::DueAt(at) => {
            let interval = refresh_interval(app);
            let now = Instant::now();
            let backoff = app.refresh_backoff.lock();
            // A deferred account is left out before the wave is chosen, so it cannot pull
            // nearly-due accounts forward with it.
            let not_deferred = accounts
                .iter()
                .filter(|account| !backoff.is_deferred(&account.id, now));
            health::accounts_due_for_refresh(not_deferred, interval, at, |id| {
                backoff.last_failed_at(id)
            })
        }
    }
}

async fn refresh_accounts(app: Arc<AppState>, scope: RefreshScope, stop: StopSignal) -> usize {
    refresh_accounts_with(app, scope, stop, |app, account, secret| async move {
        providers::refresh(app, &account, secret).await
    })
    .await
}

/// Refreshes the accounts `scope` takes, each through [`refresh_account_with`], and returns how
/// many it started.
pub(crate) async fn refresh_accounts_with<Run, RunFuture>(
    app: Arc<AppState>,
    scope: RefreshScope,
    stop: StopSignal,
    run: Run,
) -> usize
where
    Run: Fn(Arc<AppState>, Account, ProviderSecret) -> RunFuture + Send + Sync + Clone + 'static,
    RunFuture: Future<Output = RefreshOutcome> + Send + 'static,
{
    let accounts = app.store.list();
    let selected = select_accounts(&app, &accounts, scope);
    if selected.is_empty() {
        return 0;
    }
    let started_count = selected.len();
    let skipped = accounts.len() - started_count;
    let now = Instant::now();
    let counters_before = crate::perf::Counters::now();
    let mut tasks = tokio::task::JoinSet::new();

    for account in selected {
        let refresh_app = app.clone();
        let refresh_id = account.id.clone();
        let provider = account.provider.id();
        let run_fn = run.clone();
        let stop = stop.clone();
        tasks.spawn(async move {
            let started = Instant::now();
            let result =
                refresh_account_with(refresh_app, &refresh_id, ACCOUNT_REFRESH_WAIT, stop, run_fn)
                    .await;
            (provider, started.elapsed(), result)
        });
    }

    let mut wave = crate::perf::WaveTimes::default();
    while let Some(join_result) = tasks.join_next().await {
        match join_result {
            // A provider failure is saved on the account and still returns it, with the error.
            Ok((provider, spent, result)) => wave.record(
                provider,
                spent,
                result.is_ok_and(|account| account.last_error.is_none()),
            ),
            Err(error) => {
                if error.is_panic() {
                    crate::diagnostics::warn(&format!(
                        "Automatic refresh task stopped unexpectedly: {error}"
                    ));
                }
            }
        }
    }

    let refreshed = wave.ok() + wave.failed();
    if refreshed > 0 {
        crate::diagnostics::info(&format!(
            "Refresh: {refreshed} accounts in {} ({} ok, {} failed, {skipped} skipped); slowest {}; {}",
            crate::perf::format_duration(now.elapsed()),
            wave.ok(),
            wave.failed(),
            wave.slowest_by_provider(),
            crate::perf::Counters::now()
                .since(counters_before)
                .describe(),
        ));
    }

    started_count
}

fn mark_account_refresh_suspended(
    app: &AppState,
    account_id: &str,
    message: String,
) -> Result<Account, String> {
    app.refresh_backoff.lock().forget(account_id);
    app.store
        .mutate(account_id, |account| {
            if let Some(usage) = account.last_usage.as_mut() {
                usage.freshness = UsageFreshness::AuthRequired;
            }
            account.last_error = Some(message);
            account.auth_required = true;
        })
        .map_err(|error| error.to_string())
}

fn save_credential_failure(
    app: &AppState,
    account_id: &str,
    message: String,
) -> Result<Account, String> {
    mark_account_refresh_suspended(app, account_id, message)
}

fn save_success(
    app: &AppState,
    account_id: &str,
    mut usage: ProviderUsage,
) -> Result<Account, String> {
    if usage.windows.len() > MAX_REFRESH_USAGE_WINDOWS {
        return save_failure(
            app,
            account_id,
            ProviderError::Transient(
                "The provider returned more usage windows than this app can store. Cached usage is being kept."
                    .into(),
            ),
        );
    }
    if usage.windows.is_empty() {
        return save_failure(
            app,
            account_id,
            ProviderError::Transient("The provider returned no usable usage windows.".into()),
        );
    }
    // What a provider sent is bounded like what a pairing peer sends before it is stored.
    usage.plan = limits::bounded_text(usage.plan, limits::MAX_IDENTITY_CHARS);
    usage.email = limits::bounded_text(usage.email, limits::MAX_EMAIL_CHARS);
    usage.provider_account_id =
        limits::bounded_text(usage.provider_account_id, limits::MAX_IDENTITY_CHARS);
    usage.source =
        limits::bounded_text(Some(usage.source), limits::MAX_IDENTITY_CHARS).unwrap_or_default();
    usage.credits_usd = usage.credits_usd.filter(|credits| credits.is_finite());
    limits::sanitize_live_windows(&mut usage.windows);
    let fetched_at = now_rfc3339();
    let account = app
        .store
        .mutate_refreshed(account_id, |account| {
            account.plan = usage.plan.clone().or_else(|| account.plan.clone());
            account.email = usage.email.clone().or_else(|| account.email.clone());
            // Antigravity reports its Google Cloud project id in the usage
            // response. That is NOT an account identity: every project id is
            // shared across accounts, so persisting it here would make distinct
            // Antigravity accounts look like duplicates during device pairing.
            if account.provider != Provider::Antigravity {
                account.provider_account_id = usage
                    .provider_account_id
                    .clone()
                    .or_else(|| account.provider_account_id.clone());
            }
            if account.provider == Provider::Openai {
                account.chatgpt_account_id = account.provider_account_id.clone();
            }
            account.last_usage = Some(UsageSnapshot {
                plan: account.plan.clone(),
                email: account.email.clone(),
                windows: usage.windows,
                credits_usd: usage.credits_usd,
                unlimited_credits: usage.unlimited_credits,
                fetched_at,
                freshness: UsageFreshness::Live,
                source: usage.source,
                limit_resets: {
                    let mut grants = usage.limit_resets;
                    crate::providers::limit_resets::sanitize_stored(&mut grants);
                    grants
                },
            });
            account.last_error = None;
            account.auth_required = false;
        })
        .map_err(|error| error.to_string())?;
    app.refresh_backoff.lock().record_success(account_id);
    // The usage history is a bonus: failing to record must never fail the refresh.
    if let Err(error) = app.history.record(&account) {
        crate::diagnostics::warn(&format!("Could not record usage history: {error}"));
    }
    emit_alerts_for_account(app, &account);
    Ok(account)
}

#[derive(serde::Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct UsageAlertPayload {
    pub account_id: String,
    pub account_label: String,
    pub provider: String,
    pub window_label: String,
    pub remaining_percent: u8,
    pub threshold_percent: u8,
    pub title: String,
    pub body: String,
}

pub fn emit_alerts_for_account(app: &AppState, account: &Account) {
    let notifications = app.alerts.evaluate(account);
    if notifications.is_empty() {
        return;
    }
    let app_handle = app.app_handle.read().clone();
    // A background refresh with no window still owes the user the alert; on
    // Android it hands the text to the worker, which posts the notification.
    #[cfg(not(target_os = "android"))]
    let Some(app_handle) = app_handle
    else {
        return;
    };

    for notification in notifications {
        let title = format!(
            "{} {} limit alert",
            account.provider.display_name(),
            notification.window_label
        );
        let body = format!(
            "{} has {}% remaining in the {} window. Your alert threshold is {}%.",
            account.label,
            notification.remaining_percent,
            notification.window_label,
            notification.threshold_percent
        );
        #[cfg(target_os = "android")]
        let Some(app_handle) = app_handle.as_ref() else {
            crate::background_refresh::queue_alert(title, body);
            continue;
        };
        #[cfg(target_os = "android")]
        let notify_result =
            crate::platform::lan_binding::post_expandable_notification(&title, &body);
        #[cfg(not(target_os = "android"))]
        let notify_result = app_handle
            .notification()
            .builder()
            .title(&title)
            .body(&body)
            .show();
        if let Err(err) = notify_result {
            crate::diagnostics::warn(&format!("[Notification] System notification error: {err}"));
        }

        let payload = UsageAlertPayload {
            account_id: account.id.clone(),
            account_label: account.label.clone(),
            provider: account.provider.display_name().to_string(),
            window_label: notification.window_label,
            remaining_percent: notification.remaining_percent,
            threshold_percent: notification.threshold_percent,
            title,
            body,
        };
        let _ = app_handle.emit("usage-alert", payload);
    }
}

/// Longest unbroken run of letters and digits a stored message may contain.
/// Tokens, keys, ids, and encoded blobs are all longer; ordinary words and
/// endpoint names are not.
const MAX_PLAIN_WORD_CHARS: usize = 32;

/// Longest run without whitespace. Words joined by dots or slashes (a JWT, a
/// dotted key) stay under the per-word limit, so the whole token is measured too.
const MAX_PLAIN_TOKEN_CHARS: usize = 48;

/// True only for plain prose: letters, digits, spaces, and basic sentence
/// punctuation, with no long token-like run. Everything the app writes on
/// purpose passes; JSON, headers, URLs with queries, and encoded secrets do
/// not. This is an allowlist, so an unexpected shape is dropped rather than
/// stored.
fn is_plain_status_text(text: &str) -> bool {
    text.chars().all(|ch| {
        ch.is_alphanumeric() || ch.is_whitespace() || ".,:;()'\u{2019}\"/-!?%".contains(ch)
    }) && !text
        .split(|ch: char| !ch.is_alphanumeric())
        .any(|run| run.chars().count() > MAX_PLAIN_WORD_CHARS)
        && !text
            .split_whitespace()
            .any(|token| token.chars().count() > MAX_PLAIN_TOKEN_CHARS)
}

/// The text stored in `last_error` and shown in the app and the local API.
///
/// Provider errors are built from fixed sentences (see `providers`), never from
/// raw response text. This is the last line of defense: it keeps only plain
/// prose, and the keyword check stays as a second guard for credentials that
/// happen to be short.
fn sanitize_error_message(message: &str) -> String {
    let trimmed = message.trim();
    if trimmed.is_empty() {
        return "An unknown provider error occurred.".to_string();
    }
    let lower = trimmed.to_ascii_lowercase();
    if !is_plain_status_text(trimmed)
        || lower.contains("bearer ")
        || lower.contains("refresh_token")
        || lower.contains("access_token")
        || lower.contains("client_secret")
        || lower.contains("eyjh")
    {
        return "A provider error occurred while processing the request.".to_string();
    }
    // Count characters, not bytes: slicing at byte 197 panics when it lands
    // inside a multi-byte character (for example a localized provider message).
    if trimmed.chars().count() > 200 {
        let shortened: String = trimmed.chars().take(197).collect();
        return format!("{shortened}...");
    }
    trimmed.to_string()
}

fn save_failure(app: &AppState, account_id: &str, error: ProviderError) -> Result<Account, String> {
    let is_auth = matches!(&error, ProviderError::Auth);
    {
        let mut backoff = app.refresh_backoff.lock();
        if is_auth {
            // Suspended accounts are not refreshed automatically anyway.
            backoff.forget(account_id);
        } else {
            let retry_after = match &error {
                ProviderError::RateLimited { retry_after, .. } => *retry_after,
                _ => None,
            };
            backoff.record_failure(
                account_id,
                retry_after,
                Instant::now(),
                Utc::now(),
                rand::random::<f64>(),
            );
        }
    }
    let message = sanitize_error_message(&error.to_string());
    app.store
        .mutate_refreshed(account_id, |account| {
            if let Some(usage) = account.last_usage.as_mut() {
                usage.freshness = if is_auth {
                    UsageFreshness::AuthRequired
                } else {
                    UsageFreshness::Stale
                };
            }
            account.last_error = Some(message);
            account.auth_required = is_auth;
        })
        .map_err(|error| error.to_string())
}

static LIMIT_RESETS_IN_FLIGHT: std::sync::LazyLock<
    std::sync::Mutex<std::collections::HashSet<String>>,
> = std::sync::LazyLock::new(|| std::sync::Mutex::new(std::collections::HashSet::new()));

#[derive(Debug)]
struct InFlightGrant {
    key: String,
}

impl InFlightGrant {
    fn try_begin(account_id: &str, grant_id: &str) -> Result<Self, &'static str> {
        let key = format!("{account_id}\0{grant_id}");
        let mut inflight = LIMIT_RESETS_IN_FLIGHT
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        if !inflight.insert(key.clone()) {
            return Err("That limit reset is already being used.");
        }
        Ok(Self { key })
    }
}

impl Drop for InFlightGrant {
    fn drop(&mut self) {
        let mut inflight = LIMIT_RESETS_IN_FLIGHT
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        inflight.remove(&self.key);
    }
}

/// Spends one limit reset that is already on the account, then refreshes usage.
/// The account lock is not held across that refresh: `refresh_account` takes it.
pub async fn use_limit_reset(
    app: Arc<AppState>,
    account_id: &str,
    grant_id: &str,
) -> Result<Account, String> {
    if !crate::store::is_valid_account_id(account_id) {
        return Err("Account not found.".into());
    }
    if !crate::providers::limit_resets::is_valid_grant_id(grant_id) {
        return Err("That limit reset is no longer available.".into());
    }
    let account = app
        .store
        .get(account_id)
        .ok_or_else(|| "Account not found.".to_string())?;
    let known = account
        .last_usage
        .as_ref()
        .is_some_and(|usage| usage.limit_resets.iter().any(|grant| grant.id == grant_id));
    if !known {
        return Err("That limit reset is no longer available.".into());
    }
    let display_only = account.last_usage.as_ref().is_some_and(|usage| {
        usage
            .limit_resets
            .iter()
            .any(|grant| grant.id == grant_id && !grant.usable)
    });
    if display_only {
        return Err("Use that limit reset on grok.com.".into());
    }
    let secret = load_provider_secret(account_id)
        .map_err(|_| "Unable to load provider credentials.".to_string())?;
    if secret.provider() != account.provider {
        return Err("Unable to load provider credentials.".into());
    }
    let _flight = InFlightGrant::try_begin(account_id, grant_id)?;
    let request_id = crate::providers::limit_resets::new_request_id();
    match providers::use_limit_reset(app.as_ref(), &account, &secret, grant_id, &request_id).await {
        crate::providers::limit_resets::RedeemOutcome::Spent => {
            refresh_account(app, account_id).await
        }
        crate::providers::limit_resets::RedeemOutcome::Rejected(message) => {
            Err(message.to_string())
        }
        crate::providers::limit_resets::RedeemOutcome::Unconfirmed => {
            let _ = refresh_account(app, account_id).await;
            Err(crate::providers::limit_resets::UNCONFIRMED.to_string())
        }
    }
}

mod deadline;
pub(crate) use deadline::{check_refresh_deadline, refresh_deadline, StopSignal};

#[cfg(test)]
mod tests;
