//! Ready starts (MILESTONE M2 2.6b, decided 2026-12-28): any mandate saved as a ready start, used
//! again here or given to someone as a file.
//!
//! - **What goes in:** how the mandate works, never your data: its name, kind and goal, what it
//!   needs, its flow (the steps and their settings, your instructions to the model included), how
//!   long its runs are kept, and its limits (how much it does on its own). A folder's path and the
//!   connections it reads from stay out: whoever uses the start names their own.
//! - **What stays out:** results, documents, what it read, Your world, its saved knowledge, and
//!   your answers to "Ready for more" (experience under your conditions is none under another's).
//! - **Kept** in `data/starts/<id>.json`, plain, yours only; a file is the same JSON.
//! - **From a file:** shown in words before it is used; its limits only narrow, never widen what a
//!   new mandate does on its own (a level above the usual one is not taken over); steps Zetlyn does
//!   not have wait for your approval like any building block.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::flows::Flow;

/// What a file says it is.
pub const KIND: &str = "zetlyn ready start";
/// The largest file taken.
pub const MAX_BYTES: usize = 256 * 1024;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Start {
    /// Always `KIND`.
    pub zetlyn: String,
    pub version: u32,
    #[serde(default)]
    pub id: String,
    pub name: String,
    pub kind: String,
    pub goal: String,
    #[serde(default)]
    pub needs: Vec<String>,
    pub flow: Flow,
    /// Its limits: level per kind of action (MILESTONE M2 2.1).
    #[serde(default)]
    pub levels: std::collections::BTreeMap<String, u8>,
    #[serde(default)]
    pub keep_runs_days: u32,
    /// Whether a part of its flow starts from a folder: whoever uses it names one.
    #[serde(default)]
    pub needs_folder: bool,
    /// Where it came from here: `here` (saved from your mandate) or `file`.
    #[serde(default)]
    pub origin: String,
    #[serde(default)]
    pub saved_at: i64,
}

static DIR: OnceLock<PathBuf> = OnceLock::new();

pub fn set_dir(data: &Path) {
    let _ = DIR.set(data.join("starts"));
}

fn dir() -> PathBuf {
    DIR.get().cloned().unwrap_or_else(|| PathBuf::from("data/starts"))
}

fn now() -> i64 {
    crate::calendar::unix_now()
}

/// A mandate's row (from the overview) as a ready start: only how it works.
pub fn from_mandate(m: &Value) -> Result<Start, String> {
    let mut flow: Flow = serde_json::from_value(m["flow"].clone()).ok().flatten().ok_or("this mandate has no flow yet: nothing to reuse")?;
    let mut needs_folder = false;
    for s in &mut flow.segments {
        needs_folder |= s.input == "folder";
        s.folder = None;
        s.connections.clear();
        s.since = None;
    }
    let levels = serde_json::from_value(m["levels"].clone()).unwrap_or_default();
    Ok(Start {
        zetlyn: KIND.into(),
        version: 1,
        id: String::new(),
        name: m["name"].as_str().unwrap_or("").trim().chars().take(80).collect(),
        kind: m["kind"].as_str().unwrap_or("ongoing").into(),
        goal: m["goal"].as_str().unwrap_or("").trim().chars().take(1_000).collect(),
        needs: m["needs"].as_array().into_iter().flatten().filter_map(|x| x.as_str()).filter(|x| *x == "mail").map(String::from).collect(),
        flow,
        levels,
        keep_runs_days: m["keep_runs_days"].as_u64().unwrap_or(0) as u32,
        needs_folder,
        origin: String::new(),
        saved_at: 0,
    })
}

/// A file's text as a ready start, checked: what it says it is, version 1, a name, a goal, a flow
/// with steps; nothing personal kept even if the file had it.
pub fn parse(text: &str) -> Result<Start, String> {
    if text.len() > MAX_BYTES {
        return Err("the file is too large for a ready start".into());
    }
    let mut s: Start = serde_json::from_str(text).map_err(|e| format!("not a ready start: {e}"))?;
    if s.zetlyn != KIND {
        return Err("not a ready start of Zetlyn".into());
    }
    if s.version != 1 {
        return Err(format!("a ready start of version {}, Zetlyn reads version 1", s.version));
    }
    s.name = s.name.trim().chars().take(80).collect();
    s.goal = s.goal.trim().chars().take(1_000).collect();
    if s.name.chars().count() < 2 || s.goal.is_empty() {
        return Err("a ready start needs a name and a goal".into());
    }
    if s.flow.segments.is_empty() || s.flow.segments.iter().any(|x| x.blocks.is_empty()) {
        return Err("a ready start needs a flow with steps".into());
    }
    if !["ongoing", "once"].contains(&s.kind.as_str()) {
        s.kind = "ongoing".into();
    }
    s.needs.retain(|x| x == "mail");
    for seg in &mut s.flow.segments {
        s.needs_folder |= seg.input == "folder";
        seg.folder = None;
        seg.connections.clear();
        seg.since = None;
    }
    s.levels.retain(|k, v| crate::autonomy::KINDS.iter().any(|(x, _, _)| x == k) && *v <= 5);
    Ok(s)
}

/// Keeps a ready start; returns it with its id.
pub fn save(mut s: Start, origin: &str) -> Result<Start, String> {
    std::fs::create_dir_all(dir()).map_err(|e| e.to_string())?;
    s.saved_at = now();
    s.origin = origin.into();
    let base = slug(&s.name);
    let mut id = base.clone();
    let mut n = 2;
    while dir().join(format!("{id}.json")).exists() {
        id = format!("{base}-{n}");
        n += 1;
    }
    s.id = id.clone();
    std::fs::write(dir().join(format!("{id}.json")), serde_json::to_vec_pretty(&s).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    Ok(s)
}

fn slug(name: &str) -> String {
    let s: String = name.to_lowercase().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
    let s = s.split('-').filter(|x| !x.is_empty()).collect::<Vec<_>>().join("-");
    if s.is_empty() { "start".into() } else { s.chars().take(40).collect() }
}

/// Your ready starts, newest first.
pub fn list() -> Vec<Start> {
    let mut out: Vec<Start> = std::fs::read_dir(dir())
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
        .filter_map(|e| std::fs::read_to_string(e.path()).ok())
        .filter_map(|t| serde_json::from_str::<Start>(&t).ok())
        .collect();
    out.sort_by_key(|s| -s.saved_at);
    out
}

pub fn get(id: &str) -> Option<Start> {
    list().into_iter().find(|s| s.id == id)
}

pub fn remove(id: &str) -> Result<(), String> {
    if id.is_empty() || id.contains(['/', '\\', '.']) {
        return Err("no such ready start".into());
    }
    std::fs::remove_file(dir().join(format!("{id}.json"))).map_err(|_| "no such ready start".to_string())
}

/// The file to give someone: the start without where and when it was kept here.
pub fn file(s: &Start) -> Value {
    let mut v = serde_json::to_value(s).unwrap_or_default();
    if let Some(o) = v.as_object_mut() {
        for k in ["id", "origin", "saved_at"] {
            o.remove(k);
        }
    }
    v
}

/// The levels a new mandate from this start gets: all of them from a start of yours; from a file
/// only those that narrow what it does on its own (at most the usual level for that kind).
pub fn levels_to_set(s: &Start, usual: &dyn Fn(&str) -> u8) -> (Vec<(String, u8)>, Vec<String>) {
    let mut set = vec![];
    let mut left_out = vec![];
    for (k, v) in &s.levels {
        if s.origin == "file" && *v > usual(k) {
            left_out.push(k.clone());
        } else {
            set.push((k.clone(), *v));
        }
    }
    (set, left_out)
}

/// What a start does, in words, for the page before it is used.
pub fn shown(s: &Start, titles: &std::collections::HashMap<String, (String, Vec<String>)>) -> Value {
    let lines = crate::flows::description(&s.flow, titles);
    json!({ "start": s, "lines": lines, "missing": crate::flows::missing(&s.flow) })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mandate() -> Value {
        json!({ "name": "My contracts", "kind": "ongoing", "goal": "No notice period passes.", "needs": ["mail"], "keep_runs_days": 30, "levels": { "world": 2 },
                "documents": 4, "alone": { "ask": { "answer": "take" } },
                "flow": serde_json::to_value(crate::flows::contracts_flow(Some("/Users/someone/Contracts"))).unwrap() })
    }

    #[test]
    fn a_saved_start_keeps_how_it_works_and_never_your_folder_or_answers() {
        let s = from_mandate(&mandate()).unwrap();
        let text = serde_json::to_string(&file(&s)).unwrap();
        assert!(!text.contains("/Users/someone") && !text.contains("alone") && !text.contains("documents"), "{text}");
        assert!(s.needs_folder && s.flow.segments.len() == 2 && s.flow.segments[1].folder.is_none());
        assert_eq!((s.name.as_str(), s.levels.get("world"), s.keep_runs_days), ("My contracts", Some(&2), 30));
        let back = parse(&text).unwrap();
        assert_eq!((back.name, back.flow, back.needs_folder), (s.name, s.flow, true));
    }

    #[test]
    fn a_file_is_checked_before_it_is_taken() {
        assert!(parse("{}").is_err());
        assert!(parse(&json!({ "zetlyn": "something else", "version": 1, "name": "x", "kind": "ongoing", "goal": "g", "flow": { "segments": [] } }).to_string()).is_err());
        let mut s = from_mandate(&mandate()).unwrap();
        s.version = 2;
        assert!(parse(&serde_json::to_string(&s).unwrap()).unwrap_err().contains("version 2"));
        s.version = 1;
        s.flow.segments[0].folder = Some("/etc".into());
        s.levels.insert("nonsense".into(), 9);
        let p = parse(&serde_json::to_string(&s).unwrap()).unwrap();
        assert!(p.flow.segments[0].folder.is_none() && !p.levels.contains_key("nonsense"));
        assert!(parse(&"x".repeat(MAX_BYTES + 1)).is_err());
    }

    #[test]
    fn limits_from_a_file_only_narrow() {
        let mut s = from_mandate(&mandate()).unwrap();
        s.levels = [("world".to_string(), 5), ("drafts".to_string(), 1)].into_iter().collect();
        let usual = |k: &str| if k == "world" { 2 } else { 2 };
        s.origin = "file".into();
        let (set, out) = levels_to_set(&s, &usual);
        assert_eq!((set, out), (vec![("drafts".to_string(), 1)], vec!["world".to_string()]));
        s.origin = "here".into();
        assert_eq!(levels_to_set(&s, &usual).0.len(), 2, "your own start keeps your limits");
    }
}
