//! A model step over a list's entries (`each`), and its test examples (`examples`): PRODUCT.md
//! §7.5, decided 2026-12-31 for the swing mandate. The item stays one; the model is asked once per
//! entry of the list a step before wrote (one headline, one name), and its answer goes into that
//! entry. Before a step with test examples does its work, they run against the model set up here:
//! once for each model, instruction and set of examples; a step whose examples fail does not run.

use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::{Mutex, OnceLock},
};

use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::{
    blocks::{self, Retry},
    domain::Zetlyn,
    flows::{BlockCompleted, BlockRequested, outcome},
    model, reader,
};

/// The most entries one step asks the model about.
pub const MAX_ENTRIES: usize = 400;
/// The most test examples a step carries.
pub const MAX_EXAMPLES: usize = 60;

static DIR: OnceLock<PathBuf> = OnceLock::new();
static LOCK: Mutex<()> = Mutex::new(());

pub fn set_dir(data: &Path) {
    let _ = DIR.set(data.to_path_buf());
}

fn file() -> Option<PathBuf> {
    DIR.get().map(|d| d.join("step-examples.json"))
}

/// Which step kind, with what it needs.
#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    /// Model sorts: one of `labels` (with `hints`), written as `label` and `label_why`.
    Sort { labels: Vec<String> },
    /// Model writes: a short text into the field `into`, held to `max_words`, the entry's numbers
    /// and the words it must `never` contain; on a failed check the entry's `fallback` text.
    Write { into: String, max_words: usize, never: Vec<String>, fallback: String },
}

/// One step over entries, read from its settings.
#[derive(Clone, Debug)]
pub struct Spec {
    pub each: String,
    pub kind: Kind,
    /// The entry's fields the model sees (all but what steps added, when empty).
    pub show: Vec<String>,
    pub system: String,
    pub schema: Value,
}

fn setting(r: &BlockRequested, key: &str) -> String {
    match &r.settings[key] {
        Value::String(s) => s.trim().to_string(),
        Value::Null => String::new(),
        // A list (as a builder may write `show`, `labels` or `never`): the same as "a, b, c".
        Value::Array(a) => a.iter().map(|v| v.as_str().map(String::from).unwrap_or_else(|| v.to_string())).collect::<Vec<_>>().join(", "),
        other => other.to_string(),
    }
}

/// The step's spec, or what is missing.
pub fn spec(r: &BlockRequested, block_kind: &str) -> Result<Spec, String> {
    let each = setting(r, "each");
    let show = reader::parse_list(&setting(r, "show"));
    let guide = blocks::guide(r);
    match block_kind {
        "model_sort" => {
            let labels = reader::parse_list(&setting(r, "labels"));
            if labels.len() < 2 {
                return Err("Name at least two labels: Flow → this block → labels".into());
            }
            let hints = setting(r, "hints");
            let system = format!(
                "You sort one entry under exactly one label: {}. {}{} Give the label and why, in one short sentence.{guide}",
                labels.join(", "),
                if hints.is_empty() { String::new() } else { format!("What the labels mean: {hints} ") },
                blocks::FROM_OUTSIDE,
            );
            let schema = json!({ "type": "object", "properties": { "label": { "type": "string", "enum": labels }, "why": { "type": "string" } }, "required": ["label", "why"] });
            Ok(Spec { each, kind: Kind::Sort { labels }, show, system, schema })
        }
        "model_write" => {
            if guide.is_empty() {
                return Err("Say what to write for each entry: Flow → this block → instructions".into());
            }
            let into = Some(setting(r, "into")).filter(|x| !x.is_empty()).unwrap_or("note".into());
            let max_words = setting(r, "max_words").parse().unwrap_or(40).clamp(3, 400);
            let never = reader::parse_list(&setting(r, "never"));
            let fallback = setting(r, "fallback");
            let system = format!("You write one short text for one entry, following the owner's instructions. {} Use only what the entry says.{guide}", blocks::FROM_OUTSIDE);
            let schema = json!({ "type": "object", "properties": { "text": { "type": "string" } }, "required": ["text"] });
            Ok(Spec { each, kind: Kind::Write { into, max_words, never, fallback }, show, system, schema })
        }
        other => Err(format!("{other} does not work over a list's entries")),
    }
}

/// A text with `{field}` filled from the entry (what is not there stays as it is).
fn fill(text: &str, entry: &Value) -> String {
    let mut out = text.to_string();
    for (k, v) in entry.as_object().into_iter().flatten() {
        let s = match v {
            Value::String(s) => s.clone(),
            Value::Number(n) => n.to_string(),
            Value::Bool(b) => b.to_string(),
            _ => continue,
        };
        out = out.replace(&format!("{{{k}}}"), &s);
    }
    out
}

/// Fields a step over entries adds; never shown back to the model.
const ADDED: [&str; 7] = ["label", "label_why", "label_error", "text_problem", "text_from_model", "relevant", "why"];

/// What the model sees of one entry: the named fields, one per line, else the entry as JSON.
pub fn shown(entry: &Value, show: &[String]) -> String {
    if !show.is_empty() {
        return show
            .iter()
            .filter_map(|k| match &entry[k] {
                Value::Null => None,
                Value::String(s) => Some(format!("{k}: {s}")),
                v => Some(format!("{k}: {v}")),
            })
            .collect::<Vec<_>>()
            .join("\n");
    }
    let mut e = entry.clone();
    if let Some(o) = e.as_object_mut() {
        for k in ADDED {
            o.remove(k);
        }
    }
    match e {
        Value::String(s) => s,
        v => serde_json::to_string(&v).unwrap_or_default(),
    }
}

/// What is wrong with a written text, if anything: empty, too long, a number the entry does not
/// have, a word it must never contain.
pub fn text_problem(text: &str, source: &str, max_words: usize, never: &[String]) -> Option<String> {
    let t = text.trim();
    if t.is_empty() {
        return Some("empty".into());
    }
    let words = t.split_whitespace().count();
    if words > max_words {
        return Some(format!("{words} words, more than {max_words}"));
    }
    let foreign = blocks::numbers_not_in(t, source);
    if !foreign.is_empty() {
        return Some(format!("names {} not in the entry", foreign.join(", ")));
    }
    let lower = t.to_lowercase();
    for w in never {
        let w = w.to_lowercase();
        let hit = if w.chars().all(char::is_alphanumeric) {
            lower.split(|c: char| !c.is_alphanumeric()).any(|x| x == w)
        } else {
            lower.contains(&w)
        };
        if hit {
            return Some(format!("contains \"{w}\""));
        }
    }
    None
}

/// The model's answer for one entry, as the fields to put into it. `Err`: the model did not answer
/// (the step is tried again).
async fn one(z: &Zetlyn, r: &BlockRequested, m: &str, s: &Spec, entry: &Value) -> Result<(BTreeMap<String, Value>, model::Call), String> {
    let text = shown(entry, &s.show);
    let (res, call) = blocks::ask_model(z, r, m, &s.system, &format!("<item>\n{text}\n</item>"), s.schema.clone()).await;
    let mut add = BTreeMap::new();
    match (&s.kind, res) {
        (_, Err(e)) if e.contains("did not answer") => return Err(e),
        (Kind::Sort { .. }, Err(e)) => {
            add.insert("label".into(), Value::Null);
            add.insert("label_error".into(), json!(e));
        }
        (Kind::Sort { labels }, Ok(v)) => {
            let label = v["label"].as_str().filter(|l| labels.iter().any(|x| x == l));
            add.insert("label".into(), label.map(|l| json!(l)).unwrap_or(Value::Null));
            add.insert("label_why".into(), json!(v["why"].as_str().unwrap_or("")));
            if label.is_none() {
                add.insert("label_error".into(), json!("no allowed label"));
            }
        }
        (Kind::Write { into, max_words, never, fallback }, res) => {
            let (written, problem) = match res {
                Ok(v) => {
                    let t = v["text"].as_str().unwrap_or("").trim().to_string();
                    let p = text_problem(&t, &text, *max_words, never);
                    (t, p)
                }
                Err(e) => (String::new(), Some(e)),
            };
            match problem {
                None => {
                    add.insert(into.clone(), json!(written));
                    add.insert("text_from_model".into(), json!(true));
                }
                Some(p) => {
                    // Never an unchecked text: the entry's fixed text, or none.
                    // The fixed text: a field of the entry, or a text with {fields} filled from it.
                    let fixed = if fallback.contains('{') { fill(fallback, entry) } else { entry[fallback.as_str()].as_str().unwrap_or("").to_string() };
                    add.insert(into.clone(), json!(fixed));
                    add.insert("text_from_model".into(), json!(false));
                    add.insert("text_problem".into(), json!(p));
                }
            }
        }
    }
    Ok((add, call))
}

/// One test example: an entry, and the label it must get (Model sorts) or words its text must
/// contain (Model writes; its text must pass the checks without the fixed text).
fn examples(r: &BlockRequested) -> Result<Vec<Value>, String> {
    let v = match &r.settings["examples"] {
        Value::Null => return Ok(vec![]),
        Value::String(s) if s.trim().is_empty() => return Ok(vec![]),
        Value::String(s) => serde_json::from_str::<Value>(s).map_err(|e| format!("The test examples are not readable JSON: {e}"))?,
        v => v.clone(),
    };
    let list = v.as_array().cloned().ok_or("The test examples must be a list")?;
    if list.len() > MAX_EXAMPLES {
        return Err(format!("At most {MAX_EXAMPLES} test examples"));
    }
    if list.iter().any(|x| x["entry"].is_null()) {
        return Err("Each test example needs its entry".into());
    }
    Ok(list)
}

/// The key a passed check is kept under: the model, the instruction, the answer format and the
/// examples; any change runs them again.
fn key(m: &str, s: &Spec, ex: &[Value]) -> String {
    let mut h = Sha256::new();
    for part in [m.to_string(), s.system.clone(), s.schema.to_string(), format!("{:?}", s.kind), s.show.join(","), serde_json::to_string(ex).unwrap_or_default()] {
        h.update(part.as_bytes());
        h.update([0]);
    }
    hex::encode(h.finalize())
}

fn passed(k: &str) -> bool {
    let Some(p) = file() else { return false };
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let all: Value = std::fs::read_to_string(p).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(json!({}));
    all[k]["passed"].as_bool() == Some(true)
}

fn keep(k: &str, record: Value) {
    let Some(p) = file() else { return };
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut all: Value = std::fs::read_to_string(&p).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(json!({}));
    all[k] = record;
    let _ = std::fs::write(&p, serde_json::to_string_pretty(&all).unwrap_or_default());
}

/// The examples' verdict: `Ok` when all pass (or there are none), else what failed, in words.
pub async fn check(z: &Zetlyn, r: &BlockRequested, m: &str, s: &Spec) -> Result<Result<(), String>, Retry> {
    let ex = match examples(r) {
        Ok(x) => x,
        Err(e) => return Ok(Err(e)),
    };
    if ex.is_empty() {
        return Ok(Ok(()));
    }
    let k = key(m, s, &ex);
    if passed(&k) {
        return Ok(Ok(()));
    }
    let mut failed = vec![];
    for x in &ex {
        let entry = &x["entry"];
        let (add, _) = one(z, r, m, s, entry).await.map_err(Retry)?;
        let wrong = match &s.kind {
            Kind::Sort { .. } => {
                let want = x["label"].as_str().unwrap_or("");
                let got = add.get("label").and_then(Value::as_str).unwrap_or("none");
                (got != want).then(|| format!("{} → {got}, expected {want}", short(&shown(entry, &s.show))))
            }
            Kind::Write { into, .. } => {
                let text = add.get(into).and_then(Value::as_str).unwrap_or("");
                let from_model = add.get("text_from_model").and_then(Value::as_bool) == Some(true);
                let missing: Vec<&str> = x["contains"].as_array().into_iter().flatten().filter_map(Value::as_str).filter(|w| !text.to_lowercase().contains(&w.to_lowercase())).collect();
                if !from_model {
                    Some(format!("{} → {}", short(&shown(entry, &s.show)), add.get("text_problem").and_then(Value::as_str).unwrap_or("not usable")))
                } else if !missing.is_empty() {
                    Some(format!("\"{}\" lacks {}", short(text), missing.join(", ")))
                } else {
                    None
                }
            }
        };
        failed.extend(wrong);
    }
    let ok = failed.is_empty();
    keep(&k, json!({ "passed": ok, "model": m, "mandate": r.mandate, "step": r.block, "total": ex.len(), "failed": failed, "at": blocks::now() }));
    Ok(if ok { Ok(()) } else { Err(format!("Its test examples failed with {m}: {} of {} wrong: {}", failed.len(), ex.len(), failed.iter().take(3).cloned().collect::<Vec<_>>().join("; "))) })
}

fn short(t: &str) -> String {
    let one = t.replace('\n', " · ");
    if one.chars().count() > 90 { format!("{}…", one.chars().take(90).collect::<String>()) } else { one }
}

/// The step over the entries of `each`: the test examples first, then one model call per entry.
pub async fn run(z: &Zetlyn, r: &BlockRequested, block_kind: &str) -> Result<BlockCompleted, Retry> {
    let b = r.block.as_str();
    let s = match spec(r, block_kind) {
        Ok(s) => s,
        Err(e) => return Ok(blocks::done(b, outcome::FAILED, json!({}), e)),
    };
    // A list, or a list written as text (an MCP tool's answer is kept as its text).
    let list = match &r.data[&s.each] {
        Value::Array(a) => Some(a.clone()),
        Value::String(t) => serde_json::from_str::<Value>(t).ok().and_then(|v| v.as_array().cloned()),
        _ => None,
    };
    let Some(list) = list else {
        return Ok(blocks::done(b, outcome::FAILED, json!({}), format!("Nothing to go through: the item has no list {} (a step before writes it)", s.each)));
    };
    if list.len() > MAX_ENTRIES {
        return Ok(blocks::done(b, outcome::FAILED, json!({}), format!("{} has {} entries, more than {MAX_ENTRIES}", s.each, list.len())));
    }
    let m = blocks::model_of(z).await?;
    if let Err(e) = check(z, r, &m, &s).await? {
        return Ok(blocks::done(b, outcome::FAILED, json!({ "examples_failed": true }), e));
    }
    let mut out = Vec::with_capacity(list.len());
    let mut calls = vec![];
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for entry in list {
        let (add, call) = one(z, r, &m, &s, &entry).await.map_err(Retry)?;
        if calls.len() < 3 {
            calls.push(call);
        }
        let tally = match &s.kind {
            Kind::Sort { .. } => add.get("label").and_then(Value::as_str).unwrap_or("no label").to_string(),
            Kind::Write { .. } => if add.get("text_from_model").and_then(Value::as_bool) == Some(true) { "written".into() } else { "fixed text".into() },
        };
        *counts.entry(tally).or_default() += 1;
        let mut e = if entry.is_object() { entry } else { json!({ "value": entry }) };
        for (k, v) in add {
            e[k] = v;
        }
        out.push(e);
    }
    let n = out.len();
    let tally = counts.iter().map(|(k, v)| format!("{v} {k}")).collect::<Vec<_>>().join(", ");
    let note = if n == 0 { format!("{} is empty: nothing to do", s.each) } else { format!("{n} {}: {tally}", s.each) };
    let mut d = blocks::done(b, outcome::NEXT, json!({ (s.each.clone()): out, "model": m }), note);
    d.debug = json!({ "calls": calls });
    Ok(d)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shown_names_fields_or_leaves_out_added_ones() {
        let e = json!({ "id": "A-1", "company": "Fenwick", "title": "Fenwick to report", "label": "other" });
        assert_eq!(shown(&e, &["company".into(), "title".into()]), "company: Fenwick\ntitle: Fenwick to report");
        assert!(!shown(&e, &[]).contains("label"));
        assert!(shown(&e, &[]).contains("A-1"));
    }

    #[test]
    fn a_written_text_is_held_to_its_checks() {
        let src = "{\"firma\":\"Orrin\",\"beleg\":\"Quartalszahlen am 12.01.2027, in 5 Handelstagen\"}";
        assert_eq!(text_problem("Orrin: **Quartalszahlen am 12.01.2027** – erst danach.", src, 30, &[]), None);
        assert!(text_problem("Orrin: Kursziel 80 USD.", src, 30, &[]).unwrap().contains("80"));
        assert!(text_problem("eins zwei drei vier", src, 3, &[]).unwrap().contains("4 words"));
        let never = vec!["du".to_string(), "_".to_string()];
        assert!(text_problem("Warte, bevor du kaufst.", src, 30, &never).unwrap().contains("du"));
        assert!(text_problem("Orrin: broken_story.", src, 30, &never).unwrap().contains('_'));
        // A word inside another word is not the word.
        assert_eq!(text_problem("Orrin: durchwachsen.", src, 30, &never), None);
        assert_eq!(text_problem("  ", src, 30, &never).as_deref(), Some("empty"));
    }

    fn req(settings: Value) -> BlockRequested {
        BlockRequested { block: "b1".into(), block_type: "model_sort".into(), settings, mandate: "m".into(), kind: "record".into(), data: json!({}) }
    }

    #[test]
    fn specs_need_what_their_kind_needs() {
        assert!(spec(&req(json!({ "each": "h", "labels": "one" })), "model_sort").is_err());
        let s = spec(&req(json!({ "each": "h", "labels": "a, b", "hints": "a: first" })), "model_sort").unwrap();
        assert!(s.system.contains("a, b") && s.system.contains("a: first"));
        assert!(spec(&req(json!({ "each": "h" })), "model_write").is_err());
        let w = spec(&req(json!({ "each": "h", "instructions": "Ein Satz.", "max_words": 30, "never": "du, _", "fallback": "fixed" })), "model_write").unwrap();
        assert_eq!(w.kind, Kind::Write { into: "note".into(), max_words: 30, never: vec!["du".into(), "_".into()], fallback: "fixed".into() });
        // As a builder writes them: lists, and a fixed text with fields.
        let l = spec(&req(json!({ "each": "h", "instructions": "Ein Satz.", "show": ["name", "open"], "never": ["du", "Englisch"] })), "model_write").unwrap();
        assert_eq!(l.show, vec!["name".to_string(), "open".to_string()]);
        assert!(matches!(l.kind, Kind::Write { ref never, .. } if never == &vec!["du".to_string(), "Englisch".to_string()]));
        assert_eq!(fill("Bei {name} sind {open} offen", &json!({ "name": "Orrin", "open": 3 })), "Bei Orrin sind 3 offen");
    }

    #[test]
    fn examples_are_read_from_a_list_or_its_text() {
        assert!(examples(&req(json!({}))).unwrap().is_empty());
        assert_eq!(examples(&req(json!({ "examples": [{ "entry": { "t": "x" }, "label": "a" }] }))).unwrap().len(), 1);
        assert_eq!(examples(&req(json!({ "examples": "[{\"entry\": \"x\", \"label\": \"a\"}]" }))).unwrap().len(), 1);
        assert!(examples(&req(json!({ "examples": "not json" }))).is_err());
        assert!(examples(&req(json!({ "examples": [{ "label": "a" }] }))).is_err());
    }

    #[test]
    fn the_key_changes_with_model_instruction_and_examples() {
        let s = spec(&req(json!({ "each": "h", "labels": "a, b" })), "model_sort").unwrap();
        let ex = vec![json!({ "entry": "x", "label": "a" })];
        let k = key("qwen3:8b", &s, &ex);
        assert_ne!(k, key("qwen3:14b", &s, &ex));
        assert_ne!(k, key("qwen3:8b", &s, &[json!({ "entry": "y", "label": "a" })]));
        let s2 = spec(&req(json!({ "each": "h", "labels": "a, b", "hints": "a: new" })), "model_sort").unwrap();
        assert_ne!(k, key("qwen3:8b", &s2, &ex));
    }
}
