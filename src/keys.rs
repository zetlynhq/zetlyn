//! Every key from one seed: the kernel's `instance.key`.
//!
//! kernable already derives its vault key from the instance key. Zetlyn derives the rest the same
//! way, each with its own label: the root key (which signs grants, kept only in memory), its own
//! app key, and one key per approved block app. The key files the kernel and the SDK read
//! (`.keys/root.pub`, `app.key`, `app.grant`, `blocks/…`) are written again at every start, so the
//! instance key is the one file that matters: whoever has it can make all the others, and it is
//! the one to back up. Zetlyn never replaces it.
//!
//! Formats are kernable's own: a key file holds the 32-byte seed in hex, a `.pub` the key ID, a
//! `.grant` the signed grant (protobuf) in hex.

use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};

#[cfg(unix)]
use std::os::unix::fs::OpenOptionsExt;

use ed25519_dalek::SigningKey;
use kernable_core::{proto::Permission, signing};
use prost::Message;
use sha2::{Digest, Sha256};

pub const INSTANCE: &str = "instance.key";

/// The seed: the instance key, created on the first start (only the owner may read it).
pub fn seed(dir: &Path) -> Result<[u8; 32], String> {
    let path = dir.join(INSTANCE);
    if !path.exists() {
        let key = signing::generate_key();
        write_secret(&path, &key)?;
    }
    let text = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let bytes = hex::decode(text.trim()).map_err(|_| format!("{} is not a key", path.display()))?;
    bytes.try_into().map_err(|_| format!("{} is not a key", path.display()))
}

/// A key of its own for `label`, from the seed (one way: the seed cannot be found from it).
pub fn derive(seed: &[u8; 32], label: &str) -> SigningKey {
    let mut h = Sha256::new();
    h.update(b"zetlyn key v1\0");
    h.update(label.as_bytes());
    h.update(b"\0");
    h.update(seed);
    SigningKey::from_bytes(&h.finalize().into())
}

pub fn root(seed: &[u8; 32]) -> SigningKey {
    derive(seed, "root")
}

pub fn key_id(key: &SigningKey) -> String {
    signing::key_id(&key.verifying_key())
}

fn write_secret(path: &Path, key: &SigningKey) -> Result<(), String> {
    let mut f = fs::OpenOptions::new();
    f.write(true).create(true).truncate(true);
    // Readable by you only; on Windows the user folder's permissions do that (kernable likewise).
    #[cfg(unix)]
    f.mode(0o600);
    let mut f = f.open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    f.write_all(format!("{}\n", hex::encode(key.to_bytes())).as_bytes()).map_err(|e| e.to_string())
}

/// Writes `<name>.key` (only the owner may read it) and `<name>.pub` in `dir`.
pub fn write_key(dir: &Path, name: &str, key: &SigningKey) -> Result<PathBuf, String> {
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let path = dir.join(format!("{name}.key"));
    write_secret(&path, key)?;
    fs::write(dir.join(format!("{name}.pub")), format!("{}\n", key_id(key))).map_err(|e| e.to_string())?;
    Ok(path)
}

/// The permissions as `kernable grant` takes them: `<action>=<type>,<type>` or a bare `<type>`
/// for every action.
pub fn permissions(args: &[String]) -> Vec<Permission> {
    args.iter()
        .map(|a| {
            let (action, types) = a.split_once('=').unwrap_or(("*", a));
            Permission { action: action.to_owned(), types: types.split(',').map(str::to_owned).collect() }
        })
        .collect()
}

/// Writes `<name>.grant` in `dir`: the permissions for `key`, signed by the root key.
pub fn write_grant(dir: &Path, name: &str, root: &SigningKey, key: &SigningKey, perms: &[String]) -> Result<(), String> {
    write_grant_succeeding(dir, name, root, key, perms, "")
}

/// A grant that also lets the key take over what `succeeds` (another key's id) registered: its
/// listeners and aggregates (kernable's `--succeeds`).
pub fn write_grant_succeeding(dir: &Path, name: &str, root: &SigningKey, key: &SigningKey, perms: &[String], succeeds: &str) -> Result<(), String> {
    let now = crate::clock::system_now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0);
    let grant = signing::grant(root, &key_id(key), permissions(perms), succeeds, now);
    fs::write(dir.join(format!("{name}.grant")), format!("{}\n", hex::encode(grant.encode_to_vec()))).map_err(|e| e.to_string())
}

/// Before the kernel starts: the seed, `root.pub` for the kernel to trust, and Zetlyn's own key
/// with a grant for everything. Files that older versions left (`root.key`) are removed.
pub fn prepare(dir: &Path) -> Result<[u8; 32], String> {
    let seed = seed(dir)?;
    let root = root(&seed);
    fs::write(dir.join("root.pub"), format!("{}\n", key_id(&root))).map_err(|e| e.to_string())?;
    let app = derive(&seed, "app");
    write_key(dir, "app", &app)?;
    write_grant(dir, "app", &root, &app, &["*".to_string()])?;
    let _ = fs::remove_file(dir.join("root.key"));
    Ok(seed)
}

/// A block app's key and grant, written again from the seed (`.keys/blocks/<name>.key`); the grant
/// succeeds the key of the app's version before (empty: none), so the new version takes over its
/// listener.
pub fn block(dir: &Path, seed: &[u8; 32], name: &str, perms: &[String], succeeds: &str) -> Result<(PathBuf, String), String> {
    let key = derive(seed, &format!("block/{name}"));
    let path = write_key(dir, name, &key)?;
    write_grant_succeeding(dir, name, &root(seed), &key, perms, succeeds)?;
    Ok((path, key_id(&key)))
}

/// A block app key's id, without writing anything.
pub fn block_id(seed: &[u8; 32], name: &str) -> String {
    key_id(&derive(seed, &format!("block/{name}")))
}

/// One of Zetlyn's own narrow keys (a "card", `.keys/cards/<name>.key`) and its grant, written
/// again from the seed at every start: the same seed always gives the same card, so nothing
/// besides the instance key needs keeping.
pub fn card(dir: &Path, seed: &[u8; 32], name: &str, perms: &[String]) -> Result<PathBuf, String> {
    let key = derive(seed, &format!("card/{name}"));
    let dir = dir.join("cards");
    let path = write_key(&dir, name, &key)?;
    write_grant(&dir, name, &root(seed), &key, perms)?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_come_from_the_seed_alone() {
        let seed = [7u8; 32];
        assert_eq!(key_id(&derive(&seed, "app")), key_id(&derive(&seed, "app")));
        assert_ne!(key_id(&derive(&seed, "app")), key_id(&derive(&seed, "root")));
        assert_ne!(key_id(&derive(&seed, "app")), key_id(&derive(&[8u8; 32], "app")));
    }

    #[test]
    fn grants_are_signed_by_the_root() {
        let seed = [3u8; 32];
        let dir = std::env::temp_dir().join(format!("zetlyn-keys-{}", std::process::id()));
        let app = derive(&seed, "app");
        write_key(&dir, "app", &app).unwrap();
        write_grant(&dir, "app", &root(&seed), &app, &["submit=work.*".into(), "*".into()]).unwrap();
        let hex_text = fs::read_to_string(dir.join("app.grant")).unwrap();
        let g = kernable_core::proto::Grant::decode(hex::decode(hex_text.trim()).unwrap().as_slice()).unwrap();
        assert_eq!(g.key_id, key_id(&app));
        assert_eq!(g.permissions[0].action, "submit");
        assert_eq!(g.permissions[1].action, "*");
        assert!(g.root_sig.is_some());
        let _ = fs::remove_dir_all(&dir);
    }
}
