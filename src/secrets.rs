//! Secrets of connections (decided 2026-12-20): an IMAP app password, a calendar's secret iCal
//! link. Never in the event log, never shown again, never sent anywhere but to the server they
//! belong to: one sealed file, `data/secrets.sealed` (see `sealed`), a connection id to its secret.
//! Removing a connection removes its secret.

use std::{
    collections::BTreeMap,
    path::PathBuf,
    sync::{Mutex, OnceLock},
};

static PATH: OnceLock<PathBuf> = OnceLock::new();
static LOCK: Mutex<()> = Mutex::new(());

/// Where the file lies: the instance's internal data folder. Called once at start.
pub fn init(internal: &std::path::Path) {
    let _ = PATH.set(internal.join("secrets.sealed"));
}

fn load() -> BTreeMap<String, String> {
    let Some(p) = PATH.get() else { return BTreeMap::new() };
    std::fs::read(p).ok().and_then(|b| crate::sealed::open(&b).ok()).and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

fn store(m: &BTreeMap<String, String>) -> Result<(), String> {
    let p = PATH.get().ok_or("secrets are not set up")?;
    crate::sealed::write(p, &serde_json::to_vec(m).map_err(|e| e.to_string())?)
}

pub fn get(id: &str) -> Option<String> {
    let _g = LOCK.lock().unwrap();
    load().remove(id)
}

pub fn set(id: &str, secret: &str) -> Result<(), String> {
    let _g = LOCK.lock().unwrap();
    let mut m = load();
    m.insert(id.to_string(), secret.to_string());
    store(&m)
}

pub fn remove(id: &str) -> Result<(), String> {
    let _g = LOCK.lock().unwrap();
    let mut m = load();
    if m.remove(id).is_some() { store(&m) } else { Ok(()) }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_secret_is_kept_sealed_and_removed() {
        crate::sealed::init(&[3; 32]);
        let dir = std::env::temp_dir().join(format!("zetlyn-secrets-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        super::init(&dir);
        super::set("gmail", "abcd efgh ijkl mnop").unwrap();
        assert_eq!(super::get("gmail").as_deref(), Some("abcd efgh ijkl mnop"));
        let raw = std::fs::read(dir.join("secrets.sealed")).unwrap();
        assert!(!raw.windows(4).any(|w| w == b"abcd"), "not in plain text");
        super::remove("gmail").unwrap();
        assert!(super::get("gmail").is_none());
        let _ = std::fs::remove_dir_all(dir);
    }
}
