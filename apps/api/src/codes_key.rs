//! The server key redeem codes are sealed with (ADR 0059), so staff with `codes.reveal` can see a
//! generated code again after the answer that made it. Read from `CYEX_TV_CODES_KEY`: 32 bytes,
//! as base64 or hex. Without it codes are made as before (hash and hint only).
//!
//! A sealed code is `1 || nonce (12) || ChaCha20-Poly1305(code)`, with the code's row ID as the
//! associated data, so a sealed value copied onto another row doesn't open. The leading byte
//! names the format, so a later key or cipher can sit beside this one.

use base64::Engine;
use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{ChaCha20Poly1305, Key, Nonce};
use uuid::Uuid;
use zeroize::{Zeroize, Zeroizing};

/// The environment variable the key is read from.
pub const ENV: &str = "CYEX_TV_CODES_KEY";
const VERSION: u8 = 1;
const NONCE_LEN: usize = 12;

pub struct CodesKey {
    cipher: ChaCha20Poly1305,
}

impl std::fmt::Debug for CodesKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("CodesKey(..)")
    }
}

impl CodesKey {
    pub fn new(mut bytes: [u8; 32]) -> Self {
        let cipher = ChaCha20Poly1305::new(Key::from_slice(&bytes));
        // The cipher keeps (and on drop wipes) its own copy; this one goes now.
        bytes.zeroize();
        Self { cipher }
    }

    /// 32 bytes as 64 hex digits or as base64 (standard or URL-safe, padded or not).
    pub fn parse(raw: &str) -> Result<Self, String> {
        let raw = raw.trim();
        let bytes: Zeroizing<Vec<u8>> = Zeroizing::new(
            if raw.len() == 64 && raw.bytes().all(|b| b.is_ascii_hexdigit()) {
                (0..32)
                    .map(|i| u8::from_str_radix(&raw[i * 2..i * 2 + 2], 16))
                    .collect::<Result<Vec<u8>, _>>()
                    .map_err(|_| format!("{ENV} isn't valid hex"))?
            } else {
                let engines = [
                    &base64::engine::general_purpose::STANDARD,
                    &base64::engine::general_purpose::STANDARD_NO_PAD,
                    &base64::engine::general_purpose::URL_SAFE,
                    &base64::engine::general_purpose::URL_SAFE_NO_PAD,
                ];
                engines
                    .iter()
                    .find_map(|e| e.decode(raw).ok())
                    .ok_or_else(|| format!("{ENV} must be 32 bytes as base64 or 64 hex digits"))?
            },
        );
        let key: Zeroizing<[u8; 32]> = Zeroizing::new(
            bytes
                .as_slice()
                .try_into()
                .map_err(|_| format!("{ENV} must be exactly 32 bytes"))?,
        );
        Ok(Self::new(*key))
    }

    /// The key from `source` (the environment in `main`): `None` when unset or empty, an error
    /// when set but not 32 bytes.
    pub fn from_source(source: impl Fn(&str) -> Option<String>) -> Result<Option<Self>, String> {
        // The text is wiped too once parsed, set or not.
        let raw = Zeroizing::new(source(ENV).unwrap_or_default());
        if raw.trim().is_empty() {
            return Ok(None);
        }
        Self::parse(&raw).map(Some)
    }

    /// Seals a code for the row `id`.
    pub fn seal(&self, id: Uuid, code: &str) -> Vec<u8> {
        let mut nonce = [0u8; NONCE_LEN];
        getrandom::fill(&mut nonce).expect("the OS random source is available");
        let sealed = self
            .cipher
            .encrypt(
                Nonce::from_slice(&nonce),
                Payload {
                    msg: code.as_bytes(),
                    aad: id.as_bytes(),
                },
            )
            .expect("sealing a short code can't fail");
        let mut out = Vec::with_capacity(1 + NONCE_LEN + sealed.len());
        out.push(VERSION);
        out.extend_from_slice(&nonce);
        out.extend_from_slice(&sealed);
        out
    }

    /// Opens a code sealed for the row `id`; `None` when it was sealed with another key, for
    /// another row, or changed.
    pub fn open(&self, id: Uuid, sealed: &[u8]) -> Option<String> {
        let (&version, rest) = sealed.split_first()?;
        if version != VERSION || rest.len() < NONCE_LEN {
            return None;
        }
        let (nonce, body) = rest.split_at(NONCE_LEN);
        let plain = self
            .cipher
            .decrypt(
                Nonce::from_slice(nonce),
                Payload {
                    msg: body,
                    aad: id.as_bytes(),
                },
            )
            .ok()?;
        String::from_utf8(plain).ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seals_and_opens_for_its_row_only() {
        let key = CodesKey::new([7; 32]);
        let id = Uuid::from_u128(1);
        let sealed = key.seal(id, "GIFTK7PX2Q");
        assert_eq!(sealed[0], VERSION);
        assert_eq!(key.open(id, &sealed).as_deref(), Some("GIFTK7PX2Q"));
        // Fresh nonce each time.
        assert_ne!(sealed, key.seal(id, "GIFTK7PX2Q"));
        // Another row, another key, a changed byte, a cut value: nothing.
        assert_eq!(key.open(Uuid::from_u128(2), &sealed), None);
        assert_eq!(CodesKey::new([8; 32]).open(id, &sealed), None);
        let mut bent = sealed.clone();
        *bent.last_mut().unwrap() ^= 1;
        assert_eq!(key.open(id, &bent), None);
        assert_eq!(key.open(id, &sealed[..10]), None);
        assert_eq!(key.open(id, &[]), None);
        let mut other_version = sealed;
        other_version[0] = 2;
        assert_eq!(key.open(id, &other_version), None);
    }

    #[test]
    fn keys_parse_from_hex_or_base64() {
        let id = Uuid::from_u128(3);
        let hex = "00".repeat(31) + "01";
        let b64 = base64::engine::general_purpose::STANDARD.encode({
            let mut b = [0u8; 32];
            b[31] = 1;
            b
        });
        let a = CodesKey::parse(&hex).unwrap();
        let b = CodesKey::parse(&format!(" {b64} ")).unwrap();
        assert_eq!(b.open(id, &a.seal(id, "ABCDEF")).as_deref(), Some("ABCDEF"));
        for bad in ["", "short", &"00".repeat(31), &"zz".repeat(32), "AAAA"] {
            assert!(CodesKey::parse(bad).is_err(), "{bad}");
        }
        assert!(CodesKey::from_source(|_| None).unwrap().is_none());
        assert!(
            CodesKey::from_source(|_| Some("  ".into()))
                .unwrap()
                .is_none()
        );
        assert!(CodesKey::from_source(|_| Some("nope".into())).is_err());
        assert_eq!(format!("{:?}", a), "CodesKey(..)");
    }
}
