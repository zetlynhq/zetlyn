//! Skills (PRODUCT.md §7.6, founder 2026-12-31): reusable abilities with a clear input and output,
//! used as steps in a mandate's processes. A mandate is the matter, a process how it runs, a skill
//! what Zetlyn can do. Several mandates share a skill, each step with its own settings.
//!
//! A skill is a SKILL.md, the format Claude, OpenClaw and Hermes use: a header (`name`,
//! `description`) and plain instructions. What Zetlyn needs to run it sits in the header's
//! `metadata` as one line of JSON (`{"zetlyn": {...}}`), so the file stays a valid skill elsewhere:
//! `runs` (the block that does the work: a block app, or the local model sorting or writing),
//! `settings` (for a model skill its instructions, checks and test examples), `input` and
//! `output` (the fields it reads and writes, each with what it is). A skill brought from another
//! agent has no Zetlyn part yet: it is kept, not built, until a big model builds it.
//!
//! Kept in `data/skills/<id>/SKILL.md`, each earlier version beside it (`SKILL.<n>.md`). A block app
//! may bring the skills it does in its package (`skills/*.md`): they come with its approval.
//! A flow step `{"type": "skill", "settings": {"skill": "<id>", ...}}` runs the skill's block with
//! the skill's settings and the step's own on top; the process is set up with them, and set up
//! again when a skill changes.

use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::{Mutex, OnceLock},
};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{domain::Zetlyn, flows::BlockSpec};

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Field {
    pub name: String,
    #[serde(default)]
    pub what: String,
    /// `text`, `number`, `money`, `date`, `bool`, `list`, `record` or `any`: needed for a code
    /// skill (checked between steps), may be left out for a model skill (its examples hold it).
    #[serde(default, rename = "type", skip_serializing_if = "String::is_empty")]
    pub kind: String,
    /// An input that must be there; an output it always writes.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub needed: bool,
    /// An input that is a setting of the step, not a field of the data.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub setting: bool,
}

pub const TYPES: [&str; 8] = ["text", "number", "money", "date", "bool", "list", "record", "any"];

/// A code skill declares a type for every field it reads and writes (founder 2027-01-01: strict
/// for code, loose for model skills).
pub fn contract_problem(s: &Skill) -> Option<String> {
    let code = !s.zetlyn.runs.is_empty() && !["model_sort", "model_write", "model_read"].contains(&s.zetlyn.runs.as_str());
    for f in s.zetlyn.input.iter().chain(&s.zetlyn.output) {
        if f.name.trim().is_empty() {
            return Some("a field without a name".into());
        }
        if !f.kind.is_empty() && !TYPES.contains(&f.kind.as_str()) {
            return Some(format!("{}: \"{}\" is not a type ({})", f.name, f.kind, TYPES.join(", ")));
        }
        if code && f.kind.is_empty() && !f.setting {
            return Some(format!("{}: a code skill gives every field a type ({})", f.name, TYPES.join(", ")));
        }
    }
    None
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Part {
    /// The block type that does the work; empty: not built yet.
    #[serde(default)]
    pub runs: String,
    #[serde(default)]
    pub settings: Value,
    #[serde(default)]
    pub input: Vec<Field>,
    #[serde(default)]
    pub output: Vec<Field>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Skill {
    pub id: String,
    pub name: String,
    pub description: String,
    /// The instructions, as the SKILL.md has them below its header.
    pub body: String,
    pub zetlyn: Part,
    /// `yours`, `imported`, `block:<kind>` (it came with a block app).
    pub origin: String,
    pub version: u32,
    pub at: i64,
}

static DIR: OnceLock<PathBuf> = OnceLock::new();
static ALL: OnceLock<Mutex<BTreeMap<String, Skill>>> = OnceLock::new();
/// Skills a builder made that wait for your approval (their block app is not approved yet): a
/// plan can show and set up steps with them; they join the library with the app's approval.
static PENDING: OnceLock<Mutex<BTreeMap<String, Skill>>> = OnceLock::new();

/// The skills built into Zetlyn (phase 4, 2027-01-01): what its ready-made mandates do, as
/// skills with input and output. They change with Zetlyn's updates; a step uses them like any.
pub fn built_in() -> Vec<Skill> {
    use crate::flows::{DOCUMENT_HINTS, DOCUMENT_LABELS, INVOICE_FIELDS, INVOICE_HINTS, MAIL_HINTS, MAIL_LABELS};
    let f = |n: &str, t: &str, w: &str| Field { name: n.into(), what: w.into(), kind: t.into(), needed: false, setting: false };
    let mail_in = vec![f("subject", "text", "the mail's subject"), f("text", "text", "the mail's text")];
    let mk = |id: &str, name: &str, description: &str, body: &str, runs: &str, settings: Value, input: Vec<Field>, output: Vec<Field>| Skill {
        id: id.into(), name: name.into(), description: description.into(), body: body.into(),
        zetlyn: Part { runs: runs.into(), settings, input, output }, origin: "built-in".into(), version: 1, at: 0,
    };
    vec![
        mk("sort-mail", "Sort a mail", "Sorts a mail: needs a reply, waits for me, information, newsletter or ads, spam", "The local model reads the mail and gives one label, with why.", "model_sort",
           json!({ "labels": MAIL_LABELS, "hints": MAIL_HINTS }), mail_in.clone(), vec![f("label", "text", "the label, with label_why")]),
        mk("summarize-mail", "Summarize a mail", "One sentence on what a mail is about", "The local model writes one sentence from the mail; checked against it.", "model_write",
           json!({ "write": "summary", "length": "one sentence" }), mail_in.clone(), vec![f("summary", "text", "one sentence")]),
        mk("draft-reply", "Draft a reply", "A short, friendly reply draft for a mail that needs one; never sent by itself", "Short, friendly, in the mail's language; only what is certain, asks what is unclear.", "model_write",
           json!({ "write": "reply", "instructions": "Short, friendly, in the mail's language. Say only what is certain; ask what is unclear. Sign with the owner's first name if known.", "only_labels": "needs a reply" }), mail_in.clone(), vec![f("draft", "text", "the reply draft, not sent")]),
        mk("sort-documents", "Sort a document", "Sorts a document: invoice, reminder, receipt, credit note, other", "The local model reads the document and gives one label.", "model_sort",
           json!({ "labels": DOCUMENT_LABELS, "hints": DOCUMENT_HINTS }), vec![f("text", "text", "the document's text")], vec![f("label", "text", "the label, with label_why")]),
        mk("read-invoice", "Read an invoice", "Reads sender, number, amount, date, due date and IBAN from an invoice, each with its passage", "The local model reads the fields; each is checked against the passage it came from.", "model_read",
           json!({ "fields": INVOICE_FIELDS, "hints": INVOICE_HINTS, "required": "amount", "only_labels": "invoice, reminder, receipt, credit-note" }), vec![f("text", "text", "the document's text")],
           vec![f("fields", "record", "sender, number, amount, currency, date, due, iban, direct_debit, what"), f("sources", "record", "the passage of each field and whether it was checked")]),
        mk("daily-brief", "Write the daily brief", "Your morning brief: the day's appointments, what waits, what is due", "Built into Zetlyn: reads your calendar and what your mandates found.", "briefing",
           json!({ "notify": true }), vec![], vec![f("brief", "text", "the brief")]),
        mk("find-open-matters", "Find open matters", "Reads mail for what is open: promises, questions waiting for an answer, agreements", "Built into Zetlyn: proposes what it finds to Your world for you to confirm.", "matters",
           json!({}), mail_in.clone(), vec![f("matters", "list", "what is open, proposed to Your world")]),
        mk("read-contracts", "Read contracts", "Reads mail and documents for contracts, their terms and notice dates", "Built into Zetlyn: keeps contracts in Your world.", "contracts",
           json!({}), vec![f("text", "text", "a mail or a document")], vec![f("contracts", "list", "contracts with terms and notice dates")]),
        mk("read-bank-statement", "Read a bank statement", "Reads the bookings of a bank statement file", "Built into Zetlyn: keeps the bookings on this computer.", "bank_statement",
           json!({}), vec![f("key", "text", "the statement file")], vec![f("bookings", "list", "the bookings")]),
    ]
}

fn pending() -> &'static Mutex<BTreeMap<String, Skill>> {
    PENDING.get_or_init(Default::default)
}

/// A skill that waits for its block app's approval.
pub fn set_pending(s: Skill) {
    pending().lock().unwrap().insert(s.id.clone(), s);
}

pub fn drop_pending(id: &str) {
    pending().lock().unwrap().remove(id);
}

fn all() -> &'static Mutex<BTreeMap<String, Skill>> {
    ALL.get_or_init(Default::default)
}

fn now() -> i64 {
    crate::clock::system_now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

/// Reads the skills kept in `data/skills`.
pub fn set_dir(data: &Path) {
    let dir = data.join("skills");
    let _ = DIR.set(dir.clone());
    let mut map = BTreeMap::new();
    for e in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
        let p = e.path().join("SKILL.md");
        let Ok(text) = std::fs::read_to_string(&p) else { continue };
        let meta: Value = std::fs::read_to_string(e.path().join("zetlyn.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(json!({}));
        if let Ok(mut s) = parse(&text) {
            s.id = e.file_name().to_string_lossy().to_string();
            s.origin = meta["origin"].as_str().unwrap_or("yours").to_string();
            s.version = meta["version"].as_u64().unwrap_or(1) as u32;
            s.at = meta["at"].as_i64().unwrap_or(0);
            map.insert(s.id.clone(), s);
        }
    }
    *all().lock().unwrap() = map;
}

/// A skill's id from its name: lowercase letters, digits and dashes.
pub fn slug(name: &str) -> String {
    let mut s = String::new();
    for c in name.trim().to_lowercase().chars() {
        let c = match c {
            'ä' => "ae".to_string(),
            'ö' => "oe".to_string(),
            'ü' => "ue".to_string(),
            'ß' => "ss".to_string(),
            c if c.is_ascii_alphanumeric() => c.to_string(),
            _ => "-".to_string(),
        };
        s.push_str(&c);
    }
    let s: Vec<&str> = s.split('-').filter(|x| !x.is_empty()).collect();
    s.join("-").chars().take(64).collect()
}

/// A SKILL.md: its header (`name`, `description`, `metadata` with the Zetlyn part) and body.
pub fn parse(text: &str) -> Result<Skill, String> {
    let text = text.trim_start_matches('\u{feff}');
    let rest = text.strip_prefix("---").ok_or("a SKILL.md starts with a header between --- lines")?;
    let end = rest.find("\n---").ok_or("the header has no closing --- line")?;
    let (head, body) = (&rest[..end], &rest[end + 4..]);
    let body = body.trim_start_matches(['-']).trim_start_matches(['\r', '\n']).to_string();
    let mut name = String::new();
    let mut description = String::new();
    let mut zetlyn = Part::default();
    let mut lines = head.lines().peekable();
    while let Some(line) = lines.next() {
        let Some((k, v)) = line.split_once(':') else { continue };
        if line.starts_with([' ', '\t']) {
            continue;
        }
        let v = v.trim();
        match k.trim() {
            "name" => name = unquote(v),
            "description" => {
                // A folded description (`description: >` and indented lines) is joined.
                if v == ">" || v == "|" || v.is_empty() {
                    let mut parts = vec![];
                    while let Some(n) = lines.peek().filter(|n| n.starts_with([' ', '\t'])) {
                        parts.push(n.trim().to_string());
                        lines.next();
                    }
                    description = parts.join(" ");
                } else {
                    description = unquote(v);
                }
            }
            "metadata" if v.starts_with('{') => {
                let m: Value = serde_json::from_str(v).map_err(|e| format!("metadata is not one line of JSON: {e}"))?;
                if !m["zetlyn"].is_null() {
                    zetlyn = serde_json::from_value(m["zetlyn"].clone()).map_err(|e| format!("the Zetlyn part: {e}"))?;
                }
            }
            _ => {}
        }
    }
    if name.is_empty() {
        return Err("the header has no name".into());
    }
    // The header's name is the id; the first heading, if there is one, the name people read.
    let id = slug(&name);
    let title = body.lines().find(|l| !l.trim().is_empty()).and_then(|l| l.strip_prefix("# ")).map(|t| t.trim().to_string()).filter(|t| !t.is_empty());
    Ok(Skill { id, name: title.unwrap_or(name), description, body, zetlyn, origin: "yours".into(), version: 1, at: 0 })
}

fn unquote(v: &str) -> String {
    let v = v.trim();
    if v.len() >= 2 && ((v.starts_with('"') && v.ends_with('"')) || (v.starts_with('\'') && v.ends_with('\''))) {
        if v.starts_with('"') {
            if let Ok(s) = serde_json::from_str::<String>(v) {
                return s;
            }
        }
        return v[1..v.len() - 1].to_string();
    }
    v.to_string()
}

/// The SKILL.md of a skill: valid for other agents too (they read name, description, the body).
pub fn render(s: &Skill) -> String {
    let mut head = format!("---\nname: {}\ndescription: {}\n", s.id, serde_json::to_string(&s.description).unwrap_or_default());
    if s.zetlyn != Part::default() {
        head.push_str(&format!("metadata: {}\n", json!({ "zetlyn": s.zetlyn })));
    }
    let title = if s.name != s.id { format!("# {}\n\n", s.name) } else { String::new() };
    let body = if s.body.trim_start().starts_with("# ") { s.body.clone() } else { format!("{title}{}", s.body) };
    format!("{head}---\n\n{}\n", body.trim_end())
}

/// Your skills and the built-in ones.
pub fn list() -> Vec<Skill> {
    let mut v: Vec<Skill> = all().lock().unwrap().values().cloned().collect();
    let extra: Vec<Skill> = built_in().into_iter().filter(|b| !v.iter().any(|s| s.id == b.id)).collect();
    v.extend(extra);
    v
}

pub fn get(id: &str) -> Option<Skill> {
    all().lock().unwrap().get(id).cloned().or_else(|| built_in().into_iter().find(|s| s.id == id)).or_else(|| pending().lock().unwrap().get(id).cloned())
}

/// Whether a skill can run: it names a block that is there.
pub fn built(s: &Skill) -> bool {
    !s.zetlyn.runs.is_empty() && crate::flows::block_type(&s.zetlyn.runs).is_some()
}

/// Keeps a skill: a new one, or a new version of one (the one before stays beside it).
pub fn save(mut s: Skill) -> Result<Skill, String> {
    if s.id.is_empty() || s.id != slug(&s.id) {
        return Err(format!("\"{}\" is not a skill id (lowercase letters, digits, dashes)", s.id));
    }
    if s.zetlyn.runs == "skill" {
        return Err("a skill cannot run another skill".into());
    }
    if built_in().iter().any(|b| b.id == s.id) {
        return Err(format!("{} is built into Zetlyn: give yours another name", s.id));
    }
    if let Some(p) = contract_problem(&s) {
        return Err(format!("{}: {p}", s.id));
    }
    let dir = DIR.get().ok_or("skills are not set up")?.join(&s.id);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    // Compared with the library only: a skill waiting for approval is not in it yet.
    let before = all().lock().unwrap().get(&s.id).cloned();
    if let Some(b) = &before {
        if b.name == s.name && b.description == s.description && b.body == s.body && b.zetlyn == s.zetlyn {
            return Ok(b.clone());
        }
        let _ = std::fs::copy(dir.join("SKILL.md"), dir.join(format!("SKILL.{}.md", b.version)));
        s.version = b.version + 1;
    } else {
        s.version = 1;
    }
    s.at = now();
    std::fs::write(dir.join("SKILL.md"), render(&s)).map_err(|e| e.to_string())?;
    std::fs::write(dir.join("zetlyn.json"), json!({ "origin": s.origin, "version": s.version, "at": s.at }).to_string()).map_err(|e| e.to_string())?;
    all().lock().unwrap().insert(s.id.clone(), s.clone());
    drop_pending(&s.id);
    Ok(s)
}

/// The text of an earlier version.
pub fn version_text(id: &str, version: u32) -> Option<String> {
    let s = get(id)?;
    let dir = DIR.get()?.join(id);
    if version == s.version {
        return std::fs::read_to_string(dir.join("SKILL.md")).ok();
    }
    std::fs::read_to_string(dir.join(format!("SKILL.{version}.md"))).ok()
}

pub fn remove(id: &str, used: &[(String, String)]) -> Result<(), String> {
    if !used.is_empty() {
        return Err(format!("it is used by {}: take it out of those flows first", used.iter().map(|(m, s)| format!("{m} (step {s})")).collect::<Vec<_>>().join(", ")));
    }
    let dir = DIR.get().ok_or("skills are not set up")?.join(id);
    std::fs::remove_dir_all(&dir).map_err(|e| e.to_string())?;
    all().lock().unwrap().remove(id);
    Ok(())
}

/// What a step runs: a skill step becomes its skill's block with the skill's settings and the
/// step's own on top (the skill's id stays in them, for the record). Other steps as they are.
pub fn resolve(b: &BlockSpec) -> Result<(String, Value), String> {
    if b.kind != "skill" {
        return Ok((b.kind.clone(), b.settings.clone()));
    }
    let id = b.settings["skill"].as_str().unwrap_or("");
    let s = get(id).ok_or(format!("step {}: there is no skill \"{id}\"", b.id))?;
    if s.zetlyn.runs.is_empty() {
        return Err(format!("step {}: the skill \"{}\" is not built yet", b.id, s.name));
    }
    let mut settings = if s.zetlyn.settings.is_object() { s.zetlyn.settings.clone() } else { json!({}) };
    if let (Some(o), Some(own)) = (settings.as_object_mut(), b.settings.as_object()) {
        for (k, v) in own {
            o.insert(k.clone(), v.clone());
        }
    }
    Ok((s.zetlyn.runs.clone(), settings))
}

/// The flow as it runs: each skill step as its skill's block with the settings it runs with
/// (one that cannot be resolved stays as it is). For what looks at what a flow does.
pub fn resolved(f: &crate::flows::Flow) -> crate::flows::Flow {
    let mut f = f.clone();
    for b in f.segments.iter_mut().flat_map(|s| s.blocks.iter_mut()) {
        if let Ok((kind, settings)) = resolve(b) {
            b.kind = kind;
            b.settings = settings;
        }
    }
    f
}

/// Where a skill is used: (mandate, step) pairs.
pub async fn used_by(z: &Zetlyn, id: &str) -> Vec<(String, String)> {
    let Ok(o) = crate::domain::overview(z).await else { return vec![] };
    let mut out = vec![];
    for (mid, m) in o["mandates"].as_object().into_iter().flatten() {
        let Ok(Some(f)) = serde_json::from_value::<Option<crate::flows::Flow>>(m["flow"].clone()) else { continue };
        for b in f.segments.iter().flat_map(|s| &s.blocks) {
            if b.kind == "skill" && b.settings["skill"] == id {
                out.push((mid.clone(), b.id.clone()));
            }
        }
    }
    out
}

/// A skill changed: every flow that uses it is set up again with it.
pub async fn changed(z: &Zetlyn, id: &str) -> Result<(), String> {
    let mandates: Vec<String> = used_by(z, id).await.into_iter().map(|(m, _)| m).collect::<std::collections::BTreeSet<_>>().into_iter().collect();
    for m in mandates {
        if let Ok(Some(f)) = crate::domain::flow(z, &m).await {
            crate::flows::register(z, &m, &f).await.map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

/// The skills a block app brings (`skills/*.md` in its package), kept as coming from it: each
/// must run that block app.
pub fn from_package(dir: &Path, kind: &str) -> Result<Vec<Skill>, String> {
    let mut out = vec![];
    let sd = dir.join("skills");
    let mut files: Vec<PathBuf> = std::fs::read_dir(&sd).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "md")).collect();
    files.sort();
    for p in files {
        let text = std::fs::read_to_string(&p).map_err(|e| e.to_string())?;
        let mut s = parse(&text).map_err(|e| format!("{}: {e}", p.display()))?;
        if s.zetlyn.runs != kind {
            return Err(format!("{}: a skill of the block app {kind} must run it (runs: \"{}\")", p.display(), s.zetlyn.runs));
        }
        if let Some(problem) = contract_problem(&s) {
            return Err(format!("{}: {problem}", p.display()));
        }
        s.origin = format!("block:{kind}");
        out.push(s);
    }
    Ok(out)
}

/// A model step made a skill: its instructions, checks and test examples go into the skill; what
/// the step goes through and where it writes stay in the step.
pub fn from_model_step(kind: &str, settings: &Value, name: &str, description: &str) -> Result<(Skill, Value), String> {
    if kind != "model_sort" && kind != "model_write" {
        return Err("only a model step (Model sorts, Model writes) can be made a skill this way".into());
    }
    let part = crate::repair::model_part(settings);
    let mut own = serde_json::Map::new();
    for (k, v) in settings.as_object().into_iter().flatten() {
        if part.get(k).is_none() {
            own.insert(k.clone(), v.clone());
        }
    }
    let id = slug(name);
    if id.is_empty() {
        return Err("give the skill a name".into());
    }
    // What the model sees of each entry, and what it writes into it.
    let shown: Vec<Field> = settings["show"].as_str().unwrap_or("").split(',').map(str::trim).filter(|x| !x.is_empty()).map(|n| Field { name: n.into(), what: "of each entry, shown to the model".into(), ..Default::default() }).collect();
    let input = if shown.is_empty() { vec![Field { name: "entry".into(), what: "each entry of the list the step goes through".into(), ..Default::default() }] } else { shown };
    let output = if kind == "model_sort" {
        vec![Field { name: "label".into(), what: "one of the labels, with label_why".into(), kind: "text".into(), needed: true, setting: false }]
    } else {
        let into = settings["into"].as_str().unwrap_or("note").to_string();
        vec![Field { name: into, what: "a short text, checked; the fixed text when a check fails".into(), kind: "text".into(), needed: true, setting: false }]
    };
    let body = settings["instructions"].as_str().or(settings["hints"].as_str()).unwrap_or("").to_string();
    let s = Skill { id: id.clone(), name: name.trim().to_string(), description: description.trim().to_string(), body, zetlyn: Part { runs: kind.into(), settings: part, input, output }, origin: "yours".into(), version: 1, at: 0 };
    own.insert("skill".into(), json!(id));
    Ok((s, Value::Object(own)))
}

#[cfg(test)]
mod tests {
    use super::*;

    const FROM_CLAUDE: &str = "---\nname: swing-daily\ndescription: >\n  Run the daily swing report,\n  then send it.\n---\n\n# Swing daily\n\nSteps: rebuild depots, compute signals.\n";

    #[test]
    fn a_skill_from_another_agent_is_read_and_not_built() {
        let s = parse(FROM_CLAUDE).unwrap();
        assert_eq!((s.id.as_str(), s.description.as_str()), ("swing-daily", "Run the daily swing report, then send it."));
        assert!(s.body.contains("compute signals"));
        assert!(s.zetlyn.runs.is_empty());
    }

    #[test]
    fn the_zetlyn_part_goes_into_metadata_and_back() {
        let s = Skill {
            id: "write-warning-note".into(),
            name: "Write a warning note".into(),
            description: "One German sentence per warned name".into(),
            body: "Sie schreiben …".into(),
            zetlyn: Part { runs: "model_write".into(), settings: json!({ "instructions": "x", "max_words": 30 }), input: vec![Field { name: "firma".into(), what: "the company".into(), ..Default::default() }], output: vec![Field { name: "note".into(), what: "the sentence".into(), kind: "text".into(), ..Default::default() }] },
            origin: "yours".into(),
            version: 1,
            at: 0,
        };
        let text = render(&s);
        assert!(text.starts_with("---\nname: write-warning-note\n") && text.contains("metadata: {\"zetlyn\":"), "{text}");
        let back = parse(&text).unwrap();
        assert_eq!((back.zetlyn, back.description, back.name.as_str(), back.id.as_str()), (s.zetlyn.clone(), s.description.clone(), "Write a warning note", "write-warning-note"));
        assert!(back.body.contains("# Write a warning note") && back.body.contains("Sie schreiben"));
    }

    #[test]
    fn ids_are_plain() {
        assert_eq!(slug("Write a warning note!"), "write-a-warning-note");
        assert_eq!(slug("Katalysator-Fakten (Finviz)"), "katalysator-fakten-finviz");
        assert_eq!(slug("Größe"), "groesse");
    }

    #[test]
    fn a_model_step_becomes_a_skill_and_a_step_that_uses_it() {
        let st = json!({ "each": "warned", "into": "note", "instructions": "Sie schreiben", "examples": [1], "max_words": 30 });
        let (s, own) = from_model_step("model_write", &st, "Write a warning note", "One sentence").unwrap();
        assert_eq!(s.zetlyn.settings, json!({ "instructions": "Sie schreiben", "examples": [1], "max_words": 30 }));
        assert_eq!(own, json!({ "each": "warned", "into": "note", "skill": "write-a-warning-note" }));
        assert!(from_model_step("keep", &st, "x", "y").is_err());
    }

    #[test]
    fn a_skill_step_runs_the_skills_block_with_both_settings() {
        let s = Skill { id: "sig".into(), name: "sig".into(), description: String::new(), body: String::new(), zetlyn: Part { runs: "swing_signals".into(), settings: json!({ "mode": "signals", "budget": 1 }), ..Default::default() }, origin: "yours".into(), version: 1, at: 0 };
        all().lock().unwrap().insert("sig".into(), s);
        let b = BlockSpec { id: "signals".into(), kind: "skill".into(), settings: json!({ "skill": "sig", "budget": 2, "tickers": "X" }) };
        assert_eq!(resolve(&b).unwrap(), ("swing_signals".into(), json!({ "mode": "signals", "budget": 2, "tickers": "X", "skill": "sig" })));
        let other = BlockSpec { id: "k".into(), kind: "keep".into(), settings: json!({}) };
        assert_eq!(resolve(&other).unwrap().0, "keep");
        assert!(resolve(&BlockSpec { id: "x".into(), kind: "skill".into(), settings: json!({ "skill": "none" }) }).is_err());
    }
}
