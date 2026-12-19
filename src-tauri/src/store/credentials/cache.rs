use crate::model::ProviderSecret;
use parking_lot::Mutex;
use std::{
    collections::HashMap,
    sync::{
        atomic::{AtomicU64, Ordering},
        LazyLock,
    },
    time::{Duration, Instant},
};
use zeroize::Zeroize;

/// The shortest time a clean secret stays in memory unused.
pub const SECRET_CACHE_MIN_TTL: Duration = Duration::from_secs(300);
/// Added to the refresh interval: the next scheduled refresh can start a little late (the
/// refresh loop's tick, a wave's slack) and must still find the secret cached.
pub const SECRET_CACHE_SLACK: Duration = Duration::from_secs(300);
/// How long, in seconds, a clean secret stays in memory after it was last used: the refresh
/// interval plus [`SECRET_CACHE_SLACK`]. Set from the settings (`keep_secrets_for_refresh_interval`).
static SECRET_CACHE_TTL_SECS: AtomicU64 = AtomicU64::new(
    crate::store::settings::DEFAULT_ACCOUNT_REFRESH_MINUTES * 60 + SECRET_CACHE_SLACK.as_secs(),
);

/// How long a clean secret stays in memory after it was last used.
pub fn secret_cache_ttl() -> Duration {
    Duration::from_secs(SECRET_CACHE_TTL_SECS.load(Ordering::Relaxed))
}

/// Keeps clean secrets cached from one scheduled refresh to the next: a refresh every `minutes`
/// then reads each sign-in from memory instead of the keychain or Keystore. A secret not used
/// for that long is dropped and zeroized; removing an account drops it at once.
pub fn keep_secrets_for_refresh_interval(minutes: u64) {
    SECRET_CACHE_TTL_SECS.store(
        ttl_for_refresh_interval(minutes).as_secs(),
        Ordering::Relaxed,
    );
}

pub(crate) fn ttl_for_refresh_interval(minutes: u64) -> Duration {
    Duration::from_secs(minutes.saturating_mul(60))
        .saturating_add(SECRET_CACHE_SLACK)
        .max(SECRET_CACHE_MIN_TTL)
}

pub(crate) struct CachedSecret {
    pub(in crate::store) secret: ProviderSecret,
    pub(in crate::store) cached_at: Instant,
    /// True while this secret has not been durably written to the native
    /// store. Refresh tokens rotate, so the previous stored value may already
    /// be revoked: a dirty entry must outlive the cache TTL and be retried,
    /// otherwise a failed write would strand the account.
    pub(in crate::store) dirty: bool,
}

pub(crate) static SECRET_CACHE: LazyLock<Mutex<HashMap<String, CachedSecret>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

pub(crate) fn prune_secret_cache(cache: &mut HashMap<String, CachedSecret>) {
    let ttl = secret_cache_ttl();
    cache.retain(|_, entry| entry.dirty || entry.cached_at.elapsed() < ttl);
}

/// The cached secret, if any. Using it keeps it cached for another TTL, so an account refreshed
/// on schedule is read from the native store once, not on every refresh.
pub(crate) fn cached_secret(account_id: &str) -> Option<ProviderSecret> {
    let mut cache = SECRET_CACHE.lock();
    prune_secret_cache(&mut cache);
    cache.get_mut(account_id).map(|entry| {
        entry.cached_at = Instant::now();
        entry.secret.clone()
    })
}

/// True only when `secret` is cached and already persisted, so a save can be
/// skipped. A dirty entry always needs another write attempt.
pub(crate) fn cached_secret_is_clean(account_id: &str, secret: &ProviderSecret) -> bool {
    let mut cache = SECRET_CACHE.lock();
    prune_secret_cache(&mut cache);
    cache
        .get(account_id)
        .is_some_and(|entry| !entry.dirty && &entry.secret == secret)
}

pub(crate) fn remember_secret(account_id: &str, secret: ProviderSecret) {
    // A clean read from the native store must never overwrite a newer secret
    // that is still waiting to be written.
    if SECRET_CACHE
        .lock()
        .get(account_id)
        .is_some_and(|entry| entry.dirty)
    {
        return;
    }
    remember_secret_with_state(account_id, secret, false);
}

pub(crate) fn remember_secret_with_state(account_id: &str, secret: ProviderSecret, dirty: bool) {
    let mut cache = SECRET_CACHE.lock();
    prune_secret_cache(&mut cache);
    cache.insert(
        account_id.to_string(),
        CachedSecret {
            secret,
            cached_at: Instant::now(),
            dirty,
        },
    );
}

pub(crate) fn mark_secret_clean(account_id: &str, secret: &ProviderSecret) {
    let mut cache = SECRET_CACHE.lock();
    if let Some(entry) = cache.get_mut(account_id) {
        // Only clear the flag if no newer secret replaced ours meanwhile.
        if &entry.secret == secret {
            entry.dirty = false;
            entry.cached_at = Instant::now();
        }
    }
}

pub(crate) fn forget_secret(account_id: &str) {
    let mut cache = SECRET_CACHE.lock();
    if let Some(mut entry) = cache.remove(account_id) {
        entry.secret.zeroize();
    }
}

impl Drop for CachedSecret {
    fn drop(&mut self) {
        self.secret.zeroize();
    }
}
