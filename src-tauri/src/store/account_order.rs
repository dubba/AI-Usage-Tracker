use crate::{
    model::Account,
    page_events::SnapshotChanges,
    store::json_file::{change_then_save, JsonFileStore},
};
use parking_lot::RwLock;
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    path::Path,
    sync::Arc,
};

const ORDER_FILE_NAME: &str = "account-order.json";

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct AccountOrderFile {
    version: u32,
    account_ids: Vec<String>,
}

pub struct AccountOrderStore {
    file: JsonFileStore<AccountOrderFile>,
    account_ids: RwLock<Vec<String>>,
    /// Told of every change but the tidying in `apply`, which the dashboard read making it sees.
    pub(crate) changes: Arc<SnapshotChanges>,
}

impl AccountOrderStore {
    pub fn load(data_dir: &Path) -> Result<Self, String> {
        let (file, saved) = JsonFileStore::<AccountOrderFile>::open(
            data_dir,
            ORDER_FILE_NAME,
            "Unable to read saved account order",
        )?;
        Ok(Self {
            file,
            account_ids: RwLock::new(saved.account_ids),
            changes: Arc::default(),
        })
    }

    pub fn apply(&self, accounts: Vec<Account>) -> Result<Vec<Account>, String> {
        let (ordered, normalized_ids) = order_accounts(&self.account_ids.read(), accounts);
        if *self.account_ids.read() != normalized_ids {
            // Every dashboard read comes here, so the write lock is taken only when the saved
            // order needs updating (an account was added or removed).
            self.change(|ids| Ok((*ids != normalized_ids).then(|| *ids = normalized_ids)))?;
        }
        Ok(ordered)
    }

    pub fn save(
        &self,
        requested_ids: Vec<String>,
        accounts: Vec<Account>,
    ) -> Result<Vec<Account>, String> {
        if requested_ids.len() != accounts.len() {
            return Err(
                "The account order must include every connected account exactly once.".into(),
            );
        }

        let expected = accounts
            .iter()
            .map(|account| account.id.as_str())
            .collect::<HashSet<_>>();
        let requested = requested_ids
            .iter()
            .map(String::as_str)
            .collect::<HashSet<_>>();
        if requested.len() != requested_ids.len() || requested != expected {
            return Err(
                "The account order contains a duplicate, missing, or unknown account.".into(),
            );
        }

        self.change(|ids| {
            *ids = requested_ids;
            Ok(Some(()))
        })?;
        self.changes.record();
        self.apply(accounts)
    }

    pub fn snapshot_ids(&self) -> Vec<String> {
        self.account_ids.read().clone()
    }

    pub fn remove(&self, account_id: &str) -> Result<(), String> {
        let removed = self.change(|ids| {
            let before = ids.len();
            ids.retain(|candidate| candidate != account_id);
            Ok((ids.len() != before).then_some(()))
        })?;
        if removed.is_some() {
            self.changes.record();
        }
        Ok(())
    }

    /// Forgets the saved order, including ids of accounts that no longer exist.
    pub fn clear(&self) -> Result<(), String> {
        if self
            .change(|ids| Ok((!ids.is_empty()).then(|| ids.clear())))?
            .is_some()
        {
            self.changes.record();
        }
        Ok(())
    }

    /// Changes the saved order, written before memory changes (`change_then_save`).
    fn change(
        &self,
        change: impl FnOnce(&mut Vec<String>) -> Result<Option<()>, String>,
    ) -> Result<Option<()>, String> {
        change_then_save(
            &self.account_ids,
            |ids| {
                self.file.save(&AccountOrderFile {
                    version: 1,
                    account_ids: ids.clone(),
                })
            },
            change,
        )
    }
}

/// `accounts` in the saved order, then any the order does not list, oldest first; and the ids in
/// that order, which is what the saved order should become.
fn order_accounts(saved: &[String], accounts: Vec<Account>) -> (Vec<Account>, Vec<String>) {
    let mut account_by_id = accounts
        .into_iter()
        .map(|account| (account.id.clone(), account))
        .collect::<HashMap<_, _>>();
    let mut ordered = Vec::with_capacity(account_by_id.len());
    let mut normalized_ids = Vec::with_capacity(account_by_id.len());

    for account_id in saved {
        if let Some(account) = account_by_id.remove(account_id) {
            normalized_ids.push(account.id.clone());
            ordered.push(account);
        }
    }

    let mut remaining = account_by_id.into_values().collect::<Vec<_>>();
    remaining.sort_by(|left, right| {
        left.created_at
            .cmp(&right.created_at)
            .then_with(|| left.id.cmp(&right.id))
    });
    for account in remaining {
        normalized_ids.push(account.id.clone());
        ordered.push(account);
    }
    (ordered, normalized_ids)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{now_rfc3339, Provider};

    fn account(id: &str, label: &str) -> Account {
        account_at(id, label, &now_rfc3339())
    }

    fn account_at(id: &str, label: &str, created_at: &str) -> Account {
        Account {
            id: id.into(),
            label: label.into(),
            provider: Provider::Openai,
            created_at: created_at.into(),
            updated_at: created_at.into(),
            ..Account::for_test()
        }
    }

    #[test]
    fn saves_and_applies_requested_order() {
        let directory = tempfile::tempdir().unwrap();
        let store = AccountOrderStore::load(directory.path()).unwrap();
        let accounts = vec![account("a", "Alpha"), account("b", "Beta")];
        let ordered = store.save(vec!["b".into(), "a".into()], accounts).unwrap();
        assert_eq!(
            ordered
                .iter()
                .map(|account| account.id.as_str())
                .collect::<Vec<_>>(),
            vec!["b", "a"]
        );
    }

    #[test]
    fn an_order_that_cannot_be_saved_changes_nothing() {
        let directory = tempfile::tempdir().unwrap();
        let store = AccountOrderStore::load(directory.path()).unwrap();
        let accounts = vec![account("a", "A"), account("b", "B")];
        store
            .save(vec!["b".into(), "a".into()], accounts.clone())
            .unwrap();
        let path = directory.path().join(ORDER_FILE_NAME);
        std::fs::remove_file(&path).unwrap();
        std::fs::create_dir(&path).unwrap();

        assert!(store.save(vec!["a".into(), "b".into()], accounts).is_err());
        assert!(store.remove("b").is_err());
        assert_eq!(store.snapshot_ids(), ["b", "a"]);
    }

    #[test]
    fn rejects_duplicate_ids() {
        let directory = tempfile::tempdir().unwrap();
        let store = AccountOrderStore::load(directory.path()).unwrap();
        let accounts = vec![account("a", "Alpha"), account("b", "Beta")];
        assert!(store.save(vec!["a".into(), "a".into()], accounts).is_err());
    }

    #[test]
    fn appends_unknown_accounts_oldest_first() {
        let directory = tempfile::tempdir().unwrap();
        let store = AccountOrderStore::load(directory.path()).unwrap();
        let first = account_at("a", "Zed", "2026-01-01T00:00:00Z");
        store.save(vec!["a".into()], vec![first.clone()]).unwrap();
        let newer = account_at("c", "Alpha", "2026-03-01T00:00:00Z");
        let older_new = account_at("b", "Beta", "2026-02-01T00:00:00Z");
        let ordered = store.apply(vec![newer, first, older_new]).unwrap();
        assert_eq!(
            ordered
                .iter()
                .map(|account| account.id.as_str())
                .collect::<Vec<_>>(),
            vec!["a", "b", "c"]
        );
    }
}
