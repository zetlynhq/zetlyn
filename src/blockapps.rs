//! Block apps: building blocks that run as their own small kernable apps, outside Zetlyn.
//!
//! - A block app comes as a **package**: a folder with `block.json` (the manifest: what it does,
//!   its input and output, what it reaches, the command that starts it and the one that tests it)
//!   and its finished program (`bin/…`), with its source beside it to read (`source/`). Zetlyn
//!   does not compile at installation or start: `pack` makes a package from a Rust project
//!   (Claude Code's builds, `zetlyn block pack`). A Python app's package is its scripts.
//! - **Installing** copies the package to `blocks/<kind>/<hash>/` and proposes it: the hash covers
//!   every file, the program included, so what you approve is exactly what runs.
//! - **Approving** gives the app its own key with exactly these grants: listen to
//!   `BlockRequested_<kind>`, send `CompleteBlock`, apply its own service's membership, and read
//!   the domain's files only if the manifest says it needs them. Then Zetlyn starts it and keeps it
//!   running (restart with a pause after a crash, log in `block.log`).
//! - A changed folder is a new version and needs a new approval; code that changed on disk since
//!   its approval is not started.
//!
//! The kernel enforces the grants. The computer does not: an app runs with your user's rights, so only
//! apps you approved run, and the manifest says what each claims to reach.

use std::{
    collections::{BTreeMap, HashMap},
    path::{Path, PathBuf},
    process::Stdio,
    sync::{Arc, Mutex, OnceLock},
    time::Duration,
};

use kernable::{Domain, NewEvent, Outcome, Query, Rejected, Submit};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::{
    domain::{WORK, TOOLS, Zetlyn},
    flows::{self, BlockType},
};

/// The helpers Zetlyn puts into every block app (always its own version).
pub const HELPER: &str = include_str!("../assets/zetlyn_block.py");
pub const HELPER_RS: &str = include_str!("../assets/zetlyn_block.rs");

/// Where Zetlyn keeps block apps and their keys, and how to reach the kernel (set at start).
pub struct Place {
    /// `blocks/`: installed apps, their build folder, builds with Claude Code.
    pub blocks: PathBuf,
    /// `.keys/blocks/`: each approved app's key and grant.
    pub keys: PathBuf,
    pub kernel_url: String,
    /// The instance key, from which each block app's key comes.
    pub seed: [u8; 32],
}
pub static PLACE: OnceLock<Place> = OnceLock::new();

fn place() -> Result<&'static Place, String> {
    PLACE.get().ok_or_else(|| "Zetlyn is not started".to_string())
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Manifest {
    /// Letters, digits and `_`: the block type.
    pub kind: String,
    pub name: String,
    pub does: String,
    pub version: String,
    pub input: String,
    pub output: String,
    #[serde(default = "ten_minutes")]
    pub timeout: String,
    /// What it is written in (`rust`, `python`): for you to know; Zetlyn runs `start`.
    #[serde(default = "rust")]
    pub language: String,
    /// The command that runs the app, in its package folder: its program (`bin/news`) or an
    /// interpreter with its script (`uv run block.py`).
    #[serde(default)]
    pub start: Vec<String>,
    /// The command that runs its self-test (`tests.json`), e.g. `bin/news --test`.
    #[serde(default)]
    pub test: Vec<String>,
    pub reaches: Reaches,
    #[serde(default)]
    pub settings: Value,
    /// How its program was built (a Rust block, packed by Zetlyn): built again from `source/`
    /// with the same Rust, it comes out byte for byte the same (`check_build`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub build: Option<Build>,
}

/// A reproducible build: the Rust that built it, for which computer, and its program's hash.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Build {
    /// `rustc` as it names itself (`rustc 1.93.1 (01f6ddf75 2026-02-11)`).
    pub rustc: String,
    /// The computer it runs on (`aarch64-apple-darwin`).
    pub target: String,
    /// The sha256 of `bin/<program>`.
    pub sha256: String,
}

fn ten_minutes() -> String {
    "10m".into()
}

fn rust() -> String {
    "rust".into()
}

/// What the app says it reaches: shown to you before approval.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Reaches {
    /// Internet hosts it talks to.
    #[serde(default)]
    pub network: Vec<String>,
    /// Whether it reads the files Zetlyn keeps (documents): grants `data_read`.
    #[serde(default)]
    pub files: bool,
    /// Paths on this computer outside its folder.
    #[serde(default)]
    pub paths: Vec<String>,
}

impl Manifest {
    pub fn check(&self) -> Result<(), String> {
        let k = &self.kind;
        if k.len() < 2 || k.len() > 40 || !k.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_') {
            return Err("kind: 2 to 40 lowercase letters, digits and _".into());
        }
        if flows::built_ins().iter().any(|b| &b.kind == k) {
            return Err(format!("{k} is a built-in block"));
        }
        if self.name.trim().is_empty() || self.does.trim().is_empty() {
            return Err("name and does are needed".into());
        }
        if self.start.is_empty() {
            return Err("start: the command that runs the app (its program, e.g. bin/news); a Rust project is packed first (zetlyn block pack)".into());
        }
        let t = &self.timeout;
        let ok = t.len() >= 2 && t[..t.len() - 1].chars().all(|c| c.is_ascii_digit()) && matches!(&t[t.len() - 1..], "s" | "m" | "h");
        if !ok {
            return Err("timeout like 30s, 10m or 1h".into());
        }
        Ok(())
    }

    pub fn block_type(&self) -> BlockType {
        BlockType {
            kind: self.kind.clone(),
            name: self.name.clone(),
            does: self.does.clone(),
            input: self.input.clone(),
            output: self.output.clone(),
            asks: false,
            timeout: self.timeout.clone(),
            origin: "app".into(),
            settings: self.settings.clone(),
            group: "Block apps".into(),
            effects: crate::effects::named_for(&format!("app:{}", self.kind)),
        }
    }
}

/// The hash of a block app's folder: every file's path and bytes, in path order (not logs,
/// caches, virtual environments).
pub fn code_hash(dir: &Path) -> Result<String, String> {
    let mut files: Vec<PathBuf> = walkdir::WalkDir::new(dir)
        .into_iter()
        .filter_entry(|e| !matches!(e.file_name().to_str(), Some(".venv" | "__pycache__" | ".git" | "node_modules" | ".pytest_cache" | "target")))
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_file())
        .map(|e| e.path().to_path_buf())
        .filter(|p| !p.extension().is_some_and(|x| x == "log" || x == "pyc"))
        .collect();
    files.sort();
    let mut h = Sha256::new();
    for f in files {
        let rel = f.strip_prefix(dir).map_err(|e| e.to_string())?;
        h.update(rel.to_string_lossy().as_bytes());
        h.update([0]);
        h.update(std::fs::read(&f).map_err(|e| format!("{}: {e}", rel.display()))?);
        h.update([0]);
    }
    Ok(hex::encode(h.finalize()))
}

fn copy_dir(from: &Path, to: &Path) -> Result<(), String> {
    for e in walkdir::WalkDir::new(from)
        .into_iter()
        .filter_entry(|e| !matches!(e.file_name().to_str(), Some(".venv" | "__pycache__" | ".git" | "node_modules" | "target")))
        .filter_map(Result::ok)
    {
        let rel = e.path().strip_prefix(from).map_err(|e| e.to_string())?;
        let target = to.join(rel);
        if e.file_type().is_dir() {
            std::fs::create_dir_all(&target).map_err(|e| e.to_string())?;
        } else if e.file_type().is_file() {
            std::fs::copy(e.path(), &target).map_err(|e| format!("{}: {e}", rel.display()))?;
        }
    }
    Ok(())
}

pub fn app_dir(kind: &str, sha: &str) -> Result<PathBuf, String> {
    Ok(place()?.blocks.clone().join(kind).join(&sha[..16]))
}

// ---------- events ----------

#[derive(Clone, Serialize, Deserialize)]
pub struct BlockAppProposed {
    pub manifest: Manifest,
    pub code_sha256: String,
    /// Where it came from: a folder, or `claude-code`.
    pub source: String,
    pub at: i64,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct BlockAppApproved {
    pub code_sha256: String,
    /// The key the app runs with.
    pub key_id: String,
    pub grants: Vec<String>,
    pub at: i64,
    /// What it does, as you named it when you approved it (`effects::ALL`); none: not named yet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effects: Option<Vec<String>>,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct BlockAppRemoved {
    pub at: i64,
}

#[derive(Clone, Default, Serialize, Deserialize)]
struct App {
    proposed: Option<String>,
    approved: Option<String>,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct AppView {
    pub kind: String,
    pub manifest: Manifest,
    /// The version waiting for your approval, if any.
    pub proposed: Option<Proposal>,
    pub approved: Option<Approval>,
    pub removed: bool,
    /// The key the last approved version ran with, kept after a removal: the kernel ties the app's
    /// listener to it, so the next version's key succeeds it (found 2026-12-31: version 2 of a
    /// block was refused, "listener is registered with another key").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_key: Option<String>,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Proposal {
    pub manifest: Manifest,
    pub code_sha256: String,
    pub source: String,
    pub at: i64,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Approval {
    pub manifest: Manifest,
    pub code_sha256: String,
    pub key_id: String,
    pub grants: Vec<String>,
    pub at: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effects: Option<Vec<String>>,
    /// The key of the version before, which this key takes over from (empty: none).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub succeeds: String,
}

/// The key a new version's key succeeds: the one that ran last, if another.
pub fn succeeds(a: &AppView, key_id: &str) -> String {
    a.last_key.clone().filter(|k| k != key_id).unwrap_or_default()
}

pub fn register(d: &Domain) {
    let app = d.aggregate("blockapp", App::default());
    app.apply("BlockAppProposed", |s, e: BlockAppProposed, _evt, _ctx| s.proposed = Some(e.code_sha256));
    app.apply("BlockAppApproved", |s, e: BlockAppApproved, _evt, _ctx| {
        s.approved = Some(e.code_sha256);
        s.proposed = None;
    });
    app.apply("BlockAppRemoved", |s, _e: BlockAppRemoved, _evt, _ctx| {
        s.approved = None;
        s.proposed = None;
    });
    app.command("ProposeBlockApp", |s, e: BlockAppProposed, cmd, _ctx| {
        e.manifest.check().map_err(Rejected::new)?;
        if cmd.aggregate_id != e.manifest.kind {
            return Err(Rejected::new("a block app's id is its kind"));
        }
        if s.approved.as_deref() == Some(e.code_sha256.as_str()) {
            return Err(Rejected::new("this version is installed already").code("exists"));
        }
        Ok(vec![NewEvent::new("BlockAppProposed", e)])
    });
    app.command("ApproveBlockApp", |s, e: BlockAppApproved, _cmd, _ctx| {
        if s.proposed.as_deref() != Some(e.code_sha256.as_str()) {
            return Err(Rejected::new("this version is not the one proposed"));
        }
        let mut e = e;
        let given = e.effects.take().ok_or_else(|| Rejected::new("name what it does (its effects) to approve it"))?;
        e.effects = Some(crate::effects::clean(&given).map_err(Rejected::new)?);
        Ok(vec![NewEvent::new("BlockAppApproved", e)])
    });
    // Naming what an approved version does, later (approved before effects existed, or to correct).
    app.command("NameBlockAppEffects", |s, e: Value, _cmd, _ctx| {
        if s.approved.is_none() {
            return Err(Rejected::new("approve it first"));
        }
        let given: Vec<String> = serde_json::from_value(e["effects"].clone()).map_err(|_| Rejected::new("name its effects"))?;
        let effects = crate::effects::clean(&given).map_err(Rejected::new)?;
        Ok(vec![NewEvent::new("BlockAppEffectsNamed", json!({ "effects": effects, "at": e["at"] }))])
    });
    app.apply("BlockAppEffectsNamed", |_s, _e: Value, _evt, _ctx| {});
    app.command("RemoveBlockApp", |s, e: BlockAppRemoved, _cmd, _ctx| {
        if s.approved.is_none() && s.proposed.is_none() {
            return Err(Rejected::new("not installed"));
        }
        Ok(vec![NewEvent::new("BlockAppRemoved", e)])
    });

    let view: Arc<Mutex<BTreeMap<String, AppView>>> = Arc::default();
    let rm = d.read_model("blockapps");
    let v = Arc::clone(&view);
    rm.on("BlockAppProposed", move |e: BlockAppProposed, evt, _ctx| {
        let mut g = v.lock().unwrap();
        let p = Proposal { manifest: e.manifest.clone(), code_sha256: e.code_sha256, source: e.source, at: e.at };
        let a = g.entry(evt.aggregate_id.clone()).or_insert(AppView {
            kind: evt.aggregate_id.clone(),
            manifest: e.manifest.clone(),
            proposed: None,
            approved: None,
            removed: false,
            last_key: None,
        });
        a.proposed = Some(p);
        a.removed = false;
        if a.approved.is_none() {
            a.manifest = e.manifest;
        }
        async { Ok(()) }
    });
    let v = Arc::clone(&view);
    rm.on("BlockAppApproved", move |e: BlockAppApproved, evt, _ctx| {
        let mut g = v.lock().unwrap();
        crate::effects::set_named(&format!("app:{}", evt.aggregate_id), e.effects.clone());
        if let Some(a) = g.get_mut(&evt.aggregate_id) {
            if let Some(p) = a.proposed.take() {
                a.manifest = p.manifest.clone();
                let succeeds = succeeds(a, &e.key_id);
                a.last_key = Some(e.key_id.clone());
                a.approved = Some(Approval { manifest: p.manifest, code_sha256: e.code_sha256, key_id: e.key_id, grants: e.grants, at: e.at, effects: e.effects, succeeds });
            }
        }
        installed_changed(g.values());
        async { Ok(()) }
    });
    let v = Arc::clone(&view);
    rm.on("BlockAppEffectsNamed", move |e: Value, evt, _ctx| {
        let effects: Option<Vec<String>> = serde_json::from_value(e["effects"].clone()).ok();
        crate::effects::set_named(&format!("app:{}", evt.aggregate_id), effects.clone());
        let mut g = v.lock().unwrap();
        if let Some(ap) = g.get_mut(&evt.aggregate_id).and_then(|a| a.approved.as_mut()) {
            ap.effects = effects;
        }
        installed_changed(g.values());
        async { Ok(()) }
    });
    let v = Arc::clone(&view);
    rm.on("BlockAppRemoved", move |_e: BlockAppRemoved, evt, _ctx| {
        let mut g = v.lock().unwrap();
        crate::effects::set_named(&format!("app:{}", evt.aggregate_id), None);
        if let Some(a) = g.get_mut(&evt.aggregate_id) {
            a.approved = None;
            a.proposed = None;
            a.removed = true;
        }
        installed_changed(g.values());
        async { Ok(()) }
    });
    let v = Arc::clone(&view);
    rm.on("world.ZetlynStarted", |_e: Value, _evt, _ctx| async { Ok(()) });
    rm.query("BlockApps", move |_q: Value, _qry, _ctx| {
        let list: Vec<AppView> = v.lock().unwrap().values().filter(|a| !a.removed).cloned().collect();
        async move { Ok(crate::domain::pack(serde_json::to_value(list)?)) }
    });
}

pub async fn list(z: &Zetlyn) -> Result<Vec<AppView>, kernable::BoxError> {
    Ok(serde_json::from_value(crate::domain::ask(&z.kernable, Query::new(TOOLS, "BlockApps")).await?)?)
}

fn now() -> i64 {
    crate::clock::system_now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

fn committed(o: Outcome) -> Result<(), kernable::BoxError> {
    match o {
        Outcome::Committed(_) => Ok(()),
        Outcome::Rejected(r) => Err(r.message.into()),
    }
}

/// Copies a block app's folder in and proposes it for your approval. Its kind.
pub async fn install(z: &Zetlyn, from: &Path, source: &str) -> Result<Proposal, kernable::BoxError> {
    let raw = std::fs::read_to_string(from.join("block.json")).map_err(|e| format!("block.json: {e}"))?;
    let manifest: Manifest = serde_json::from_str(&raw).map_err(|e| format!("block.json: {e}"))?;
    manifest.check()?;
    // Python apps get the helper if they do not bring it.
    let staging = place()?.blocks.clone().join(".staging");
    let _ = std::fs::remove_dir_all(&staging);
    copy_dir(from, &staging)?;
    // A Python app always gets Zetlyn's own helper; a program brings it compiled in.
    if manifest.language == "python" && staging.join("block.py").exists() {
        std::fs::write(staging.join("zetlyn_block.py"), HELPER)?;
    }
    if let Some(p) = program_in(&staging, &manifest.start) {
        if !p.is_file() {
            let _ = std::fs::remove_dir_all(&staging);
            return Err(format!("the package has no program {} (a Rust project is packed first: zetlyn block pack)", manifest.start[0]).into());
        }
    }
    let sha = code_hash(&staging)?;
    let dir = app_dir(&manifest.kind, &sha)?;
    if !dir.exists() {
        std::fs::create_dir_all(dir.parent().unwrap())?;
        std::fs::rename(&staging, &dir)?;
    } else {
        let _ = std::fs::remove_dir_all(&staging);
    }
    let e = BlockAppProposed { manifest: manifest.clone(), code_sha256: sha.clone(), source: source.into(), at: now() };
    committed(z.submit(Submit::new(TOOLS, "blockapp", &manifest.kind, "ProposeBlockApp").data(&e)).await?)?;
    Ok(Proposal { manifest, code_sha256: sha, source: source.into(), at: e.at })
}

/// The program a command names inside the package (`bin/news`), if it names one there (not an
/// interpreter on the PATH like `uv`).
fn program_in(dir: &Path, cmd: &[String]) -> Option<PathBuf> {
    let first = cmd.first()?;
    (first.contains('/') || dir.join(first).exists()).then(|| dir.join(first))
}

/// A command with its program resolved inside the package.
fn resolve(dir: &Path, cmd: &[String]) -> Vec<String> {
    let mut c = cmd.to_vec();
    if let Some(p) = program_in(dir, cmd) {
        c[0] = p.display().to_string();
    }
    c
}

/// The commands that start and test an app, as its package says.
async fn commands(kind: &str, sha: &str, m: &Manifest) -> Result<(Vec<String>, Vec<String>), String> {
    let dir = app_dir(kind, sha)?;
    Ok((resolve(&dir, &m.start), if m.test.is_empty() { vec![] } else { resolve(&dir, &m.test) }))
}

fn package_name(dir: &Path) -> Result<String, String> {
    let toml = std::fs::read_to_string(dir.join("Cargo.toml")).map_err(|_| "a Rust block needs a Cargo.toml".to_string())?;
    let mut in_package = false;
    for line in toml.lines() {
        let l = line.trim();
        if l.starts_with('[') {
            in_package = l == "[package]";
        } else if in_package {
            if let Some(v) = l.strip_prefix("name").map(str::trim).and_then(|r| r.strip_prefix('=')) {
                return Ok(v.trim().trim_matches('"').to_string());
            }
        }
    }
    Err("Cargo.toml has no package name".into())
}

/// Where developer tools are, besides the search path a Mac app gets from macOS (only /usr/bin, /bin,
/// /usr/sbin, /sbin): Rust's (~/.cargo/bin, then rustup's toolchains), Claude Code's (~/.local/bin,
/// ~/.claude/local) and Homebrew's folders (2026-12-30: the app found no Rust that a terminal finds).
pub fn tool_path() -> std::ffi::OsString {
    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).map(PathBuf::from).unwrap_or_default();
    let cargo = std::env::var_os("CARGO_HOME").map(PathBuf::from).unwrap_or_else(|| home.join(".cargo")).join("bin");
    let mut dirs: Vec<PathBuf> = std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()).collect();
    // Where rustup keeps its toolchains, for a Rust that is there without its ~/.cargo/bin in reach
    // (2027-01-02: GitHub's Mac found none with an app's search path).
    let rustup = std::env::var_os("RUSTUP_HOME").map(PathBuf::from).unwrap_or_else(|| home.join(".rustup")).join("toolchains");
    let mut toolchains: Vec<PathBuf> = std::fs::read_dir(&rustup).into_iter().flatten().flatten().map(|e| e.path().join("bin")).collect();
    toolchains.sort();
    // A stable toolchain first, the others after it.
    toolchains.sort_by_key(|p| !p.to_string_lossy().contains("/stable-"));
    for d in [cargo, home.join(".local/bin"), home.join(".claude/local"), PathBuf::from("/opt/homebrew/bin"), PathBuf::from("/usr/local/bin")].into_iter().chain(toolchains) {
        if d.is_dir() && !dirs.contains(&d) {
            dirs.push(d);
        }
    }
    std::env::join_paths(dirs).unwrap_or_default()
}

/// A developer tool (`cargo`, `rustc`, `claude`) found on `tool_path`, to start with that path.
pub fn tool(name: &str) -> tokio::process::Command {
    let path = tool_path();
    let exe = format!("{name}{}", std::env::consts::EXE_SUFFIX);
    let found = std::env::split_paths(&path).map(|d| d.join(&exe)).find(|p| p.is_file()).unwrap_or_else(|| PathBuf::from(name));
    let mut c = tokio::process::Command::new(found);
    c.env("PATH", path);
    c
}

/// The folders `tool` searched for `name`, each marked with what it holds: said when a tool is
/// not found, so the note shows why.
fn looked_in(name: &str) -> String {
    let exe = format!("{name}{}", std::env::consts::EXE_SUFFIX);
    std::env::split_paths(&tool_path())
        .map(|d| {
            let p = d.join(&exe);
            let what = match std::fs::symlink_metadata(&p) {
                Err(_) => "none",
                Ok(m) if m.file_type().is_symlink() => if p.is_file() { "link" } else { "broken link" },
                Ok(m) if m.is_file() => "yes",
                Ok(_) => "not a file",
            };
            format!("{} ({what})", d.display())
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// The one folder every Rust block is built in, the same on every computer: the linker writes the
/// folder's paths into the program's id, so another folder gives another program.
fn build_root() -> PathBuf {
    if cfg!(windows) { std::env::temp_dir().join("zetlyn-build") } else { PathBuf::from("/tmp/zetlyn-build") }
}

/// One build at a time: they share the folder.
static BUILDING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

fn sha256_file(p: &Path) -> Result<String, String> {
    Ok(hex::encode(Sha256::digest(std::fs::read(p).map_err(|e| format!("{}: {e}", p.display()))?)))
}

async fn rustc_here() -> Result<(String, String), String> {
    let out = tool("rustc").arg("-vV").stdin(Stdio::null()).output().await.map_err(|e| format!("Rust is not installed here (rustc: {e}; looked in {})", looked_in("rustc")))?;
    let text = String::from_utf8_lossy(&out.stdout).to_string();
    let first = text.lines().next().unwrap_or("").trim().to_string();
    let host = text.lines().find_map(|l| l.strip_prefix("host:")).map(|h| h.trim().to_string()).unwrap_or_default();
    if !out.status.success() || first.is_empty() || host.is_empty() {
        return Err("Rust is not installed here (rustc -vV gave no version)".into());
    }
    Ok((first, host))
}

/// The folder the build runs in, made by this user: refused if someone else made it (it is in
/// the shared temporary folder).
fn own_dir(dir: &Path) -> Result<(), String> {
    match std::fs::create_dir(dir) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
        Err(e) => return Err(format!("{}: {e}", dir.display())),
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let m = std::fs::symlink_metadata(dir).map_err(|e| e.to_string())?;
        if !m.is_dir() || m.uid() != unsafe { libc::getuid() } {
            return Err(format!("{} belongs to someone else: not built there", dir.display()));
        }
    }
    Ok(())
}

/// Builds a Rust project reproducibly: its `Cargo.toml`, `Cargo.lock` (pinned: `--locked`),
/// `rust-toolchain.toml` and `src/` copied into the fixed build folder, the folders written into
/// the program renamed (`/src`, `/cargo`, `/rustup`), symbols left out. Returns the program's
/// bytes and the build.
async fn build_rust(project: &Path, name: &str) -> Result<(Vec<u8>, Build), String> {
    let _one = BUILDING.lock().await;
    let (rustc, target) = rustc_here().await?;
    let root = build_root();
    own_dir(&root)?;
    let dir = root.join(name);
    own_dir(&dir)?;
    let work = std::fs::canonicalize(&dir).map_err(|e| e.to_string())?;
    let src = work.join("project");
    let _ = std::fs::remove_dir_all(&src);
    std::fs::create_dir_all(&src).map_err(|e| e.to_string())?;
    for f in ["Cargo.toml", "Cargo.lock", "rust-toolchain.toml"] {
        if project.join(f).exists() {
            std::fs::copy(project.join(f), src.join(f)).map_err(|e| format!("{f}: {e}"))?;
        }
    }
    copy_dir(&project.join("src"), &src.join("src"))?;
    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).map(PathBuf::from).unwrap_or_default();
    let cargo_home = std::env::var_os("CARGO_HOME").map(PathBuf::from).unwrap_or_else(|| home.join(".cargo"));
    let rustup_home = std::env::var_os("RUSTUP_HOME").map(PathBuf::from).unwrap_or_else(|| home.join(".rustup"));
    // The last that fits wins: the project's folder inside the build folder is `/src`.
    let flags = format!(
        "--remap-path-prefix={}=/build --remap-path-prefix={}=/src --remap-path-prefix={}=/cargo --remap-path-prefix={}=/rustup",
        work.display(),
        src.display(),
        cargo_home.display(),
        rustup_home.display()
    );
    let target_dir = work.join("target");
    let mut cmd = tool("cargo");
    cmd.args(["build", "--release", "--locked", "--quiet"])
        .current_dir(&src)
        .env("CARGO_TARGET_DIR", &target_dir)
        .env("RUSTFLAGS", flags)
        .env_remove("CARGO_ENCODED_RUSTFLAGS")
        .env("CARGO_PROFILE_RELEASE_STRIP", "symbols")
        .env("CARGO_PROFILE_RELEASE_DEBUG", "false")
        .env("CARGO_INCREMENTAL", "0")
        .stdin(Stdio::null())
        .kill_on_drop(true);
    let run = tokio::time::timeout(Duration::from_secs(20 * 60), cmd.output())
        .await
        .map_err(|_| "building took longer than 20 minutes".to_string())?
        .map_err(|e| format!("cargo could not start (is Rust installed?): {e}"))?;
    if !run.status.success() {
        let err = String::from_utf8_lossy(&run.stderr);
        let tail: Vec<&str> = err.lines().rev().take(25).collect();
        return Err(format!("the block does not build:\n{}", tail.into_iter().rev().collect::<Vec<_>>().join("\n")));
    }
    let exe = if cfg!(windows) { format!("{name}.exe") } else { name.to_string() };
    let bytes = std::fs::read(target_dir.join("release").join(&exe)).map_err(|e| format!("the built program is missing: {e}"))?;
    let sha256 = hex::encode(Sha256::digest(&bytes));
    Ok((bytes, Build { rustc, target, sha256 }))
}

/// What building an installed block again from its source gave.
#[derive(Clone, Serialize)]
pub struct BuildCheck {
    /// Built again here, it is byte for byte the program in the package.
    pub same: bool,
    /// Checked at all (Rust here, the same version, it built).
    pub checked: bool,
    pub note: String,
}

/// Builds an installed block's `source/` again here and compares it with its program: the same
/// bytes mean the program is what the source says. Needs Rust in the version that built it.
pub async fn check_build(kind: &str, sha: &str, manifest: &Manifest) -> Result<BuildCheck, String> {
    let not = |note: String| Ok(BuildCheck { same: false, checked: false, note });
    let Some(b) = &manifest.build else {
        return not("Not checkable: this package says nothing about its build (packed before Zetlyn built reproducibly, or not Rust). Pack it again with zetlyn block pack.".into());
    };
    let dir = app_dir(kind, sha)?;
    let source = dir.join("source");
    if !source.join("Cargo.toml").exists() {
        return not("Not checkable: the package has no source.".into());
    }
    let program = program_in(&dir, &manifest.start).ok_or("the package names no program of its own")?;
    let shipped = sha256_file(&program)?;
    if shipped != b.sha256 {
        return Ok(BuildCheck { same: false, checked: true, note: format!("Differs: its program ({}) is not the one its package names ({}). Do not approve it.", &shipped[..12], &b.sha256[..12.min(b.sha256.len())]) });
    }
    let (rustc, target) = match rustc_here().await {
        Ok(r) => r,
        Err(e) => return not(format!("Not checked: {e}. Install Rust ({}) to check it.", b.rustc)),
    };
    if target != b.target {
        return not(format!("Not checkable here: it was built for {}, this computer is {target}.", b.target));
    }
    if rustc != b.rustc {
        return not(format!("Not checkable with this Rust: it was built with {}, here is {rustc}.", b.rustc));
    }
    let name = package_name(&source)?;
    let (_, again) = build_rust(&source, &name).await?;
    Ok(if again.sha256 == shipped {
        BuildCheck { same: true, checked: true, note: format!("Checked: built here from its source, its program is byte for byte the same ({}).", &shipped[..12]) }
    } else {
        BuildCheck { same: false, checked: true, note: format!("Differs: built here from its source it gives {}, its program is {}. Do not approve it.", &again.sha256[..12], &shipped[..12]) }
    })
}

/// Makes a package from a block's project: a Rust project is built reproducibly (`build_rust`)
/// and its program put into `bin/`, with `block.json` saying how to start and test it and how it
/// was built, and the source beside it in `source/`; a Python app is copied as it is. Returns the
/// package's folder (`out`, which must not exist yet). A project without a `Cargo.lock` gets one.
pub async fn pack(src: &Path, out: &Path) -> Result<Manifest, String> {
    let raw = std::fs::read_to_string(src.join("block.json")).map_err(|e| format!("block.json: {e}"))?;
    let mut manifest: Manifest = serde_json::from_str(&raw).map_err(|e| format!("block.json: {e}"))?;
    if out.exists() {
        return Err(format!("{} exists already", out.display()));
    }
    if !src.join("Cargo.toml").exists() {
        copy_dir(src, out)?;
        manifest.check()?;
        return Ok(manifest);
    }
    // Zetlyn's helper, always its own version, is compiled in.
    std::fs::create_dir_all(src.join("src")).map_err(|e| e.to_string())?;
    std::fs::write(src.join("src/zetlyn_block.rs"), HELPER_RS).map_err(|e| e.to_string())?;
    let name = package_name(src)?;
    if !src.join("Cargo.lock").exists() {
        let lock = tool("cargo").arg("generate-lockfile").current_dir(src).stdin(Stdio::null()).output().await.map_err(|e| format!("cargo could not start (is Rust installed?): {e}"))?;
        if !lock.status.success() {
            return Err(format!("no Cargo.lock, and cargo could not make one: {}", String::from_utf8_lossy(&lock.stderr).trim()));
        }
    }
    let (bytes, build) = build_rust(src, &name).await?;
    std::fs::create_dir_all(out.join("bin")).map_err(|e| e.to_string())?;
    let program = out.join("bin").join(&name);
    std::fs::write(&program, bytes).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).map_err(|e| e.to_string())?;
    }
    let source = out.join("source");
    std::fs::create_dir_all(&source).map_err(|e| e.to_string())?;
    for f in ["Cargo.toml", "Cargo.lock", "rust-toolchain.toml"] {
        if src.join(f).exists() {
            std::fs::copy(src.join(f), source.join(f)).map_err(|e| e.to_string())?;
        }
    }
    copy_dir(&src.join("src"), &source.join("src"))?;
    if src.join("tests.json").exists() {
        std::fs::copy(src.join("tests.json"), out.join("tests.json")).map_err(|e| e.to_string())?;
    }
    // The skills it does (PRODUCT.md §7.6), each a SKILL.md that runs it.
    if src.join("skills").is_dir() {
        copy_dir(&src.join("skills"), &out.join("skills"))?;
        crate::skills::from_package(out, &manifest.kind)?;
    }
    manifest.language = "rust".into();
    manifest.start = vec![format!("bin/{name}")];
    manifest.test = vec![format!("bin/{name}"), "--test".into()];
    manifest.build = Some(build);
    manifest.check()?;
    std::fs::write(out.join("block.json"), serde_json::to_string_pretty(&manifest).map_err(|e| e.to_string())? + "\n").map_err(|e| e.to_string())?;
    Ok(manifest)
}

/// `zetlyn block pack <project> [<package>]`: makes a package from a block's project.
pub async fn pack_cli(src: &str, out: Option<&str>) -> Result<(), kernable::BoxError> {
    let src = std::fs::canonicalize(src).map_err(|e| format!("{src}: {e}"))?;
    let out = match out {
        Some(o) => PathBuf::from(o),
        None => src.with_file_name(format!("{}-package", src.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default())),
    };
    let m = pack(&src, &out).await?;
    println!("packed {} ({}): {}", m.kind, m.name, out.display());
    if let Some(b) = &m.build {
        println!("built reproducibly with {} for {}: program {}", b.rustc, b.target, b.sha256);
    }
    println!("install it in Zetlyn: Settings → Tools → Available → A block app → install from a folder");
    Ok(())
}

/// The result of a block app's self-test.
#[derive(Clone, Serialize)]
pub struct TestRun {
    pub ok: bool,
    pub output: Value,
    pub log: String,
}

pub async fn test(kind: &str, sha: &str, manifest: &Manifest) -> Result<TestRun, String> {
    test_in(&app_dir(kind, sha)?, manifest).await
}

/// Runs the tests of the package in `dir` (installed or not).
pub async fn test_in(dir: &Path, manifest: &Manifest) -> Result<TestRun, String> {
    let kind = manifest.kind.as_str();
    let test = if manifest.test.is_empty() { vec![] } else { resolve(dir, &manifest.test) };
    if test.is_empty() {
        return Ok(TestRun { ok: false, output: json!(null), log: "The app has no test command.".into() });
    }
    let dir = dir.to_path_buf();
    let mut cmd = tokio::process::Command::new(&test[0]);
    cmd.args(&test[1..]).current_dir(&dir).env("ZETLYN_BLOCK_KIND", kind).stdin(Stdio::null()).kill_on_drop(true);
    let out = tokio::time::timeout(Duration::from_secs(300), cmd.output())
        .await
        .map_err(|_| "the test took longer than 5 minutes".to_string())?
        .map_err(|e| format!("the test could not start ({}): {e}", test[0]))?;
    let stdout = String::from_utf8_lossy(&out.stdout).to_string();
    let stderr = String::from_utf8_lossy(&out.stderr).to_string();
    let output = stdout.find('{').and_then(|i| serde_json::from_str::<Value>(&stdout[i..]).ok()).unwrap_or(json!(null));
    let tail: String = stderr.lines().rev().take(30).collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>().join("\n");
    Ok(TestRun { ok: out.status.success() && output["failed"] == json!(0), output, log: tail })
}

/// The grants a block app gets, from its manifest.
pub fn grants(m: &Manifest) -> Vec<String> {
    let mut g = vec![
        format!("listen={WORK}.BlockRequested_{}", m.kind),
        format!("submit={WORK}.CompleteBlock"),
        format!("manage={}", service(&m.kind)),
    ];
    if m.reaches.files {
        g.push(format!("data_read={WORK}.*"));
    }
    g
}

fn service(kind: &str) -> String {
    format!("block-{}", kind.replace('_', "-"))
}

fn key_dir() -> Result<PathBuf, String> {
    Ok(place()?.keys.clone())
}

/// Approves the proposed version: its own key with exactly its grants, then it starts.
pub async fn approve(z: &Zetlyn, kind: &str, sha: &str, effects: &[String]) -> Result<(), kernable::BoxError> {
    approve_with(z, kind, sha, Some(effects.to_vec())).await
}

/// Approves a version with its effects as they were: none named stays none named (a repair or
/// an undo carries them over; review 2027-01-01).
pub async fn approve_with(z: &Zetlyn, kind: &str, sha: &str, effects: Option<Vec<String>>) -> Result<(), kernable::BoxError> {
    let apps = list(z).await?;
    let a = apps.iter().find(|a| a.kind == kind).ok_or("no such block app")?;
    let p = a.proposed.as_ref().filter(|p| p.code_sha256 == sha).ok_or("this version is not the one proposed")?;
    let dir = app_dir(kind, sha)?;
    if code_hash(&dir)? != sha {
        return Err("the app's files changed since it was proposed: install it again".into());
    }
    let name = format!("{kind}-{}", &sha[..8]);
    let g = grants(&p.manifest);
    // The key is known before its grant is written: the grant names the key it succeeds.
    let key_id = crate::keys::block_id(&place()?.seed, &name);
    crate::keys::block(&key_dir()?, &place()?.seed, &name, &g, &succeeds(a, &key_id))?;
    let e = BlockAppApproved { code_sha256: sha.into(), key_id, grants: g, at: now(), effects };
    committed(z.submit(Submit::new(TOOLS, "blockapp", kind, "ApproveBlockApp").data(&e)).await?)?;
    supervise(kind, &p.manifest, sha);
    // The skills it brings come with it; flows that use them are set up again.
    for s in crate::skills::from_package(&dir, kind).unwrap_or_default() {
        let id = s.id.clone();
        match crate::skills::get(&id) {
            Some(old) if old.origin != s.origin => eprintln!("block app {kind}: its skill {id} is taken by another skill, left out"),
            _ => {
                if crate::skills::save(s).is_ok() {
                    let _ = crate::skills::changed(z, &id).await;
                }
            }
        }
    }
    Ok(())
}

/// Names what the approved version does (`effects::ALL`).
pub async fn name_effects(z: &Zetlyn, kind: &str, effects: &[String]) -> Result<(), kernable::BoxError> {
    committed(z.submit(Submit::new(TOOLS, "blockapp", kind, "NameBlockAppEffects").data(json!({ "effects": effects, "at": now() }))).await?)
}

pub async fn remove(z: &Zetlyn, kind: &str) -> Result<(), kernable::BoxError> {
    committed(z.submit(Submit::new(TOOLS, "blockapp", kind, "RemoveBlockApp").data(&BlockAppRemoved { at: now() })).await?)?;
    stop(kind);
    Ok(())
}

// ---------- the supervisor ----------

#[derive(Clone, Default, Serialize)]
pub struct Running {
    /// `starting`, `running`, `restarting`, `stopped`, `refused`.
    pub state: String,
    pub pid: Option<u32>,
    pub restarts: u32,
    pub version: String,
    pub note: String,
}

static RUNNING: OnceLock<Mutex<HashMap<String, Running>>> = OnceLock::new();
static STOPS: OnceLock<Mutex<HashMap<String, tokio::sync::watch::Sender<bool>>>> = OnceLock::new();

fn running() -> &'static Mutex<HashMap<String, Running>> {
    RUNNING.get_or_init(Default::default)
}

fn stops() -> &'static Mutex<HashMap<String, tokio::sync::watch::Sender<bool>>> {
    STOPS.get_or_init(Default::default)
}

pub fn status() -> HashMap<String, Running> {
    running().lock().unwrap().clone()
}

fn set(kind: &str, f: impl FnOnce(&mut Running)) {
    f(running().lock().unwrap().entry(kind.to_string()).or_default());
}

/// The approved apps: (kind, manifest, code) for what looks at them without asking the kernel.
static APPROVED: std::sync::RwLock<Vec<(String, Manifest, String)>> = std::sync::RwLock::new(Vec::new());

fn installed_changed<'a>(apps: impl Iterator<Item = &'a AppView>) {
    let approved: Vec<(String, Manifest, String)> = apps.filter_map(|a| a.approved.as_ref().map(|x| (a.kind.clone(), x.manifest.clone(), x.code_sha256.clone()))).collect();
    *flows::INSTALLED.write().unwrap() = approved.iter().map(|(_, m, _)| m.block_type()).collect();
    *APPROVED.write().unwrap() = approved;
}

/// What an approved block app reaches, in words (hosts, your documents, paths).
pub fn reaches_of(kind: &str) -> Vec<String> {
    let g = APPROVED.read().unwrap();
    let Some((_, m, _)) = g.iter().find(|(k, _, _)| k == kind) else { return vec![] };
    let mut out: Vec<String> = m.reaches.network.clone();
    if m.reaches.files {
        out.push("your documents in Zetlyn".into());
    }
    out.extend(m.reaches.paths.iter().cloned());
    out
}

/// How many test cases an approved block app brings.
pub fn tests_of(kind: &str) -> usize {
    let g = APPROVED.read().unwrap();
    let Some((k, _, sha)) = g.iter().find(|(k, _, _)| k == kind) else { return 0 };
    app_dir(k, sha).ok().and_then(|d| std::fs::read_to_string(d.join("tests.json")).ok()).and_then(|t| serde_json::from_str::<Vec<Value>>(&t).ok()).map(|v| v.len()).unwrap_or(0)
}

/// Starts every approved block app whose code is unchanged (at Zetlyn's start).
/// Starts every approved app: asked only once the read model has caught up with the start, so
/// none is missed.
pub async fn start_all(z: &Zetlyn, start: u64) -> Result<(), kernable::BoxError> {
    let apps: Vec<AppView> = serde_json::from_value(crate::domain::ask(&z.kernable, crate::domain::caught_up(Query::new(TOOLS, "BlockApps"), start)).await?)?;
    installed_changed(apps.iter());
    for a in apps {
        if stops().lock().unwrap().contains_key(&a.kind) {
            continue;
        }
        if let Some(ap) = a.approved {
            // The key and its grant, written again from the instance key.
            let name = format!("{}-{}", a.kind, &ap.code_sha256[..8]);
            if let Err(e) = crate::keys::block(&key_dir()?, &place()?.seed, &name, &ap.grants, &ap.succeeds) {
                eprintln!("block app {}: {e}", a.kind);
                continue;
            }
            supervise(&a.kind, &ap.manifest, &ap.code_sha256);
        }
    }
    Ok(())
}

/// Stops a running app (when it is removed or replaced, and when Zetlyn stops).
pub fn stop(kind: &str) {
    if let Some(tx) = stops().lock().unwrap().remove(kind) {
        let _ = tx.send(true);
    }
}

/// Stops every app now, process groups included (Zetlyn is stopping; its tasks may not run again).
pub fn stop_all() {
    let kinds: Vec<String> = stops().lock().unwrap().keys().cloned().collect();
    for k in kinds {
        stop(&k);
    }
    for r in running().lock().unwrap().values() {
        if let Some(pid) = r.pid {
            kill_group(pid);
        }
    }
}

fn kill_group(pid: u32) {
    // SAFETY: sends SIGTERM to the process group the app leads.
    #[cfg(unix)]
    unsafe {
        libc::kill(-(pid as i32), libc::SIGTERM);
    }
    // Windows: Ctrl+Break to the group the app leads (it shares Zetlyn's console).
    #[cfg(windows)]
    crate::win::ctrl_break(pid);
}

/// Runs the app and starts it again after a crash, with a growing pause (5 s to 60 s).
pub fn supervise(kind: &str, manifest: &Manifest, sha: &str) {
    stop(kind);
    let (tx, mut rx) = tokio::sync::watch::channel(false);
    stops().lock().unwrap().insert(kind.to_string(), tx);
    let kind = kind.to_string();
    let manifest = manifest.clone();
    let sha = sha.to_string();
    tokio::spawn(async move {
        let version = format!("{} ({})", manifest.version, &sha[..8]);
        set(&kind, |r| {
            r.state = "starting".into();
            r.version = version.clone();
            r.note.clear();
        });
        let (dir, keys, url) = match (app_dir(&kind, &sha), key_dir(), place()) {
            (Ok(d), Ok(k), Ok(p)) => (d, k, p.kernel_url.clone()),
            _ => return,
        };
        match code_hash(&dir) {
            Ok(h) if h == sha => {}
            _ => {
                set(&kind, |r| {
                    r.state = "refused".into();
                    r.note = "Its files changed since you approved them: not started. Install it again.".into();
                });
                return;
            }
        }
        let key = keys.join(format!("{kind}-{}.key", &sha[..8]));
        let start = match commands(&kind, &sha, &manifest).await {
            Ok((start, _)) => start,
            Err(e) => {
                set(&kind, |r| {
                    r.state = "refused".into();
                    r.note = e;
                });
                return;
            }
        };
        set(&kind, |r| r.note.clear());
        let mut pause = 5;
        loop {
            let log = std::fs::OpenOptions::new().create(true).append(true).open(dir.join("block.log"));
            let Ok(log) = log else { return };
            let mut command = tokio::process::Command::new(&start[0]);
            // Its own process group: stopping it reaches what it starts (uv starts python).
            #[cfg(unix)]
            command.process_group(0);
            #[cfg(windows)]
            command.creation_flags(crate::win::CREATE_NEW_PROCESS_GROUP);
            let child = command
                .args(&start[1..])
                .current_dir(&dir)
                .env("KERNABLE_URL", &url)
                .env("KERNABLE_KEY", &key)
                .env("KERNABLE_SERVICE", service(&kind))
                .env("ZETLYN_BLOCK_KIND", &kind)
                .stdin(Stdio::null())
                .stdout(log.try_clone().map(Stdio::from).unwrap_or(Stdio::null()))
                .stderr(Stdio::from(log))
                .kill_on_drop(true)
                .spawn();
            let mut child = match child {
                Ok(c) => c,
                Err(e) => {
                    set(&kind, |r| {
                        r.state = "restarting".into();
                        r.note = format!("could not start {}: {e}", start[0]);
                    });
                    tokio::select! {
                        _ = tokio::time::sleep(Duration::from_secs(pause)) => {}
                        _ = rx.changed() => { set(&kind, |r| r.state = "stopped".into()); return; }
                    }
                    pause = (pause * 2).min(60);
                    continue;
                }
            };
            set(&kind, |r| {
                r.state = "running".into();
                r.pid = child.id();
            });
            let started = std::time::Instant::now();
            tokio::select! {
                status = child.wait() => {
                    if started.elapsed() > Duration::from_secs(120) {
                        pause = 5;
                    }
                    set(&kind, |r| {
                        r.state = "restarting".into();
                        r.pid = None;
                        r.restarts += 1;
                        r.note = format!("stopped ({}); starting again in {pause} s", status.map(|s| s.to_string()).unwrap_or_default());
                    });
                }
                _ = rx.changed() => {
                    if let Some(pid) = child.id() {
                        kill_group(pid);
                    }
                    let _ = child.kill().await;
                    set(&kind, |r| { r.state = "stopped".into(); r.pid = None; });
                    return;
                }
            }
            tokio::select! {
                _ = tokio::time::sleep(Duration::from_secs(pause)) => {}
                _ = rx.changed() => { set(&kind, |r| r.state = "stopped".into()); return; }
            }
            pause = (pause * 2).min(60);
        }
    });
}

/// The last lines of an app's log.
pub fn log_tail(kind: &str, sha: &str, lines: usize) -> String {
    let Ok(dir) = app_dir(kind, sha) else { return String::new() };
    let text = std::fs::read_to_string(dir.join("block.log")).unwrap_or_default();
    let all: Vec<&str> = text.lines().collect();
    all[all.len().saturating_sub(lines)..].join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rustups_toolchains_are_searched_too_a_stable_one_first() {
        let root = std::env::temp_dir().join(format!("zetlyn-rustup-{}", std::process::id()));
        for t in ["nightly-aarch64-apple-darwin", "stable-aarch64-apple-darwin"] {
            std::fs::create_dir_all(root.join("toolchains").join(t).join("bin")).unwrap();
        }
        // Only this test reads RUSTUP_HOME.
        unsafe { std::env::set_var("RUSTUP_HOME", &root) };
        let dirs: Vec<PathBuf> = std::env::split_paths(&tool_path()).collect();
        unsafe { std::env::remove_var("RUSTUP_HOME") };
        let at = |t: &str| dirs.iter().position(|d| d == &root.join("toolchains").join(t).join("bin"));
        assert!(at("stable-aarch64-apple-darwin").is_some() && at("stable-aarch64-apple-darwin") < at("nightly-aarch64-apple-darwin"), "{dirs:?}");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[cfg(unix)]
    #[test]
    fn looked_in_names_each_folder_and_what_it_holds() {
        let said = looked_in("sh");
        assert!(said.contains("/bin (yes)") || said.contains("/bin (link)"), "{said}");
        assert!(looked_in("no-such-tool-zetlyn").contains("(none)"));
    }

    fn manifest(kind: &str) -> Manifest {
        Manifest {
            kind: kind.into(),
            name: "Test".into(),
            does: "tests".into(),
            version: "1".into(),
            input: "record".into(),
            output: "record".into(),
            timeout: "10m".into(),
            language: "rust".into(),
            start: vec!["bin/test".into()],
            test: vec![],
            reaches: Reaches::default(),
            settings: json!({}),
            build: None,
        }
    }

    #[test]
    fn manifests_are_checked() {
        assert!(manifest("tenders_vergabe").check().is_ok());
        assert!(manifest("Tenders").check().is_err());
        assert!(manifest("model_sort").check().is_err(), "built-in kinds are taken");
        let mut m = manifest("ok_kind");
        m.timeout = "forever".into();
        assert!(m.check().is_err());
        let mut m = manifest("py_kind");
        m.language = "python".into();
        m.start = vec![];
        assert!(m.check().is_err(), "every app needs its start command");
        m.start = vec!["python3".into(), "block.py".into()];
        assert!(m.check().is_ok());
    }

    #[test]
    fn grants_are_narrow() {
        let mut m = manifest("tenders");
        assert_eq!(grants(&m), vec!["listen=work.BlockRequested_tenders", "submit=work.CompleteBlock", "manage=block-tenders"]);
        m.reaches.files = true;
        assert!(grants(&m).contains(&"data_read=work.*".to_string()));
    }

    #[test]
    fn the_hash_covers_code_not_logs() {
        let d = std::env::temp_dir().join(format!("zetlyn-hash-{}", std::process::id()));
        std::fs::create_dir_all(d.join("__pycache__")).unwrap();
        std::fs::write(d.join("block.py"), "print(1)").unwrap();
        let a = code_hash(&d).unwrap();
        std::fs::write(d.join("block.log"), "x").unwrap();
        std::fs::create_dir_all(d.join("target/release")).unwrap();
        std::fs::write(d.join("target/release/x"), "x").unwrap();
        std::fs::write(d.join("__pycache__/x.pyc"), "x").unwrap();
        assert_eq!(code_hash(&d).unwrap(), a);
        std::fs::write(d.join("block.py"), "print(2)").unwrap();
        assert_ne!(code_hash(&d).unwrap(), a);
        let _ = std::fs::remove_dir_all(&d);
    }
}

#[cfg(test)]
mod package_tests {
    #[test]
    fn the_package_name_comes_from_cargo_toml() {
        let d = std::env::temp_dir().join(format!("zetlyn-pkg-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("Cargo.toml"), "[package]\nname = \"sample-news\"\nversion = \"1.0.0\"\n[dependencies]\nname = 1\n").unwrap();
        assert_eq!(super::package_name(&d).unwrap(), "sample-news");
        let _ = std::fs::remove_dir_all(&d);
    }
}
