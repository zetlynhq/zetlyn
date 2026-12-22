//! Local files Zetlyn keeps beside the kernel's own store, encrypted (decided 2026-12-17): the
//! search index (`data/search.sealed`) and the spell-check log (`data/normalize.sealed`). Before,
//! both lay in plain text on disk with words from your conversations, documents and messages.
//!
//! The key comes from the instance key (the one seed) with its own label, like every other key; it
//! lies on the same computer, so this protects against the files being copied or read on their own, not
//! against someone who has the whole working folder. XChaCha20-Poly1305, a fresh nonce each time.

use std::sync::OnceLock;

use chacha20poly1305::{
    XChaCha20Poly1305, XNonce,
    aead::{Aead, AeadCore, KeyInit, OsRng},
};
use sha2::{Digest, Sha256};

static CIPHER: OnceLock<XChaCha20Poly1305> = OnceLock::new();
const MAGIC: &[u8; 4] = b"ZLS1";

/// Sets the key, from the seed. Called once at start, before the index opens.
pub fn init(seed: &[u8; 32]) {
    let mut h = Sha256::new();
    h.update(b"zetlyn local files\0");
    h.update(seed);
    let key: [u8; 32] = h.finalize().into();
    let _ = CIPHER.set(XChaCha20Poly1305::new(&key.into()));
}

fn cipher() -> Result<&'static XChaCha20Poly1305, String> {
    CIPHER.get().ok_or_else(|| "the key for local files is not set".to_string())
}

/// Encrypts: magic, nonce, then the sealed bytes.
pub fn seal(plain: &[u8]) -> Result<Vec<u8>, String> {
    let nonce = XChaCha20Poly1305::generate_nonce(&mut OsRng);
    let ct = cipher()?.encrypt(&nonce, plain).map_err(|_| "could not encrypt".to_string())?;
    let mut out = Vec::with_capacity(4 + nonce.len() + ct.len());
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(&nonce);
    out.extend_from_slice(&ct);
    Ok(out)
}

/// Decrypts what `seal` made; fails on anything else or changed bytes.
pub fn open(data: &[u8]) -> Result<Vec<u8>, String> {
    if data.len() < 4 + 24 || &data[..4] != MAGIC {
        return Err("not a sealed file".into());
    }
    let nonce = XNonce::from_slice(&data[4..28]);
    cipher()?.decrypt(nonce, &data[28..]).map_err(|_| "could not decrypt (another key, or changed)".to_string())
}

/// Writes sealed bytes so that a crash never leaves half a file.
pub fn write(path: &std::path::Path, plain: &[u8]) -> Result<(), String> {
    let tmp = path.with_extension("sealed.tmp");
    std::fs::write(&tmp, seal(plain)?).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, path).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_sealed_opens_again_and_only_then() {
        init(&[7; 32]);
        let s = seal(b"Termin beim Arzt").unwrap();
        assert!(!s.windows(6).any(|w| w == b"Termin"));
        assert_eq!(open(&s).unwrap(), b"Termin beim Arzt");
        let mut bad = s.clone();
        *bad.last_mut().unwrap() ^= 1;
        assert!(open(&bad).is_err());
    }
}
