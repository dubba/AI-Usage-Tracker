//! Set-up shared by the backend's tests.

use crate::{
    model::{Account, OAuthSecret, Provider, ProviderSecret},
    state::AppState,
};
use std::{ops::Deref, path::Path, sync::Arc};

/// An app on its own data folder, which is deleted with it. Use it like the `Arc<AppState>` it
/// holds.
pub struct TestApp {
    state: Arc<AppState>,
    dir: tempfile::TempDir,
}

impl TestApp {
    pub fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let state = Arc::new(AppState::new(dir.path().to_path_buf()).unwrap());
        Self { state, dir }
    }

    /// The data folder.
    pub fn path(&self) -> &Path {
        self.dir.path()
    }

    /// Connects an account the way a finished sign-in does.
    pub async fn connect(&self, account: Account, secret: ProviderSecret) {
        self.persist_connected_account(account, &secret)
            .await
            .unwrap();
    }
}

impl Deref for TestApp {
    type Target = Arc<AppState>;

    fn deref(&self) -> &Self::Target {
        &self.state
    }
}

/// An account as a sign-in to `provider` leaves it.
pub fn account(provider: Provider, id: &str, label: &str, email: &str) -> Account {
    let now = crate::model::now_rfc3339();
    Account {
        id: id.into(),
        label: label.into(),
        provider,
        email: Some(email.into()),
        created_at: now.clone(),
        updated_at: now,
        ..Account::for_test()
    }
}

/// Tokens that expire at once and can be told apart by their tag.
pub fn oauth_secret(tag: &str) -> OAuthSecret {
    OAuthSecret {
        access_token: format!("access-{tag}"),
        refresh_token: format!("refresh-{tag}"),
        id_token: None,
        expires_at: 0,
    }
}
