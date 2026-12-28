//! Backups (MILESTONE.md M0 0.1, decided 2026-12-28): every day, and when you press "Back up now",
//! one complete copy of Zetlyn into a folder you choose (an external disk, a NAS), encrypted to a
//! recovery key Zetlyn shows you once. Zetlyn keeps only the key's public half, so it can write
//! backups but never read them; with the key, any computer restores one (`zetlyn restore`).
//!
//! What a backup holds:
//! - `kernel.export`: everything the running kernel holds (every record, every file of the data
//!   store, the vault values still sealed with its vault key), written by `kernable export` with a
//!   narrow key that may only export; kernable signs a checkpoint first and `kernable import`
//!   checks the whole file before it writes anything;
//! - `.keys/instance.key`: the one key (every other key comes from it);
//! - every other file in `data/` (sealed secrets, what reading your archive found, learned
//!   spellings, …; SQLite files copied in one consistent view), but not the search index, which
//!   rebuilds itself;
//! - the installed block apps (`blocks/`, without their shared build folder);
//! - `MANIFEST.json` last: each entry's size and SHA-256, checked before a restore writes anything.
//!
//! The file (`zetlyn-backup-<date>-<time>.zbk`, format 1): `ZBK1`, a fresh X25519 public key, then
//! chunks of at most 1 MiB, each `u32` length and ChaCha20-Poly1305 ciphertext under a key from
//! X25519 with the recovery key; a chunk's nonce is its number and whether it is the last, so
//! chunks cannot be reordered, dropped or cut off unnoticed. Inside, entries one after the other:
//! `E`, `u16` path length, path, `u64` size, bytes; `Z` at the end.
//!
//! Kept: the newest of each of the last 7 days and of the 4 weeks before them; older backups
//! Zetlyn made are removed from the folder.

use std::{
    collections::{BTreeMap, HashMap},
    fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
    sync::{Mutex, OnceLock},
    time::Duration,
};

use chacha20poly1305::{
    ChaCha20Poly1305, KeyInit,
    aead::{Aead, OsRng},
};
use curve25519_dalek::montgomery::MontgomeryPoint;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::domain::Zetlyn;

const MAGIC: &[u8; 4] = b"ZBK1";
const CHUNK: usize = 1 << 20;
const PREFIX: &str = "zetlyn-backup-";
const SUFFIX: &str = ".zbk";
/// The kernel's own stores and log: they come through `kernable export`.
const KERNEL_FILES: [&str; 4] = ["events.db", "snapshots.db", "vault.db", "kernel.log"];

/// Where Zetlyn runs, set at start.
struct Place {
    root: PathBuf,
    kernel_url: String,
    /// The narrow key that may only export.
    card: PathBuf,
}

static PLACE: OnceLock<Place> = OnceLock::new();

/// At start: the narrow key that may only export (from the instance key, like every key).
pub fn init(root: &Path, kernel: &crate::kernel::Kernel) -> Result<(), String> {
    let card = crate::keys::card(&kernel.keys, &kernel.seed, "backup", &["export=*".to_string()])?;
    let _ = PLACE.set(Place { root: root.to_path_buf(), kernel_url: kernel.url.clone(), card });
    Ok(())
}

fn place() -> Result<&'static Place, String> {
    PLACE.get().ok_or_else(|| "backups are not ready yet".to_string())
}

/* ---------- settings ---------- */

/// What `data/backup.json` keeps: no secret, only where backups go and to which key.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Settings {
    /// Where the daily backup goes; empty: no daily backup.
    #[serde(default)]
    pub folder: String,
    /// The recovery key's public half (hex); empty: none made yet.
    #[serde(default)]
    pub recipient: String,
    /// The first characters of its hash: shown so you can tell which key a backup needs.
    #[serde(default)]
    pub fingerprint: String,
    #[serde(default)]
    pub set_at: i64,
    /// How the last daily backup went.
    #[serde(default)]
    pub last: Option<Last>,
    /// Where you last backed up by hand (offered again).
    #[serde(default)]
    pub last_folder: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Last {
    pub at: i64,
    pub ok: bool,
    #[serde(default)]
    pub file: String,
    #[serde(default)]
    pub bytes: u64,
    #[serde(default)]
    pub note: String,
}

fn settings_path(root: &Path) -> PathBuf {
    root.join("data").join("backup.json")
}

pub fn settings() -> Option<Settings> {
    let p = place().ok()?;
    fs::read_to_string(settings_path(&p.root)).ok().and_then(|t| serde_json::from_str(&t).ok())
}

fn save(s: &Settings) -> Result<(), String> {
    let p = settings_path(&place()?.root);
    let tmp = p.with_extension("json.tmp");
    fs::write(&tmp, serde_json::to_vec_pretty(s).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    fs::rename(&tmp, &p).map_err(|e| e.to_string())
}

/// The folder must exist and take files: it is tried with a small file first.
fn check_folder(folder: &str) -> Result<PathBuf, String> {
    let f = PathBuf::from(folder.trim());
    if !f.is_absolute() {
        return Err("the folder needs its whole path, like /Volumes/Backup/Zetlyn".into());
    }
    if !f.is_dir() {
        return Err(format!("{} is not a folder (is the disk connected?)", f.display()));
    }
    let probe = f.join(".zetlyn-write-test");
    fs::write(&probe, b"ok").map_err(|e| format!("Zetlyn cannot write to {}: {e}", f.display()))?;
    let _ = fs::remove_file(probe);
    Ok(f)
}

/// The recovery key, made when first needed (a backup now, or the daily backup) or anew when you
/// lost yours: returned once, to be shown once, with its mark. Zetlyn keeps only its public half.
pub fn new_recovery_key(renew: bool) -> Result<(String, String), String> {
    let old = settings().unwrap_or_default();
    if !old.recipient.is_empty() && !renew {
        return Err("there is a recovery key already".into());
    }
    let (key, public) = new_key();
    let s = Settings { recipient: hex::encode(public), fingerprint: fingerprint(&public), set_at: now(), ..old };
    save(&s)?;
    Ok((show_key(&key), s.fingerprint))
}

/// The daily backup into `folder`, or none (`None`). Needs the recovery key first.
pub fn set_daily(folder: Option<&str>) -> Result<(), String> {
    let mut s = settings().filter(|s| !s.recipient.is_empty()).ok_or("the recovery key comes first")?;
    match folder {
        Some(f) => {
            check_folder(f)?;
            s.folder = f.trim().to_string();
        }
        None => s.folder.clear(),
    }
    save(&s)
}

/* ---------- the recovery key ---------- */

fn new_key() -> ([u8; 32], [u8; 32]) {
    let key: [u8; 32] = ChaCha20Poly1305::generate_key(&mut OsRng).into();
    (key, MontgomeryPoint::mul_base_clamped(key).0)
}

fn fingerprint(public: &[u8; 32]) -> String {
    let h = Sha256::digest(public);
    hex::encode(&h[..4]).to_uppercase()
}

/// Crockford's base32: no I, L, O or U, so it reads and types without mix-ups.
const B32: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

/// The key as you write it down: 32 bytes and a 2-byte check, in base32, groups of five.
fn show_key(key: &[u8; 32]) -> String {
    let mut bytes = key.to_vec();
    bytes.extend_from_slice(&Sha256::digest(key)[..2]);
    let (mut out, mut acc, mut bits) = (String::new(), 0u32, 0);
    for b in bytes {
        acc = (acc << 8) | b as u32;
        bits += 8;
        while bits >= 5 {
            bits -= 5;
            out.push(B32[((acc >> bits) & 31) as usize] as char);
        }
    }
    if bits > 0 {
        out.push(B32[((acc << (5 - bits)) & 31) as usize] as char);
    }
    out.as_bytes().chunks(5).map(|c| String::from_utf8_lossy(c).into_owned()).collect::<Vec<_>>().join("-")
}

/// The key from what you typed: case, spaces and dashes do not matter, O reads as 0, I and L as 1.
pub fn parse_key(text: &str) -> Result<[u8; 32], String> {
    let (mut bytes, mut acc, mut bits) = (vec![], 0u32, 0);
    for c in text.chars().filter(|c| c.is_ascii_alphanumeric()) {
        let c = match c.to_ascii_uppercase() {
            'O' => '0',
            'I' | 'L' => '1',
            c => c,
        };
        let v = B32.iter().position(|b| *b as char == c).ok_or("the recovery key has a letter it cannot have")? as u32;
        acc = (acc << 5) | v;
        bits += 5;
        if bits >= 8 {
            bits -= 8;
            bytes.push((acc >> bits) as u8);
        }
    }
    if bytes.len() != 34 {
        return Err("the recovery key is not complete (55 characters)".into());
    }
    let key: [u8; 32] = bytes[..32].try_into().unwrap();
    if Sha256::digest(key)[..2] != bytes[32..] {
        return Err("the recovery key has a typo".into());
    }
    Ok(key)
}

/* ---------- the encrypted file ---------- */

fn file_key(shared: &[u8; 32], eph: &[u8; 32], recipient: &[u8; 32]) -> ChaCha20Poly1305 {
    let mut h = Sha256::new();
    h.update(b"zetlyn backup v1\0");
    h.update(shared);
    h.update(eph);
    h.update(recipient);
    let k: [u8; 32] = h.finalize().into();
    ChaCha20Poly1305::new(&k.into())
}

fn nonce(n: u64, last: bool) -> [u8; 12] {
    let mut x = [0u8; 12];
    x[..8].copy_from_slice(&n.to_be_bytes());
    x[8] = last as u8;
    x
}

/// Writes a backup's bytes encrypted to the recovery key's public half, chunk by chunk.
struct Sealer<W: Write> {
    out: W,
    cipher: ChaCha20Poly1305,
    buf: Vec<u8>,
    n: u64,
    written: u64,
}

impl<W: Write> Sealer<W> {
    fn new(mut out: W, recipient: &[u8; 32]) -> io::Result<Self> {
        let (eph_secret, eph) = new_key();
        let shared = MontgomeryPoint(*recipient).mul_clamped(eph_secret).0;
        out.write_all(MAGIC)?;
        out.write_all(&eph)?;
        Ok(Sealer { out, cipher: file_key(&shared, &eph, recipient), buf: Vec::with_capacity(CHUNK), n: 0, written: 36 })
    }

    fn seal(&mut self, last: bool) -> io::Result<()> {
        let ct = self.cipher.encrypt(&nonce(self.n, last).into(), self.buf.as_slice()).map_err(|_| io::Error::other("cannot encrypt"))?;
        self.out.write_all(&(ct.len() as u32).to_be_bytes())?;
        self.out.write_all(&ct)?;
        self.written += 4 + ct.len() as u64;
        self.n += 1;
        self.buf.clear();
        Ok(())
    }

    fn finish(mut self) -> io::Result<(W, u64)> {
        self.seal(true)?;
        self.out.flush()?;
        Ok((self.out, self.written))
    }
}

impl<W: Write> Write for Sealer<W> {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        let take = (CHUNK - self.buf.len()).min(data.len());
        self.buf.extend_from_slice(&data[..take]);
        if self.buf.len() == CHUNK {
            self.seal(false)?;
        }
        Ok(take)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// Reads a backup back with the recovery key; refuses a wrong key and anything changed or cut off.
struct Opener<R: Read> {
    inp: R,
    cipher: ChaCha20Poly1305,
    buf: Vec<u8>,
    pos: usize,
    n: u64,
    done: bool,
}

impl<R: Read> Opener<R> {
    fn new(mut inp: R, key: &[u8; 32]) -> Result<Self, String> {
        let mut head = [0u8; 36];
        inp.read_exact(&mut head).map_err(|_| "this is not a Zetlyn backup".to_string())?;
        if &head[..4] != MAGIC {
            return Err("this is not a Zetlyn backup".into());
        }
        let eph: [u8; 32] = head[4..].try_into().unwrap();
        let shared = MontgomeryPoint(eph).mul_clamped(*key).0;
        let recipient = MontgomeryPoint::mul_base_clamped(*key).0;
        Ok(Opener { inp, cipher: file_key(&shared, &eph, &recipient), buf: vec![], pos: 0, n: 0, done: false })
    }

    fn next_chunk(&mut self) -> io::Result<bool> {
        if self.done {
            return Ok(false);
        }
        let mut len = [0u8; 4];
        self.inp.read_exact(&mut len).map_err(|_| io::Error::other("the backup is cut off"))?;
        let len = u32::from_be_bytes(len) as usize;
        if len > CHUNK + 16 {
            return Err(io::Error::other("the backup is damaged"));
        }
        let mut ct = vec![0u8; len];
        self.inp.read_exact(&mut ct).map_err(|_| io::Error::other("the backup is cut off"))?;
        let plain = match self.cipher.decrypt(&nonce(self.n, false).into(), ct.as_slice()) {
            Ok(p) => p,
            Err(_) => {
                let p = self.cipher.decrypt(&nonce(self.n, true).into(), ct.as_slice()).map_err(|_| {
                    io::Error::other(if self.n == 0 { "the recovery key does not open this backup (another key, or the file was changed)" } else { "the backup was changed or is damaged" })
                })?;
                self.done = true;
                p
            }
        };
        self.n += 1;
        self.buf = plain;
        self.pos = 0;
        Ok(true)
    }
}

impl<R: Read> Read for Opener<R> {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        while self.pos == self.buf.len() {
            if !self.next_chunk()? {
                return Ok(0);
            }
        }
        let k = (self.buf.len() - self.pos).min(out.len());
        out[..k].copy_from_slice(&self.buf[self.pos..self.pos + k]);
        self.pos += k;
        Ok(k)
    }
}

/* ---------- entries ---------- */

/// Writes one file as an entry, and notes its size and hash for the manifest.
fn put_file(w: &mut impl Write, path: &str, file: &Path, manifest: &mut BTreeMap<String, Value>) -> Result<(), String> {
    let mut f = fs::File::open(file).map_err(|e| format!("{}: {e}", file.display()))?;
    let size = f.metadata().map_err(|e| e.to_string())?.len();
    w.write_all(b"E").map_err(|e| e.to_string())?;
    w.write_all(&(path.len() as u16).to_be_bytes()).map_err(|e| e.to_string())?;
    w.write_all(path.as_bytes()).map_err(|e| e.to_string())?;
    w.write_all(&size.to_be_bytes()).map_err(|e| e.to_string())?;
    let mut h = Sha256::new();
    let mut left = size;
    let mut buf = vec![0u8; 256 * 1024];
    while left > 0 {
        let want = left.min(buf.len() as u64) as usize;
        let k = f.read(&mut buf[..want]).map_err(|e| e.to_string())?;
        if k == 0 {
            return Err(format!("{} changed while it was backed up", file.display()));
        }
        h.update(&buf[..k]);
        w.write_all(&buf[..k]).map_err(|e| e.to_string())?;
        left -= k as u64;
    }
    manifest.insert(path.to_string(), json!({ "size": size, "sha256": hex::encode(h.finalize()) }));
    Ok(())
}

fn put_bytes(w: &mut impl Write, path: &str, data: &[u8]) -> Result<(), String> {
    w.write_all(b"E").map_err(|e| e.to_string())?;
    w.write_all(&(path.len() as u16).to_be_bytes()).map_err(|e| e.to_string())?;
    w.write_all(path.as_bytes()).map_err(|e| e.to_string())?;
    w.write_all(&(data.len() as u64).to_be_bytes()).map_err(|e| e.to_string())?;
    w.write_all(data).map_err(|e| e.to_string())
}

/// Which files of the working folder go into a backup besides the kernel's export, as (path in the
/// backup, file); SQLite files are first copied in one consistent view into `tmp`.
fn own_files(root: &Path, tmp: &Path) -> Result<Vec<(String, PathBuf)>, String> {
    let mut out = vec![(".keys/instance.key".to_string(), root.join(".keys").join(crate::keys::INSTANCE))];
    let data = root.join("data");
    for e in walkdir::WalkDir::new(&data).into_iter().filter_map(Result::ok).filter(|e| e.file_type().is_file()) {
        let rel = e.path().strip_prefix(&data).unwrap_or(e.path());
        let rel_s = rel.to_string_lossy().replace('\\', "/");
        let name = e.file_name().to_string_lossy().to_string();
        let top = rel_s.split('/').next().unwrap_or("");
        let kernel = KERNEL_FILES.iter().any(|k| name == *k || name.starts_with(&format!("{k}-")) || name.starts_with(&format!("{k}.")));
        if kernel || top == "files" || name.ends_with(".lock") || name.ends_with("-wal") || name.ends_with("-shm") || name == "search.sealed" || name.ends_with(".tmp") {
            continue;
        }
        if name.ends_with(".db") {
            let copy = tmp.join(format!("db-{}", rel_s.replace('/', "_")));
            let _ = fs::remove_file(&copy);
            let c = rusqlite::Connection::open_with_flags(e.path(), rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(|e| e.to_string())?;
            c.execute("VACUUM INTO ?1", [copy.to_string_lossy().as_ref()]).map_err(|e| format!("{rel_s}: {e}"))?;
            out.push((format!("data/{rel_s}"), copy));
        } else {
            out.push((format!("data/{rel_s}"), e.path().to_path_buf()));
        }
    }
    let blocks = root.join("blocks");
    for e in walkdir::WalkDir::new(&blocks).into_iter().filter_entry(|e| !(e.depth() == 1 && e.file_name() == "target")).filter_map(Result::ok).filter(|e| e.file_type().is_file()) {
        let rel = e.path().strip_prefix(&blocks).unwrap_or(e.path()).to_string_lossy().replace('\\', "/");
        if rel.split('/').any(|p| p == "target") {
            continue;
        }
        out.push((format!("blocks/{rel}"), e.path().to_path_buf()));
    }
    Ok(out)
}

/* ---------- backing up ---------- */

static RUNNING: Mutex<bool> = Mutex::new(false);

/// Whether a backup is being made right now.
pub fn running() -> bool {
    *RUNNING.lock().unwrap()
}

/// Makes a backup now, into the folder backups go to or, once, into `to` (another folder you
/// choose: a USB stick, say; nothing is removed there). Records how a daily one went and, when it
/// failed, opens a problem (resolved by the next one that works).
pub async fn run(z: &Zetlyn, to: Option<&str>) -> Result<Last, String> {
    {
        let mut r = RUNNING.lock().unwrap();
        if *r {
            return Err("a backup is being made already".into());
        }
        *r = true;
    }
    let result = make(z, to).await;
    *RUNNING.lock().unwrap() = false;
    let last = match &result {
        Ok((file, bytes)) => Last { at: now(), ok: true, file: file.clone(), bytes: *bytes, note: String::new() },
        Err(e) => Last { at: now(), ok: false, file: String::new(), bytes: 0, note: e.clone() },
    };
    if let Some(f) = to {
        if result.is_ok() {
            if let Some(mut s) = settings() {
                s.last_folder = f.trim().to_string();
                let _ = save(&s);
            }
        }
        return result.map(|_| last);
    }
    if let Some(mut s) = settings() {
        s.last = Some(last.clone());
        let _ = save(&s);
    }
    let id = crate::problems::problem_id("backup", "", "backup");
    match &result {
        Ok(_) => {
            let _ = crate::problems::resolve(z, &id, "zetlyn").await;
        }
        Err(e) => {
            let _ = crate::problems::open(z, "backup", "", "backup", "The backup did not work", e, None).await;
        }
    }
    result.map(|_| last)
}

async fn make(z: &Zetlyn, to: Option<&str>) -> Result<(String, u64), String> {
    let p = place()?;
    let s = settings().filter(|s| !s.recipient.is_empty()).ok_or("a backup needs your recovery key first")?;
    let target = to.unwrap_or(&s.folder);
    if target.trim().is_empty() {
        return Err("choose the folder the backup goes to".into());
    }
    let folder = check_folder(target)?;
    let recipient: [u8; 32] = hex::decode(&s.recipient).ok().and_then(|b| b.try_into().ok()).ok_or("the recovery key's public half is damaged: set up a new key")?;
    // Work space inside the working folder (as plain as it, readable by you only), emptied after.
    let tmp = p.root.join(".backup-tmp");
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&tmp, fs::Permissions::from_mode(0o700));
    }
    let result = make_in(z, p, &folder, &recipient, &tmp, to.is_none()).await;
    let _ = fs::remove_dir_all(&tmp);
    result
}

async fn make_in(z: &Zetlyn, p: &Place, folder: &Path, recipient: &[u8; 32], tmp: &Path, prune_after: bool) -> Result<(String, u64), String> {
    // 1. The kernel's export, from the running kernel (it signs a checkpoint first).
    let export = tmp.join("kernel.export");
    let addr = p.kernel_url.trim_start_matches("http://").to_string();
    let out = tokio::process::Command::new(crate::kernel::binary())
        .args(["export", &addr, &p.card.to_string_lossy(), &export.to_string_lossy()])
        .stdin(std::process::Stdio::null())
        .output()
        .await
        .map_err(|e| format!("cannot run kernable for the export: {e}"))?;
    if !out.status.success() {
        return Err(format!("the kernel's export failed: {}", String::from_utf8_lossy(&out.stderr).trim()));
    }
    // 2. The readable copy: your world as Markdown and JSON, your documents as their files
    // (`export`), opened from the backup with the key and no Zetlyn (`zetlyn open`).
    let readable = tmp.join("readable");
    fs::create_dir_all(&readable).map_err(|e| e.to_string())?;
    crate::export::fill_into(z, &readable).await?;
    // 3. Into the folder: a hidden file first, renamed when complete, so a cut-off copy never
    // looks like a backup.
    let (root, folder, recipient, tmp) = (p.root.clone(), folder.to_path_buf(), *recipient, tmp.to_path_buf());
    tokio::task::spawn_blocking(move || -> Result<(String, u64), String> {
        let name = format!("{PREFIX}{}{SUFFIX}", stamp(now()));
        let part = folder.join(format!(".{name}.part"));
        let file = fs::OpenOptions::new().write(true).create_new(true).open(&part).map_err(|e| format!("{}: {e}", part.display()))?;
        let written = (|| -> Result<u64, String> {
            let mut w = Sealer::new(io::BufWriter::new(file), &recipient).map_err(|e| e.to_string())?;
            let mut manifest = BTreeMap::new();
            put_file(&mut w, "kernel.export", &export, &mut manifest)?;
            for (path, f) in own_files(&root, &tmp)? {
                put_file(&mut w, &path, &f, &mut manifest)?;
            }
            let readable = tmp.join("readable");
            for e in walkdir::WalkDir::new(&readable).into_iter().filter_map(Result::ok).filter(|e| e.file_type().is_file()) {
                let rel = e.path().strip_prefix(&readable).unwrap_or(e.path()).to_string_lossy().replace('\\', "/");
                put_file(&mut w, &format!("readable/{rel}"), e.path(), &mut manifest)?;
            }
            let m = json!({ "format": 1, "made_at": now(), "zetlyn": crate::VERSION, "entries": manifest });
            put_bytes(&mut w, "MANIFEST.json", &serde_json::to_vec_pretty(&m).map_err(|e| e.to_string())?)?;
            w.write_all(b"Z").map_err(|e| e.to_string())?;
            let (inner, n) = w.finish().map_err(|e| e.to_string())?;
            inner.into_inner().map_err(|e| e.to_string())?.sync_all().map_err(|e| e.to_string())?;
            Ok(n)
        })();
        match written {
            Ok(n) => {
                fs::rename(&part, folder.join(&name)).map_err(|e| e.to_string())?;
                if prune_after {
                    prune(&folder);
                }
                Ok((name, n))
            }
            Err(e) => {
                let _ = fs::remove_file(&part);
                Err(e)
            }
        }
    })
    .await
    .map_err(|e| e.to_string())?
}

/// The backups Zetlyn made in a folder, newest first: (file name, when, size).
pub fn list(folder: &Path) -> Vec<(String, i64, u64)> {
    let mut out: Vec<(String, i64, u64)> = fs::read_dir(folder)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().to_string();
            let at = parse_stamp(name.strip_prefix(PREFIX)?.strip_suffix(SUFFIX)?)?;
            Some((name, at, e.metadata().ok()?.len()))
        })
        .collect();
    out.sort_by_key(|x| -x.1);
    out
}

/// Which backups to keep: the newest of each of the last 7 days that have one, and of each of the
/// 4 weeks before them.
fn keep(list: &[(String, i64, u64)]) -> Vec<String> {
    let off = crate::briefing::utc_offset();
    let mut days: Vec<i64> = vec![];
    let mut weeks: Vec<i64> = vec![];
    let mut kept = vec![];
    for (name, at, _) in list {
        let day = (at + off).div_euclid(86_400);
        if days.len() < 7 {
            if !days.contains(&day) {
                days.push(day);
                kept.push(name.clone());
            }
            continue;
        }
        // Weeks from Monday (1 Jan 1970 was a Thursday).
        let week = (day + 3).div_euclid(7);
        // A week that already has a daily one kept needs no weekly one.
        if days.contains(&day) || weeks.contains(&week) || days.iter().any(|d| (d + 3).div_euclid(7) == week) {
            continue;
        }
        if weeks.len() < 4 {
            weeks.push(week);
            kept.push(name.clone());
        }
    }
    kept
}

fn prune(folder: &Path) {
    let all = list(folder);
    let kept = keep(&all);
    for (name, _, _) in all.iter().filter(|(n, _, _)| !kept.contains(n)) {
        let _ = fs::remove_file(folder.join(name));
    }
}

/// `2026-12-28-143005`, this computer's time.
fn stamp(t: i64) -> String {
    let l = t + crate::briefing::utc_offset();
    let s = l.rem_euclid(86_400);
    format!("{}-{:02}{:02}{:02}", crate::world::day_string(l.div_euclid(86_400)), s / 3600, s % 3600 / 60, s % 60)
}

fn parse_stamp(s: &str) -> Option<i64> {
    let (day, time) = s.rsplit_once('-')?;
    let d = crate::world::parse_day(day)?;
    if time.len() != 6 {
        return None;
    }
    let n = |r: std::ops::Range<usize>| time.get(r)?.parse::<i64>().ok();
    Some(d * 86_400 + n(0..2)? * 3600 + n(2..4)? * 60 + n(4..6)? - crate::briefing::utc_offset())
}

fn now() -> i64 {
    crate::calendar::unix_now()
}

/// Every half hour: a backup when the last that worked is a day old (or there is none yet).
pub fn start(z: Zetlyn) {
    tokio::spawn(async move {
        // Not in the first minutes: Zetlyn has enough to do as it starts.
        tokio::time::sleep(Duration::from_secs(120)).await;
        loop {
            if let Some(s) = settings() {
                let due = match &s.last {
                    Some(l) if l.ok => now() - l.at >= 23 * 3600 + 1800,
                    // After one that failed: again in an hour, not every half hour.
                    Some(l) => now() - l.at >= 3600,
                    None => true,
                };
                if due && !s.folder.is_empty() {
                    let _ = run(&z, None).await;
                }
            }
            tokio::time::sleep(Duration::from_secs(1800)).await;
        }
    });
}

/// What the settings page shows.
pub fn status() -> Value {
    let s = settings().unwrap_or_default();
    let daily = !s.folder.is_empty();
    let backups: Vec<Value> = if daily { list(Path::new(&s.folder)).into_iter().map(|(name, at, bytes)| json!({ "name": name, "at": at, "bytes": bytes })).collect() } else { vec![] };
    let next = match &s.last {
        Some(l) if l.ok => l.at + 24 * 3600,
        Some(l) => l.at + 3600,
        None => now() + 1800,
    };
    json!({
        "key": !s.recipient.is_empty(),
        "fingerprint": s.fingerprint,
        "daily": daily,
        "folder": s.folder,
        "reachable": daily && Path::new(&s.folder).is_dir(),
        "last": s.last,
        "next": if daily { next } else { 0 },
        "running": running(),
        "backups": backups,
        "last_folder": if s.last_folder.is_empty() { s.folder.clone() } else { s.last_folder.clone() },
    })
}

/* ---------- restoring and opening ---------- */

/// Reads a backup with its key: every entry checked against the manifest (size and SHA-256), the
/// whole file read before anything counts. `pick` says where an entry goes (none: only checked).
/// What was written, if the backup checks out; on any doubt an error, and the caller removes
/// what was written.
fn unpack(backup: &Path, key: &[u8; 32], pick: &dyn Fn(&str) -> Option<PathBuf>) -> Result<Vec<String>, String> {
    let f = fs::File::open(backup).map_err(|e| format!("{}: {e}", backup.display()))?;
    let mut r = Opener::new(io::BufReader::new(f), key)?;
    let mut seen: HashMap<String, (u64, String)> = HashMap::new();
    let mut written = vec![];
    let mut manifest: Option<Value> = None;
    loop {
        let mut tag = [0u8; 1];
        r.read_exact(&mut tag).map_err(|e| e.to_string())?;
        if tag[0] == b'Z' {
            break;
        }
        if tag[0] != b'E' {
            return Err("the backup is damaged".into());
        }
        let mut l = [0u8; 2];
        r.read_exact(&mut l).map_err(|e| e.to_string())?;
        let mut p = vec![0u8; u16::from_be_bytes(l) as usize];
        r.read_exact(&mut p).map_err(|e| e.to_string())?;
        let path = String::from_utf8(p).map_err(|_| "the backup is damaged")?;
        // Only plain relative paths: nothing can be written outside the folder.
        if path.starts_with('/') || path.contains('\\') || path.contains(':') || path.split('/').any(|x| x == ".." || x == "." || x.is_empty()) {
            return Err(format!("the backup holds a path it may not: {path}"));
        }
        let mut sz = [0u8; 8];
        r.read_exact(&mut sz).map_err(|e| e.to_string())?;
        let size = u64::from_be_bytes(sz);
        if path == "MANIFEST.json" {
            let mut m = vec![0u8; size.min(64 << 20) as usize];
            r.read_exact(&mut m).map_err(|e| e.to_string())?;
            manifest = Some(serde_json::from_slice(&m).map_err(|_| "the backup's manifest is damaged")?);
            continue;
        }
        let mut out = match pick(&path) {
            Some(dest) => {
                fs::create_dir_all(dest.parent().unwrap()).map_err(|e| e.to_string())?;
                written.push(path.clone());
                Some(io::BufWriter::new(fs::File::create(&dest).map_err(|e| e.to_string())?))
            }
            None => None,
        };
        let mut h = Sha256::new();
        let mut left = size;
        let mut buf = vec![0u8; 256 * 1024];
        while left > 0 {
            let k = (left.min(buf.len() as u64)) as usize;
            r.read_exact(&mut buf[..k]).map_err(|e| e.to_string())?;
            h.update(&buf[..k]);
            if let Some(o) = out.as_mut() {
                o.write_all(&buf[..k]).map_err(|e| e.to_string())?;
            }
            left -= k as u64;
        }
        if let Some(mut o) = out {
            o.flush().map_err(|e| e.to_string())?;
        }
        seen.insert(path, (size, hex::encode(h.finalize())));
    }
    let m = manifest.ok_or("the backup has no manifest")?;
    if m["format"] != 1 {
        return Err("this backup was made by a newer Zetlyn: restore it with that version".into());
    }
    let entries = m["entries"].as_object().ok_or("the backup's manifest is damaged")?;
    if entries.len() != seen.len() {
        return Err("the backup does not hold what its manifest lists".into());
    }
    for (path, e) in entries {
        let (size, sum) = seen.get(path).ok_or_else(|| format!("{path} is missing from the backup"))?;
        if e["size"].as_u64() != Some(*size) || e["sha256"].as_str() != Some(sum.as_str()) {
            return Err(format!("{path} does not match the manifest"));
        }
    }
    Ok(written)
}

/// The recovery key: given, else `ZETLYN_RECOVERY_KEY`, else typed in.
fn key_from(given: Option<&str>) -> Result<[u8; 32], String> {
    let text = match given {
        Some(k) => k.to_string(),
        None => match std::env::var("ZETLYN_RECOVERY_KEY") {
            Ok(k) if !k.trim().is_empty() => k,
            _ => {
                eprint!("Recovery key: ");
                let mut line = String::new();
                io::stdin().read_line(&mut line).map_err(|e| e.to_string())?;
                line
            }
        },
    };
    parse_key(&text)
}

/// A folder that is new or empty (a backup never writes over anything).
fn empty_folder(dir: &Path, except: Option<&Path>) -> Result<(), String> {
    if dir.exists() {
        let others = fs::read_dir(dir).map_err(|e| e.to_string())?.filter_map(Result::ok).filter(|e| Some(e.path().as_path()) != except).count();
        if others > 0 {
            return Err(format!("{} has files in it: choose an empty folder (a backup never writes over anything)", dir.display()));
        }
    }
    Ok(())
}

/// Opens a backup's readable copy into `folder` (new or empty): your world as Markdown and JSON, your
/// documents as their files. Needs the key, not a running Zetlyn. How many files.
pub fn open(backup: &Path, key: &[u8; 32], folder: &Path) -> Result<usize, String> {
    empty_folder(folder, None)?;
    let made = !folder.exists();
    let r = unpack(backup, key, &|p| p.strip_prefix("readable/").map(|rel| folder.join(rel)));
    match r {
        Ok(w) if w.is_empty() => Err("this backup holds no readable copy".into()),
        Ok(w) => Ok(w.len()),
        Err(e) => {
            // Nothing half opened stays behind.
            if made {
                let _ = fs::remove_dir_all(folder);
            } else if let Ok(d) = fs::read_dir(folder) {
                for e in d.filter_map(Result::ok) {
                    let _ = if e.path().is_dir() { fs::remove_dir_all(e.path()) } else { fs::remove_file(e.path()) };
                }
            }
            Err(e)
        }
    }
}

/// `zetlyn open <backup> <folder>`.
pub async fn open_cli(file: &str, folder: &str) -> Result<(), kernable::BoxError> {
    let key = key_from(None)?;
    let n = open(Path::new(file), &key, Path::new(folder))?;
    println!("Opened {n} files into {folder}: your world as Markdown and JSON, your documents as their files.");
    Ok(())
}

/// Puts a checked backup, unpacked in `from`, into the working folder `root`, and fills the kernel's
/// stores from its export (kernable checks them). What was there is moved aside into `aside`, never
/// removed.
async fn install(root: &Path, from: &Path, aside: Option<&Path>) -> Result<(), String> {
    if let Some(aside) = aside {
        fs::create_dir_all(aside).map_err(|e| e.to_string())?;
        for dir in [".keys", "data", "blocks"] {
            if root.join(dir).exists() {
                fs::rename(root.join(dir), aside.join(dir)).map_err(|e| e.to_string())?;
            }
        }
    }
    for e in walkdir::WalkDir::new(from).into_iter().filter_map(Result::ok).filter(|e| e.file_type().is_file()) {
        let rel = e.path().strip_prefix(from).unwrap_or(e.path());
        let top = rel.components().next().map(|c| c.as_os_str().to_string_lossy().to_string()).unwrap_or_default();
        if !matches!(top.as_str(), ".keys" | "data" | "blocks") {
            continue;
        }
        let dest = root.join(rel);
        fs::create_dir_all(dest.parent().unwrap()).map_err(|e| e.to_string())?;
        fs::rename(e.path(), &dest).map_err(|e| e.to_string())?;
    }
    let instance = root.join(".keys").join(crate::keys::INSTANCE);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&instance, fs::Permissions::from_mode(0o600)).map_err(|e| e.to_string())?;
    }
    let data = root.join("data");
    fs::create_dir_all(&data).map_err(|e| e.to_string())?;
    let out = tokio::process::Command::new(crate::kernel::binary())
        .args(["import", &from.join("kernel.export").to_string_lossy()])
        .args(["--store", "sqlite:events.db", "--data-store", "file:files", "--vault-store", "sqlite:vault.db", "--instance-key", &instance.to_string_lossy()])
        .current_dir(&data)
        .stdin(std::process::Stdio::null())
        .output()
        .await
        .map_err(|e| format!("cannot run kernable for the import: {e}"))?;
    if !out.status.success() {
        return Err(format!("kernable could not restore the kernel's data: {}{}", String::from_utf8_lossy(&out.stderr).trim(), String::from_utf8_lossy(&out.stdout).trim()));
    }
    Ok(())
}

/// `zetlyn restore <backup>`: into the current folder, which must be empty (the backup file may lie
/// in it).
pub async fn restore_cli(file: &str) -> Result<(), kernable::BoxError> {
    let root = std::env::current_dir()?;
    let backup = fs::canonicalize(file).map_err(|e| format!("{file}: {e}"))?;
    empty_folder(&root, Some(&backup)).map_err(|_| "restore into an empty folder: this one has files in it (a backup never overwrites a working folder)")?;
    let key = key_from(None)?;
    let tmp = root.join(".restore-tmp");
    let r = match unpack(&backup, &key, &|p| Some(tmp.join(p))) {
        Ok(_) => install(&root, &tmp, None).await,
        Err(e) => Err(e),
    };
    let _ = fs::remove_dir_all(&tmp);
    if r.is_err() {
        // Nothing half restored stays behind.
        for dir in [".keys", "data", "blocks"] {
            let _ = fs::remove_dir_all(root.join(dir));
        }
    }
    r?;
    println!("Restored. Start Zetlyn in this folder: it is the working folder now.");
    Ok(())
}

/// Where a backup chosen in the app waits, checked, for Zetlyn to start again.
const PENDING: &str = ".restore-pending";

/// Restoring from the app (the first screen, or Settings → Backups): this Zetlyn is replaced by the
/// backup, and what it holds that the backup does not is gone (founder, 2026-12-28: wanted). The
/// backup is read and checked now and put in place as Zetlyn starts again, before its kernel runs;
/// the state it replaces is kept aside in `.before-restore-<time>/`. Whether Zetlyn restarts by itself
/// (installed) or you need to start it again.
pub async fn restore_in_app(file: &str, key: &str) -> Result<bool, String> {
    let p = place()?;
    let key = parse_key(key)?;
    let backup = PathBuf::from(file.trim());
    if !backup.is_file() {
        return Err(format!("{} is not a file", backup.display()));
    }
    let pending = p.root.join(PENDING);
    let _ = fs::remove_dir_all(&pending);
    let (b, pd) = (backup.clone(), pending.clone());
    let r = tokio::task::spawn_blocking(move || unpack(&b, &key, &|x| Some(pd.join(x)))).await.map_err(|e| e.to_string())?;
    if let Err(e) = r {
        let _ = fs::remove_dir_all(&pending);
        return Err(e);
    }
    fs::write(pending.join("READY"), b"checked").map_err(|e| e.to_string())?;
    Ok(match crate::install::restart() {
        Ok(()) => true,
        Err(_) => {
            crate::install::stop();
            false
        }
    })
}

/// At start, before the kernel: a backup chosen in the app goes into place. What was there is moved
/// aside into `.before-restore-<time>/`; if anything fails, it is put back.
pub async fn restore_pending(root: &Path) -> Result<bool, String> {
    let pending = root.join(PENDING);
    if !pending.join("READY").is_file() {
        let _ = fs::remove_dir_all(&pending);
        return Ok(false);
    }
    let aside = root.join(format!(".before-restore-{}", stamp(now())));
    match install(root, &pending, Some(&aside)).await {
        Ok(()) => {
            let _ = fs::remove_dir_all(&pending);
            Ok(true)
        }
        Err(e) => {
            for dir in [".keys", "data", "blocks"] {
                let _ = fs::remove_dir_all(root.join(dir));
                if aside.join(dir).exists() {
                    let _ = fs::rename(aside.join(dir), root.join(dir));
                }
            }
            let _ = fs::remove_dir_all(&pending);
            Err(e)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_recovery_key_reads_back_and_catches_typos() {
        let (key, _) = new_key();
        let shown = show_key(&key);
        assert_eq!(shown.replace('-', "").len(), 55);
        assert_eq!(parse_key(&shown).unwrap(), key);
        assert_eq!(parse_key(&shown.to_lowercase().replace('-', " ")).unwrap(), key, "case and spaces do not matter");
        let mut typo: Vec<char> = shown.chars().collect();
        typo[3] = if typo[3] == 'A' { 'B' } else { 'A' };
        assert!(parse_key(&typo.into_iter().collect::<String>()).unwrap_err().contains("typo"));
        assert!(parse_key("ABC").unwrap_err().contains("not complete"));
    }

    #[test]
    fn a_backup_opens_only_with_its_key_and_never_cut_off_or_changed() {
        let (key, public) = new_key();
        let data: Vec<u8> = (0..(CHUNK * 2 + 123)).map(|i| (i % 251) as u8).collect();
        let mut w = Sealer::new(vec![], &public).unwrap();
        w.write_all(&data).unwrap();
        let (file, n) = w.finish().unwrap();
        assert_eq!(n as usize, file.len());
        let mut back = vec![];
        Opener::new(file.as_slice(), &key).unwrap().read_to_end(&mut back).unwrap();
        assert_eq!(back, data);
        let (other, _) = new_key();
        let mut x = vec![];
        assert!(Opener::new(file.as_slice(), &other).unwrap().read_to_end(&mut x).unwrap_err().to_string().contains("does not open"));
        // Cut off after the first chunk: refused, not taken as the end.
        let cut = &file[..36 + 4 + CHUNK + 16];
        assert!(Opener::new(cut, &key).unwrap().read_to_end(&mut vec![]).unwrap_err().to_string().contains("cut off"));
        let mut changed = file.clone();
        changed[36 + 4 + 10] ^= 1;
        assert!(Opener::new(changed.as_slice(), &key).unwrap().read_to_end(&mut vec![]).is_err());
    }

    #[test]
    fn seven_days_and_four_weeks_are_kept() {
        let day = 86_400;
        let base = crate::world::parse_day("2026-12-28").unwrap() * day + 12 * 3600 - crate::briefing::utc_offset();
        // Two a day for 60 days, newest first.
        let mut all = vec![];
        for d in 0..60 {
            for h in [0, 3600] {
                let at = base - d * day - h;
                all.push((format!("{PREFIX}{}{SUFFIX}", stamp(at)), at, 1u64));
            }
        }
        let kept = keep(&all);
        assert_eq!(kept.len(), 11, "{kept:?}");
        assert_eq!(kept[0], all[0].0, "the newest stays");
        assert!(!kept.contains(&all[1].0), "one a day");
        assert_eq!(parse_stamp(all[0].0.strip_prefix(PREFIX).unwrap().strip_suffix(SUFFIX).unwrap()), Some(all[0].1));
    }
}
