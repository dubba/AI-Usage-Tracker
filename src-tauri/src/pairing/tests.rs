use super::{
    crypto::{
        build_transcript, compute_confirmation_tag, decrypt_payload, encrypt_payload,
        verify_confirmation_tag, PakeExchange, CONFIRM_RECEIVER_INFO, CONFIRM_SENDER_INFO,
        KEY_CONFIRM_HOST_INFO, KEY_CONFIRM_JOINER_INFO,
    },
    discovery::Sighting,
    payload::{create_export_payload, import_sync_payload},
    protocol::{
        read_frame, read_frame_limited, write_frame, AbortReason, DiscoveredHost,
        HANDSHAKE_INIT_LEN, MAX_FRAME_SIZE, MAX_PREAUTH_FRAME_SIZE, MSG_ABORT,
        MSG_ENCRYPTED_PAYLOAD, MSG_HANDSHAKE_INIT, MSG_HANDSHAKE_RESP, MSG_KEY_CONFIRM,
        MSG_ROLE_SELECT, MSG_ROLE_SELECT_RESP, MSG_TRANSFER_CONFIRM, PAKE_MESSAGE_LEN,
        ROLE_JOINER_SENDS, TRANSFER_ACCEPTED,
    },
    transport::{
        run_client_connector, run_host_listener, HostSession, LiveHosts, PairingEvent,
        RoleChannels, SessionChannels, MAX_CODE_ATTEMPTS, MAX_HOSTS_TRIED,
        MORE_ACCOUNTS_THAN_SHOWN, ROLES_DISAGREE, TOO_MANY_WRONG_CODES, WRONG_CODE,
    },
    PairingRole,
};
use crate::{
    model::{Account, Provider, ProviderSecret, ResetTarget},
    state::AppState,
    test_support::{account, oauth_secret, TestApp},
};
use chrono::Utc;
use std::{sync::Arc, time::Duration};
use tokio::{
    net::{TcpListener, TcpStream},
    sync::{mpsc, oneshot},
    time::timeout,
};
use uuid::Uuid;

#[test]
fn test_payload_encryption_and_tamper_detection() {
    let key = [42u8; 32];
    let transcript = b"transcript-test-aad";
    let plaintext = b"sensitive-credentials-and-tokens-here";

    let ciphertext = encrypt_payload(&key, transcript, plaintext).unwrap();
    assert_ne!(ciphertext, plaintext);

    // Decrypt with correct key & transcript
    let decrypted = decrypt_payload(&key, transcript, &ciphertext).unwrap();
    assert_eq!(*decrypted, plaintext);

    // Tampered ciphertext fails Poly1305 MAC
    let mut tampered_cipher = ciphertext.clone();
    tampered_cipher[30] ^= 0x01;
    assert!(decrypt_payload(&key, transcript, &tampered_cipher).is_err());

    // Tampered transcript (AAD mismatch) fails Poly1305 MAC
    let tampered_transcript = b"transcript-test-aad-tampered";
    assert!(decrypt_payload(&key, tampered_transcript, &ciphertext).is_err());

    // Wrong key fails
    let wrong_key = [99u8; 32];
    assert!(decrypt_payload(&wrong_key, transcript, &ciphertext).is_err());
}

#[tokio::test]
async fn test_framing_read_write() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();

    let server_task = tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.unwrap();
        let (msg_type, payload) = read_frame(&mut socket).await.unwrap();
        assert_eq!(msg_type, MSG_HANDSHAKE_INIT);
        assert_eq!(payload, b"hello-frame");

        write_frame(&mut socket, MSG_HANDSHAKE_RESP, b"ack-frame")
            .await
            .unwrap();
    });

    let mut client = TcpStream::connect(addr).await.unwrap();
    write_frame(&mut client, MSG_HANDSHAKE_INIT, b"hello-frame")
        .await
        .unwrap();

    let (resp_type, resp_payload) = read_frame(&mut client).await.unwrap();
    assert_eq!(resp_type, MSG_HANDSHAKE_RESP);
    assert_eq!(resp_payload, b"ack-frame");

    server_task.await.unwrap();
}

#[tokio::test]
async fn preauth_frame_cap_rejects_oversized_frames() {
    use std::io::Cursor;

    // Frame of exactly MAX_PREAUTH_FRAME_SIZE (1024 bytes: 1 type byte + 1023 payload bytes)
    let mut valid_bytes = Vec::new();
    let frame_len = MAX_PREAUTH_FRAME_SIZE as u32;
    valid_bytes.extend_from_slice(&frame_len.to_be_bytes());
    valid_bytes.push(MSG_HANDSHAKE_INIT);
    valid_bytes.resize(4 + MAX_PREAUTH_FRAME_SIZE, 0x42);

    let mut cursor = Cursor::new(&valid_bytes);
    let (msg_type, payload) = read_frame_limited(&mut cursor, MAX_PREAUTH_FRAME_SIZE)
        .await
        .expect("1024-byte frame must be accepted under MAX_PREAUTH_FRAME_SIZE");
    assert_eq!(msg_type, MSG_HANDSHAKE_INIT);
    assert_eq!(payload.len(), 1023);

    // Frame of MAX_PREAUTH_FRAME_SIZE + 1 (1025 bytes): rejected before reading payload
    let mut oversized_bytes = Vec::new();
    let over_len = (MAX_PREAUTH_FRAME_SIZE + 1) as u32;
    oversized_bytes.extend_from_slice(&over_len.to_be_bytes());
    oversized_bytes.push(MSG_HANDSHAKE_INIT);

    let mut cursor = Cursor::new(&oversized_bytes);
    let err = read_frame_limited(&mut cursor, MAX_PREAUTH_FRAME_SIZE)
        .await
        .expect_err("frame > 1024 bytes must be rejected under MAX_PREAUTH_FRAME_SIZE");
    assert!(
        err.contains("exceeds maximum allowed size 1024"),
        "error message must cite the limit: {err}"
    );

    // The same 1025-byte frame succeeds under the authenticated MAX_FRAME_SIZE budget
    let mut full_oversized = Vec::new();
    full_oversized.extend_from_slice(&over_len.to_be_bytes());
    full_oversized.push(MSG_HANDSHAKE_INIT);
    full_oversized.resize(4 + 1025, 0x42);

    let mut cursor = Cursor::new(&full_oversized);
    let (msg_type, payload) = read_frame_limited(&mut cursor, MAX_FRAME_SIZE)
        .await
        .expect("1025-byte frame is allowed under MAX_FRAME_SIZE");
    assert_eq!(msg_type, MSG_HANDSHAKE_INIT);
    assert_eq!(payload.len(), 1024);
}

#[tokio::test]
async fn test_export_and_import_payload() {
    let state_sender = TestApp::new();

    // Populate sender state with an account and bucket
    state_sender
        .connect(
            claude_account("acc-1", "Claude Primary", "user@example.com"),
            claude_secret("123"),
        )
        .await;

    state_sender
        .buckets
        .save(
            None,
            "Work Accounts".into(),
            Some(Provider::Anthropic),
            vec!["acc-1".into()],
        )
        .unwrap();

    // Export payload
    let export_bytes = create_export_payload(&state_sender).unwrap();
    assert!(!export_bytes.is_empty());

    // Import into fresh receiver state
    let state_receiver = TestApp::new();

    let summary = import(&state_receiver, &export_bytes).await;
    assert_eq!(summary.added, 1);
    assert_eq!(summary.updated, 0);
    assert_eq!(summary.skipped, 0);

    let accounts = state_receiver.store.list();
    assert_eq!(accounts.len(), 1);
    assert_eq!(accounts[0].label, "Claude Primary");
    assert_eq!(accounts[0].provider, Provider::Anthropic);

    let buckets = state_receiver.buckets.list();
    assert_eq!(buckets.len(), 1);
    assert_eq!(buckets[0].name, "Work Accounts");

    assert_eq!(buckets[0].account_ids, vec!["acc-1".to_string()]);

    // Importing again never replaces what is already here: the account is skipped.
    let summary2 = import(&state_receiver, &export_bytes).await;
    assert_eq!(summary2.added, 0);
    assert_eq!(summary2.updated, 0);
    assert_eq!(summary2.skipped, 1);
}

#[tokio::test]
async fn import_replaces_unsafe_peer_account_ids_with_local_ids() {
    let state_sender = TestApp::new();
    state_sender
        .connect(
            claude_account("acc-evil", "Peer Account", "peer@example.com"),
            claude_secret("evil"),
        )
        .await;
    state_sender
        .buckets
        .save(None, "Peer".into(), None, vec!["acc-evil".into()])
        .unwrap();

    // A hostile peer rewrites the account id (and the bucket reference) to a
    // path traversal string before the payload is encrypted and sent.
    let mut payload: serde_json::Value =
        serde_json::from_slice(&create_export_payload(&state_sender).unwrap()).unwrap();
    payload["accounts"][0]["account"]["id"] = "../accounts".into();
    payload["buckets"][0]["accountIds"] = serde_json::json!(["../accounts"]);
    let tampered = serde_json::to_vec(&payload).unwrap();

    let state_receiver = TestApp::new();
    let summary = import(&state_receiver, &tampered).await;
    assert_eq!(summary.added, 1);
    assert_eq!(summary.skipped, 0);

    let accounts = state_receiver.store.list();
    assert_eq!(accounts.len(), 1);
    let local_id = accounts[0].id.clone();
    assert_ne!(local_id, "../accounts");
    assert!(Uuid::parse_str(&local_id).is_ok());
    assert!(crate::store::load_provider_secret(&local_id).is_ok());

    // Buckets follow the remapped id instead of the hostile one.
    let buckets = state_receiver.buckets.list();
    assert_eq!(buckets.len(), 1);
    assert_eq!(buckets[0].account_ids, vec![local_id]);
}

/// A sender on an older version may still hold a legacy default label and sign-in error, which
/// this version rewrote at its own start; the receiver rewrites them too.
#[tokio::test]
async fn import_rewrites_legacy_labels_and_errors_from_an_older_sender() {
    let state_sender = TestApp::new();
    state_sender
        .connect(
            Account {
                last_error: Some("authentication is required".into()),
                auth_required: true,
                ..claude_account("acc-old", "Anthropic Claude 2", "old@example.com")
            },
            claude_secret("old"),
        )
        .await;
    let export_bytes = create_export_payload(&state_sender).unwrap();

    let state_receiver = TestApp::new();
    import(&state_receiver, &export_bytes).await;
    let imported = state_receiver.store.list().remove(0);
    assert_eq!(imported.label, "Claude 2");
    assert_eq!(
        imported.last_error.as_deref(),
        Some("Re-authentication required")
    );
}

#[tokio::test]
async fn import_bounds_peer_supplied_fields() {
    use crate::limits::{MAX_BUCKETS, MAX_EMAIL_CHARS, MAX_LABEL_CHARS};

    let state_sender = TestApp::new();
    state_sender
        .connect(
            claude_account("acc-big", "Peer", "peer@example.com"),
            claude_secret("r"),
        )
        .await;

    let mut payload: serde_json::Value =
        serde_json::from_slice(&create_export_payload(&state_sender).unwrap()).unwrap();
    payload["accounts"][0]["account"]["label"] = "L".repeat(10_000).into();
    payload["accounts"][0]["account"]["email"] = "e".repeat(10_000).into();
    payload["accounts"][0]["account"]["lastError"] = "!".repeat(10_000).into();
    let now = Utc::now().to_rfc3339();
    payload["buckets"] = (0..200)
        .map(|index| {
            serde_json::json!({
                "id": if index == 0 { "../weird id".to_string() } else { format!("bucket_{index}") },
                "name": format!("Group {index}"),
                "provider": null,
                "accountIds": vec!["acc-big"; 500],
                "createdAt": now,
                "updatedAt": now,
            })
        })
        .collect::<Vec<_>>()
        .into();
    payload["ui_state"] = serde_json::json!({
        "collapsedAccountIds": vec!["x".repeat(1000); 5000],
        "sidebarWidth": 4_000_000,
    });

    let state_receiver = TestApp::new();
    let summary = import_sync_payload(
        &state_receiver,
        &serde_json::to_vec(&payload).unwrap(),
        true,
    )
    .await
    .unwrap();
    assert_eq!(summary.added, 1);

    let accounts = state_receiver.store.list();
    assert_eq!(accounts[0].label.chars().count(), MAX_LABEL_CHARS);
    assert_eq!(
        accounts[0].email.as_ref().unwrap().chars().count(),
        MAX_EMAIL_CHARS
    );
    assert!(accounts[0].last_error.as_ref().unwrap().chars().count() <= 500);

    let buckets = state_receiver.buckets.list();
    assert_eq!(buckets.len(), MAX_BUCKETS);
    assert!(buckets
        .iter()
        .all(|bucket| crate::store::is_valid_account_id(&bucket.id)));
    // 500 repeated references collapse to the one real account.
    assert!(buckets
        .iter()
        .all(|bucket| bucket.account_ids == vec![accounts[0].id.clone()]));
}

#[test]
fn ui_state_clamp_bounds_lists_pages_and_text() {
    use super::payload::UiStateSyncPayload;
    use crate::limits::{MAX_SIDEBAR_WIDTH, MAX_UI_LIST_ENTRIES, MAX_UI_PAGES, MAX_UI_TEXT_CHARS};

    let mut ui = UiStateSyncPayload {
        sidebar_group_order: Some(vec!["g".repeat(1000); 1000]),
        provider_order: Some(vec!["openai".into()]),
        sidebar_window: Some("w".repeat(1000)),
        collapsed_account_ids: Some(vec!["a".into(); 1000]),
        collapsed_cards: Some(
            (0..1000)
                .map(|index| (format!("page-{index}"), vec!["c".repeat(1000); 1000]))
                .collect(),
        ),
        page_account_order: None,
        sidebar_width: Some(u32::MAX),
        theme: Some("light".into()),
        accent_color: Some("#2563EB".into()),
        usage_display_mode: Some("used".into()),
        bottom_nav_labels: Some("off".into()),
    };
    ui.clamp();

    let order = ui.sidebar_group_order.unwrap();
    assert_eq!(order.len(), MAX_UI_LIST_ENTRIES);
    assert!(order
        .iter()
        .all(|entry| entry.chars().count() == MAX_UI_TEXT_CHARS));
    assert_eq!(ui.provider_order.unwrap(), vec!["openai".to_string()]);
    assert_eq!(
        ui.sidebar_window.unwrap().chars().count(),
        MAX_UI_TEXT_CHARS
    );
    assert_eq!(ui.collapsed_account_ids.unwrap().len(), MAX_UI_LIST_ENTRIES);
    let cards = ui.collapsed_cards.unwrap();
    assert_eq!(cards.len(), MAX_UI_PAGES);
    assert!(cards.values().all(|ids| ids.len() == MAX_UI_LIST_ENTRIES));
    assert_eq!(ui.sidebar_width, Some(MAX_SIDEBAR_WIDTH));
    assert_eq!(ui.theme, Some("light".to_string()));
    assert_eq!(ui.accent_color, Some("#2563eb".to_string()));
    assert_eq!(ui.usage_display_mode, Some("used".to_string()));
    assert_eq!(ui.bottom_nav_labels, Some("off".to_string()));

    // Theme, accent color, usage display mode and menu bar labels are allowlists: anything else is dropped.
    let mut evil = UiStateSyncPayload {
        theme: Some("sepia'; DROP TABLE".into()),
        accent_color: Some("red; background:url(x)".into()),
        usage_display_mode: Some("remaining<script>".into()),
        bottom_nav_labels: Some("maybe<script>".into()),
        ..Default::default()
    };
    evil.clamp();
    assert_eq!(evil.theme, None);
    assert_eq!(evil.accent_color, None);
    assert_eq!(evil.usage_display_mode, None);
    assert_eq!(evil.bottom_nav_labels, None);

    let mut oled = UiStateSyncPayload {
        theme: Some("oled".into()),
        ..Default::default()
    };
    oled.clamp();
    assert_eq!(oled.theme, Some("oled".to_string()));

    let mut labels_on = UiStateSyncPayload {
        bottom_nav_labels: Some("on".into()),
        ..Default::default()
    };
    labels_on.clamp();
    assert_eq!(labels_on.bottom_nav_labels, Some("on".to_string()));

    // Ordinary state passes through unchanged.
    let mut small = UiStateSyncPayload {
        sidebar_width: Some(320),
        provider_order: Some(vec!["openai".into(), "anthropic".into()]),
        ..Default::default()
    };
    small.clamp();
    assert_eq!(small.sidebar_width, Some(320));
    assert_eq!(small.provider_order.unwrap().len(), 2);
    // A transfer that never mentions the labels leaves them unset.
    assert_eq!(small.bottom_nav_labels, None);
}

#[tokio::test]
async fn test_settings_transfer_includes_beta_flag() {
    let state_sender = TestApp::new();
    state_sender
        .settings
        .set_account_refresh_minutes(30)
        .unwrap();
    state_sender
        .settings
        .set_automatic_updates_enabled(false)
        .unwrap();
    state_sender
        .settings
        .set_include_beta_updates(true)
        .unwrap();
    state_sender.pairing_options.write().include_settings = true;

    let export_bytes = create_export_payload(&state_sender).unwrap();
    let payload: super::payload::SyncPayload = serde_json::from_slice(&export_bytes).unwrap();
    let settings = payload
        .settings
        .expect("settings must be included when opted in");
    assert!(settings.include_beta_updates);
    assert!(!settings.automatic_updates_enabled);
    assert_eq!(settings.account_refresh_minutes, 30);

    let state_receiver = TestApp::new();
    assert!(!state_receiver.settings.get().include_beta_updates);
    import(&state_receiver, &export_bytes).await;
    assert!(state_receiver.settings.get().include_beta_updates);
    assert!(!state_receiver.settings.get().automatic_updates_enabled);
    assert_eq!(state_receiver.settings.get().account_refresh_minutes, 30);
}

#[test]
fn old_settings_payload_without_beta_flag_still_parses() {
    // Payloads from older peers lack `include_beta_updates`; the default (off) applies.
    let raw = serde_json::json!({
        "account_refresh_minutes": 15,
        "automatic_updates_enabled": true,
        "autostart_enabled": false,
        "paseo_bridge_enabled": false
    });
    let parsed: super::payload::AppSettingsSyncPayload = serde_json::from_value(raw).unwrap();
    assert!(!parsed.include_beta_updates);
}

#[test]
fn the_removed_paseo_bridge_flag_is_still_sent_off_for_older_peers() {
    // Versions before the removal read `paseo_bridge_enabled` without a default, so it must
    // stay in every payload; it is always false and a received value is ignored.
    let raw = serde_json::json!({
        "account_refresh_minutes": 15,
        "automatic_updates_enabled": true,
        "autostart_enabled": false
    });
    let parsed: super::payload::AppSettingsSyncPayload = serde_json::from_value(raw).unwrap();
    assert_eq!(
        serde_json::to_value(&parsed).unwrap()["paseo_bridge_enabled"],
        serde_json::json!(false)
    );
    assert!(include_str!("payload/export.rs").contains("paseo_bridge_enabled: false,"));
    assert!(!include_str!("payload/import.rs").contains("paseo_bridge_enabled"));
}

fn antigravity_account(id: &str, label: &str, email: &str, project_id: Option<&str>) -> Account {
    Account {
        provider_account_id: project_id.map(str::to_string),
        plan: Some("Antigravity".into()),
        ..account(Provider::Antigravity, id, label, email)
    }
}

fn antigravity_secret(tag: &str) -> ProviderSecret {
    ProviderSecret::Antigravity(oauth_secret(tag))
}

fn claude_account(id: &str, label: &str, email: &str) -> Account {
    Account {
        plan: Some("Pro".into()),
        ..account(Provider::Anthropic, id, label, email)
    }
}

fn claude_secret(tag: &str) -> ProviderSecret {
    ProviderSecret::Anthropic(oauth_secret(tag))
}

/// Imports a payload together with the sender's settings.
async fn import(receiver: &Arc<AppState>, payload: &[u8]) -> super::payload::SyncSummary {
    import_sync_payload(receiver, payload, true).await.unwrap()
}

// Regression test for the project-id collision: three Antigravity accounts whose
// usage polling resolved the SAME cloud project id must NOT collapse on import.
// Different emails prove they are different accounts even when the provider id
// (project id, cached by older builds) matches.
#[tokio::test]
async fn test_import_keeps_accounts_sharing_project_id() {
    let state_sender = TestApp::new();

    for (id, email) in [
        ("sender-ag-1", "alice@example.com"),
        ("sender-ag-2", "bob@example.com"),
        ("sender-ag-3", "carol@example.com"),
    ] {
        state_sender
            .connect(
                antigravity_account(id, id, email, Some("shared-project-123")),
                antigravity_secret(id),
            )
            .await;
    }
    state_sender
        .buckets
        .save(
            None,
            "Antigravity Team".into(),
            Some(Provider::Antigravity),
            vec!["sender-ag-1".into(), "sender-ag-2".into()],
        )
        .unwrap();

    let export_bytes = create_export_payload(&state_sender).unwrap();

    let state_receiver = TestApp::new();

    let summary = import(&state_receiver, &export_bytes).await;
    let accounts = state_receiver.store.list();
    assert_eq!(summary.added, 3, "all three distinct accounts must survive");
    assert_eq!(summary.updated, 0);
    assert_eq!(accounts.len(), 3);

    // The group keeps both grouped accounts after id remapping.
    let buckets = state_receiver.buckets.list();
    assert_eq!(buckets.len(), 1);
    assert_eq!(buckets[0].account_ids.len(), 2);

    // A second import of the same payload keeps all three accounts as they are.
    let summary2 = import(&state_receiver, &export_bytes).await;
    assert_eq!(summary2.added, 0);
    assert_eq!(summary2.updated, 0);
    assert_eq!(summary2.skipped, 3);
    assert_eq!(state_receiver.store.list().len(), 3);
}

// Control: distinct identity fields import independently.
#[tokio::test]
async fn test_import_keeps_distinct_antigravity_accounts() {
    let state_sender = TestApp::new();

    for (id, email, project) in [
        ("sender-bg-1", "alice@example.com", Some("proj-a")),
        ("sender-bg-2", "bob@example.com", Some("proj-b")),
        ("sender-bg-3", "carol@example.com", None),
    ] {
        state_sender
            .connect(
                antigravity_account(id, id, email, project),
                antigravity_secret(id),
            )
            .await;
    }

    let state_receiver = TestApp::new();

    let export_bytes = create_export_payload(&state_sender).unwrap();
    let summary = import(&state_receiver, &export_bytes).await;
    assert_eq!(summary.added, 3);
    assert_eq!(state_receiver.store.list().len(), 3);
}

// Duplicate email (case-insensitive) also collapses two different accounts that
// have no provider_account_id yet (e.g. before first successful refresh).
#[tokio::test]
async fn test_import_collapses_accounts_with_duplicate_email() {
    let state_sender = TestApp::new();

    let mut first = antigravity_account("sender-ce-1", "Main", "User@Example.com", None);
    let mut second = antigravity_account("sender-ce-2", "Re-added", "user@example.com", None);
    first.plan = Some("Antigravity".into());
    second.plan = Some("Antigravity".into());
    state_sender
        .persist_connected_account(first, &antigravity_secret("ce1"))
        .await
        .unwrap();
    state_sender
        .persist_connected_account(second, &antigravity_secret("ce2"))
        .await
        .unwrap();

    let state_receiver = TestApp::new();

    let export_bytes = create_export_payload(&state_sender).unwrap();
    let summary = import(&state_receiver, &export_bytes).await;
    assert_eq!(summary.added, 1);
    assert_eq!(summary.updated, 0);
    assert_eq!(summary.skipped, 1);
    assert_eq!(state_receiver.store.list().len(), 1);
}

// Deleting an account on the receiving device must not permanently block it.
// A later transfer of the same live account from another device restores it.
#[tokio::test]
async fn test_live_retransfer_restores_locally_deleted_account() {
    let state_a = TestApp::new();
    state_a
        .connect(
            antigravity_account("ghost-1", "Ghost", "ghost@example.com", Some("proj-g")),
            antigravity_secret("ghost"),
        )
        .await;

    let export_ab = create_export_payload(&state_a).unwrap();

    let state_b = TestApp::new();
    let summary = import(&state_b, &export_ab).await;
    assert_eq!(summary.added, 1);
    assert!(state_b.store.get("ghost-1").is_some());

    state_b.store.remove("ghost-1").unwrap();
    assert!(state_b.store.list().is_empty());
    assert_eq!(state_b.store.tombstones(), vec!["ghost-1".to_string()]);

    crate::store::save_provider_secret_in(state_a.path(), "ghost-1", &antigravity_secret("ghost"));

    let export_ab2 = create_export_payload(&state_a).unwrap();
    let summary = import(&state_b, &export_ab2).await;
    assert_eq!(
        summary.added, 1,
        "live re-transfer must restore a locally deleted account"
    );
    assert_eq!(summary.skipped, 0);
    assert!(state_b.store.get("ghost-1").is_some());
    assert!(state_b.store.tombstones().is_empty());
}

// Deleting an account on the sender must not remove it from the receiver.
#[tokio::test]
async fn test_sender_deletion_does_not_remove_receiver_account() {
    let state_a = TestApp::new();
    state_a
        .connect(
            antigravity_account("ghost-2", "Ghost", "ghost2@example.com", Some("proj-g2")),
            antigravity_secret("ghost2"),
        )
        .await;

    let export_ab = create_export_payload(&state_a).unwrap();

    let state_b = TestApp::new();
    let summary = import(&state_b, &export_ab).await;
    assert_eq!(summary.added, 1);

    state_a.store.remove("ghost-2").unwrap();
    crate::store::save_provider_secret_in(state_a.path(), "ghost-2", &antigravity_secret("ghost2"));

    let export_a2 = create_export_payload(&state_a).unwrap();
    let summary = import(&state_b, &export_a2).await;
    assert_eq!(summary.added, 0);
    assert!(
        state_b.store.get("ghost-2").is_some(),
        "receiver accounts must not be deleted by a transfer"
    );
}

#[tokio::test]
async fn test_select_role_rejects_invalid_role_string() {
    let manager = crate::pairing::PairingSessionManager::new();
    let err = manager.select_role("nonsense").await.unwrap_err();
    assert!(err.contains("Invalid role"), "unexpected error: {err}");
    assert!(
        !err.contains("nonsense"),
        "the rejected value must not be echoed: {err}"
    );
    let long = "x".repeat(10_000);
    let err = manager.select_role(&long).await.unwrap_err();
    assert!(err.len() < 100, "error must not grow with the input");
}

#[tokio::test]
async fn test_bucket_account_remapping_on_import() {
    let state_receiver = TestApp::new();

    // Receiver already has the Anthropic account, but with a different local ID ("receiver-acc-99")
    state_receiver
        .connect(
            claude_account("receiver-acc-99", "Claude Local", "claude@example.com"),
            claude_secret("refresh-local"),
        )
        .await;

    // Sender has that same account with sender-side ID ("sender-acc-1") and a bucket containing it
    let state_sender = TestApp::new();
    state_sender
        .connect(
            claude_account("sender-acc-1", "Claude Sender", "claude@example.com"),
            claude_secret("sender"),
        )
        .await;
    state_sender
        .buckets
        .save(
            None,
            "Shared Project".into(),
            Some(Provider::Anthropic),
            vec!["sender-acc-1".into()],
        )
        .unwrap();

    let export_bytes = create_export_payload(&state_sender).unwrap();
    let summary = import(&state_receiver, &export_bytes).await;
    assert_eq!(summary.added, 0);
    assert_eq!(summary.updated, 0);
    assert_eq!(summary.skipped, 1);

    // Verify the bucket was imported and its account ID remapped to the receiver's local ID
    let receiver_buckets = state_receiver.buckets.list();
    assert_eq!(receiver_buckets.len(), 1);
    assert_eq!(receiver_buckets[0].name, "Shared Project");
    assert_eq!(
        receiver_buckets[0].account_ids,
        vec!["receiver-acc-99".to_string()]
    );

    // Default (preserve) path still remaps buckets while skipping credentials.
    let state_receiver2 = TestApp::new();
    state_receiver2
        .persist_connected_account(
            Account {
                id: "receiver-acc-99".into(),
                label: "Claude Local".into(),
                provider: Provider::Anthropic,
                email: Some("claude@example.com".into()),
                ..Account::for_test()
            },
            &ProviderSecret::Anthropic(crate::model::OAuthSecret {
                access_token: "sk-ant-local".into(),
                refresh_token: "refresh-local".into(),
                id_token: None,
                expires_at: 0,
            }),
        )
        .await
        .unwrap();
    let preserve = import(&state_receiver2, &export_bytes).await;
    assert_eq!(preserve.added, 0);
    assert_eq!(preserve.updated, 0);
    assert_eq!(preserve.skipped, 1);
    assert_eq!(state_receiver2.buckets.list().len(), 1);
}

#[tokio::test]
async fn host_listener_binds_only_the_advertised_address() {
    let listener = super::bind_pairing_listener("127.0.0.1").await.unwrap();
    assert_eq!(
        listener.local_addr().unwrap().ip(),
        std::net::IpAddr::from([127, 0, 0, 1])
    );

    // No fallback to all interfaces: anything that is not a local-network
    // address this machine can bind refuses host mode instead.
    for address in [
        "not-an-ip",
        "0.0.0.0",
        "8.8.8.8",        // public
        "192.0.2.10",     // public (documentation range)
        "10.254.254.253", // private, but not an address of this machine
    ] {
        assert!(
            super::bind_pairing_listener(address).await.is_err(),
            "{address} must not produce a listener"
        );
    }
}

#[tokio::test]
async fn without_a_network_address_the_host_listens_only_on_loopback() {
    let loopback = std::net::IpAddr::from([127, 0, 0, 1]);
    // No local-network address (a public one, none at all, or one this machine no longer has):
    // the session is file-only, unreachable from other devices and not announced.
    for address in ["8.8.8.8", "", "not-an-ip", "10.254.254.253"] {
        let (ip, listener, on_network) = super::bind_host_listener(address.to_string())
            .await
            .unwrap();
        assert!(!on_network, "{address}");
        assert_eq!(ip, "127.0.0.1");
        assert_eq!(listener.local_addr().unwrap().ip(), loopback);
    }
    // A local-network address is used as before, and announced.
    let (_, listener, on_network) = super::bind_host_listener("127.0.0.1".to_string())
        .await
        .unwrap();
    assert!(on_network);
    assert_eq!(listener.local_addr().unwrap().ip(), loopback);
}

#[test]
fn host_address_prefers_wifi_over_cellular_and_vpn() {
    use super::transport::lan::select_lan_ipv4;
    use std::net::Ipv4Addr;
    let candidates = |list: &[(&str, [u8; 4])]| -> Vec<(String, Ipv4Addr)> {
        list.iter()
            .map(|(name, ip)| (name.to_string(), Ipv4Addr::from(*ip)))
            .collect()
    };

    // iPhone: cellular pdp_ip0 (carrier 10.x) is listed before Wi-Fi en0.
    let iphone = candidates(&[
        ("lo0", [127, 0, 0, 1]),
        ("pdp_ip0", [10, 47, 3, 9]),
        ("en0", [192, 168, 1, 23]),
    ]);
    assert_eq!(
        select_lan_ipv4(&iphone),
        Some(Ipv4Addr::new(192, 168, 1, 23))
    );

    // Android with "mobile data always active" and a VPN-based ad blocker.
    let android = candidates(&[
        ("rmnet_data0", [10, 120, 4, 2]),
        ("tun0", [10, 111, 222, 1]),
        ("wlan0", [192, 168, 1, 40]),
    ]);
    assert_eq!(
        select_lan_ipv4(&android),
        Some(Ipv4Addr::new(192, 168, 1, 40))
    );

    // Desktop names that match no list keep their system order.
    let windows = candidates(&[("Ethernet", [10, 0, 0, 5]), ("Wi-Fi", [192, 168, 0, 9])]);
    assert_eq!(select_lan_ipv4(&windows), Some(Ipv4Addr::new(10, 0, 0, 5)));

    // With only a cellular private address it is still used rather than none.
    let cellular_only = candidates(&[("pdp_ip0", [10, 47, 3, 9])]);
    assert_eq!(
        select_lan_ipv4(&cellular_only),
        Some(Ipv4Addr::new(10, 47, 3, 9))
    );

    // Loopback, link-local, and CGNAT alone are not hosting addresses.
    let none = candidates(&[
        ("lo0", [127, 0, 0, 1]),
        ("en0", [169, 254, 3, 4]),
        ("utun3", [100, 101, 1, 2]),
    ]);
    assert_eq!(select_lan_ipv4(&none), None);
}

/// A phone sharing its hotspot while it is also on a Wi-Fi network: a joiner on the hotspot is
/// found on the hotspot interface, not the Wi-Fi the app ties pairing to.
#[test]
fn a_peer_is_matched_to_the_interface_on_its_subnet() {
    use super::transport::lan::interface_on_peer_subnet;
    use std::net::Ipv4Addr;
    let interfaces: Vec<(String, Ipv4Addr, u8)> = [
        ("lo", [127, 0, 0, 1], 8),
        ("rmnet_data0", [10, 120, 4, 2], 30),
        ("tun0", [10, 111, 222, 1], 32),
        ("wlan0", [192, 168, 1, 40], 24),
        ("swlan0", [10, 46, 172, 1], 24),
    ]
    .iter()
    .map(|(name, ip, prefix)| (name.to_string(), Ipv4Addr::from(*ip), *prefix))
    .collect();
    let on = |peer: [u8; 4]| interface_on_peer_subnet(&interfaces, Ipv4Addr::from(peer));

    assert_eq!(on([10, 46, 172, 88]), Some("swlan0"));
    assert_eq!(on([192, 168, 1, 7]), Some("wlan0"));
    // Behind a router, or loopback: no interface holds it.
    assert_eq!(on([192, 168, 2, 7]), None);
    assert_eq!(on([127, 0, 0, 1]), None);

    // The most specific subnet wins when two overlap.
    let overlapping: Vec<(String, Ipv4Addr, u8)> = vec![
        ("wide".into(), Ipv4Addr::new(10, 0, 0, 1), 8),
        ("narrow".into(), Ipv4Addr::new(10, 46, 172, 1), 24),
    ];
    assert_eq!(
        interface_on_peer_subnet(&overlapping, Ipv4Addr::new(10, 46, 172, 9)),
        Some("narrow")
    );
    assert_eq!(
        interface_on_peer_subnet(&overlapping, Ipv4Addr::new(10, 9, 9, 9)),
        Some("wide")
    );
}

/// A sender with an account plus everything an opted-in transfer carries: a group, non-default
/// settings, an account order and an alert.
async fn export_everything() -> (TestApp, Vec<u8>) {
    let state_sender = TestApp::new();
    state_sender
        .connect(
            claude_account("acc-w", "Claude Work", "work@example.com"),
            claude_secret("w"),
        )
        .await;
    state_sender
        .buckets
        .save(
            None,
            "Work".into(),
            Some(Provider::Anthropic),
            vec!["acc-w".into()],
        )
        .unwrap();
    state_sender
        .settings
        .set_automatic_updates_enabled(false)
        .unwrap();
    state_sender
        .account_order
        .save(vec!["acc-w".into()], state_sender.store.list())
        .unwrap();
    state_sender
        .alerts
        .save(
            "acc-w",
            vec![crate::store::alerts::UsageAlertSetting {
                window_id: "weekly".into(),
                enabled: true,
                threshold_percent: 20,
            }],
        )
        .unwrap();
    state_sender.pairing_options.write().include_settings = true;
    let bytes = create_export_payload(&state_sender).unwrap();
    (state_sender, bytes.to_vec())
}

#[tokio::test]
async fn import_reports_no_warnings_when_everything_is_saved() {
    let (_sender, export_bytes) = export_everything().await;
    let state_receiver = TestApp::new();

    let summary = import(&state_receiver, &export_bytes).await;

    assert_eq!(summary.added, 1);
    assert!(summary.warnings.is_empty(), "{:?}", summary.warnings);
    assert_eq!(state_receiver.buckets.list().len(), 1);
    assert!(!state_receiver.settings.get().automatic_updates_enabled);
    assert_eq!(state_receiver.account_order.snapshot_ids(), vec!["acc-w"]);
    assert_eq!(state_receiver.alerts.get("acc-w").len(), 1);
}

#[tokio::test]
async fn import_reports_each_part_it_could_not_save_without_failing_the_transfer() {
    let (_sender, export_bytes) = export_everything().await;
    let state_receiver = TestApp::new();
    // A directory where a store writes its file makes that one save fail.
    for file in [
        "account-buckets.json",
        "app-settings.json",
        "account-order.json",
        "usage-alerts.json",
    ] {
        std::fs::create_dir(state_receiver.path().join(file)).unwrap();
    }

    let summary = import(&state_receiver, &export_bytes).await;

    // The account itself still arrived.
    assert_eq!(summary.added, 1);
    assert_eq!(state_receiver.store.list().len(), 1);
    let mut warnings = summary.warnings.clone();
    warnings.sort();
    assert_eq!(
        warnings,
        vec![
            "Some account groups couldn't be saved.",
            "Some settings couldn't be applied.",
            "Some usage alerts couldn't be saved.",
            "The account order couldn't be saved.",
        ]
    );
    // Warnings are fixed sentences, never what the peer sent.
    let text = warnings.join(" ");
    for secret in [
        "Claude Work",
        "work@example.com",
        "access-w",
        "refresh-w",
        "acc-w",
    ] {
        assert!(!text.contains(secret), "warning leaks {secret}");
    }
}

#[test]
fn sync_summary_without_warnings_still_parses() {
    // An older peer's summary has no `warnings` field.
    let parsed: super::payload::SyncSummary =
        serde_json::from_str(r#"{"added":1,"updated":2,"skipped":3}"#).unwrap();
    assert_eq!((parsed.added, parsed.updated, parsed.skipped), (1, 2, 3));
    assert!(parsed.warnings.is_empty());
}

#[test]
fn transfer_options_default_to_nothing_extra_and_reset_clears_every_choice() {
    use super::PairingTransferOptions;
    let fresh = PairingTransferOptions::default();
    assert!(!fresh.include_settings);
    assert!(fresh.pending_ui_state.is_none());

    let mut options = PairingTransferOptions {
        include_settings: true,
        accept_incoming_settings: true,
        pending_ui_state: Some(serde_json::json!({"theme": "dark"})),
        frozen: None,
    };
    options.freeze();
    options.reset();
    assert!(!options.include_settings);
    assert!(!options.accept_incoming_settings);
    assert!(options.pending_ui_state.is_none());
    // A confirm-time snapshot must not survive into the next transfer.
    assert!(!options.exported_extras().0);
}

#[tokio::test]
async fn starting_a_host_session_resets_the_transfer_options() {
    let state = TestApp::new();
    {
        let mut options = state.pairing_options.write();
        options.include_settings = true;
        options.pending_ui_state = Some(serde_json::json!({}));
    }
    // A host session needs a local network address; where there is none it fails after the
    // reset, which is the part under test.
    let _ = state
        .pairing
        .start_host(state.clone(), PairingRole::Receive)
        .await;
    state.pairing.cancel().await;
    let options = state.pairing_options.read();
    assert!(!options.include_settings);
    assert!(options.pending_ui_state.is_none());
}

/// Pairing never replaces credentials: an account this device already has keeps its own secret,
/// label and plan, whatever the other device sends for it.
#[tokio::test]
async fn import_never_overwrites_an_existing_accounts_local_credentials() {
    let state_receiver = TestApp::new();
    state_receiver
        .connect(
            claude_account("local-1", "Local name", "me@example.com"),
            claude_secret("local"),
        )
        .await;

    let state_sender = TestApp::new();
    let mut sent = claude_account("sender-1", "Sender name", "ME@example.com");
    sent.plan = Some("Max".into());
    state_sender
        .persist_connected_account(sent, &claude_secret("sender"))
        .await
        .unwrap();
    let export_bytes = create_export_payload(&state_sender).unwrap();

    let summary = import(&state_receiver, &export_bytes).await;

    assert_eq!((summary.added, summary.updated, summary.skipped), (0, 0, 1));
    let accounts = state_receiver.store.list();
    assert_eq!(accounts.len(), 1);
    assert_eq!(accounts[0].id, "local-1");
    assert_eq!(accounts[0].label, "Local name");
    assert_eq!(accounts[0].plan.as_deref(), Some("Pro"));
    match crate::store::load_provider_secret("local-1").unwrap() {
        ProviderSecret::Anthropic(secret) => {
            assert_eq!(secret.access_token, "access-local");
            assert_eq!(secret.refresh_token, "refresh-local");
        }
        _ => panic!("the local secret changed provider"),
    }
    // Nothing was stored under the sender's id either.
    assert!(state_receiver.store.get("sender-1").is_none());
}

/// An account that matches only by the sender's own id still keeps its credentials.
#[tokio::test]
async fn import_keeps_credentials_when_only_the_account_id_matches() {
    // Credentials live in one store per process, keyed by account id, so the sender's payload is
    // exported before the receiver stores its own secret under the same id.
    let state_sender = TestApp::new();
    state_sender
        .connect(
            claude_account("shared-id", "Theirs", "theirs@example.com"),
            claude_secret("theirs"),
        )
        .await;
    let export_bytes = create_export_payload(&state_sender).unwrap();

    let state_receiver = TestApp::new();
    state_receiver
        .connect(
            claude_account("shared-id", "Mine", "mine@example.com"),
            claude_secret("mine"),
        )
        .await;

    let summary = import(&state_receiver, &export_bytes).await;
    assert_eq!(summary.skipped, 1);
    assert_eq!(state_receiver.store.list().len(), 1);
    assert_eq!(state_receiver.store.list()[0].label, "Mine");
    match crate::store::load_provider_secret("shared-id").unwrap() {
        ProviderSecret::Anthropic(secret) => assert_eq!(secret.access_token, "access-mine"),
        _ => panic!("the local secret changed provider"),
    }
}

fn exported_payload(state: &AppState) -> super::payload::SyncPayload {
    let bytes = create_export_payload(state).unwrap();
    serde_json::from_slice(&bytes).unwrap()
}

/// Offers the transfer to the user of `session_id` and gives their answer, which must arrive.
async fn answer_confirm(state: &AppState, session_id: &str, answer: bool) {
    let (confirm_tx, mut confirm_rx) = oneshot::channel();
    state
        .pairing
        .offer_transfer_confirm(session_id, confirm_tx)
        .await;
    state
        .pairing
        .confirm_transfer(session_id, answer, true, &state.pairing_options)
        .await
        .unwrap();
    assert_eq!(confirm_rx.try_recv(), Ok(answer));
}

#[tokio::test]
async fn answers_are_refused_until_that_phase_and_a_confirm_freezes_the_extras() {
    let state = TestApp::new();
    let session_id = "session-phase";
    state.pairing.testing_open_session(session_id).await;

    let role_err = state.pairing.select_role("send").await.unwrap_err();
    assert!(role_err.contains("not in role selection"));
    let confirm_err = state
        .pairing
        .confirm_transfer(session_id, true, true, &state.pairing_options)
        .await
        .unwrap_err();
    assert!(confirm_err.contains("not waiting for confirmation"));

    // An offer for a different session is dropped, and this session stays closed.
    let (bogus_role_tx, mut bogus_role_rx) = oneshot::channel();
    state
        .pairing
        .offer_role_select("other-session", bogus_role_tx)
        .await;
    assert!(matches!(
        bogus_role_rx.try_recv(),
        Err(oneshot::error::TryRecvError::Closed)
    ));
    assert!(state.pairing.select_role("send").await.is_err());

    let (role_tx, mut role_rx) = oneshot::channel();
    state.pairing.offer_role_select(session_id, role_tx).await;
    state.pairing.select_role("send").await.unwrap();
    assert_eq!(role_rx.try_recv().unwrap(), "send");
    assert!(state.pairing.select_role("send").await.is_err());

    {
        let mut options = state.pairing_options.write();
        options.include_settings = true;
        options.pending_ui_state = Some(serde_json::json!({"theme": "dark"}));
    }
    answer_confirm(&state, session_id, true).await;
    assert!(state
        .pairing
        .confirm_transfer(session_id, true, true, &state.pairing_options)
        .await
        .is_err());

    // A later write must not take the settings back out of this transfer.
    {
        let mut options = state.pairing_options.write();
        options.include_settings = false;
        options.pending_ui_state = None;
    }
    let payload = exported_payload(&state);
    assert!(payload.settings.is_some());
    assert_eq!(
        payload.ui_state.and_then(|ui| ui.theme),
        Some("dark".to_string())
    );
}

#[tokio::test]
async fn a_confirm_while_settings_are_off_keeps_them_out_of_the_export() {
    let state = TestApp::new();
    let session_id = "session-off";
    state.pairing.testing_open_session(session_id).await;

    answer_confirm(&state, session_id, true).await;

    state.pairing_options.write().include_settings = true;
    state.pairing_options.write().pending_ui_state = Some(serde_json::json!({"theme": "light"}));
    let payload = exported_payload(&state);
    assert!(payload.settings.is_none());
    assert!(payload.ui_state.is_none());
}

#[tokio::test]
async fn declining_the_transfer_does_not_freeze_the_extras() {
    let state = TestApp::new();
    let session_id = "session-reject";
    state.pairing.testing_open_session(session_id).await;
    state.pairing_options.write().include_settings = true;

    answer_confirm(&state, session_id, false).await;

    state.pairing_options.write().include_settings = false;
    assert!(exported_payload(&state).settings.is_none());
}

// ---------------------------------------------------------------------------
// Link-code key exchange and the pairing flow it gates
// ---------------------------------------------------------------------------

#[test]
fn the_same_code_gives_both_sides_the_same_key_and_another_code_does_not() {
    let salt = [3u8; 16];
    let (joiner, joiner_message) = PakeExchange::start_joiner("482019");
    let (host, host_message) = PakeExchange::start_host("482019");
    assert_eq!(joiner_message.len(), PAKE_MESSAGE_LEN);
    assert_eq!(host_message.len(), PAKE_MESSAGE_LEN);
    let joiner_key = joiner.finish(&host_message, &salt).unwrap();
    let host_key = host.finish(&joiner_message, &salt).unwrap();
    assert_eq!(joiner_key, host_key);

    // A wrong code is not an error: it is a key the other side does not have.
    let (guesser, guess_message) = PakeExchange::start_joiner("482018");
    let (host, host_message) = PakeExchange::start_host("482019");
    let guess_key = guesser.finish(&host_message, &salt).unwrap();
    let host_key = host.finish(&guess_message, &salt).unwrap();
    assert_ne!(guess_key, host_key);

    // The session nonce is part of the key.
    let (joiner, joiner_message) = PakeExchange::start_joiner("482019");
    let (host, host_message) = PakeExchange::start_host("482019");
    assert_ne!(
        joiner.finish(&host_message, &[1u8; 16]).unwrap(),
        host.finish(&joiner_message, &[2u8; 16]).unwrap()
    );
}

#[test]
fn malformed_and_reflected_key_exchange_messages_are_rejected() {
    let (host, host_message) = PakeExchange::start_host("482019");
    assert!(host.finish(&[0u8; 5], &[0u8; 16]).is_err());
    // A message sent back to the side that made it must not be accepted.
    let (host, _) = PakeExchange::start_host("482019");
    assert!(host.finish(&host_message, &[0u8; 16]).is_err());
}

#[test]
fn confirmation_tags_are_bound_to_the_key_the_session_and_the_role() {
    let key = [7u8; 32];
    let transcript = build_transcript(&[1u8; 16], &[2u8; 16], &[3u8; 33], &[4u8; 33]);
    let tag = compute_confirmation_tag(&key, &transcript, KEY_CONFIRM_JOINER_INFO);
    assert!(verify_confirmation_tag(
        &key,
        &transcript,
        KEY_CONFIRM_JOINER_INFO,
        &tag
    ));
    // Not replayable as the other side's proof, or as a transfer confirmation.
    for other in [
        KEY_CONFIRM_HOST_INFO,
        CONFIRM_SENDER_INFO,
        CONFIRM_RECEIVER_INFO,
    ] {
        assert!(!verify_confirmation_tag(&key, &transcript, other, &tag));
    }
    assert!(!verify_confirmation_tag(
        &[8u8; 32],
        &transcript,
        KEY_CONFIRM_JOINER_INFO,
        &tag
    ));
    let other_session = build_transcript(&[9u8; 16], &[2u8; 16], &[3u8; 33], &[4u8; 33]);
    assert!(!verify_confirmation_tag(
        &key,
        &other_session,
        KEY_CONFIRM_JOINER_INFO,
        &tag
    ));
}

/// Every frame read before the transfer is confirmed must use a small budget,
/// so a device on the network cannot make this one allocate 16 MB.
#[test]
fn only_the_encrypted_payload_is_read_with_the_large_frame_budget() {
    let source = [
        include_str!("transport/mod.rs"),
        include_str!("transport/host.rs"),
        include_str!("transport/client.rs"),
        include_str!("transport/transfer.rs"),
        include_str!("transport/events.rs"),
        include_str!("transport/lan.rs"),
    ]
    .concat()
    .replace("\r\n", "\n");
    let mut large = 0;
    for (index, _) in source.match_indices("read_frame_limited(") {
        let call = &source[index..];
        let call = &call[..call.find(')').expect("end of call")];
        if call.contains("MAX_PREAUTH_FRAME_SIZE") || call.contains("MAX_CONTROL_FRAME_SIZE") {
            continue;
        }
        assert!(call.contains("MAX_FRAME_SIZE"), "unbounded read: {call}");
        large += 1;
    }
    assert_eq!(large, 1, "only the encrypted payload may be a large frame");
    let receive = &source[source.find("async fn receive_accounts(").unwrap()..];
    assert!(receive.contains("read_frame_limited(&mut stream, MAX_FRAME_SIZE)"));
}

#[test]
fn abort_reasons_keep_their_wire_numbers() {
    use crate::pairing::protocol::AbortReason::*;
    let expected: [(AbortReason, u8); 13] = [
        (BadHandshake, 0x01),
        (RoleSelectFailed, 0x04),
        (RoleSelectTimedOut, 0x05),
        (CanceledBeforeRole, 0x06),
        (RoleChoiceDropped, 0x07),
        (CanceledBeforeConfirm, 0x08),
        (TransferDeclined, 0x09),
        (PayloadInvalid, 0x0A),
        (PayloadTimedOut, 0x0B),
        (ImportFailed, 0x0C),
        (InvalidPeerKey, 0x0D),
        (WrongCode, 0x0E),
        (InvalidRole, 0x10),
    ];
    for (reason, number) in expected {
        assert_eq!(reason.payload(), [number], "{reason:?}");
    }
}

const TEST_CODE: &str = "482019";

async fn app_with_account() -> TestApp {
    let app = TestApp::new();
    app.connect(
        claude_account("acc-pair", "Claude Pair", "pair@example.com"),
        claude_secret("pair"),
    )
    .await;
    app
}

/// A host session listening on loopback.
struct TestHost {
    found: DiscoveredHost,
    events: mpsc::Receiver<PairingEvent>,
    confirm: oneshot::Sender<bool>,
    cancel: oneshot::Sender<()>,
}

async fn spawn_host(state: &Arc<AppState>, code: &str) -> TestHost {
    spawn_host_as(state, code, PairingRole::Receive).await
}

async fn spawn_host_as(state: &Arc<AppState>, code: &str, role: PairingRole) -> TestHost {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let session_id = Uuid::new_v4();
    let nonce = super::discovery::session_nonce_for(session_id);
    let (status_tx, events) = mpsc::channel(16);
    let (confirm, confirm_rx) = oneshot::channel();
    let (cancel, cancel_rx) = oneshot::channel();
    tokio::spawn(run_host_listener(
        state.clone(),
        HostSession {
            session_id,
            listener,
            code: code.to_string(),
            session_nonce: nonce.clone(),
            role,
        },
        SessionChannels {
            status_tx,
            confirm_offer: None,
            confirm_rx,
            cancel_rx,
        },
    ));
    TestHost {
        found: DiscoveredHost {
            host: "127.0.0.1".into(),
            port,
            session_id,
            session_nonce: nonce,
        },
        events,
        confirm,
        cancel,
    }
}

/// A joining device.
struct TestClient {
    events: mpsc::Receiver<PairingEvent>,
    role: oneshot::Sender<String>,
    confirm: oneshot::Sender<bool>,
    cancel: oneshot::Sender<()>,
}

/// A finished search that found `hosts`.
fn found(hosts: Vec<DiscoveredHost>) -> LiveHosts {
    let (sightings, receiver) = mpsc::channel(hosts.len().max(1));
    for host in hosts {
        sightings.try_send(Sighting::Host(host)).unwrap();
    }
    LiveHosts::follow(receiver, Duration::from_secs(2))
}

fn spawn_client(state: &Arc<AppState>, hosts: Vec<DiscoveredHost>, code: &str) -> TestClient {
    spawn_client_with(state, found(hosts), code)
}

fn spawn_client_with(state: &Arc<AppState>, hosts: LiveHosts, code: &str) -> TestClient {
    let (status_tx, events) = mpsc::channel(16);
    let (role, role_rx) = oneshot::channel();
    let (confirm, confirm_rx) = oneshot::channel();
    let (cancel, cancel_rx) = oneshot::channel();
    tokio::spawn(run_client_connector(
        state.clone(),
        "client-session".into(),
        hosts,
        code.to_string(),
        SessionChannels {
            status_tx,
            confirm_offer: None,
            confirm_rx,
            cancel_rx,
        },
        RoleChannels {
            role_offer: None,
            role_select_rx: role_rx,
        },
    ));
    TestClient {
        events,
        role,
        confirm,
        cancel,
    }
}

/// Joins `host` with the right code: both devices see each other, then the joiner picks `role`.
async fn join_as(state: &Arc<AppState>, host: &mut TestHost, role: &str) -> TestClient {
    let mut client = spawn_client(state, vec![host.found.clone()], TEST_CODE);
    assert!(matches!(
        next(&mut host.events).await,
        PairingEvent::PeerConnected
    ));
    assert!(matches!(
        next(&mut client.events).await,
        PairingEvent::RoleSelection
    ));
    let (role_tx, _) = oneshot::channel();
    let choose = std::mem::replace(&mut client.role, role_tx);
    choose.send(role.into()).unwrap();
    client
}

/// The right device joins `host` and receives its one account.
async fn receive_from(mut host: TestHost, state: &Arc<AppState>) {
    let mut client = join_as(state, &mut host, "receive").await;
    next(&mut host.events).await;
    host.confirm.send(true).unwrap();
    client.confirm.send(true).unwrap();
    assert_eq!(completed(&mut client.events).await.added, 1);
}

async fn next<E>(events: &mut mpsc::Receiver<E>) -> E {
    timeout(Duration::from_secs(10), events.recv())
        .await
        .expect("an event in time")
        .expect("the session is still running")
}

async fn completed(events: &mut mpsc::Receiver<PairingEvent>) -> super::payload::SyncSummary {
    loop {
        match next(events).await {
            PairingEvent::Completed(summary) => return summary,
            PairingEvent::Failed(error) => panic!("the transfer failed: {error}"),
            _ => {}
        }
    }
}

/// The role and account count the confirm screen would show next.
async fn confirm_prompt(events: &mut mpsc::Receiver<PairingEvent>) -> (String, usize) {
    match next(events).await {
        PairingEvent::ConfirmTransfer {
            role,
            account_count,
        } => (role, account_count),
        other => panic!("unexpected event: {other:?}"),
    }
}

async fn failure(events: &mut mpsc::Receiver<PairingEvent>) -> String {
    loop {
        if let PairingEvent::Failed(error) = next(events).await {
            return error;
        }
    }
}

#[tokio::test]
async fn both_sides_must_confirm_before_accounts_transfer() {
    let host_state = TestApp::new();
    let client_state = app_with_account().await;

    let mut host = spawn_host(&host_state, TEST_CODE).await;
    let mut client = spawn_client(&client_state, vec![host.found.clone()], TEST_CODE);

    assert!(matches!(
        next(&mut host.events).await,
        PairingEvent::PeerConnected
    ));
    assert!(matches!(
        next(&mut client.events).await,
        PairingEvent::RoleSelection
    ));
    client.role.send("send".into()).unwrap();

    assert_eq!(
        confirm_prompt(&mut client.events).await,
        ("sender".into(), 1)
    );
    assert_eq!(
        confirm_prompt(&mut host.events).await,
        ("receiver".into(), 1)
    );

    // Nothing moves until the sending user confirms.
    tokio::time::sleep(Duration::from_millis(150)).await;
    assert!(host_state.store.list().is_empty());

    // Nothing moves after only the sender confirms: the receiver must agree before importing.
    client.confirm.send(true).unwrap();
    tokio::time::sleep(Duration::from_millis(150)).await;
    assert!(host_state.store.list().is_empty());

    host.confirm.send(true).unwrap();
    assert_eq!(completed(&mut host.events).await.added, 1);
    assert_eq!(completed(&mut client.events).await.added, 1);
    assert_eq!(host_state.store.list()[0].label, "Claude Pair");
}

#[tokio::test]
async fn the_receiver_declining_sends_nothing() {
    let host_state = TestApp::new();
    let client_state = app_with_account().await;

    let mut host = spawn_host_as(&host_state, TEST_CODE, PairingRole::Receive).await;
    let mut client = join_as(&client_state, &mut host, "send").await;
    next(&mut client.events).await;
    next(&mut host.events).await;

    client.confirm.send(true).unwrap();
    host.confirm.send(false).unwrap();
    assert!(failure(&mut host.events).await.contains("declined"));
    assert!(failure(&mut client.events).await.contains("declined"));
    assert!(host_state.store.list().is_empty());
}

/// A peer that finished the link-code exchange still cannot deliver more
/// accounts than the number the role frame put on the confirm screen.
#[tokio::test]
async fn a_sender_cannot_deliver_more_accounts_than_it_showed() {
    let host_state = TestApp::new();
    let sender_state = app_with_account().await;
    let mut host = spawn_host(&host_state, TEST_CODE).await;
    let found = host.found.clone();
    let sender = sender_state.clone();
    let join = tokio::spawn(async move {
        lie_about_the_account_count(&found, TEST_CODE, &sender).await;
    });

    assert!(matches!(
        next(&mut host.events).await,
        PairingEvent::PeerConnected
    ));
    assert_eq!(
        confirm_prompt(&mut host.events).await,
        ("receiver".into(), 0)
    );
    host.confirm.send(true).unwrap();
    assert!(matches!(
        next(&mut host.events).await,
        PairingEvent::Transferring
    ));
    assert_eq!(failure(&mut host.events).await, MORE_ACCOUNTS_THAN_SHOWN);
    assert!(
        host_state.store.list().is_empty(),
        "a payload larger than the shown count must not be imported"
    );
    join.await.unwrap();
}

/// The next frame, which must be of `kind`.
async fn expect_frame(stream: &mut TcpStream, kind: u8) -> Vec<u8> {
    let read = read_frame_limited(stream, MAX_PREAUTH_FRAME_SIZE);
    let (msg_type, payload) = timeout(Duration::from_secs(5), read)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(msg_type, kind);
    payload
}

/// Joins `host` with the real link code, tells it this device has no accounts,
/// then sends one. The host must refuse.
async fn lie_about_the_account_count(host: &DiscoveredHost, code: &str, sender: &AppState) {
    let mut stream = TcpStream::connect((host.host.as_str(), host.port))
        .await
        .unwrap();
    let (exchange, joiner_message) = PakeExchange::start_joiner(code);
    let mut init = Vec::with_capacity(HANDSHAKE_INIT_LEN);
    init.extend_from_slice(&joiner_message);
    init.extend_from_slice(host.session_id.as_bytes());
    write_frame(&mut stream, MSG_HANDSHAKE_INIT, &init)
        .await
        .unwrap();

    let host_message = expect_frame(&mut stream, MSG_HANDSHAKE_RESP).await;
    assert_eq!(host_message.len(), PAKE_MESSAGE_LEN);
    let key = exchange.finish(&host_message, &host.session_nonce).unwrap();
    let transcript = build_transcript(
        host.session_id.as_bytes(),
        &host.session_nonce,
        &joiner_message,
        &host_message,
    );
    let proof = compute_confirmation_tag(&key, &transcript, KEY_CONFIRM_JOINER_INFO);
    write_frame(&mut stream, MSG_KEY_CONFIRM, &proof)
        .await
        .unwrap();

    let payload = expect_frame(&mut stream, MSG_KEY_CONFIRM).await;
    let tag: [u8; 32] = payload.as_slice().try_into().unwrap();
    assert!(verify_confirmation_tag(
        &key,
        &transcript,
        KEY_CONFIRM_HOST_INFO,
        &tag
    ));

    write_frame(
        &mut stream,
        MSG_ROLE_SELECT,
        &[ROLE_JOINER_SENDS, 0x00, 0x00],
    )
    .await
    .unwrap();
    expect_frame(&mut stream, MSG_ROLE_SELECT_RESP).await;

    let confirm = compute_confirmation_tag(&key, &transcript, CONFIRM_SENDER_INFO);
    let mut body = Vec::with_capacity(1 + confirm.len());
    body.push(TRANSFER_ACCEPTED);
    body.extend_from_slice(&confirm);
    write_frame(&mut stream, MSG_TRANSFER_CONFIRM, &body)
        .await
        .unwrap();
    // Read the host's own confirmation before sending the payload. Closing
    // with that frame still unread makes the kernel reset the connection,
    // and the host then never sees the payload.
    expect_frame(&mut stream, MSG_TRANSFER_CONFIRM).await;

    let export = create_export_payload(sender).unwrap();
    let encrypted = encrypt_payload(&key, &transcript, &export).unwrap();
    write_frame(&mut stream, MSG_ENCRYPTED_PAYLOAD, &encrypted)
        .await
        .unwrap();
    // Drain the refusal too, so dropping the socket does not reset it.
    let _ = timeout(
        Duration::from_secs(5),
        read_frame_limited(&mut stream, MAX_PREAUTH_FRAME_SIZE),
    )
    .await;
}

#[tokio::test]
async fn the_host_sends_when_the_joiner_chooses_to_receive() {
    let host_state = app_with_account().await;
    let client_state = TestApp::new();
    // The sender includes its settings, but the receiving user did not ask for them.
    host_state
        .settings
        .set_automatic_updates_enabled(false)
        .unwrap();
    host_state.pairing_options.write().include_settings = true;
    assert!(client_state.settings.get().automatic_updates_enabled);

    let mut host = spawn_host_as(&host_state, TEST_CODE, PairingRole::Send).await;
    let mut client = join_as(&client_state, &mut host, "receive").await;

    assert_eq!(confirm_prompt(&mut host.events).await.0, "sender");
    assert_eq!(confirm_prompt(&mut client.events).await.0, "receiver");
    host.confirm.send(true).unwrap();
    client.confirm.send(true).unwrap();
    assert_eq!(completed(&mut client.events).await.added, 1);
    assert_eq!(completed(&mut host.events).await.added, 1);
    assert_eq!(client_state.store.list().len(), 1);
    assert!(
        client_state.settings.get().automatic_updates_enabled,
        "a sender must not change the receiver's settings unasked"
    );
}

#[tokio::test]
async fn a_host_that_chose_receive_never_sends() {
    let host_state = app_with_account().await;
    let client_state = TestApp::new();

    let mut host = spawn_host_as(&host_state, TEST_CODE, PairingRole::Receive).await;
    let mut client = join_as(&client_state, &mut host, "receive").await;
    // Even a page that would confirm at once has nothing to confirm.
    let _ = host.confirm.send(true);
    let _ = client.confirm.send(true);

    // No ConfirmTransfer comes first: the next event is the refusal, on both devices.
    assert_eq!(failure(&mut host.events).await, ROLES_DISAGREE);
    assert_eq!(failure(&mut client.events).await, ROLES_DISAGREE);
    assert!(client_state.store.list().is_empty());

    // The code is used up: the same code no longer connects.
    let mut again = spawn_client(&client_state, vec![host.found.clone()], TEST_CODE);
    failure(&mut again.events).await;
}

#[tokio::test]
async fn a_host_that_chose_receive_does_not_reveal_its_account_count() {
    let host_state = app_with_account().await;
    let client_state = TestApp::new();
    let mut host = spawn_host_as(&host_state, TEST_CODE, PairingRole::Receive).await;
    let mut client = join_as(&client_state, &mut host, "receive").await;
    // A ConfirmTransfer event would carry the count.
    assert!(matches!(
        next(&mut client.events).await,
        PairingEvent::Failed(_)
    ));
}

#[tokio::test]
async fn a_host_that_chose_send_never_receives() {
    let host_state = TestApp::new();
    let client_state = app_with_account().await;

    let mut host = spawn_host_as(&host_state, TEST_CODE, PairingRole::Send).await;
    let mut client = join_as(&client_state, &mut host, "send").await;
    let _ = client.confirm.send(true);

    assert_eq!(failure(&mut host.events).await, ROLES_DISAGREE);
    assert_eq!(failure(&mut client.events).await, ROLES_DISAGREE);
    assert!(host_state.store.list().is_empty());
}

#[test]
fn a_pairing_role_is_only_send_or_receive() {
    assert_eq!(PairingRole::parse("send"), Ok(PairingRole::Send));
    assert_eq!(PairingRole::parse("receive"), Ok(PairingRole::Receive));
    for bad in ["", "Send", "sender", "receive "] {
        let error = PairingRole::parse(bad).unwrap_err();
        assert!(
            bad.is_empty() || !error.contains(&format!("'{bad}'")),
            "{bad}"
        );
    }
}

#[tokio::test]
async fn a_declined_transfer_sends_nothing() {
    let host_state = TestApp::new();
    let client_state = app_with_account().await;

    let mut host = spawn_host_as(&host_state, TEST_CODE, PairingRole::Receive).await;
    let mut client = join_as(&client_state, &mut host, "send").await;
    next(&mut client.events).await;

    client.confirm.send(false).unwrap();
    assert!(failure(&mut client.events).await.contains("declined"));
    failure(&mut host.events).await;
    assert!(host_state.store.list().is_empty());
}

#[tokio::test]
async fn the_receiver_can_cancel_while_waiting_for_the_sender() {
    let host_state = TestApp::new();
    let client_state = app_with_account().await;

    let mut host = spawn_host_as(&host_state, TEST_CODE, PairingRole::Receive).await;
    let mut client = join_as(&client_state, &mut host, "send").await;
    next(&mut client.events).await;
    assert!(matches!(
        next(&mut host.events).await,
        PairingEvent::ConfirmTransfer { .. }
    ));

    // The receiving host cancels before the sender presses Send.
    host.cancel.send(()).unwrap();
    assert!(failure(&mut host.events).await.contains("Canceled"));
    // A Send pressed afterwards must not transfer anything.
    let _ = client.confirm.send(true);
    failure(&mut client.events).await;
    assert!(host_state.store.list().is_empty());
}

#[tokio::test]
async fn a_wrong_code_shows_nothing_on_the_host_and_three_end_the_session() {
    let host_state = app_with_account().await;
    let client_state = TestApp::new();
    let mut host = spawn_host(&host_state, TEST_CODE).await;

    for attempt in 1..MAX_CODE_ATTEMPTS {
        let mut wrong = spawn_client(&client_state, vec![host.found.clone()], "482018");
        assert_eq!(failure(&mut wrong.events).await, WRONG_CODE);
        // A device that does not know the code never reaches the host's user.
        assert!(
            host.events.try_recv().is_err(),
            "attempt {attempt} must not produce a host event"
        );
    }

    let mut last = spawn_client(&client_state, vec![host.found.clone()], "482017");
    assert_eq!(failure(&mut last.events).await, WRONG_CODE);
    assert_eq!(failure(&mut host.events).await, TOO_MANY_WRONG_CODES);

    // The session is over: even the right code no longer connects.
    let mut late = spawn_client(&client_state, vec![host.found.clone()], TEST_CODE);
    failure(&mut late.events).await;
    assert!(client_state.store.list().is_empty());
}

#[tokio::test]
async fn a_typo_does_not_end_the_session() {
    let host_state = app_with_account().await;
    let client_state = TestApp::new();
    let host = spawn_host_as(&host_state, TEST_CODE, PairingRole::Send).await;

    let mut wrong = spawn_client(&client_state, vec![host.found.clone()], "482010");
    assert_eq!(failure(&mut wrong.events).await, WRONG_CODE);

    receive_from(host, &client_state).await;
}

/// A device on the network knows the session id (it is announced) but not the
/// code. Whatever it sends, the host shows nothing and stays usable.
#[tokio::test]
async fn garbage_and_strangers_do_not_reach_the_user_or_use_up_attempts() {
    let host_state = app_with_account().await;
    let client_state = TestApp::new();
    let mut host = spawn_host_as(&host_state, TEST_CODE, PairingRole::Send).await;
    let address = ("127.0.0.1", host.found.port);

    // More than MAX_CODE_ATTEMPTS malformed connections: none is a guess.
    for _ in 0..(MAX_CODE_ATTEMPTS + 2) {
        // Not a handshake at all.
        let mut socket = TcpStream::connect(address).await.unwrap();
        write_frame(&mut socket, MSG_HANDSHAKE_RESP, b"nonsense")
            .await
            .unwrap();
        let (kind, _) = read_frame(&mut socket).await.unwrap();
        assert_eq!(kind, MSG_ABORT);

        // The right session id with an invalid key exchange message.
        let mut socket = TcpStream::connect(address).await.unwrap();
        let mut init = vec![0xEEu8; PAKE_MESSAGE_LEN];
        init.extend_from_slice(host.found.session_id.as_bytes());
        assert_eq!(init.len(), HANDSHAKE_INIT_LEN);
        write_frame(&mut socket, MSG_HANDSHAKE_INIT, &init)
            .await
            .unwrap();
        let (kind, _) = read_frame(&mut socket).await.unwrap();
        assert_eq!(kind, MSG_ABORT);
    }

    // A well-formed exchange that stops before proving anything: the host
    // answers with its message only, never with its own proof.
    let mut socket = TcpStream::connect(address).await.unwrap();
    let (_exchange, message) = PakeExchange::start_joiner("000042");
    let mut init = message.clone();
    init.extend_from_slice(host.found.session_id.as_bytes());
    write_frame(&mut socket, MSG_HANDSHAKE_INIT, &init)
        .await
        .unwrap();
    let (kind, payload) = read_frame(&mut socket).await.unwrap();
    assert_eq!(kind, MSG_HANDSHAKE_RESP);
    assert_eq!(payload.len(), PAKE_MESSAGE_LEN);
    // A made-up proof is one wrong guess and gets an abort, not the host's proof.
    write_frame(&mut socket, MSG_KEY_CONFIRM, &[0u8; 32])
        .await
        .unwrap();
    let (kind, payload) = read_frame(&mut socket).await.unwrap();
    assert_eq!(kind, MSG_ABORT);
    assert_eq!(payload, AbortReason::WrongCode.payload());

    assert!(host.events.try_recv().is_err(), "nothing reached the user");

    // The real device still pairs.
    receive_from(host, &client_state).await;
}

#[tokio::test]
async fn a_joiner_skips_hosts_that_do_not_share_the_code_but_only_a_few() {
    let real_state = app_with_account().await;
    let client_state = TestApp::new();

    // Other pairing hosts on the network, showing other codes.
    let mut others = Vec::new();
    let mut other_apps = Vec::new();
    for _ in 0..MAX_HOSTS_TRIED {
        let state = TestApp::new();
        others.push(spawn_host(&state, "135790").await);
        other_apps.push(state);
    }

    // One other host first: the joiner moves on to the real one.
    let mut real = spawn_host(&real_state, TEST_CODE).await;
    let mut client = spawn_client(
        &client_state,
        vec![others[0].found.clone(), real.found.clone()],
        TEST_CODE,
    );
    assert!(matches!(
        next(&mut real.events).await,
        PairingEvent::PeerConnected
    ));
    assert!(matches!(
        next(&mut client.events).await,
        PairingEvent::RoleSelection
    ));
    drop(client.cancel);

    // More hosts than the limit ahead of the real one: the joiner stops
    // before reaching it, so a crowd of fake hosts gets few guesses.
    let (sightings, receiver) = mpsc::channel(8);
    for other in &others {
        sightings
            .try_send(Sighting::Host(other.found.clone()))
            .unwrap();
    }
    let mut hosts = LiveHosts::follow(receiver, Duration::from_secs(2));
    hosts.found_one().await.unwrap();
    let mut second_real = spawn_host(&real_state, TEST_CODE).await;
    let mut crowded = spawn_client_with(&client_state, hosts, TEST_CODE);
    assert_eq!(failure(&mut crowded.events).await, WRONG_CODE);
    // The search was still on, but it is no longer listened to.
    assert!(sightings
        .try_send(Sighting::Host(second_real.found.clone()))
        .is_err());
    assert!(second_real.events.try_recv().is_err());
}

#[tokio::test]
async fn settings_are_imported_only_when_the_receiving_user_asked_for_them() {
    let (_sender, export_bytes) = export_everything().await;
    let receiver = TestApp::new();

    let summary = import_sync_payload(&receiver, &export_bytes, false)
        .await
        .unwrap();
    assert_eq!(summary.added, 1, "accounts always come over");
    assert!(receiver.settings.get().automatic_updates_enabled);
    assert!(receiver.alerts.get("acc-w").is_empty());
    // Groups are part of the accounts, not of the settings.
    assert_eq!(receiver.buckets.list().len(), 1);
}

#[tokio::test]
async fn a_replaced_session_leaves_the_new_codes_status_alone() {
    let state = TestApp::new();
    // Generate New Code while the old session still waits: its listener answers the cancel
    // after the new session is up.
    let _first = state
        .pairing
        .start_host(state.clone(), PairingRole::Receive)
        .await
        .unwrap();
    // Let the first listener start waiting.
    tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    let second = state
        .pairing
        .start_host(state.clone(), PairingRole::Receive)
        .await
        .unwrap();
    // A host only ever shows a twelve-letter link code; the six-digit codes are gone.
    assert!(
        super::discovery::is_link_code(&second.join_code),
        "{}",
        second.join_code.len()
    );
    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    let status = state.pairing.get_status().await;
    assert!(
        matches!(&status, super::PairingStatus::HostWaiting { session_id, .. } if *session_id == second.session_id),
        "{status:?}"
    );
    state.pairing.cancel().await;
    assert_eq!(state.pairing.get_status().await, super::PairingStatus::Idle);
}

/// A new session takes no settings until its user adds the accounts with the option on.
#[tokio::test]
async fn the_receiver_chooses_to_take_settings_when_it_adds_the_accounts() {
    for accept in [false, true] {
        let state = TestApp::new();
        state.pairing_options.write().accept_incoming_settings = true;
        // Hosting needs a local network address; without one it fails after the
        // options are reset, which is the part under test.
        let _ = state
            .pairing
            .start_host(state.clone(), PairingRole::Receive)
            .await;
        assert!(!state.pairing_options.read().accept_incoming_settings);
        state.pairing.cancel().await;

        let session_id = "session-accept";
        state.pairing.testing_open_session(session_id).await;
        let (confirm_tx, _confirm_rx) = oneshot::channel();
        state
            .pairing
            .offer_transfer_confirm(session_id, confirm_tx)
            .await;
        state
            .pairing
            .confirm_transfer(session_id, true, accept, &state.pairing_options)
            .await
            .unwrap();
        assert_eq!(
            state.pairing_options.read().accept_incoming_settings,
            accept
        );
    }
}

#[tokio::test]
async fn joining_with_a_malformed_or_six_digit_code_says_what_a_code_looks_like() {
    let state = TestApp::new();
    // "482019" is the kind of code an older version shows; this version no longer joins one.
    for code in ["12345", "482019"] {
        let error = state
            .pairing
            .start_client_by_code(state.clone(), code.into())
            .await
            .unwrap_err();
        assert_eq!(error, super::discovery::INVALID_CODE, "{code}");
    }
}

// Discovery between Bonjour (iOS) and mdns-sd (every other platform), in
// both directions. Needs a real network interface, so these are run by hand.
#[cfg(target_os = "macos")]
mod link_code_interop {
    use super::super::{discovery, dnssd, transport};
    use std::time::Duration;
    use tokio::net::TcpStream;
    use uuid::Uuid;

    #[derive(Clone, Copy, Debug)]
    enum Side {
        DnsSd,
        MdnsSd,
    }

    async fn check(advertiser: Side, browser: Side) {
        check_named(advertiser, browser, false).await;
    }

    /// `connect_name`: announce the address in the instance name, as hosts do now, instead of
    /// an older version's random name.
    async fn check_named(advertiser: Side, browser: Side, connect_name: bool) {
        let ip = transport::get_local_lan_ip();
        let listener = super::super::bind_pairing_listener(&ip)
            .await
            .expect("this test needs a Wi-Fi or Ethernet address");
        let port = listener.local_addr().unwrap().port();
        let session_id = Uuid::new_v4();
        let (nonce, instance) = if connect_name {
            (
                discovery::session_nonce_for(session_id),
                discovery::connect_instance_name(&ip, port, session_id),
            )
        } else {
            (vec![9u8; 16], discovery::generate_instance_name())
        };

        let _dnssd_ad;
        let _mdns_ad;
        match advertiser {
            Side::DnsSd => {
                _dnssd_ad = Some(
                    dnssd::register(
                        &instance,
                        discovery::DNSSD_REGTYPE,
                        port,
                        transport::lan::interface_index_for_ip(&ip).unwrap_or(0),
                        &discovery::advertised_properties(session_id, &nonce),
                    )
                    .unwrap(),
                );
            }
            Side::MdnsSd => {
                _mdns_ad = Some(
                    discovery::advertise_mdns_sd(
                        &instance,
                        &ip,
                        port,
                        &discovery::advertised_properties(session_id, &nonce),
                    )
                    .unwrap(),
                );
            }
        }

        let within = Duration::from_secs(15);
        let started = std::time::Instant::now();
        let mut sightings = match browser {
            Side::DnsSd => discovery::search_dnssd(within),
            Side::MdnsSd => discovery::search_mdns_sd(within),
        };
        let host = loop {
            match sightings.recv().await {
                Some(discovery::Sighting::Host(host)) if host.session_id == session_id => {
                    break host
                }
                Some(_) => {}
                None => panic!("{advertiser:?} -> {browser:?}: host not found"),
            }
        };
        println!("{advertiser:?} -> {browser:?}: {:?}", started.elapsed());

        assert_eq!(host.host, ip, "{advertiser:?} -> {browser:?}");
        assert_eq!(host.port, port);
        assert_eq!(host.session_nonce, nonce);

        // The address the joiner found reaches the bound listener.
        let (accepted, connected) = tokio::join!(
            tokio::time::timeout(Duration::from_secs(5), listener.accept()),
            TcpStream::connect((host.host.as_str(), host.port)),
        );
        connected.expect("joiner connects to the found address");
        accepted.expect("host accepts in time").unwrap();
    }

    #[tokio::test(flavor = "multi_thread")]
    #[ignore = "needs a LAN address and mDNSResponder"]
    async fn link_code_ios_host_android_joiner() {
        check(Side::DnsSd, Side::MdnsSd).await;
    }

    #[tokio::test(flavor = "multi_thread")]
    #[ignore = "needs a LAN address and mDNSResponder"]
    async fn link_code_android_host_ios_joiner() {
        check(Side::MdnsSd, Side::DnsSd).await;
    }

    #[tokio::test(flavor = "multi_thread")]
    #[ignore = "needs a LAN address and mDNSResponder"]
    async fn link_code_android_host_android_joiner() {
        check(Side::MdnsSd, Side::MdnsSd).await;
    }

    #[tokio::test(flavor = "multi_thread")]
    #[ignore = "needs a LAN address and mDNSResponder"]
    async fn link_code_ios_host_ios_joiner() {
        check(Side::DnsSd, Side::DnsSd).await;
    }

    #[tokio::test(flavor = "multi_thread")]
    #[ignore = "needs a LAN address and mDNSResponder"]
    async fn link_code_android_host_ios_joiner_by_name() {
        check_named(Side::MdnsSd, Side::DnsSd, true).await;
    }

    #[tokio::test(flavor = "multi_thread")]
    #[ignore = "needs a LAN address and mDNSResponder"]
    async fn link_code_android_host_android_joiner_by_name() {
        check_named(Side::MdnsSd, Side::MdnsSd, true).await;
    }
}

/// How long a typed code takes to connect when found over the real Bonjour service, also while an
/// announcement of a device that left the Wi-Fi is around. The host listens on loopback, since the
/// macOS firewall holds connections from the network to a new test program. Run by hand with
/// `--nocapture`.
#[cfg(target_os = "macos")]
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs a LAN address and mDNSResponder"]
async fn a_typed_code_connects_in_well_under_a_second() {
    use super::{discovery, dnssd};
    let announce = |host: &DiscoveredHost| {
        let name = discovery::connect_instance_name(&host.host, host.port, host.session_id);
        dnssd::register(&name, discovery::DNSSD_REGTYPE, host.port, 0, &[]).unwrap()
    };
    // An address of this network that nothing has: a connection there gets no answer at all.
    let lan_ip = super::transport::get_local_lan_ip();
    let gone = DiscoveredHost {
        host: format!("{}.253", lan_ip.rsplit_once('.').unwrap().0),
        ..local_host(9)
    };
    for with_a_gone_device in [false, true] {
        let (host_state, client_state) = (TestApp::new(), TestApp::new());
        let mut host = spawn_host(&host_state, TEST_CODE).await;
        let _announced = announce(&host.found);
        let _gone = with_a_gone_device.then(|| announce(&gone));
        let started = std::time::Instant::now();
        let hosts = LiveHosts::search(Duration::from_secs(10));
        let mut client = spawn_client_with(&client_state, hosts, TEST_CODE);
        assert!(matches!(
            next(&mut client.events).await,
            PairingEvent::RoleSelection
        ));
        println!(
            "gone device around: {with_a_gone_device}; connected in {:?}",
            started.elapsed()
        );
        assert!(started.elapsed() < Duration::from_secs(1));
        assert!(matches!(
            next(&mut host.events).await,
            PairingEvent::PeerConnected
        ));
    }
}

/// A cancel while a join is still finding hosts must stop that join: it may
/// not install a session or report "connecting" afterwards (L-105).
#[tokio::test]
async fn a_join_cancelled_during_discovery_does_not_start_afterwards() {
    let state = TestApp::new();
    let epoch = state.pairing.testing_begin_start();
    // The user cancels while discovery is still running.
    state.pairing.cancel().await;
    let result = state
        .pairing
        .start_client(state.clone(), found(Vec::new()), "482019".into(), epoch)
        .await;
    assert!(result.unwrap_err().contains("interrupted"));
    assert!(matches!(
        state.pairing.get_status().await,
        super::PairingStatus::Idle
    ));
    assert!(
        state.pairing.select_role("send").await.is_err(),
        "no session was installed"
    );
}

async fn export_with_secret(id: &str, tag: &str) -> Vec<u8> {
    let sender = TestApp::new();
    sender
        .connect(
            claude_account(id, "Claude", "l106@example.com"),
            claude_secret(tag),
        )
        .await;
    create_export_payload(&sender).unwrap().to_vec()
}

/// Two imports of the same account with different sign-ins, at the same
/// time: the first adds it, the second finds it and skips, and the first
/// sign-in is the one kept (L-106).
#[tokio::test]
async fn concurrent_imports_of_one_account_add_it_once_and_keep_the_first_sign_in() {
    let id = "acc-l106-concurrent";
    let first = export_with_secret(id, "first").await;
    let second = export_with_secret(id, "second").await;
    let receiver = TestApp::new();

    // Hold the account's lock, as a refresh would, so both imports are in
    // flight before either can save.
    let lock = receiver.account_lock(id);
    let guard = lock.lock().await;
    let import = |payload: Vec<u8>| {
        let receiver = receiver.clone();
        tokio::spawn(async move {
            import_sync_payload(&receiver, &payload, false)
                .await
                .unwrap()
        })
    };
    let first_import = import(first);
    tokio::time::sleep(Duration::from_millis(50)).await;
    let second_import = import(second);
    tokio::time::sleep(Duration::from_millis(50)).await;
    drop(guard);
    let first_summary = first_import.await.unwrap();
    let second_summary = second_import.await.unwrap();

    assert_eq!((first_summary.added, first_summary.skipped), (1, 0));
    assert_eq!((second_summary.added, second_summary.skipped), (0, 1));
    assert_eq!(receiver.store.list().len(), 1);
    match crate::store::load_provider_secret(id).unwrap() {
        ProviderSecret::Anthropic(secret) => assert_eq!(secret.refresh_token, "refresh-first"),
        other => panic!("unexpected secret {other:?}"),
    }
}

/// A payload with every optional part filled in, as a newer or older peer might send it.
fn full_sync_payload() -> super::payload::SyncPayload {
    use super::payload::{
        AccountOrderSyncPayload, AlertSyncEntry, AppSettingsSyncPayload, SyncAccountEntry,
        SyncPayload, UiStateSyncPayload, PAYLOAD_FORMAT,
    };
    use crate::model::{
        AccountBucket, LimitReset, OAuthSecret, UsageSnapshot, UsageWindow, WindowKind,
    };
    let pages = || std::collections::BTreeMap::from([("all".to_string(), vec!["acc-1".into()])]);
    SyncPayload {
        format: PAYLOAD_FORMAT.into(),
        exported_at: "2026-11-19T00:00:00Z".into(),
        accounts: vec![SyncAccountEntry {
            account: Account {
                id: "acc-1".into(),
                label: "Work".into(),
                provider: Provider::Anthropic,
                email: Some("user@example.com".into()),
                provider_account_id: Some("org-1".into()),
                plan: Some("max".into()),
                created_at: "2026-11-01T00:00:00Z".into(),
                updated_at: "2026-11-19T00:00:00Z".into(),
                last_usage: Some(UsageSnapshot {
                    plan: Some("max".into()),
                    windows: vec![UsageWindow {
                        id: "five_hour".into(),
                        label: "5 hour".into(),
                        used_percent: Some(40.0),
                        remaining_percent: Some(60.0),
                        resets_at: Some("2026-11-19T05:00:00Z".into()),
                        window_seconds: Some(18_000),
                        kind: Some(WindowKind::FiveHour),
                    }],
                    credits_usd: Some(2.5),
                    fetched_at: "2026-11-19T00:00:00Z".into(),
                    limit_resets: vec![LimitReset {
                        id: "grant-1".into(),
                        label: "Full reset".into(),
                        detail: "Clears the 5-hour limit".into(),
                        expires_at: None,
                        usable: true,
                        clears: vec![ResetTarget::FiveHour],
                        remaining: 2,
                    }],
                    ..UsageSnapshot::for_test()
                }),
                ..Account::for_test()
            },
            secret: zeroize::Zeroizing::new(ProviderSecret::Anthropic(OAuthSecret {
                access_token: "access".into(),
                refresh_token: "refresh".into(),
                id_token: Some("id".into()),
                expires_at: 1_790_000_000,
            })),
        }],
        buckets: vec![AccountBucket {
            id: "bucket-1".into(),
            name: "Work".into(),
            provider: Some(Provider::Anthropic),
            account_ids: vec!["acc-1".into()],
            created_at: "2026-11-01T00:00:00Z".into(),
            updated_at: "2026-11-01T00:00:00Z".into(),
        }],
        deleted_account_ids: vec!["acc-0".into()],
        settings: Some(AppSettingsSyncPayload {
            account_refresh_minutes: 15,
            automatic_updates_enabled: true,
            include_beta_updates: false,
            autostart_enabled: false,
            paseo_bridge_enabled: false,
        }),
        account_order: Some(AccountOrderSyncPayload {
            account_ids: vec!["acc-1".into()],
        }),
        alerts: Some(vec![AlertSyncEntry {
            account_id: "acc-1".into(),
            settings: vec![crate::store::alerts::UsageAlertSetting {
                window_id: "five_hour".into(),
                enabled: true,
                threshold_percent: 20,
            }],
        }]),
        ui_state: Some(UiStateSyncPayload {
            sidebar_group_order: Some(vec!["anthropic".into()]),
            provider_order: Some(vec!["anthropic".into()]),
            sidebar_window: Some("five_hour".into()),
            collapsed_account_ids: Some(vec!["acc-1".into()]),
            collapsed_cards: Some(pages()),
            page_account_order: Some(pages()),
            sidebar_width: Some(300),
            theme: Some("dark".into()),
            accent_color: Some("#2563eb".into()),
            usage_display_mode: Some("left".into()),
            bottom_nav_labels: Some("on".into()),
        }),
    }
}

/// Adds a field this version does not know to every JSON object in `value`, except the maps whose
/// keys are page names (any key there is a page, not a field).
fn add_unknown_fields(value: &mut serde_json::Value) -> usize {
    const PAGE_MAPS: [&str; 2] = ["collapsed_cards", "page_account_order"];
    match value {
        serde_json::Value::Object(object) => {
            let mut added = 0;
            for (key, child) in object.iter_mut() {
                if !PAGE_MAPS.contains(&key.as_str()) {
                    added += add_unknown_fields(child);
                }
            }
            object.insert(
                "fieldFromANewerVersion".into(),
                serde_json::json!({ "nested": [1, "two", null] }),
            );
            added + 1
        }
        serde_json::Value::Array(items) => items.iter_mut().map(add_unknown_fields).sum(),
        _ => 0,
    }
}

/// New optional fields can be added to anything a peer sends (accounts, snapshots, windows, limit
/// resets, groups, settings, alerts, layout, secrets) without breaking older receivers: a field a
/// device does not know is ignored, and everything it does know still arrives. Nothing in the
/// payload may use `#[serde(deny_unknown_fields)]`.
#[test]
fn payload_fields_from_a_newer_peer_are_ignored() {
    let expected = serde_json::to_value(full_sync_payload()).unwrap();
    let mut from_newer_peer = expected.clone();
    let added = add_unknown_fields(&mut from_newer_peer);
    // Every struct in the payload got one, from the top level down to the secret's credentials.
    assert!(added >= 14, "only {added} objects were extended");

    let bytes = serde_json::to_vec(&from_newer_peer).unwrap();
    let parsed = super::payload::validate_payload(&bytes).unwrap();
    assert_eq!(serde_json::to_value(parsed).unwrap(), expected);
}

/// Fields a newer peer leaves out entirely parse too, so an older peer's payload is accepted. This
/// lists the fields that may be missing; a new one belongs here with `#[serde(default)]`.
#[test]
fn payload_from_an_older_peer_without_newer_fields_parses() {
    let mut payload = serde_json::to_value(full_sync_payload()).unwrap();
    let object = payload.as_object_mut().unwrap();
    for key in [
        "deleted_account_ids",
        "settings",
        "account_order",
        "alerts",
        "ui_state",
    ] {
        object.remove(key);
    }
    let account = &mut payload["accounts"][0]["account"];
    for key in ["provider", "providerAccountId", "chatgptAccountId"] {
        account.as_object_mut().unwrap().remove(key);
    }
    let usage = &mut account["lastUsage"];
    usage["windows"][0].as_object_mut().unwrap().remove("kind");
    let reset = usage["limitResets"][0].as_object_mut().unwrap();
    reset.remove("usable");
    reset.remove("clears");
    reset.remove("remaining");
    let mut without_resets = payload.clone();
    without_resets["accounts"][0]["account"]["lastUsage"]
        .as_object_mut()
        .unwrap()
        .remove("limitResets");

    let bytes = serde_json::to_vec(&payload).unwrap();
    let parsed = super::payload::validate_payload(&bytes).unwrap();
    assert!(parsed.settings.is_none() && parsed.ui_state.is_none());
    let reset = &parsed.accounts[0]
        .account
        .last_usage
        .as_ref()
        .unwrap()
        .limit_resets[0];
    assert!(reset.usable && reset.clears.is_empty() && reset.remaining == 1);

    let bytes = serde_json::to_vec(&without_resets).unwrap();
    let parsed = super::payload::validate_payload(&bytes).unwrap();
    assert!(parsed.accounts[0]
        .account
        .last_usage
        .as_ref()
        .unwrap()
        .limit_resets
        .is_empty());
}

/// `ResetTarget` shipped with its fallback, so a target a newer peer adds is read as `Other`
/// instead of refusing the payload (docs/DATA_COMPATIBILITY.md, rule 4).
#[test]
fn a_reset_target_from_a_newer_peer_is_read_as_other() {
    let mut payload = serde_json::to_value(full_sync_payload()).unwrap();
    *payload
        .pointer_mut("/accounts/0/account/lastUsage/limitResets/0/clears/0")
        .unwrap() = "monthly".into();
    let bytes = serde_json::to_vec(&payload).unwrap();
    let parsed = super::payload::validate_payload(&bytes).unwrap();
    let reset = &parsed.accounts[0]
        .account
        .last_usage
        .as_ref()
        .unwrap()
        .limit_resets[0];
    assert_eq!(reset.clears, [ResetTarget::Other]);
}

/// The limit of the rule above: a value this version does not know for an existing enum (a new
/// provider, window kind or freshness) is not ignored, and the whole payload is refused. New values
/// for those enums therefore need a fallback (`#[serde(other)]`) first, or must stay out of what
/// peers send. If this starts passing payloads through, update the additive-fields rule in
/// `docs/DATA_COMPATIBILITY.md`.
#[test]
fn an_unknown_enum_value_from_a_newer_peer_refuses_the_payload() {
    let expected = serde_json::to_value(full_sync_payload()).unwrap();
    let cases = [
        ("provider", "/accounts/0/account/provider", "new_provider"),
        (
            "window kind",
            "/accounts/0/account/lastUsage/windows/0/kind",
            "daily",
        ),
        (
            "freshness",
            "/accounts/0/account/lastUsage/freshness",
            "partial",
        ),
        (
            "secret provider",
            "/accounts/0/secret/provider",
            "new_provider",
        ),
    ];
    for (name, pointer, value) in cases {
        let mut payload = expected.clone();
        *payload.pointer_mut(pointer).unwrap() = value.into();
        let bytes = serde_json::to_vec(&payload).unwrap();
        assert!(
            super::payload::validate_payload(&bytes).is_err(),
            "an unknown {name} was accepted"
        );
    }
}

/// The page shows a pairing failure's message as it is: the sentences the pairing code writes
/// for people keep their text and get a code, and protocol detail never reaches the page.
#[test]
fn pairing_failures_are_sentences_with_codes() {
    use super::transport::{
        CANCELED_BY_USER, MORE_ACCOUNTS_THAN_SHOWN, NO_DEVICE, OTHER_DEVICE_DECLINED,
        ROLES_DISAGREE, TOO_MANY_WRONG_CODES, WRONG_CODE,
    };
    use crate::commands::error::ErrorCode;
    let cases = [
        (WRONG_CODE, ErrorCode::Invalid),
        (TOO_MANY_WRONG_CODES, ErrorCode::Invalid),
        (OTHER_DEVICE_DECLINED, ErrorCode::Cancelled),
        (CANCELED_BY_USER, ErrorCode::Cancelled),
        (NO_DEVICE, ErrorCode::NotFound),
        (ROLES_DISAGREE, ErrorCode::Pairing),
        (MORE_ACCOUNTS_THAN_SHOWN, ErrorCode::Pairing),
    ];
    for (sentence, code) in cases {
        let error = super::failure(sentence.to_string());
        assert_eq!((error.code, error.message.as_str()), (code, sentence));
    }
    for detail in [
        "Expected MSG_ACK",
        "Invalid handshake length: 12",
        "Socket accept error: Bearer abcdefghijklmnopqrstuvwxyz0123456789",
        "Timed out waiting for host account count",
    ] {
        let error = super::failure(detail.to_string());
        assert_eq!(error.code, ErrorCode::Pairing);
        assert_eq!(error.message, super::LINK_BROKE);
    }
}

fn local_host(port: u16) -> DiscoveredHost {
    DiscoveredHost {
        host: "127.0.0.1".into(),
        port,
        session_id: Uuid::new_v4(),
        session_nonce: vec![1; 16],
    }
}

/// A port nothing listens on, as a session that ended leaves in an announcement still cached.
async fn gone_port() -> u16 {
    let gone = TcpListener::bind("127.0.0.1:0").await.unwrap();
    gone.local_addr().unwrap().port()
}

/// A host whose announcement outlived its session (or whose device left the Wi-Fi) is not
/// joined, so the page falls back to AirDrop or Quick Share instead of "the link broke".
#[tokio::test]
async fn only_hosts_that_accept_a_connection_are_joined() {
    let live = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let live_port = live.local_addr().unwrap().port();
    let mut hosts = found(vec![local_host(gone_port().await), local_host(live_port)]);
    hosts.found_one().await.unwrap();
    assert_eq!(hosts.next().await.unwrap().host.port, live_port);
    assert!(hosts.next().await.is_none());
    assert_eq!(hosts.gone(), 1);

    let mut hosts = found(vec![local_host(gone_port().await)]);
    assert_eq!(
        hosts.found_one().await.unwrap_err(),
        super::discovery::NOT_FOUND
    );
    assert_eq!(hosts.gone(), 1);
}

/// A crowd of fake announcements makes the joiner hold only so many.
#[tokio::test]
async fn a_search_follows_a_bounded_number_of_hosts() {
    let port = gone_port().await;
    let mut hosts = found((0..20).map(|_| local_host(port)).collect());
    assert!(hosts.next().await.is_none());
    assert_eq!(hosts.gone(), super::discovery::MAX_DISCOVERED_HOSTS);
}

/// The page hears that the other device needs an update, unless a host that can pair answers.
#[tokio::test]
async fn a_search_that_found_no_host_says_why() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let live = local_host(listener.local_addr().unwrap().port());
    for (host, expected) in [
        (None, Err(super::discovery::OLDER_VERSION.to_string())),
        (Some(live), Ok(())),
    ] {
        let (sightings, receiver) = mpsc::channel(8);
        let older = Sighting::Problem(super::discovery::OLDER_VERSION.into());
        sightings.try_send(older).unwrap();
        if let Some(host) = host {
            sightings.try_send(Sighting::Host(host)).unwrap();
        }
        drop(sightings);
        let mut hosts = LiveHosts::follow(receiver, Duration::from_secs(2));
        assert_eq!(hosts.found_one().await, expected);
    }
}

/// The joiner connects as soon as one host answers, while the search goes on, and opens one
/// connection to it: a second one would find the host pausing after the first.
#[tokio::test]
async fn a_host_is_joined_at_once_on_its_first_connection() {
    let state = TestApp::new();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let host = local_host(listener.local_addr().unwrap().port());
    // Never closed: a search that keeps looking.
    let (sightings, receiver) = mpsc::channel(8);
    let hosts = LiveHosts::follow(receiver, Duration::from_secs(60));
    let _client = spawn_client_with(&state, hosts, TEST_CODE);
    // Reported twice, as when the search starts over.
    for _ in 0..2 {
        sightings.send(Sighting::Host(host.clone())).await.unwrap();
    }
    let (mut stream, _) = timeout(Duration::from_secs(2), listener.accept())
        .await
        .expect("connects without waiting for the search")
        .unwrap();
    let (kind, _) = timeout(Duration::from_secs(2), read_frame(&mut stream))
        .await
        .expect("the key exchange starts on that connection")
        .unwrap();
    assert_eq!(kind, MSG_HANDSHAKE_INIT);
    let second = timeout(Duration::from_millis(100), listener.accept()).await;
    assert!(second.is_err(), "one connection per host");
}

/// A gone host is tried again when the search hears it again, for a device still joining the
/// Wi-Fi; one that shares another code does not end the join while the right one may answer.
#[tokio::test]
async fn the_right_host_is_joined_after_gone_and_wrong_ones() {
    let (real_state, other_state) = (app_with_account().await, TestApp::new());
    let client_state = TestApp::new();
    let other = spawn_host(&other_state, "135790").await;
    let mut real = spawn_host(&real_state, TEST_CODE).await;
    let late_port = gone_port().await;
    let late = local_host(late_port);

    let (sightings, receiver) = mpsc::channel(8);
    let mut hosts = LiveHosts::follow(receiver, Duration::from_secs(60));
    sightings.send(Sighting::Host(late.clone())).await.unwrap();
    // A closed port refuses at once on most systems; Windows tries for about two seconds.
    let started = std::time::Instant::now();
    while hosts.gone() == 0 {
        assert!(started.elapsed() < Duration::from_secs(5));
        assert!(timeout(Duration::from_millis(50), hosts.found_one())
            .await
            .is_err());
    }
    let _listener = TcpListener::bind(("127.0.0.1", late_port)).await.unwrap();
    sightings.send(Sighting::Host(late)).await.unwrap();
    timeout(Duration::from_secs(2), hosts.found_one())
        .await
        .expect("tried again")
        .unwrap();

    let (sightings, receiver) = mpsc::channel(8);
    let hosts = LiveHosts::follow(receiver, Duration::from_secs(60));
    let mut client = spawn_client_with(&client_state, hosts, TEST_CODE);
    sightings
        .send(Sighting::Host(other.found.clone()))
        .await
        .unwrap();
    tokio::time::sleep(Duration::from_millis(200)).await;
    sightings
        .send(Sighting::Host(real.found.clone()))
        .await
        .unwrap();
    assert!(matches!(
        next(&mut real.events).await,
        PairingEvent::PeerConnected
    ));
    assert!(matches!(
        next(&mut client.events).await,
        PairingEvent::RoleSelection
    ));
}

/// The page is told of every status, those no event used to be sent for too: a code shown, the
/// search for a typed code's device ending in a connection, and a cancel.
#[tokio::test]
async fn every_status_change_is_announced_whoever_makes_it() {
    let state = TestApp::new();
    let mut status = state.pairing.watch_status();
    assert!(!status.has_changed().unwrap());

    let host = state
        .pairing
        .start_host(state.clone(), PairingRole::Receive)
        .await
        .unwrap();
    assert!(status.has_changed().unwrap());
    assert!(matches!(
        &*status.borrow_and_update(),
        super::PairingStatus::HostWaiting { session_id, .. } if *session_id == host.session_id
    ));

    state.pairing.cancel().await;
    assert!(status.has_changed().unwrap());
    assert_eq!(*status.borrow_and_update(), super::PairingStatus::Idle);
    state.pairing.cancel().await;
    assert!(!status.has_changed().unwrap(), "already idle");

    let epoch = state.pairing.testing_begin_start();
    state
        .pairing
        .start_client(
            state.clone(),
            found(Vec::new()),
            "KTQMPRXDHWAB".into(),
            epoch,
        )
        .await
        .unwrap();
    status.changed().await.unwrap();
    assert_ne!(*status.borrow_and_update(), super::PairingStatus::Idle);
    state.pairing.cancel().await;
}

/// macOS asks about local network access at the first announcement, which fails; the code is
/// announced once its user allows it, and not after the code is gone.
#[tokio::test]
async fn a_code_is_announced_once_local_network_access_is_allowed() {
    const REFUSED: &str = "Failed to advertise pairing service (DNS-SD -65570)";
    let pause = Duration::from_millis(1);
    let mut told = 0;
    let mut answers = vec![Ok(7), Err(REFUSED.to_string()), Err(REFUSED.to_string())];
    let announced = super::announce_once_allowed(
        pause,
        || std::future::ready(answers.pop().unwrap()),
        || std::future::ready(true),
        || told += 1,
    )
    .await;
    assert_eq!(announced, Some(Ok(7)));
    assert_eq!(told, 1, "the page is told once");

    let gone = super::announce_once_allowed(
        pause,
        || std::future::ready(Err::<(), _>(REFUSED.to_string())),
        || std::future::ready(false),
        || {},
    )
    .await;
    assert_eq!(gone, None);

    let mut tries = 0;
    let other = super::announce_once_allowed(
        pause,
        || {
            tries += 1;
            std::future::ready(Err::<(), _>("DNS-SD -65537".to_string()))
        },
        || std::future::ready(true),
        || panic!("not a refusal"),
    )
    .await;
    assert_eq!(other, Some(Err("DNS-SD -65537".into())));
    assert_eq!(tries, 1, "any other failure is final");
}

#[tokio::test]
async fn the_page_learns_that_the_network_is_blocked_only_for_the_code_it_shows() {
    let status = tokio::sync::watch::Sender::new(super::PairingStatus::HostWaiting {
        session_id: "shown".into(),
        join_code: "KTQMPRXDHWAB".into(),
        expires_at: 0,
        network_blocked: false,
    });
    let blocked = |status: &tokio::sync::watch::Sender<super::PairingStatus>| {
        matches!(
            &*status.borrow(),
            super::PairingStatus::HostWaiting {
                network_blocked: true,
                ..
            }
        )
    };
    super::set_network_blocked(&status, "older", true);
    assert!(!blocked(&status));
    super::set_network_blocked(&status, "shown", true);
    assert!(blocked(&status));
    super::set_network_blocked(&status, "shown", false);
    assert!(!blocked(&status));
    status.send_replace(super::PairingStatus::Idle);
    super::set_network_blocked(&status, "shown", true);
    assert_eq!(*status.borrow(), super::PairingStatus::Idle);
}
