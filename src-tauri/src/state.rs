use crate::{
    history::HistoryStore,
    model::{Account, LoginStatus, ProviderSecret},
    page_events::SnapshotChanges,
    refresh_backoff::RefreshBackoff,
    store::account_order::AccountOrderStore,
    store::alerts::AlertStore,
    store::buckets::BucketStore,
    store::settings::SettingsStore,
    store::{AccountStore, StoreError},
};
use parking_lot::{Mutex, RwLock, RwLockReadGuard, RwLockWriteGuard};
use reqwest::Client;
use std::{
    collections::HashMap,
    fs,
    ops::{Deref, DerefMut},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    },
    time::Duration,
};
use tauri::{AppHandle, Emitter};
use tokio::sync::{oneshot, watch, Mutex as AsyncMutex, Notify, Semaphore};

/// Most accounts refreshed at the same time.
pub const MAX_CONCURRENT_REFRESHES: usize = 4;

pub(crate) type InFlightRefreshReceiver = watch::Receiver<Option<Result<Account, String>>>;

pub(crate) enum InFlightRefresh {
    Leader(InFlightRefreshGuard),
    Joined(InFlightRefreshReceiver),
}

pub(crate) struct InFlightRefreshGuard {
    app: Arc<AppState>,
    account_id: String,
    tx: Option<watch::Sender<Option<Result<Account, String>>>>,
}

impl InFlightRefreshGuard {
    pub(crate) fn finish(mut self, result: Result<Account, String>) {
        if let Some(tx) = self.tx.take() {
            self.app.remove_in_flight_refresh(&self.account_id);
            let _ = tx.send(Some(result));
        }
    }
}

impl Drop for InFlightRefreshGuard {
    fn drop(&mut self) {
        if let Some(tx) = self.tx.take() {
            self.app.remove_in_flight_refresh(&self.account_id);
            let _ = tx.send(Some(Err("Account refresh stopped unexpectedly.".into())));
        }
    }
}

/// A login attempt that has begun but has put nothing in front of the user yet. Dropping it
/// forgets the attempt, so a start that fails on any early return cannot block the next Add
/// Account; `keep` leaves the attempt pending once the sign-in is under way.
#[must_use = "dropping this forgets the login attempt; call keep() once the sign-in has started"]
pub struct PendingLoginGuard {
    app: Arc<AppState>,
    attempt_id: String,
    armed: bool,
}

impl PendingLoginGuard {
    /// The sign-in is running: from here its timeout, cancel or completion ends the attempt.
    pub fn keep(mut self) {
        self.armed = false;
    }
}

impl Drop for PendingLoginGuard {
    fn drop(&mut self) {
        if self.armed {
            self.app.clear_pending_login(&self.attempt_id);
        }
    }
}

/// A sign-in's account being saved (`AppState::claim_login_save`). While it is held, nothing can
/// cancel, time out or fail that attempt, so a cancel can never land between the save and the
/// "connected" it reports; a cancel that comes during the save finds the account connected.
#[must_use = "dropping this ends the save without marking the sign-in connected"]
pub struct LoginSaveClaim {
    app: Arc<AppState>,
    attempt_id: String,
    completed: bool,
}

impl LoginSaveClaim {
    /// The account was saved: the sign-in is connected. The status and the end of the claim
    /// share the pending-login lock, so nothing can fail the attempt in between.
    pub fn complete(mut self, account: Account) {
        let mut pending = self.app.pending_login.write();
        if pending
            .as_ref()
            .is_some_and(|login| login.attempt_id == self.attempt_id)
        {
            *pending = Some(LoginStatus::complete(self.attempt_id.clone(), account));
        }
        self.app.end_login_save(&self.attempt_id);
        self.completed = true;
    }
}

impl Drop for LoginSaveClaim {
    /// The save failed or was dropped: the attempt can be failed or cancelled again.
    fn drop(&mut self) {
        if self.completed {
            return;
        }
        let _pending = self.app.pending_login.write();
        self.app.end_login_save(&self.attempt_id);
    }
}

/// The sign-in under way, or the last one. Every change made through [`Self::write`] is announced
/// to the page (`page_events`), so no writer can forget to.
#[derive(Default)]
pub struct PendingLogin {
    login: RwLock<Option<LoginStatus>>,
    changed: Notify,
}

impl PendingLogin {
    pub fn read(&self) -> RwLockReadGuard<'_, Option<LoginStatus>> {
        self.login.read()
    }

    pub fn write(&self) -> PendingLoginWrite<'_> {
        PendingLoginWrite {
            login: self.login.write(),
            changed: &self.changed,
            touched: false,
        }
    }

    /// Has the page ask for the status although it is the same: the next question does something
    /// (`oauth::login_status` finishes a queued exchange).
    pub fn announce(&self) {
        self.changed.notify_one();
    }

    pub(crate) async fn changed(&self) {
        self.changed.notified().await;
    }
}

/// Write access to the pending login; dropping it announces the change, if there was one.
pub struct PendingLoginWrite<'a> {
    login: RwLockWriteGuard<'a, Option<LoginStatus>>,
    changed: &'a Notify,
    touched: bool,
}

impl Deref for PendingLoginWrite<'_> {
    type Target = Option<LoginStatus>;

    fn deref(&self) -> &Self::Target {
        &self.login
    }
}

impl DerefMut for PendingLoginWrite<'_> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        self.touched = true;
        &mut self.login
    }
}

impl Drop for PendingLoginWrite<'_> {
    fn drop(&mut self) {
        if self.touched {
            self.changed.notify_one();
        }
    }
}

#[derive(Clone)]
pub struct PendingAuthExchange {
    pub attempt_id: String,
    pub provider: crate::model::Provider,
    pub label: String,
    pub reconnect_account_id: Option<String>,
    pub code: String,
    pub verifier: String,
    pub expected_state: String,
    pub redirect_uri: String,
}

impl std::fmt::Debug for PendingAuthExchange {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("PendingAuthExchange")
            .field("attempt_id", &self.attempt_id)
            .field("provider", &self.provider)
            .field("label", &self.label)
            .field("reconnect_account_id", &self.reconnect_account_id)
            .field("code", &crate::model::REDACTED_DEBUG)
            .field("verifier", &crate::model::REDACTED_DEBUG)
            .field("expected_state", &crate::model::REDACTED_DEBUG)
            .field("redirect_uri", &self.redirect_uri)
            .finish()
    }
}

/// The HTTP client every provider request uses, with the app's timeouts and user agent.
fn build_http_client(redirects: reqwest::redirect::Policy) -> Result<Client, reqwest::Error> {
    crate::http::client_builder()
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(15))
        .user_agent(concat!("AI-Usage-Tracker/", env!("CARGO_PKG_VERSION")))
        .redirect(redirects)
        .build()
}

/// Redirects provider requests may follow: at most 10, and only to HTTPS
/// addresses, so a redirect cannot move a request onto an unencrypted link.
/// (A redirect that changes origin still drops `Authorization` and cookies;
/// requests with a custom key header, or a secret in the body, use [`NoRedirectClient`] instead.)
pub(crate) fn provider_redirects() -> reqwest::redirect::Policy {
    reqwest::redirect::Policy::custom(|attempt| {
        if attempt.previous().len() >= 10 {
            attempt.error("too many redirects")
        } else if attempt.url().scheme() != "https" {
            attempt.error("redirected to an address that is not HTTPS")
        } else {
            attempt.follow()
        }
    })
}

/// For requests whose secret reqwest would carry along when a redirect changes origin: an API key
/// in a custom header (L-84), or a refresh token, authorization code or API key in the body, which
/// a 307 or 308 sends again in full. It follows no redirect at all. Its own type, so that sending
/// such a request with the ordinary client does not compile (`RefreshBody::post`,
/// `RefreshRequest::client`).
#[derive(Clone)]
pub struct NoRedirectClient(Client);

impl NoRedirectClient {
    pub(crate) fn new() -> Result<Self, reqwest::Error> {
        build_http_client(reqwest::redirect::Policy::none()).map(Self)
    }

    pub(crate) fn get(&self, url: &str) -> reqwest::RequestBuilder {
        self.0.get(url)
    }

    pub(crate) fn post(&self, url: &str) -> reqwest::RequestBuilder {
        self.0.post(url)
    }
}

pub struct AppState {
    /// Counts changes to the dashboard snapshot; the page is told of them (`page_events`).
    pub(crate) snapshot_changes: Arc<SnapshotChanges>,
    pub store: AccountStore,
    pub account_order: AccountOrderStore,
    pub alerts: AlertStore,
    pub buckets: BucketStore,
    pub settings: SettingsStore,
    /// Weekly usage readings for the Usage page.
    pub history: HistoryStore,
    pub client: Client,
    pub no_redirect_client: NoRedirectClient,
    pub pending_login: PendingLogin,
    /// The sign-in whose account is being saved (`LoginSaveClaim`). Always locked inside
    /// `pending_login`, never the other way round.
    login_saving: Mutex<Option<String>>,
    /// The loopback OAuth callback (`redirect_uri`) of the sign-in that set
    /// it, keyed by attempt id. The mobile navigation guard lets the main
    /// window load only this URL's origin and path, and only while that same
    /// attempt is in progress (L-96).
    login_callback: RwLock<Option<(String, tauri::Url)>>,
    pub pending_auth_exchange: Mutex<Option<PendingAuthExchange>>,
    /// Serializes OAuth callback completion so overlapping status checks cannot
    /// replay a single-use authorization code.
    pub login_status_lock: AsyncMutex<()>,
    /// Held for a whole pairing or transfer-file import, so two imports cannot both
    /// find an account missing and then save over each other (L-106).
    pub import_lock: AsyncMutex<()>,
    login_shutdowns: Mutex<HashMap<String, oneshot::Sender<()>>>,
    /// Saved sign-ins still stored unencrypted because sealing them failed
    /// (Android). Zero everywhere else.
    unprotected_credentials: AtomicUsize,
    /// Account ids for those sign-ins. Empty when the count is zero.
    unprotected_account_ids: RwLock<Vec<String>>,
    pub app_handle: RwLock<Option<AppHandle>>,
    pub pairing: Arc<crate::pairing::PairingSessionManager>,
    /// The receiving side of a transfer by file: the file that opened, its accounts not imported
    /// yet (`pairing::file_transfer`). Memory only.
    pub pairing_file_received: Mutex<Option<crate::pairing::file_transfer::OpenedFile>>,
    /// The transfer file this device made last, in the app's cache folder until it is shared or
    /// saved; either can be repeated.
    pub pairing_file_outgoing: Mutex<Option<std::path::PathBuf>>,
    /// While this device waits for a transfer file, what it watches Downloads with.
    pub pairing_incoming: Mutex<Option<crate::pairing::incoming_files::IncomingWatch>>,
    account_locks: Mutex<HashMap<String, Arc<AsyncMutex<()>>>>,
    in_flight_refreshes: Mutex<HashMap<String, InFlightRefreshReceiver>>,
    /// Caps how many accounts are refreshed at once so a large account list
    /// does not open dozens of simultaneous provider connections.
    pub refresh_permits: Arc<Semaphore>,
    /// Failure backoff for automatic refreshes (in memory only).
    pub refresh_backoff: Mutex<RefreshBackoff>,
    /// Removed accounts whose order, alert, group or history entries could not all be removed
    /// yet; tried again with the next removal.
    pending_cleanups: Mutex<std::collections::HashSet<String>>,
    refresh_check: Notify,
    /// What the next pairing transfer carries beyond accounts; reset between transfers.
    pub pairing_options: RwLock<crate::pairing::PairingTransferOptions>,
}

impl AppState {
    pub fn new(data_dir: PathBuf) -> Result<Self, String> {
        let mut store = load_with_metadata_recovery(&data_dir, "accounts.json", || {
            AccountStore::load(data_dir.clone()).map_err(|error| error.to_string())
        })?;
        let mut account_order =
            load_with_metadata_recovery(&data_dir, "account-order.json", || {
                AccountOrderStore::load(&data_dir)
            })?;
        let alerts = load_with_metadata_recovery(&data_dir, "usage-alerts.json", || {
            AlertStore::load(&data_dir)
        })?;
        let mut buckets = load_with_metadata_recovery(&data_dir, "account-buckets.json", || {
            BucketStore::load(&data_dir)
        })?;
        let settings = load_with_metadata_recovery(&data_dir, "app-settings.json", || {
            SettingsStore::load(&data_dir)
        })?;
        // Cannot fail: it is read when first used, and unreadable history is set aside then.
        let history = HistoryStore::new(&data_dir);
        let client = build_http_client(provider_redirects()).map_err(|error| error.to_string())?;
        let no_redirect_client = NoRedirectClient::new().map_err(|error| error.to_string())?;
        let snapshot_changes = Arc::<SnapshotChanges>::default();
        store.changes = snapshot_changes.clone();
        account_order.changes = snapshot_changes.clone();
        buckets.changes = snapshot_changes.clone();
        Ok(Self {
            snapshot_changes,
            store,
            account_order,
            alerts,
            buckets,
            settings,
            history,
            client,
            no_redirect_client,
            pending_login: PendingLogin::default(),
            login_saving: Mutex::new(None),
            login_callback: RwLock::new(None),
            pending_auth_exchange: Mutex::new(None),
            login_status_lock: AsyncMutex::new(()),
            import_lock: AsyncMutex::new(()),
            login_shutdowns: Mutex::new(HashMap::new()),
            unprotected_credentials: AtomicUsize::new(0),
            unprotected_account_ids: RwLock::new(Vec::new()),
            app_handle: RwLock::new(None),
            pairing: Arc::new(crate::pairing::PairingSessionManager::new()),
            pairing_file_received: Mutex::new(None),
            pairing_file_outgoing: Mutex::new(None),
            pairing_incoming: Mutex::new(None),
            account_locks: Mutex::new(HashMap::new()),
            in_flight_refreshes: Mutex::new(HashMap::new()),
            refresh_permits: Arc::new(Semaphore::new(MAX_CONCURRENT_REFRESHES)),
            refresh_backoff: Mutex::new(RefreshBackoff::default()),
            pending_cleanups: Mutex::new(Default::default()),
            refresh_check: Notify::new(),
            pairing_options: RwLock::new(Default::default()),
        })
    }

    pub fn set_unprotected_credentials(&self, count: usize, account_ids: Vec<String>) {
        let account_ids = if count == 0 { Vec::new() } else { account_ids };
        let changed = {
            let mut ids = self.unprotected_account_ids.write();
            let before = self.unprotected_credentials.swap(count, Ordering::Relaxed);
            let changed = before != count || *ids != account_ids;
            *ids = account_ids;
            changed
        };
        if changed {
            self.snapshot_changes.record();
        }
    }

    pub fn unprotected_credentials(&self) -> usize {
        self.unprotected_credentials.load(Ordering::Relaxed)
    }

    pub fn unprotected_account_ids(&self) -> Vec<String> {
        self.unprotected_account_ids.read().clone()
    }

    /// Asks the refresh loop to re-check which accounts are due (app resumed or
    /// regained focus, accounts imported). The request is remembered if the loop
    /// is mid-refresh.
    pub fn request_refresh_check(&self) {
        self.refresh_check.notify_one();
    }

    pub async fn wait_for_refresh_check(&self) {
        self.refresh_check.notified().await;
    }

    pub fn set_app_handle(&self, app_handle: AppHandle) {
        *self.app_handle.write() = Some(app_handle);
    }

    pub fn register_login_shutdown(&self, attempt_id: String, sender: oneshot::Sender<()>) {
        if let Some(previous) = self.login_shutdowns.lock().insert(attempt_id, sender) {
            let _ = previous.send(());
        }
    }

    pub fn stop_login_shutdown(&self, attempt_id: &str) {
        if let Some(sender) = self.login_shutdowns.lock().remove(attempt_id) {
            let _ = sender.send(());
        }
    }

    /// Stops the loopback callback server and drops any queued authorization
    /// code for this attempt so it cannot be retried on a later poll.
    pub fn abort_login_resources(&self, attempt_id: &str) {
        self.stop_login_shutdown(attempt_id);
        let mut exchange = self.pending_auth_exchange.lock();
        if exchange
            .as_ref()
            .is_some_and(|pending| pending.attempt_id == attempt_id)
        {
            *exchange = None;
        }
    }

    /// True while attempt `attempt_id` is the pending login and still waiting on
    /// the provider. Only a hint: use `update_login_if_waiting` to act on it.
    pub fn login_is_waiting(&self, attempt_id: &str) -> bool {
        self.pending_login
            .read()
            .as_ref()
            .is_some_and(|login| login.is_waiting_for(attempt_id))
    }

    /// Starts saving the account of sign-in `attempt_id`, if it is still waiting and not already
    /// saving. Until the claim completes or drops, the attempt cannot be cancelled, timed out or
    /// failed (`update_login_if_waiting`, `cancel_login`, `abandon_waiting_login` leave it alone).
    pub fn claim_login_save(self: &Arc<Self>, attempt_id: &str) -> Option<LoginSaveClaim> {
        let pending = self.pending_login.read();
        if !pending
            .as_ref()
            .is_some_and(|login| login.is_waiting_for(attempt_id))
        {
            return None;
        }
        let mut saving = self.login_saving.lock();
        if saving.is_some() {
            return None;
        }
        *saving = Some(attempt_id.to_string());
        Some(LoginSaveClaim {
            app: self.clone(),
            attempt_id: attempt_id.to_string(),
            completed: false,
        })
    }

    /// Whether sign-in `attempt_id` is saving its account. Call with `pending_login` held.
    pub(crate) fn login_is_saving(&self, attempt_id: &str) -> bool {
        self.login_saving.lock().as_deref() == Some(attempt_id)
    }

    fn end_login_save(&self, attempt_id: &str) {
        let mut saving = self.login_saving.lock();
        if saving.as_deref() == Some(attempt_id) {
            *saving = None;
        }
    }

    /// Runs `update` on the pending login only while attempt `attempt_id` is
    /// still waiting and not saving its account. The check and the write share one lock, so an
    /// attempt that completes or is cancelled at the same moment is never overwritten.
    /// Returns whether `update` ran.
    pub fn update_login_if_waiting(
        &self,
        attempt_id: &str,
        update: impl FnOnce(&mut LoginStatus),
    ) -> bool {
        let mut pending = self.pending_login.write();
        match pending.as_mut() {
            Some(login)
                if login.is_waiting_for(attempt_id) && !self.login_is_saving(attempt_id) =>
            {
                update(login);
                true
            }
            _ => false,
        }
    }

    /// Makes `attempt_id` the pending login, waiting with `message`, unless another login is still
    /// in progress. The check and the write share one lock.
    pub fn begin_login(&self, attempt_id: &str, message: Option<String>) -> Result<(), String> {
        let mut pending = self.pending_login.write();
        if pending
            .as_ref()
            .is_some_and(|login| login.status.is_in_progress())
        {
            return Err(crate::auth::oauth_common::LOGIN_IN_PROGRESS_MESSAGE.into());
        }
        *pending = Some(LoginStatus::waiting(attempt_id, message));
        Ok(())
    }

    /// `begin_login`, with a guard that forgets the attempt again unless the caller keeps it.
    pub fn begin_login_guarded(
        self: &Arc<Self>,
        attempt_id: &str,
        message: Option<String>,
    ) -> Result<PendingLoginGuard, String> {
        self.begin_login(attempt_id, message)?;
        Ok(PendingLoginGuard {
            app: self.clone(),
            attempt_id: attempt_id.to_string(),
            armed: true,
        })
    }

    /// Records the loopback callback of sign-in `attempt_id`. A value that is
    /// not a URL records nothing, so no callback is allowed.
    pub fn set_login_callback(&self, attempt_id: &str, redirect_uri: &str) {
        *self.login_callback.write() = tauri::Url::parse(redirect_uri)
            .ok()
            .map(|url| (attempt_id.to_string(), url));
    }

    /// The callback the main window may load now: only while the sign-in that
    /// recorded it is still in progress.
    pub fn active_login_callback(&self) -> Option<tauri::Url> {
        let pending = self.pending_login.read();
        let login = pending
            .as_ref()
            .filter(|login| login.status.is_in_progress())?;
        self.login_callback
            .read()
            .as_ref()
            .filter(|(attempt_id, _)| *attempt_id == login.attempt_id)
            .map(|(_, url)| url.clone())
    }

    /// Forgets the pending login if it is attempt `attempt_id`, e.g. when starting it failed
    /// before anything was shown to the user. Another attempt's status is left alone.
    pub fn clear_pending_login(&self, attempt_id: &str) {
        let mut pending = self.pending_login.write();
        if pending
            .as_ref()
            .is_some_and(|login| login.attempt_id == attempt_id)
        {
            *pending = None;
        }
    }

    /// Marks attempt `attempt_id` failed with `message` if it is still waiting.
    pub fn fail_login_if_waiting(&self, attempt_id: &str, message: String) {
        self.update_login_if_waiting(attempt_id, |login| {
            *login = LoginStatus::failed(attempt_id, message);
        });
    }

    /// Shows `message` on attempt `attempt_id` if it is still waiting.
    pub fn set_waiting_message(&self, attempt_id: &str, message: String) {
        self.update_login_if_waiting(attempt_id, |login| login.message = Some(message));
    }

    /// Updates the account in `pending_login` if attempt `attempt_id` has completed.
    pub fn update_login_account(&self, attempt_id: &str, refreshed_account: Account) {
        let mut pending = self.pending_login.write();
        if let Some(login) = pending.as_mut() {
            if login.attempt_id == attempt_id && login.status == crate::model::LoginState::Complete
            {
                login.account = Some(refreshed_account);
            }
        }
    }

    /// Drops a waiting in-app login so backing out of the provider page does not
    /// block the next Add Account attempt. Returns whether an attempt was cleared.
    #[cfg_attr(not(any(test, mobile)), allow(dead_code))]
    pub fn abandon_waiting_login(&self, attempt_id: &str) -> bool {
        let abandoned = {
            let mut pending = self.pending_login.write();
            let matches = pending.as_ref().is_some_and(|login| {
                login.attempt_id == attempt_id && login.status.is_in_progress()
            }) && !self.login_is_saving(attempt_id);
            if matches {
                *pending = None;
            }
            matches
        };
        if abandoned {
            self.abort_login_resources(attempt_id);
        }
        abandoned
    }

    #[cfg(test)]
    pub(crate) fn account_lock_count(&self) -> usize {
        self.account_locks.lock().len()
    }

    pub fn account_lock(&self, account_id: &str) -> Arc<AsyncMutex<()>> {
        let mut locks = self.account_locks.lock();
        locks
            .entry(account_id.to_string())
            .or_insert_with(|| Arc::new(AsyncMutex::new(())))
            .clone()
    }

    /// Drops the lock entry for a removed account once nobody else holds or
    /// awaits it, so the map does not grow with every account ever added.
    pub(crate) fn forget_account_lock(&self, account_id: &str) {
        let mut locks = self.account_locks.lock();
        if locks
            .get(account_id)
            .is_some_and(|lock| Arc::strong_count(lock) == 1)
        {
            locks.remove(account_id);
        }
    }

    pub(crate) fn join_or_lead_refresh(self: &Arc<Self>, account_id: &str) -> InFlightRefresh {
        let mut in_flight = self.in_flight_refreshes.lock();
        if let Some(rx) = in_flight.get(account_id) {
            return InFlightRefresh::Joined(rx.clone());
        }
        let (tx, rx) = watch::channel(None);
        in_flight.insert(account_id.to_string(), rx);
        InFlightRefresh::Leader(InFlightRefreshGuard {
            app: self.clone(),
            account_id: account_id.to_string(),
            tx: Some(tx),
        })
    }

    pub(crate) fn remove_in_flight_refresh(&self, account_id: &str) {
        self.in_flight_refreshes.lock().remove(account_id);
    }

    pub(crate) fn emit_to_page<T: serde::Serialize + Clone>(&self, event: &str, payload: T) {
        if let Some(app_handle) = self.app_handle.read().as_ref() {
            let _ = app_handle.emit(event, payload);
        }
    }

    /// Removes an account and everything keyed by it. Holds the account's lock
    /// for the whole removal so it cannot interleave with an in-flight refresh:
    /// a refresh that saved rotated credentials after the delete would leave an
    /// orphaned secret behind for an account the user removed.
    pub async fn remove_account(&self, account_id: &str) -> Result<(), String> {
        let result = self.remove_account_keeping_session(account_id).await;
        result?;
        // The saved sign-in is gone. On a phone the in-app WebView can still
        // hold that provider's cookies, so drop those too. A failure here is
        // logged and does not bring the account back.
        self.clear_provider_sign_in_session();
        Ok(())
    }

    /// [`Self::remove_account`] without clearing the in-app sign-in session, for a caller that
    /// clears it once after removing several (each clear can take seconds on a phone).
    async fn remove_account_keeping_session(&self, account_id: &str) -> Result<(), String> {
        let lock = self.account_lock(account_id);
        let guard = lock.clone().lock_owned().await;
        let result = self.remove_account_locked(account_id);
        drop(guard);
        drop(lock);
        self.forget_account_lock(account_id);
        result
    }

    /// Drops the phone's in-app provider session. No window on desktop, and no
    /// app handle in tests, so those calls do nothing.
    fn clear_provider_sign_in_session(&self) {
        let app = self.app_handle.read().clone();
        crate::auth::mobile_auth::clear_provider_sign_in_session(app.as_ref());
    }

    /// Removes the account (its sign-in, then its details: a failure there keeps the account),
    /// then what the other stores keep about it. Once the account is gone the removal has
    /// succeeded: each of those parts is tried, and one that fails is logged and tried again with
    /// the next removal instead of stopping the others.
    fn remove_account_locked(&self, account_id: &str) -> Result<(), String> {
        self.store
            .remove(account_id)
            .map_err(|error| error.to_string())?;
        self.refresh_backoff.lock().forget(account_id);
        self.pending_cleanups.lock().insert(account_id.to_string());
        self.finish_pending_cleanups();
        Ok(())
    }

    fn finish_pending_cleanups(&self) {
        let pending: Vec<String> = self.pending_cleanups.lock().iter().cloned().collect();
        for id in pending {
            // An account that came back (a sync brought it again) keeps what it has now.
            if self.store.get(&id).is_none() {
                let failures: Vec<String> = [
                    self.account_order.remove(&id),
                    self.alerts.remove(&id),
                    self.buckets.cleanup_account(&id),
                    self.history.remove_account(&id),
                ]
                .into_iter()
                .filter_map(Result::err)
                .collect();
                if !failures.is_empty() {
                    crate::diagnostics::warn(&format!(
                        "Part of a removed account's data could not be deleted yet; it is tried again with the next removal: {}",
                        failures.join("; ")
                    ));
                    continue;
                }
            }
            self.pending_cleanups.lock().remove(&id);
        }
    }

    /// Forgets the transfer file this device made, and deletes it from `dir` (its cache folder) or,
    /// without one, from where it was written. A failure is logged: the file is encrypted, and it
    /// is tried again at the next start.
    pub(crate) fn discard_outgoing_file(&self, dir: Option<&Path>) {
        let written = self.pairing_file_outgoing.lock().take();
        let Some(dir) = dir.or_else(|| written.as_deref().and_then(Path::parent)) else {
            return;
        };
        if let Err(error) = crate::pairing::outgoing_file::remove(dir) {
            crate::diagnostics::warn(&format!(
                "Deleting a transfer file failed: {}",
                crate::diagnostics::command_error(error)
            ));
        }
    }

    /// Removes every account with its saved sign-in, then what is left over: bucket groups, the
    /// account order, alert settings, the usage history, the deleted-account list, the transfer
    /// file, the account backup, files set aside as unreadable, the log, and all settings. Accounts go one at a time, each removed as `remove_account` does, so a failure part-way leaves
    /// the rest of the data as it was and can simply be tried again.
    pub async fn delete_all_local_data(&self) -> Result<(), String> {
        // The in-app sign-in session is cleared once, at the end, or before giving up when a
        // removal fails after others succeeded.
        let mut removed_any = false;
        for account in self.store.list() {
            if let Err(error) = self.remove_account_keeping_session(&account.id).await {
                if removed_any {
                    self.clear_provider_sign_in_session();
                }
                return Err(error);
            }
            removed_any = true;
        }
        self.store.clear_tombstones();
        self.account_order.clear()?;
        self.alerts.clear()?;
        self.buckets.clear()?;
        self.history.clear()?;
        // A pairing under way, and the sign-ins it holds in memory or in its transfer file.
        self.pairing.cancel().await;
        self.pairing_options.write().reset();
        *self.pairing_file_received.lock() = None;
        *self.pairing_incoming.lock() = None;
        let outgoing = self
            .app_handle
            .read()
            .as_ref()
            .and_then(crate::pairing::outgoing_file::dir);
        self.discard_outgoing_file(outgoing.as_deref());
        // What the accounts were in: the backup, files set aside as unreadable, and the log.
        self.store.remove_leftovers()?;
        crate::diagnostics::clear_log()?;
        self.settings.reset()?;
        #[cfg(target_os = "ios")]
        if let Some(app) = self.app_handle.read().clone() {
            use tauri::Manager;
            if let Ok(data_dir) = app.path().app_data_dir() {
                crate::platform::ios_files::clear_downloads_bookmark(&data_dir);
            }
        }
        // Once for every removal above, and also when nothing was stored: a
        // sign-in can leave cookies without an account.
        self.clear_provider_sign_in_session();
        Ok(())
    }

    pub async fn persist_connected_account(
        &self,
        account: Account,
        secret: &ProviderSecret,
    ) -> Result<Account, StoreError> {
        let lock = self.account_lock(&account.id);
        let _guard = lock.lock().await;
        self.store.persist_account(account, secret)
    }

    /// Like [`Self::persist_connected_account`], but builds the secret from the
    /// one stored now (`None` when there is none or it cannot be read), under
    /// the account lock. A flow that keeps fields it does not own, such as an
    /// API-key reconnect keeping the Cloud sign-in, uses this so a token a
    /// refresh rotated meanwhile is not replaced by an earlier copy.
    pub async fn persist_connected_account_from_current<F>(
        &self,
        account: Account,
        build: F,
    ) -> Result<Account, StoreError>
    where
        F: FnOnce(Option<ProviderSecret>) -> ProviderSecret,
    {
        let lock = self.account_lock(&account.id);
        let _guard = lock.lock().await;
        let current = crate::store::load_provider_secret(&account.id).ok();
        let secret = build(current);
        self.store.persist_account(account, &secret)
    }
}

fn load_with_metadata_recovery<T, F>(data_dir: &Path, file_name: &str, load: F) -> Result<T, String>
where
    F: Fn() -> Result<T, String>,
{
    match load() {
        Ok(value) => Ok(value),
        Err(original_error) => {
            let Some(quarantined_path) = quarantine_metadata_file(data_dir, file_name)? else {
                return Err(original_error);
            };
            load().map_err(|recovery_error| {
                format!(
                    "Unable to recover {file_name} after moving the unreadable file to {}. Original error: {original_error}. Recovery error: {recovery_error}",
                    quarantined_path.display()
                )
            })
        }
    }
}

pub(crate) fn quarantine_metadata_file(
    data_dir: &Path,
    file_name: &str,
) -> Result<Option<PathBuf>, String> {
    let source = data_dir.join(file_name);
    if !source.exists() {
        return Ok(None);
    }

    for index in 0..1000 {
        let suffix = if index == 0 {
            "invalid".to_string()
        } else {
            format!("invalid-{index}")
        };
        let destination = data_dir.join(format!("{file_name}.{suffix}"));
        if destination.exists() {
            continue;
        }
        fs::rename(&source, &destination).map_err(|error| {
            format!(
                "Unable to preserve unreadable startup metadata {}: {error}",
                source.display()
            )
        })?;
        return Ok(Some(destination));
    }

    Err(format!(
        "Unable to preserve unreadable startup metadata {} because too many quarantine files already exist.",
        source.display()
    ))
}

#[cfg(test)]
mod tests;
