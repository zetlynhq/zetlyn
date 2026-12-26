//! Programs Zetlyn runs: existing tools on this computer (e.g. the scripts that prepare a report).
//!
//! - A program is added with its folder and its exact command (`python3 make_report.py`). Zetlyn
//!   takes a **fingerprint** over the command and every script in the folder (top level: .py, .sh,
//!   .rb, .js, .ts, .pl, .r) and shows it to you; only you approve it.
//! - The block "Run a program" runs only the approved version: if a script or the command changed
//!   since, it refuses and says so. The interpreter itself is not part of the fingerprint.
//! - Zetlyn cannot see what a program does. It runs it in its folder with a plain environment
//!   (PATH, HOME, LANG) and no input, and keeps its output. A command with `--send` is refused:
//!   nothing Zetlyn runs sends anything (founder's rule, 2026-12-16).

use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

use kernable::{Domain, NewEvent, Outcome, Query, Rejected, Submit};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::domain::{TOOLS, Zetlyn};

const SCRIPT_EXTENSIONS: [&str; 8] = ["py", "sh", "rb", "js", "ts", "pl", "r", "mjs"];

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Script {
    pub path: String,
    pub sha256: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ProgramAdded {
    /// Lowercase letters, digits and `-`.
    pub name: String,
    pub title: String,
    pub folder: String,
    pub command: Vec<String>,
    pub scripts: Vec<Script>,
    pub fingerprint: String,
    /// `false` until you approve it.
    #[serde(default)]
    pub approved: bool,
    pub at: i64,
    /// What it does, as you named it when you approved it (`effects::ALL`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effects: Option<Vec<String>>,
}

/// A program Zetlyn proposes to add (from what you said); added only when you apply it, and run
/// only after you approve it.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ProgramDraft {
    pub name: String,
    pub title: String,
    pub folder: String,
    pub command: Vec<String>,
}

/// A name from a title: lowercase letters, digits and `-`.
pub fn slug(title: &str) -> String {
    let mut s = String::new();
    for ch in title.to_lowercase().chars() {
        let c = match ch {
            'ä' => "ae".to_string(),
            'ö' => "oe".to_string(),
            'ü' => "ue".to_string(),
            'ß' => "ss".to_string(),
            c if c.is_ascii_alphanumeric() => c.to_string(),
            _ => "-".to_string(),
        };
        s.push_str(&c);
    }
    s.split('-').filter(|x| !x.is_empty()).collect::<Vec<_>>().join("-").chars().take(40).collect()
}

/// What a folder holds, for the model to name its files: top-level files and each subfolder with a
/// few of its file names (at most `max` lines; hidden files left out).
pub fn listing(folder: &Path, max: usize) -> String {
    let mut lines = vec![];
    let Ok(rd) = std::fs::read_dir(folder) else { return "(not readable)".into() };
    let mut entries: Vec<_> = rd.flatten().filter(|e| !e.file_name().to_string_lossy().starts_with('.')).collect();
    entries.sort_by_key(|e| e.file_name());
    let (dirs, files): (Vec<_>, Vec<_>) = entries.into_iter().partition(|e| e.path().is_dir());
    lines.push(format!("files: {}", files.iter().map(|e| e.file_name().to_string_lossy().into_owned()).collect::<Vec<_>>().join(", ")));
    for d in dirs {
        let name = d.file_name().to_string_lossy().into_owned();
        if name.starts_with('_') || name == "__pycache__" {
            continue;
        }
        let mut inner: Vec<String> = std::fs::read_dir(d.path()).map(|r| r.flatten().filter(|e| e.path().is_file()).map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| !n.starts_with('.')).collect()).unwrap_or_default();
        inner.sort();
        let n = inner.len();
        let shown: Vec<String> = inner.into_iter().rev().take(6).collect();
        lines.push(format!("{name}/ ({n} files): {}", shown.join(", ")));
        if lines.len() >= max {
            break;
        }
    }
    lines.join("\n")
}

#[derive(Clone, Default, Serialize, Deserialize)]
struct Program {
    fingerprint: String,
    approved: bool,
}

/// The parameters a command takes: each `{name}` in it (`python3 report.py {person}` → person).
pub fn params(command: &[String]) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for a in command {
        let mut rest = a.as_str();
        while let Some(i) = rest.find('{') {
            let Some(j) = rest[i..].find('}') else { break };
            let name = &rest[i + 1..i + j];
            if !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') && !out.iter().any(|o| o == name) {
                out.push(name.to_string());
            }
            rest = &rest[i + j + 1..];
        }
    }
    out
}

/// Whether a value may fill a parameter: one plain word (letters, digits, `_ . -`), not starting
/// with `-` or `.`, no `/` or `..`: nothing like `--send` or a path can be slipped in.
pub fn plain(v: &str) -> bool {
    !v.is_empty()
        && v.chars().count() <= 64
        && v.chars().all(|c| c.is_alphanumeric() || matches!(c, '_' | '.' | '-'))
        && !v.starts_with(['-', '.'])
        && !v.contains("..")
}

/// The command with its parameters filled, or why not.
pub fn fill(command: &[String], values: &BTreeMap<String, String>) -> Result<Vec<String>, String> {
    let mut out = vec![];
    for a in command {
        let mut a = a.clone();
        for name in params(std::slice::from_ref(&a)) {
            let v = values.get(&name).ok_or_else(|| format!("no value for {{{name}}}: put a \"For each\" before it, or give the item a {name}"))?;
            if !plain(v) {
                return Err(format!("\"{v}\" cannot be a value for {{{name}}}: one plain word only"));
            }
            a = a.replace(&format!("{{{name}}}"), v);
        }
        out.push(a);
    }
    Ok(out)
}

/// Why a command is never run, whoever approves it.
pub fn refused(command: &[String]) -> Option<&'static str> {
    if command.is_empty() {
        return Some("a command is needed");
    }
    if !params(&command[..1]).is_empty() {
        return Some("the program itself (the first word) cannot be a parameter");
    }
    if command.iter().any(|a| a.eq_ignore_ascii_case("--send") || a.to_lowercase().starts_with("--send=")) {
        return Some("Zetlyn sends nothing: a command with --send is never run");
    }
    None
}

/// The scripts of a folder (top level) with their SHA-256, sorted by name.
pub fn scripts(folder: &Path) -> Result<Vec<Script>, String> {
    let mut out = vec![];
    let entries = std::fs::read_dir(folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    for e in entries.flatten() {
        let p = e.path();
        let ext = p.extension().and_then(|x| x.to_str()).unwrap_or("").to_lowercase();
        if !p.is_file() || !SCRIPT_EXTENSIONS.contains(&ext.as_str()) {
            continue;
        }
        let bytes = std::fs::read(&p).map_err(|e| format!("{}: {e}", p.display()))?;
        out.push(Script { path: e.file_name().to_string_lossy().into_owned(), sha256: hex(&Sha256::digest(&bytes)) });
    }
    out.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(out)
}

/// The fingerprint: the folder, the command and every script.
pub fn fingerprint(folder: &str, command: &[String], scripts: &[Script]) -> String {
    let mut h = Sha256::new();
    h.update(folder.as_bytes());
    for a in command {
        h.update(b"\0");
        h.update(a.as_bytes());
    }
    for s in scripts {
        h.update(format!("\n{}\0{}", s.path, s.sha256).as_bytes());
    }
    hex(&h.finalize())
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

pub fn register(d: &Domain) {
    let program = d.aggregate("program", Program::default());
    program.apply("ProgramAdded", |p, e: ProgramAdded, _evt, _ctx| {
        p.fingerprint = e.fingerprint;
        p.approved = false;
    });
    program.apply("ProgramApproved", |p, _e: Value, _evt, _ctx| p.approved = true);
    program.apply("ProgramRemoved", |p, _e: Value, _evt, _ctx| {
        p.approved = false;
        p.fingerprint.clear();
    });
    program.command("AddProgram", |_p, e: ProgramAdded, cmd, _ctx| {
        let ok = !e.name.is_empty() && e.name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-') && cmd.aggregate_id == e.name;
        if !ok {
            return Err(Rejected::new("name: lowercase letters, digits and -"));
        }
        if let Some(why) = refused(&e.command) {
            return Err(Rejected::new(why));
        }
        if !Path::new(&e.folder).is_absolute() || e.approved {
            return Err(Rejected::new("the folder must be a full path; approval comes after"));
        }
        Ok(vec![NewEvent::new("ProgramAdded", e)])
    });
    program.command("ApproveProgram", |p, e: Value, _cmd, _ctx| {
        if p.fingerprint.is_empty() || e["fingerprint"].as_str() != Some(p.fingerprint.as_str()) {
            return Err(Rejected::new("this is not the version that was added"));
        }
        let given: Vec<String> = serde_json::from_value(e["effects"].clone()).map_err(|_| Rejected::new("name what it does (its effects) to approve it"))?;
        let effects = crate::effects::clean(&given).map_err(Rejected::new)?;
        Ok(vec![NewEvent::new("ProgramApproved", json!({ "fingerprint": p.fingerprint, "effects": effects, "at": e["at"] }))])
    });
    program.command("RemoveProgram", |_p, _e: Value, _cmd, _ctx| Ok(vec![NewEvent::new("ProgramRemoved", json!({}))]));

    let view: Arc<Mutex<BTreeMap<String, ProgramAdded>>> = Arc::default();
    let rm = d.read_model("programs");
    let v = Arc::clone(&view);
    rm.on("ProgramAdded", move |e: ProgramAdded, evt, _ctx| {
        crate::effects::set_named(&crate::access::program(&evt.aggregate_id), None);
        v.lock().unwrap().insert(evt.aggregate_id.clone(), e);
        async { Ok(()) }
    });
    let v = Arc::clone(&view);
    rm.on("ProgramApproved", move |e: Value, evt, _ctx| {
        let effects: Option<Vec<String>> = serde_json::from_value(e["effects"].clone()).ok();
        crate::effects::set_named(&crate::access::program(&evt.aggregate_id), effects.clone());
        if let Some(p) = v.lock().unwrap().get_mut(&evt.aggregate_id) {
            p.approved = true;
            p.effects = effects;
        }
        async { Ok(()) }
    });
    let v = Arc::clone(&view);
    rm.on("ProgramRemoved", move |_e: Value, evt, _ctx| {
        crate::effects::set_named(&crate::access::program(&evt.aggregate_id), None);
        v.lock().unwrap().remove(&evt.aggregate_id);
        async { Ok(()) }
    });
    let v = Arc::clone(&view);
    rm.query("Programs", move |_q: Value, _qry, _ctx| {
        let list: Vec<ProgramAdded> = v.lock().unwrap().values().cloned().collect();
        async move { Ok(crate::domain::pack(serde_json::to_value(list)?)) }
    });
}

pub async fn list(z: &Zetlyn) -> Result<Vec<ProgramAdded>, kernable::BoxError> {
    Ok(serde_json::from_value(crate::domain::ask(&z.kernable, Query::new(TOOLS, "Programs")).await?)?)
}

fn committed(o: Outcome) -> Result<(), kernable::BoxError> {
    match o {
        Outcome::Committed(_) => Ok(()),
        Outcome::Rejected(r) => Err(r.message.into()),
    }
}

fn now() -> i64 {
    crate::clock::system_now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

/// Records a program with its fingerprint, waiting for your approval. Adding it again (a changed
/// script) needs a new approval.
pub async fn add(z: &Zetlyn, name: &str, title: &str, folder: &str, command: Vec<String>) -> Result<ProgramAdded, kernable::BoxError> {
    if let Some(why) = refused(&command) {
        return Err(why.into());
    }
    let dir = PathBuf::from(folder);
    if !dir.is_absolute() || !dir.is_dir() {
        return Err(format!("{folder} is not a folder (a full path is needed)").into());
    }
    let s = scripts(&dir)?;
    let e = ProgramAdded {
        name: name.into(),
        title: if title.trim().is_empty() { name.into() } else { title.trim().into() },
        folder: folder.into(),
        fingerprint: fingerprint(folder, &command, &s),
        command,
        scripts: s,
        approved: false,
        at: now(),
        effects: None,
    };
    committed(z.submit(Submit::new(TOOLS, "program", name, "AddProgram").data(&e)).await?)?;
    Ok(e)
}

/// Approves the program as added, with what it does as you name it (`effects::ALL`).
pub async fn approve(z: &Zetlyn, name: &str, effects: &[String]) -> Result<(), kernable::BoxError> {
    let p = list(z).await?.into_iter().find(|p| p.name == name).ok_or("no such program")?;
    committed(z.submit(Submit::new(TOOLS, "program", name, "ApproveProgram").data(json!({ "fingerprint": p.fingerprint, "effects": effects, "at": now() }))).await?)
}

pub async fn remove(z: &Zetlyn, name: &str) -> Result<(), kernable::BoxError> {
    committed(z.submit(Submit::new(TOOLS, "program", name, "RemoveProgram").data(json!({}))).await?)
}

/// The approved program, if it is still what you approved; else why not.
pub async fn ready(z: &Zetlyn, name: &str) -> Result<ProgramAdded, String> {
    let p = list(z).await.map_err(|e| e.to_string())?.into_iter().find(|p| p.name == name).ok_or_else(|| format!("no program \"{name}\" (Settings → Building blocks & tools → Programs)"))?;
    if !p.approved {
        return Err(format!("the program \"{}\" waits for your approval", p.title));
    }
    if let Some(why) = refused(&p.command) {
        return Err(why.into());
    }
    let now = scripts(Path::new(&p.folder))?;
    if fingerprint(&p.folder, &p.command, &now) != p.fingerprint {
        let changed: Vec<String> = now
            .iter()
            .filter(|s| !p.scripts.contains(s))
            .map(|s| s.path.clone())
            .chain(p.scripts.iter().filter(|s| !now.iter().any(|n| n.path == s.path)).map(|s| format!("{} (gone)", s.path)))
            .collect();
        return Err(format!("\"{}\" changed since you approved it ({}): look at it and approve it again", p.title, changed.join(", ")));
    }
    Ok(p)
}

/// What a run gave: exit code, the output (the end, if long), seconds.
pub struct Ran {
    pub code: Option<i32>,
    pub output: String,
    pub seconds: f64,
    pub timed_out: bool,
}

/// One lock per folder: programs that share a folder run one at a time (they share its files).
fn folder_lock(folder: &str) -> Arc<tokio::sync::Mutex<()>> {
    static L: std::sync::OnceLock<Mutex<std::collections::HashMap<String, Arc<tokio::sync::Mutex<()>>>>> = std::sync::OnceLock::new();
    L.get_or_init(Mutex::default).lock().unwrap().entry(folder.to_string()).or_default().clone()
}

/// Runs the program in its folder with its parameters filled, a plain environment, no input, at
/// most `minutes` (waiting for another program of the same folder does not count).
pub async fn run(p: &ProgramAdded, values: &BTreeMap<String, String>, minutes: u64) -> Result<Ran, String> {
    let command = fill(&p.command, values)?;
    let lock = folder_lock(&p.folder);
    let _turn = lock.lock().await;
    let started = std::time::Instant::now();
    let mut cmd = tokio::process::Command::new(&command[0]);
    cmd.args(&command[1..]).current_dir(&p.folder).env_clear().stdin(std::process::Stdio::null()).kill_on_drop(true);
    // Windows programs need a few more to start at all (SystemRoot for its libraries, the user's folders).
    for k in ["PATH", "HOME", "LANG", "LC_ALL", "TMPDIR", "USER", "SystemRoot", "SystemDrive", "windir", "TEMP", "TMP", "USERPROFILE", "LOCALAPPDATA", "APPDATA", "PATHEXT", "COMSPEC"] {
        if let Ok(v) = std::env::var(k) {
            cmd.env(k, v);
        }
    }
    cmd.env("PYTHONUNBUFFERED", "1");
    let child = cmd.output();
    match tokio::time::timeout(std::time::Duration::from_secs(minutes.max(1) * 60), child).await {
        Err(_) => Ok(Ran { code: None, output: String::new(), seconds: started.elapsed().as_secs_f64(), timed_out: true }),
        Ok(Err(e)) => Err(format!("{} could not start: {e}", command[0])),
        Ok(Ok(o)) => {
            let mut text = String::from_utf8_lossy(&o.stdout).into_owned();
            let err = String::from_utf8_lossy(&o.stderr);
            if !err.trim().is_empty() {
                text.push_str("\n--- errors and warnings ---\n");
                text.push_str(&err);
            }
            Ok(Ran { code: o.status.code(), output: tail(&text, 40_000), seconds: started.elapsed().as_secs_f64(), timed_out: false })
        }
    }
}

fn tail(s: &str, max: usize) -> String {
    let n = s.chars().count();
    if n <= max {
        return s.to_string();
    }
    format!("… (the first {} characters left out)\n{}", n - max, s.chars().skip(n - max).collect::<String>())
}

/// Whether a path matches a pattern with `*` inside its parts (`*/report.html`, `out/*.md`).
pub fn matches(pattern: &str, path: &str) -> bool {
    let (ps, xs): (Vec<&str>, Vec<&str>) = (pattern.split('/').collect(), path.split('/').collect());
    ps.len() == xs.len() && ps.iter().zip(&xs).all(|(p, x)| part_matches(p, x))
}

fn part_matches(p: &str, x: &str) -> bool {
    let parts: Vec<&str> = p.split('*').collect();
    if parts.len() == 1 {
        return p == x;
    }
    let mut rest = x;
    for (i, part) in parts.iter().enumerate() {
        if i == 0 {
            let Some(r) = rest.strip_prefix(part) else { return false };
            rest = r;
        } else if i == parts.len() - 1 {
            return rest.ends_with(part);
        } else {
            let Some(at) = rest.find(part) else { return false };
            rest = &rest[at + part.len()..];
        }
    }
    true
}

/// The files under a folder (up to `depth` folders down, hidden ones left out) matching a pattern.
pub fn find(folder: &Path, pattern: &str) -> Vec<PathBuf> {
    let depth = pattern.matches('/').count();
    let mut out = vec![];
    walk(folder, folder, depth, &mut |rel, p| {
        if matches(pattern, rel) {
            out.push(p.to_path_buf());
        }
    });
    out.sort();
    out
}

fn walk(root: &Path, dir: &Path, depth: usize, f: &mut dyn FnMut(&str, &Path)) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for e in entries.flatten() {
        let p = e.path();
        let name = e.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') {
            continue;
        }
        if p.is_dir() {
            if depth > 0 {
                walk(root, &p, depth - 1, f);
            }
        } else if let Ok(rel) = p.strip_prefix(root) {
            f(&rel.to_string_lossy(), &p);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patterns_match_parts() {
        assert!(matches("*/empfehlungen.html", "mia/empfehlungen.html"));
        assert!(!matches("*/empfehlungen.html", "empfehlungen.html"));
        assert!(matches("alex/*Transactions*.csv", "alex/2026-07-08_08-01-39_Scalable_Capital_Scalable_Broker_Transactions.csv"));
        assert!(!matches("alex/*Transactions*.csv", "alex/Depot-AS.csv"));
        assert!(matches("RECOMMENDATIONS.md", "RECOMMENDATIONS.md"));
    }

    #[test]
    fn parameters_take_plain_words_only() {
        let c: Vec<String> = vec!["python3".into(), "swing_signals.py".into(), "{person}".into()];
        assert_eq!(params(&c), vec!["person".to_string()]);
        let mut v = BTreeMap::new();
        v.insert("person".to_string(), "mia".to_string());
        assert_eq!(fill(&c, &v).unwrap()[2], "mia");
        for bad in ["--send", "../x", "a/b", ""] {
            v.insert("person".to_string(), bad.to_string());
            assert!(fill(&c, &v).is_err(), "{bad}");
        }
    }

    #[test]
    fn sending_is_never_run() {
        assert!(refused(&["python3".into(), "run_daily.py".into(), "--send".into()]).is_some());
        assert!(refused(&["python3".into(), "swing_signals.py".into()]).is_none());
    }

    #[test]
    fn a_changed_script_changes_the_fingerprint() {
        let a = vec![Script { path: "a.py".into(), sha256: "1".into() }];
        let b = vec![Script { path: "a.py".into(), sha256: "2".into() }];
        let c: Vec<String> = vec!["python3".into(), "a.py".into()];
        assert_ne!(fingerprint("/x", &c, &a), fingerprint("/x", &c, &b));
    }
}
