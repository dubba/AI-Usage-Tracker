//! Removes saved sign-ins whose account is gone (N-05, F-18).
//!
//! Removing an account deletes its entries (`legacy_cleanup`), but entries outlived their account
//! when that failed, when an older version had no such clean-up, when the app stopped between
//! saving a sign-in and saving its account, and as leftover pieces of the old split format. They
//! hold real refresh tokens that nothing uses. Each launch lists the entry *names* under both
//! services (never a secret) and deletes the account entries whose account no longer exists.
//!
//! Only a trustworthy account list may decide that. The sweep does nothing unless `accounts.json`
//! itself was read (not its backup), no unreadable copy of it was set aside
//! (`accounts.json.invalid*`), and at least one account exists. Ids in `accounts.json.bak` are kept
//! too. It runs in the background after launch, when a sign-in or an import may already be saving a
//! new entry (its account is added to the list only after that). [`SavedThisRun`] keeps the two
//! apart: a save names its account first, and the sweep never deletes an entry of an account named
//! there. The old Paseo Bridge token (deleted by `forget_bridge_token`) and anything
//! that is not an account entry are never touched.
#![cfg_attr(
    not(any(
        test,
        all(
            any(target_os = "macos", target_os = "ios", windows),
            not(debug_assertions)
        )
    )),
    allow(dead_code)
)]

use super::keyring_store::{CREDENTIAL_SERVICE, LEGACY_CREDENTIAL_SERVICE};
use super::legacy_cleanup::CredentialBackend;
use parking_lot::Mutex;
use std::collections::HashSet;
use std::path::Path;
use std::sync::LazyLock;

const SERVICES: [&str; 2] = [CREDENTIAL_SERVICE, LEGACY_CREDENTIAL_SERVICE];
const ACCOUNT_PREFIX: &str = "account:";
const CHUNK_MARKER: &str = ":chunk:";

/// The accounts whose sign-in this run of the app has saved, or is saving.
#[derive(Default)]
pub(crate) struct SavedThisRun(Mutex<HashSet<String>>);

pub(crate) static SAVED_THIS_RUN: LazyLock<SavedThisRun> = LazyLock::new(SavedThisRun::default);

impl SavedThisRun {
    /// Call before writing anything for `account_id`. If the sweep is deleting an entry right now
    /// this waits for that one deletion.
    pub(crate) fn note(&self, account_id: &str) {
        let mut saved = self.0.lock();
        if !saved.contains(account_id) {
            saved.insert(account_id.to_string());
        }
    }

    /// Runs `delete` unless the account's sign-in was saved in this run. A save cannot begin
    /// while `delete` runs.
    fn unless_saved<T>(&self, account_id: &str, delete: impl FnOnce() -> T) -> Option<T> {
        let saved = self.0.lock();
        (!saved.contains(account_id)).then(delete)
    }
}

/// Lists the user names saved under a service. Never reads a secret.
pub(crate) trait CredentialNames {
    /// `None` when the list cannot be read; an empty list when there are none.
    fn users(&self, service: &str) -> Option<Vec<String>>;
}

/// The account an entry belongs to: `account:{id}` or `account:{id}:chunk:{generation}:{index}`.
/// `None` for anything else, such as the bridge token.
fn account_of(user: &str) -> Option<&str> {
    let rest = user.strip_prefix(ACCOUNT_PREFIX)?;
    let id = rest.split_once(CHUNK_MARKER).map_or(rest, |(id, _)| id);
    let valid = (1..=64).contains(&id.len())
        && id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-');
    valid.then_some(id)
}

/// The account ids whose entries must stay, or `None` when the account list cannot be trusted
/// enough to delete anything.
pub(crate) fn ids_to_keep(data_dir: &Path, live_ids: &[String]) -> Option<HashSet<String>> {
    // A copy built with another identifier shares the service names, not the account list.
    if !crate::store::installation::owns_shared_credentials(data_dir) {
        return None;
    }
    if live_ids.is_empty() || !data_dir.join("accounts.json").is_file() {
        return None;
    }
    let set_aside = std::fs::read_dir(data_dir).ok()?.flatten().any(|entry| {
        entry
            .file_name()
            .to_str()
            .is_some_and(|name| name.starts_with("accounts.json.invalid"))
    });
    if set_aside {
        return None;
    }
    let mut keep: HashSet<String> = live_ids.iter().cloned().collect();
    // The backup can only add ids. One that cannot be read adds none; the live list decides.
    if let Ok(raw) = std::fs::read_to_string(data_dir.join("accounts.json.bak")) {
        if let Ok(backup) = serde_json::from_str::<serde_json::Value>(&raw) {
            let ids = backup["accounts"].as_array().into_iter().flatten();
            keep.extend(ids.filter_map(|account| account["id"].as_str().map(str::to_string)));
        }
    }
    Some(keep)
}

/// What a sweep did.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct SweepReport {
    pub deleted: usize,
    pub failed: usize,
    /// Services whose entries could not be listed, so nothing there was looked at.
    pub unlisted: usize,
}

/// Deletes every account entry, under both services, whose account is not in `keep` and was not
/// saved in this run.
pub(crate) fn sweep(
    store: &(impl CredentialNames + CredentialBackend),
    keep: &HashSet<String>,
    saved: &SavedThisRun,
) -> SweepReport {
    let mut report = SweepReport::default();
    for service in SERVICES {
        let Some(users) = store.users(service) else {
            report.unlisted += 1;
            continue;
        };
        for user in users {
            let Some(account) = account_of(&user) else {
                continue;
            };
            if keep.contains(account) {
                continue;
            }
            match saved.unless_saved(account, || store.delete(service, &user)) {
                Some(Ok(())) => report.deleted += 1,
                Some(Err(_)) => report.failed += 1,
                None => {}
            }
        }
    }
    report
}

/// The OS store's entry names: Keychain items on Apple platforms, Credential Manager on Windows.
#[cfg(all(
    any(target_os = "macos", target_os = "ios", windows),
    not(debug_assertions)
))]
impl CredentialNames for super::legacy_cleanup::Keychain {
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    fn users(&self, service: &str) -> Option<Vec<String>> {
        use security_framework::item::{ItemClass, ItemSearchOptions, Limit};
        let mut query = ItemSearchOptions::new();
        // Attributes only: the item's data (the secret) is never requested.
        query
            .class(ItemClass::generic_password())
            .service(service)
            .load_attributes(true)
            .limit(Limit::All);
        match query.search() {
            Ok(results) => Some(
                results
                    .iter()
                    .filter_map(|result| result.simplify_dict()?.get("acct").cloned())
                    .collect(),
            ),
            Err(error) if error.code() == -25300 /* errSecItemNotFound */ => Some(Vec::new()),
            Err(_) => None,
        }
    }

    #[cfg(windows)]
    fn users(&self, service: &str) -> Option<Vec<String>> {
        // keyring names a Windows credential `{user}.{service}`.
        let suffix = format!(".{service}");
        let targets = super::uninstall::windows::generic_credential_targets()?;
        Some(
            targets
                .into_iter()
                .filter(|target| super::uninstall::is_app_credential_target(target, &[service]))
                .filter_map(|target| target.strip_suffix(&suffix).map(str::to_string))
                .collect(),
        )
    }
}

/// Runs the sweep for the account list loaded from `data_dir`. Called once after launch
/// (`backend::housekeeping`).
#[cfg(all(
    any(target_os = "macos", target_os = "ios", windows),
    not(debug_assertions)
))]
pub(crate) fn sweep_orphaned_credentials(data_dir: &Path, live_ids: &[String]) {
    let Some(keep) = ids_to_keep(data_dir, live_ids) else {
        return;
    };
    let report = sweep(&super::legacy_cleanup::Keychain, &keep, &SAVED_THIS_RUN);
    if report.deleted > 0 || report.failed > 0 {
        crate::diagnostics::info(&format!(
            "Removed {} saved sign-in entries that belonged to no account ({} could not be removed)",
            report.deleted, report.failed
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::StoreError;
    use std::cell::RefCell;
    use std::collections::BTreeMap;

    /// An in-memory store of `(service, user)` names.
    #[derive(Default)]
    struct Names {
        entries: RefCell<BTreeMap<(String, String), ()>>,
        unlistable: Option<&'static str>,
        undeletable: Option<&'static str>,
    }

    impl Names {
        fn with(entries: &[(&str, &str)]) -> Self {
            let names = Self::default();
            for (service, user) in entries {
                names
                    .entries
                    .borrow_mut()
                    .insert((service.to_string(), user.to_string()), ());
            }
            names
        }
        fn left(&self) -> Vec<(String, String)> {
            self.entries.borrow().keys().cloned().collect()
        }
    }

    impl CredentialNames for Names {
        fn users(&self, service: &str) -> Option<Vec<String>> {
            if self.unlistable == Some(service) {
                return None;
            }
            Some(
                self.entries
                    .borrow()
                    .keys()
                    .filter(|(s, _)| s == service)
                    .map(|(_, user)| user.clone())
                    .collect(),
            )
        }
    }

    impl CredentialBackend for Names {
        fn get(&self, _: &str, _: &str) -> Result<Option<String>, StoreError> {
            unreachable!("the sweep never reads a secret")
        }
        fn delete(&self, service: &str, user: &str) -> Result<(), StoreError> {
            if self.undeletable == Some(user) {
                return Err(StoreError::Credential("denied".into()));
            }
            self.entries
                .borrow_mut()
                .remove(&(service.to_string(), user.to_string()));
            Ok(())
        }
    }

    /// A data folder named like the shipped app's, inside a temporary parent.
    fn shipping_data_dir() -> (tempfile::TempDir, std::path::PathBuf) {
        let parent = tempfile::tempdir().unwrap();
        let dir = parent
            .path()
            .join(crate::store::installation::SHIPPING_IDENTIFIER);
        std::fs::create_dir(&dir).unwrap();
        (parent, dir)
    }

    fn keep(ids: &[&str]) -> HashSet<String> {
        ids.iter().map(|id| id.to_string()).collect()
    }

    const S: &str = CREDENTIAL_SERVICE;
    const L: &str = LEGACY_CREDENTIAL_SERVICE;

    #[test]
    fn entries_of_gone_accounts_are_removed_under_both_services() {
        let store = Names::with(&[
            (S, "account:live"),
            (S, "account:live:chunk:AbCdEfGhIjKlMnOp:0"),
            (S, "account:gone"),
            (S, "account:gone:chunk:AbCdEfGhIjKlMnOp:0"),
            (L, "account:gone"),
            (L, "account:older:chunk:AbCdEfGhIjKlMnOp:3"),
            (S, "bridge-api-token"),
            (L, "bridge-api-token"),
        ]);
        let report = sweep(&store, &keep(&["live"]), &SavedThisRun::default());
        assert_eq!(
            report,
            SweepReport {
                deleted: 4,
                failed: 0,
                unlisted: 0
            }
        );
        assert_eq!(
            store.left(),
            vec![
                (S.to_string(), "account:live".to_string()),
                (
                    S.to_string(),
                    "account:live:chunk:AbCdEfGhIjKlMnOp:0".to_string()
                ),
                (S.to_string(), "bridge-api-token".to_string()),
                (L.to_string(), "bridge-api-token".to_string()),
            ]
        );
    }

    /// A sign-in or import saves the entry first and the account after, so a sweep that runs in
    /// between sees an entry whose account it does not know.
    #[test]
    fn an_entry_saved_in_this_run_is_kept() {
        let store = Names::with(&[
            (S, "account:new"),
            (S, "account:new:chunk:AbCdEfGhIjKlMnOp:0"),
            (S, "account:gone"),
        ]);
        let saved = SavedThisRun::default();
        saved.note("new");
        let report = sweep(&store, &keep(&["live"]), &saved);
        assert_eq!((report.deleted, report.failed), (1, 0));
        assert!(!store
            .left()
            .contains(&(S.to_string(), "account:gone".into())));
        assert_eq!(store.left().len(), 2);
    }

    #[test]
    fn every_save_is_noted_before_it_is_written() {
        let id = "noted-before-written";
        let secret = crate::model::ProviderSecret::Grok(crate::model::GrokSecret {
            cookie_header: Some("sso=x".into()),
        });
        let result = crate::store::credentials::save_provider_secret_with(id, &secret, |id, _| {
            // What a sweep would find at this moment.
            assert!(SAVED_THIS_RUN.unless_saved(id, || ()).is_none());
            Err(StoreError::Credential("denied".into()))
        });
        assert!(result.is_err());
        // A failed save may still have written part of the entry, and is tried again.
        assert!(SAVED_THIS_RUN.unless_saved(id, || ()).is_none());
        assert!(SAVED_THIS_RUN.unless_saved("never-saved", || ()).is_some());
    }

    #[test]
    fn a_save_waits_for_a_deletion_that_has_begun() {
        let saved = SavedThisRun::default();
        saved.unless_saved("a", || assert!(saved.0.try_lock().is_none()));
    }

    #[test]
    fn names_that_are_not_account_entries_are_never_touched() {
        let store = Names::with(&[
            (S, "bridge-api-token"),
            (S, "something-else"),
            (S, "account:"),
            (S, "account:has space"),
            (S, "account:../x"),
        ]);
        let before = store.left();
        assert_eq!(
            sweep(&store, &keep(&["live"]), &SavedThisRun::default()).deleted,
            0
        );
        assert_eq!(store.left(), before);
        assert_eq!(account_of("account:abc-1_2"), Some("abc-1_2"));
        assert_eq!(account_of("account:abc:chunk:g:0"), Some("abc"));
        assert_eq!(account_of(&format!("account:{}", "a".repeat(65))), None);
    }

    #[test]
    fn a_failure_is_counted_and_the_rest_still_runs() {
        let mut store = Names::with(&[(S, "account:a"), (S, "account:b"), (L, "account:c")]);
        store.undeletable = Some("account:a");
        let report = sweep(&store, &keep(&["live"]), &SavedThisRun::default());
        assert_eq!(
            report,
            SweepReport {
                deleted: 2,
                failed: 1,
                unlisted: 0
            }
        );

        let mut store = Names::with(&[(S, "account:a"), (L, "account:c")]);
        store.unlistable = Some(S);
        let report = sweep(&store, &keep(&["live"]), &SavedThisRun::default());
        assert_eq!(
            report,
            SweepReport {
                deleted: 1,
                failed: 0,
                unlisted: 1
            }
        );
        assert_eq!(store.left(), vec![(S.to_string(), "account:a".to_string())]);
    }

    #[test]
    fn an_untrusted_account_list_deletes_nothing() {
        let (_parent, dir) = shipping_data_dir();
        let live = vec!["live".to_string()];
        // No accounts.json (a fresh install, or the list came from the backup).
        assert_eq!(ids_to_keep(&dir, &live), None);
        std::fs::write(dir.join("accounts.json"), "{}").unwrap();
        // No accounts at all: removal already cleaned up, and an empty list is the riskiest guess.
        assert_eq!(ids_to_keep(&dir, &[]), None);
        assert_eq!(ids_to_keep(&dir, &live), Some(keep(&["live"])));
        // An unreadable list was set aside this launch or an earlier one.
        std::fs::write(dir.join("accounts.json.invalid-2"), "x").unwrap();
        assert_eq!(ids_to_keep(&dir, &live), None);
    }

    #[test]
    fn a_copy_with_another_identifier_deletes_nothing() {
        // A QA or benchmark build: its own (valid) account list says nothing about the real
        // app's saved sign-ins, which share the service names.
        let parent = tempfile::tempdir().unwrap();
        let dir = parent.path().join("com.dubba.ai.usage.tracker.check");
        std::fs::create_dir(&dir).unwrap();
        std::fs::write(dir.join("accounts.json"), "{}").unwrap();
        assert_eq!(ids_to_keep(&dir, &["live".to_string()]), None);
    }

    #[test]
    fn ids_in_the_backup_are_kept_too() {
        let (_parent, dir) = shipping_data_dir();
        std::fs::write(dir.join("accounts.json"), "{}").unwrap();
        std::fs::write(
            dir.join("accounts.json.bak"),
            r#"{"version":2,"accounts":[{"id":"older"},{"id":"live"}]}"#,
        )
        .unwrap();
        assert_eq!(
            ids_to_keep(&dir, &["live".to_string()]),
            Some(keep(&["live", "older"]))
        );
        // A broken backup adds nothing and does not stop the sweep.
        std::fs::write(dir.join("accounts.json.bak"), "not json").unwrap();
        assert_eq!(
            ids_to_keep(&dir, &["live".to_string()]),
            Some(keep(&["live"]))
        );
    }

    #[test]
    fn the_sweep_runs_after_launch_and_knows_what_was_saved_since() {
        let backend = include_str!("../../backend.rs");
        let sweep_at = backend
            .find("crate::store::sweep_orphaned_credentials(")
            .expect("housekeeping runs the sweep");
        // In housekeeping, which only a launch with a window starts, never on the way to the
        // first window or in a phone's background refresh.
        assert!(sweep_at > backend.find("fn housekeeping").unwrap());
        assert!(sweep_at < backend.find("fn background_state").unwrap());
        assert_eq!(backend.matches("housekeeping(&state").count(), 1);
        let source = include_str!("orphan_sweep.rs");
        let production = &source[..source.find("#[cfg(test)]\nmod tests").unwrap()];
        assert!(production.contains("&keep, &SAVED_THIS_RUN)"));
        // Names only: the secret is never requested.
        assert!(!production.contains("load_data(true)"));
        assert!(!production.contains("get_password"));
    }
}
