use chacha20poly1305::{
    aead::{Aead, KeyInit, Payload},
    XChaCha20Poly1305, XNonce,
};
use hkdf::Hkdf;
use rand::{CryptoRng, RngCore};
use sha2::{Digest, Sha256};
use spake2::{Ed25519Group, Identity, Password, Spake2};
use subtle::ConstantTimeEq;
use zeroize::{Zeroize, Zeroizing};

pub const KEY_INFO: &[u8] = b"ai-usage-tracker-pairing-v2";
/// Proves the joiner derived the same key, so it knew the link code.
pub const KEY_CONFIRM_JOINER_INFO: &[u8] = b"ai-usage-tracker-key-confirm-joiner";
/// Proves the host derived the same key, so it is the device showing the code.
pub const KEY_CONFIRM_HOST_INFO: &[u8] = b"ai-usage-tracker-key-confirm-host";
pub const CONFIRM_RECEIVER_INFO: &[u8] = b"ai-usage-tracker-confirm-receiver";
pub const CONFIRM_SENDER_INFO: &[u8] = b"ai-usage-tracker-confirm-sender";

const JOINER_IDENTITY: &[u8] = b"ai-usage-tracker-pairing-joiner";
const HOST_IDENTITY: &[u8] = b"ai-usage-tracker-pairing-host";

/// One side of the link-code key exchange (SPAKE2).
///
/// The link code is the shared password. Each side sends one message;
/// neither message lets an observer test codes offline, and a peer that does
/// not know the code ends up with a different key. That shows up when the
/// confirmation tags are compared, so each connection is one guess at the code.
pub struct PakeExchange {
    state: Spake2<Ed25519Group>,
}

impl PakeExchange {
    /// The device that typed the code. Returns the message to send to the host.
    pub fn start_joiner(code: &str) -> (Self, Vec<u8>) {
        Self::start_joiner_with(code, rand::rngs::OsRng)
    }

    fn start_joiner_with(code: &str, random: impl RngCore + CryptoRng) -> (Self, Vec<u8>) {
        let (state, message) = Spake2::<Ed25519Group>::start_a_with_rng(
            &Password::new(code.as_bytes()),
            &Identity::new(JOINER_IDENTITY),
            &Identity::new(HOST_IDENTITY),
            random,
        );
        (Self { state }, message)
    }

    /// The device that shows the code. Returns the message to send to the joiner.
    pub fn start_host(code: &str) -> (Self, Vec<u8>) {
        Self::start_host_with(code, rand::rngs::OsRng)
    }

    fn start_host_with(code: &str, random: impl RngCore + CryptoRng) -> (Self, Vec<u8>) {
        let (state, message) = Spake2::<Ed25519Group>::start_b_with_rng(
            &Password::new(code.as_bytes()),
            &Identity::new(JOINER_IDENTITY),
            &Identity::new(HOST_IDENTITY),
            random,
        );
        (Self { state }, message)
    }

    /// Derives the session key from the peer's message. `salt` is the host's
    /// session nonce. A malformed message is an error; a wrong code is not: it
    /// yields a key the peer does not share. The key is wiped when dropped.
    pub fn finish(self, peer_message: &[u8], salt: &[u8]) -> Result<Zeroizing<[u8; 32]>, String> {
        let mut shared = self
            .state
            .finish(peer_message)
            .map_err(|_| "The other device sent an invalid key exchange message.".to_string())?;
        let hk = Hkdf::<Sha256>::new(Some(salt), &shared);
        shared.zeroize();
        let mut key = Zeroizing::new([0u8; 32]);
        hk.expand(KEY_INFO, key.as_mut())
            .map_err(|_| "Failed to derive the pairing key".to_string())?;
        Ok(key)
    }
}

/// Builds the transcript the confirmation tags and the payload encryption are
/// bound to: `session_id (16B) || session_nonce || joiner message || host message`.
pub fn build_transcript(
    session_id: &[u8; 16],
    session_nonce: &[u8],
    joiner_message: &[u8],
    host_message: &[u8],
) -> Vec<u8> {
    let mut transcript =
        Vec::with_capacity(16 + session_nonce.len() + joiner_message.len() + host_message.len());
    transcript.extend_from_slice(session_id);
    transcript.extend_from_slice(session_nonce);
    transcript.extend_from_slice(joiner_message);
    transcript.extend_from_slice(host_message);
    transcript
}

/// A tag only a holder of `encryption_key` can compute for this session.
/// `role_info` separates the tags so one side's tag cannot be replayed as the
/// other's.
pub fn compute_confirmation_tag(
    encryption_key: &[u8; 32],
    transcript: &[u8],
    role_info: &[u8],
) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(role_info);
    hasher.update(encryption_key);
    hasher.update(transcript);
    let mut tag = [0u8; 32];
    tag.copy_from_slice(&hasher.finalize());
    tag
}

/// Verifies a confirmation tag in constant time.
pub fn verify_confirmation_tag(
    encryption_key: &[u8; 32],
    transcript: &[u8],
    role_info: &[u8],
    received_tag: &[u8; 32],
) -> bool {
    let expected = compute_confirmation_tag(encryption_key, transcript, role_info);
    expected.ct_eq(received_tag).into()
}

/// Encrypts plaintext using XChaCha20-Poly1305 with a 24-byte random nonce and AAD.
/// Returns `[24 bytes nonce] || [ciphertext + 16 bytes tag]`.
pub fn encrypt_payload(
    encryption_key: &[u8; 32],
    aad: &[u8],
    plaintext: &[u8],
) -> Result<Vec<u8>, String> {
    let cipher = XChaCha20Poly1305::new(encryption_key.into());
    let mut nonce_bytes = [0u8; 24];
    rand::rngs::OsRng.fill_bytes(&mut nonce_bytes);
    let nonce = XNonce::from_slice(&nonce_bytes);

    let payload = Payload {
        msg: plaintext,
        aad,
    };

    let ciphertext = cipher
        .encrypt(nonce, payload)
        .map_err(|e| format!("Encryption error: {e}"))?;

    let mut out = Vec::with_capacity(24 + ciphertext.len());
    out.extend_from_slice(&nonce_bytes);
    out.extend_from_slice(&ciphertext);
    Ok(out)
}

/// Decrypts payload using XChaCha20-Poly1305.
/// Input must be at least 24 bytes (nonce) + 16 bytes (Poly1305 tag).
/// What comes out holds sign-ins, so it is wiped when dropped.
pub fn decrypt_payload(
    encryption_key: &[u8; 32],
    aad: &[u8],
    ciphertext_with_nonce: &[u8],
) -> Result<Zeroizing<Vec<u8>>, String> {
    if ciphertext_with_nonce.len() < 40 {
        return Err("Ciphertext too short".into());
    }

    let (nonce_bytes, ciphertext) = ciphertext_with_nonce.split_at(24);
    let nonce = XNonce::from_slice(nonce_bytes);
    let cipher = XChaCha20Poly1305::new(encryption_key.into());

    let payload = Payload {
        msg: ciphertext,
        aad,
    };

    cipher
        .decrypt(nonce, payload)
        .map(Zeroizing::new)
        .map_err(|_| "Decryption or authentication tag failure".to_string())
}

/// What two app versions must agree on, byte for byte. A library upgrade that changes any of these
/// values would leave devices on the old and new versions unable to sync: do not update them to
/// make a test pass, but add a protocol version instead.
#[cfg(test)]
mod wire_format {
    use super::*;

    const CODE: &str = "KTQMPRXDHWAB";
    const SALT: &[u8] = b"0123456789abcdef";

    /// "Random" bytes that are always the same.
    struct Fixed(u8);

    impl RngCore for Fixed {
        fn next_u32(&mut self) -> u32 {
            let mut bytes = [0; 4];
            self.fill_bytes(&mut bytes);
            u32::from_le_bytes(bytes)
        }
        fn next_u64(&mut self) -> u64 {
            let mut bytes = [0; 8];
            self.fill_bytes(&mut bytes);
            u64::from_le_bytes(bytes)
        }
        fn fill_bytes(&mut self, dest: &mut [u8]) {
            for byte in dest {
                *byte = self.0;
                self.0 = self.0.wrapping_mul(5).wrapping_add(1);
            }
        }
        fn try_fill_bytes(&mut self, dest: &mut [u8]) -> Result<(), rand::Error> {
            self.fill_bytes(dest);
            Ok(())
        }
    }

    impl CryptoRng for Fixed {}

    fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|byte| format!("{byte:02x}")).collect()
    }

    #[test]
    fn the_key_exchange_is_unchanged() {
        let (joiner, joiner_message) = PakeExchange::start_joiner_with(CODE, Fixed(1));
        let (host, host_message) = PakeExchange::start_host_with(CODE, Fixed(2));
        assert_eq!(
            hex(&joiner_message),
            "41201a008d6f991d710d450610fe23946b0109ab41a99e7b5331737d592ba4abc5"
        );
        assert_eq!(
            hex(&host_message),
            "42ffb5c987fd09d7ad17f6be2614175fd4f591004f1a830b2b2478a409d56415b7"
        );
        let key = joiner.finish(&host_message, SALT).unwrap();
        assert_eq!(*key, *host.finish(&joiner_message, SALT).unwrap());
        assert_eq!(
            hex(&*key),
            "ab3db93fa12f516bb141c456724cde9811ec89f4a6a40d4f34ed966ce1276104"
        );

        let transcript = build_transcript(&[7; 16], SALT, &joiner_message, &host_message);
        let tag = compute_confirmation_tag(&key, &transcript, KEY_CONFIRM_JOINER_INFO);
        assert_eq!(
            hex(&tag),
            "30eec03d9ab672fdba99ad1d8e87b75ab55166a11ebe9e91052ef099b6299bf9"
        );
    }
}
