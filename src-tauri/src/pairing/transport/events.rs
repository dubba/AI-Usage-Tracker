//! Progress each side reports to the pairing manager.

use crate::pairing::payload::SyncSummary;

#[derive(Debug, Clone)]
pub enum PairingEvent {
    /// The showing device: the other device proved it knows the code.
    PeerConnected,
    /// The joining device: its user now picks send or receive.
    RoleSelection,
    ConfirmTransfer {
        role: String, // "sender" | "receiver"
        account_count: usize,
    },
    Transferring,
    Completed(SyncSummary),
    Cancelled,
    Failed(String),
}
