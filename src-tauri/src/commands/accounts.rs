use super::error::CommandResult;
use super::validate_label;
use crate::{
    model::{Account, DashboardSnapshot},
    state::AppState,
    usage,
};
use chrono::Utc;
use std::sync::Arc;
use tauri::{AppHandle, State};

#[tauri::command]
pub async fn get_dashboard_snapshot(
    state: State<'_, Arc<AppState>>,
) -> CommandResult<DashboardSnapshot> {
    crate::perf::note_first_snapshot_request();
    // Before anything is read, so the answer has at least the changes this version counts.
    let version = state.snapshot_changes.version();
    let accounts = state
        .account_order
        .apply(state.store.list())
        .map_err(crate::diagnostics::command_error)?;
    let buckets = state.buckets.list();
    let protection = retry_credential_sealing(state.inner()).await;
    let unprotected_account_ids = accounts
        .iter()
        .filter(|account| protection.account_ids.iter().any(|id| id == &account.id))
        .map(|account| account.id.clone())
        .collect();
    Ok(DashboardSnapshot {
        version,
        accounts,
        buckets,
        unprotected_credentials: protection.failed,
        unprotected_account_ids,
    })
}

/// Sign-ins still stored unencrypted, and which accounts they belong to.
pub(crate) struct CredentialProtection {
    failed: usize,
    account_ids: Vec<String>,
}

/// While any saved sign-in is still unencrypted, each dashboard load and each
/// tick of the refresh loop tries to seal it again. A keystore that was briefly
/// unavailable at startup then fixes itself, and the account resumes. A failed
/// seal leaves the plain file in place but unused (see
/// `credential_file::read_credential_file`).
pub(crate) async fn retry_credential_sealing(state: &Arc<AppState>) -> CredentialProtection {
    let remaining = state.unprotected_credentials();
    if remaining == 0 {
        return CredentialProtection {
            failed: 0,
            account_ids: Vec::new(),
        };
    }
    let report = tauri::async_runtime::spawn_blocking(crate::store::upgrade_plaintext_credentials)
        .await
        .ok();
    let (failed, account_ids) = match report {
        Some(report) => (report.failed, report.failed_accounts),
        None => (remaining, state.unprotected_account_ids()),
    };
    state.set_unprotected_credentials(failed, account_ids.clone());
    CredentialProtection {
        failed,
        account_ids,
    }
}

#[tauri::command]
pub async fn refresh_account(
    state: State<'_, Arc<AppState>>,
    account_id: String,
) -> CommandResult<Account> {
    usage::refresh_account(state.inner().clone(), &account_id)
        .await
        .map_err(Into::into)
}

#[tauri::command]
pub async fn use_limit_reset(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    account_id: String,
    grant_id: String,
) -> CommandResult<Account> {
    // A native dialog, outside the page, decides. The page's own confirmation
    // explains the account and what would come back; page code cannot answer
    // this one, and nothing is spent until it is confirmed.
    if !crate::confirm::ask(&app, &crate::confirm::USE_LIMIT_RESET).await {
        return Err(crate::confirm::USE_LIMIT_RESET.cancelled.into());
    }
    usage::use_limit_reset(state.inner().clone(), &account_id, &grant_id)
        .await
        .map_err(Into::into)
}

#[tauri::command]
pub async fn refresh_all(state: State<'_, Arc<AppState>>) -> CommandResult<Vec<Account>> {
    Ok(usage::refresh_all(state.inner().clone()).await)
}

/// Refreshes the accounts that are due at the interval in Settings and not backing off (see
/// `health::accounts_due_for_refresh`). The frontend calls it when the window comes back into
/// view, so usage that went out of date while it was hidden is fetched at once; an account the
/// refresh loop is already refreshing is joined, not asked twice. Returns whether it refreshed.
#[tauri::command]
pub async fn refresh_if_due(state: State<'_, Arc<AppState>>) -> CommandResult<bool> {
    Ok(usage::refresh_due(state.inner().clone(), Utc::now()).await > 0)
}

#[tauri::command]
pub async fn reorder_accounts(
    state: State<'_, Arc<AppState>>,
    account_ids: Vec<String>,
) -> CommandResult<Vec<Account>> {
    let state = state.inner().clone();
    super::on_blocking_thread(move || {
        state
            .account_order
            .save(account_ids, state.store.list())
            .map_err(crate::diagnostics::command_error)
            .map_err(Into::into)
    })
    .await
}

#[tauri::command]
pub async fn rename_account(
    state: State<'_, Arc<AppState>>,
    account_id: String,
    label: String,
) -> CommandResult<Account> {
    let label = validate_label(&label)?;
    let state = state.inner().clone();
    super::on_blocking_thread(move || {
        state
            .store
            // A legacy default name ("Codex/GPT") is stored as the current one, as every start
            // would rewrite it anyway (`usage_core::legacy`).
            .mutate(&account_id, |account| {
                account.label = usage_core::legacy::current_label(&account.provider, &label)
            })
            .map_err(crate::diagnostics::command_error)
            .map_err(Into::into)
    })
    .await
}

/// Removes the accounts whose saved sign-in is still unencrypted, after the
/// user chose to sign in to them again rather than keep retrying. Only the
/// accounts the last seal pass reported are removed, never any other.
#[tauri::command]
pub async fn remove_unprotected_accounts(
    state: State<'_, Arc<AppState>>,
) -> CommandResult<Vec<String>> {
    let ids = state.unprotected_account_ids();
    let mut removed = Vec::new();
    for id in ids {
        state.remove_account(&id).await?;
        removed.push(id);
    }
    retry_credential_sealing(state.inner()).await;
    Ok(removed)
}

#[tauri::command]
pub async fn remove_account(
    state: State<'_, Arc<AppState>>,
    account_id: String,
) -> CommandResult<()> {
    state.remove_account(&account_id).await.map_err(Into::into)
}
