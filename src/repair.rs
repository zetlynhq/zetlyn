//! Repair in Zetlyn (PRODUCT.md §7.5, piece 3; founder 2026-12-31). You say what is wrong with a
//! result or a step, or Zetlyn notices a step that failed or a value that is suddenly missing
//! everywhere. Zetlyn writes the repair job and shows you exactly what goes to Claude Code; it goes
//! only on your OK. What goes: your words, the run's status lines, the code of the flow's block
//! apps and the instructions, checks and test examples of its model steps. Never the run's data,
//! never settings that hold yours (a ticker list, accounts, addresses).
//!
//! Claude Code changes that code or those instructions in a folder of its own. Zetlyn builds the
//! block, runs its tests and a model step's test examples (on the local model), and when all pass
//! and the block reaches nothing new, applies the repair by itself and tells you, with Undo. A
//! block that wants to reach more is not applied: it waits for your approval like any new block.

use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::{Mutex, OnceLock},
};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{
    blockapps,
    domain::Zetlyn,
    flows::{self, BlockRequested, outcome},
};

/// What of a model step's settings a repair sees and may change; the rest (which list it goes
/// through, where it writes) stays as it is.
pub const MODEL_KEYS: [&str; 8] = ["instructions", "hints", "labels", "examples", "never", "max_words", "fallback", "show"];
const MODEL_STEPS: [&str; 2] = ["model_sort", "model_write"];

#[derive(Clone, Serialize, Deserialize)]
pub struct Change {
    /// `block` or `step`.
    pub kind: String,
    /// The block app's kind, or the step's id.
    pub target: String,
    pub before: Value,
    pub after: Value,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Repair {
    pub id: String,
    pub mandate: String,
    pub complaint: String,
    #[serde(default)]
    pub step: Option<String>,
    /// The run it is about.
    #[serde(default)]
    pub item: Option<String>,
    /// `draft` (shown, not sent), `working`, `testing`, `applied`, `failed`, `undone`, `cancelled`.
    pub state: String,
    /// Exactly what goes to Claude Code, besides the code files named in `files`.
    pub outgoing: String,
    pub files: Vec<String>,
    pub blocks: Vec<String>,
    pub model_steps: Vec<String>,
    #[serde(default)]
    pub progress: Vec<String>,
    #[serde(default)]
    pub error: Option<String>,
    /// Claude Code's last words: what it changed.
    #[serde(default)]
    pub summary: Option<String>,
    #[serde(default)]
    pub changes: Vec<Change>,
    /// What the builder's work cost (turns, tokens, the price named).
    #[serde(default)]
    pub cost: Value,
    pub at: i64,
}

static DIR: OnceLock<PathBuf> = OnceLock::new();
static ALL: OnceLock<Mutex<Vec<Repair>>> = OnceLock::new();

/// Where repairs are kept (`data/repairs.json`): Undo works after a restart too.
pub fn set_dir(data: &Path) {
    let _ = DIR.set(data.to_path_buf());
    let list = std::fs::read_to_string(data.join("repairs.json")).ok().and_then(|t| serde_json::from_str::<Vec<Repair>>(&t).ok()).unwrap_or_default();
    // A repair that was working when Zetlyn stopped did not finish.
    let list = list
        .into_iter()
        .map(|mut r| {
            if r.state == "working" || r.state == "testing" {
                r.state = "failed".into();
                r.error = Some("Zetlyn stopped while it was being repaired: send it again".into());
            }
            r
        })
        .collect();
    let _ = ALL.set(Mutex::new(list));
}

fn all() -> &'static Mutex<Vec<Repair>> {
    ALL.get_or_init(Default::default)
}

fn save() {
    let Some(dir) = DIR.get() else { return };
    let list = all().lock().unwrap().clone();
    if let Ok(t) = serde_json::to_string_pretty(&list) {
        let _ = std::fs::write(dir.join("repairs.json"), t);
    }
}

fn now() -> i64 {
    crate::clock::system_now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

pub fn list(mandate: &str) -> Vec<Repair> {
    let mut v: Vec<Repair> = all().lock().unwrap().iter().filter(|r| r.mandate == mandate && r.state != "cancelled").cloned().collect();
    v.sort_by(|a, b| b.at.cmp(&a.at));
    v
}

/// Every repair (for what the builder cost).
pub fn all_of() -> Vec<Repair> {
    all().lock().unwrap().clone()
}

pub fn get(id: &str) -> Option<Repair> {
    all().lock().unwrap().iter().find(|r| r.id == id).cloned()
}

fn update(id: &str, f: impl FnOnce(&mut Repair)) {
    if let Some(r) = all().lock().unwrap().iter_mut().find(|r| r.id == id) {
        f(r);
    }
    save();
}

fn progress(id: &str, line: impl Into<String>) {
    let line = line.into();
    update(id, |r| {
        r.progress.push(line);
        let n = r.progress.len();
        if n > 40 {
            r.progress.drain(..n - 40);
        }
    });
}

/// The part of a model step's settings a repair sees.
pub fn model_part(settings: &Value) -> Value {
    let mut m = serde_json::Map::new();
    for k in MODEL_KEYS {
        if let Some(v) = settings.get(k) {
            m.insert(k.to_string(), v.clone());
        }
    }
    Value::Object(m)
}

/// What a repair may change of a model step: the keys of `MODEL_KEYS` it gave back, the rest as
/// it was. Anything else Claude Code wrote is left out.
pub fn merged(settings: &Value, changed: &Value) -> Value {
    let mut s = settings.clone();
    if let (Some(o), Some(c)) = (s.as_object_mut(), changed.as_object()) {
        for k in MODEL_KEYS {
            match c.get(k) {
                Some(v) => {
                    o.insert(k.to_string(), v.clone());
                }
                None => {
                    o.remove(k);
                }
            }
        }
    }
    s
}

/// A step's status line for the job: its id, how it ended and its note, without its data.
fn status_line(s: &flows::Step) -> String {
    let note: String = s.note.chars().take(300).collect();
    format!("- {} · {} · {}", s.block, outcome::name(s.outcome), note)
}

/// What Zetlyn notices in a run by itself: steps that failed, and fields of a list a step gives
/// that are empty in every entry while the run before had them (2026-12-31: on an options expiry
/// day every put/call value was empty). Lines for you and for the repair job.
pub async fn noticed(z: &Zetlyn, item_id: &str) -> Vec<String> {
    let Ok(items) = flows::items(z, json!({ "id": item_id })).await else { return vec![] };
    let Some(item) = items.into_iter().next() else { return vec![] };
    let mut out = vec![];
    for s in item.history.iter().filter(|s| s.outcome == outcome::FAILED) {
        let note: String = s.note.chars().take(200).collect();
        out.push(format!("Step {} failed: {note}", s.block));
    }
    if item.status == "done" || item.status == "failed" {
        let before = flows::items(z, json!({ "mandate": item.mandate })).await.unwrap_or_default();
        let prev = before.into_iter().filter(|i| i.id != item.id && i.status == "done" && i.segment == item.segment && i.at < item.at && i.parent.is_none() && i.data["dry"] != true).max_by_key(|i| (i.at, i.seq));
        if let Some(prev) = prev {
            for s in &item.history {
                let Some(p) = prev.history.iter().find(|x| x.block == s.block) else { continue };
                out.extend(missing(&s.block, &s.output, &p.output));
            }
        }
    }
    out
}

/// Fields of the lists in a step's output that no entry has now but some had before.
pub fn missing(step: &str, now: &Value, before: &Value) -> Vec<String> {
    let mut out = vec![];
    let (Some(now), Some(before)) = (now.as_object(), before.as_object()) else { return out };
    let given = |v: &Value| !(v.is_null() || v.as_str() == Some("") || v.as_array().is_some_and(|a| a.is_empty()));
    // A list, or a list as JSON text (an MCP tool's answer is kept as its text).
    let as_list = |v: &Value| -> Option<Vec<Value>> {
        match v {
            Value::Array(a) => Some(a.clone()),
            Value::String(s) if s.trim_start().starts_with('[') => serde_json::from_str::<Vec<Value>>(s).ok(),
            _ => None,
        }
    };
    for (list, entries) in now {
        let (Some(entries), Some(prev)) = (as_list(entries), before.get(list).and_then(&as_list)) else { continue };
        let (entries, prev) = (&entries, &prev);
        if entries.len() < 2 || !entries.iter().all(Value::is_object) {
            continue;
        }
        let mut fields: BTreeMap<&str, (usize, usize)> = BTreeMap::new();
        for e in prev {
            for (k, v) in e.as_object().into_iter().flatten() {
                if given(v) {
                    fields.entry(k.as_str()).or_default().0 += 1;
                }
            }
        }
        for (field, (had, _)) in fields.iter_mut() {
            let has_now = entries.iter().filter(|e| e.get(*field).is_some_and(given)).count();
            // Entries that cannot have it (e.g. names without data at all) do not count: only a
            // field that some entry still carries the key for, empty everywhere.
            let keyed = entries.iter().filter(|e| e.get(*field).is_some()).count();
            if has_now == 0 && keyed >= 2 && *had >= 2 {
                out.push(format!("Step {step}: {field} is empty in all {keyed} entries of {list} (the run before had it in {had} of {})", prev.len()));
            }
        }
    }
    out
}

const JOB: &str = r#"# Repair a Zetlyn flow

Zetlyn runs work as flows of steps. Someone uses this flow and says something is wrong. Find the
cause and repair it, in this folder only.

## What is wrong, in their words

{COMPLAINT}

## How the run went (each step: how it ended, its note)

{STATUS}

## What you may change

{TARGETS}

## Rules

- Only change files in this folder. Do not change `src/zetlyn_block.rs` in a block.
- You get no data of the run: build made-up cases that show the problem, or read public pages
  (WebFetch) to see how a source looks today. Never use anyone's private data.
- A block: fix the cause in its code, add a case to its `tests.json` that fails without your fix,
  then `cargo build --release --manifest-path blocks/<kind>/Cargo.toml` and `cargo run --release
  --manifest-path blocks/<kind>/Cargo.toml -- --test` must pass without warnings (exactly so, no
  `cd`, nothing around them: only these are allowed). Zetlyn checks JSON files itself.
  Keep what it reaches (`reaches` in block.json) unless the fix cannot work without more; do not
  change "version" (Zetlyn sets it).
- A model step (`steps/<id>.json`): it is the instruction and checks a small local model works
  with, one entry at a time. Change only these keys: instructions, hints, labels, examples,
  never, max_words, fallback, show. Every changed step needs test examples (`examples`) that
  show the fix: for a sorting step `{"entry": {...}, "label": "..."}`, for a writing step
  `{"entry": {...}, "contains": ["..."]}`, with made-up entries.
- Change as little as the fix needs. When done, reply with one or two sentences: the cause and
  what you changed.
"#;

/// Prepares a repair: what goes to Claude Code, shown to you before anything goes.
pub async fn prepare(z: &Zetlyn, mandate: &str, complaint: &str, step: Option<String>, item: Option<String>) -> Result<Repair, String> {
    let complaint = complaint.trim().to_string();
    if complaint.chars().count() < 5 || complaint.len() > 2000 {
        return Err("Say in a sentence what is wrong".into());
    }
    let flow = crate::domain::flow(z, mandate).await.map_err(|e| e.to_string())?.ok_or("this mandate has no flow")?;
    let apps = blockapps::list(z).await.map_err(|e| e.to_string())?;
    let mut blocks: Vec<String> = vec![];
    let mut model_steps: Vec<(String, String, Value)> = vec![];
    for b in flow.segments.iter().flat_map(|s| &s.blocks) {
        if step.as_ref().is_some_and(|s| s != &b.id) {
            continue;
        }
        // A skill step is repaired in its skill (a model skill's instructions, a block app's code).
        let Ok((kind, settings)) = crate::skills::resolve(b) else { continue };
        if MODEL_STEPS.contains(&kind.as_str()) {
            model_steps.push((b.id.clone(), kind.clone(), model_part(&settings)));
        } else if let Some(a) = apps.iter().find(|a| a.kind == kind && !a.removed) {
            let Some(ap) = &a.approved else { continue };
            let src = blockapps::app_dir(&a.kind, &ap.code_sha256)?.join("source");
            if src.is_dir() && !blocks.contains(&a.kind) {
                blocks.push(a.kind.clone());
            }
        }
    }
    if blocks.is_empty() && model_steps.is_empty() {
        return Err(if step.is_some() {
            "This step is built into Zetlyn: it changes only with Zetlyn's updates, not by a repair. Say what is wrong in the mandate's chat.".into()
        } else {
            "Nothing in this flow can be repaired this way: its steps are built into Zetlyn.".into()
        });
    }
    let mut status = vec![];
    if let Some(i) = &item {
        if let Some(it) = flows::items(z, json!({ "id": i })).await.map_err(|e| e.to_string())?.into_iter().next() {
            status.extend(it.history.iter().map(status_line));
            for n in noticed(z, i).await {
                status.push(format!("- Zetlyn noticed: {n}"));
            }
        }
    }
    if status.is_empty() {
        status.push("- (no run given)".into());
    }
    let mut targets = vec![];
    let mut files = vec![];
    for kind in &blocks {
        let a = apps.iter().find(|a| &a.kind == kind).unwrap();
        targets.push(format!("- The block app `{kind}` ({}: {}), in `blocks/{kind}/`: its Rust code, block.json and tests.json.", a.manifest.name, a.manifest.does));
        let ap = a.approved.as_ref().unwrap();
        let src = blockapps::app_dir(kind, &ap.code_sha256)?.join("source");
        for f in walk(&src) {
            files.push(format!("blocks/{kind}/{f}"));
        }
        files.push(format!("blocks/{kind}/block.json"));
        files.push(format!("blocks/{kind}/tests.json"));
    }
    for (id, kind, part) in &model_steps {
        targets.push(format!(
            "- The model step `{id}` ({}), in `steps/{id}.json`; now:\n\n```json\n{}\n```",
            if kind == "model_sort" { "the local model sorts each entry into one label" } else { "the local model writes a short text for each entry" },
            serde_json::to_string_pretty(part).unwrap_or_default()
        ));
    }
    let outgoing = JOB.replace("{COMPLAINT}", &complaint).replace("{STATUS}", &status.join("\n")).replace("{TARGETS}", &targets.join("\n"));
    let r = Repair {
        id: format!("r{}", crate::clock::system_now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0)),
        mandate: mandate.into(),
        complaint,
        step,
        item,
        state: "draft".into(),
        outgoing,
        files,
        blocks,
        model_steps: model_steps.iter().map(|m| m.0.clone()).collect(),
        progress: vec![],
        error: None,
        summary: None,
        changes: vec![],
        cost: Value::Null,
        at: now(),
    };
    {
        let mut a = all().lock().unwrap();
        // An older draft of the same mandate is replaced: one shown at a time.
        a.retain(|x| !(x.mandate == mandate && x.state == "draft"));
        a.push(r.clone());
    }
    save();
    Ok(r)
}

/// The files of a folder, as paths inside it.
fn walk(dir: &Path) -> Vec<String> {
    let mut out = vec![];
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else if let Ok(rel) = p.strip_prefix(dir) {
                out.push(rel.to_string_lossy().replace('\\', "/"));
            }
        }
    }
    out.sort();
    out
}

pub fn cancel(id: &str) -> Result<(), String> {
    let r = get(id).ok_or("no such repair")?;
    if r.state != "draft" {
        return Err("only a repair not sent yet can be cancelled".into());
    }
    update(id, |r| r.state = "cancelled".into());
    Ok(())
}

/// Sends a prepared repair to Claude Code (your OK) and works on it in the background.
pub async fn send(z: Zetlyn, internal: PathBuf, id: &str) -> Result<(), String> {
    let r = get(id).ok_or("no such repair")?;
    if r.state != "draft" {
        return Err("this repair was sent already".into());
    }
    if !crate::access::allowed(crate::access::CLAUDE) {
        return Err(crate::access::off_note("Claude Code"));
    }
    if all().lock().unwrap().iter().any(|x| x.state == "working" || x.state == "testing") {
        return Err("A repair is being worked on already; wait for it".into());
    }
    crate::access::record(&z, crate::access::CLAUDE, "was asked to repair a flow (your words and the run's status lines go to Anthropic)", vec![r.complaint.clone()], "you").await;
    update(id, |r| {
        r.state = "working".into();
        r.progress.push("Claude Code starts".into());
    });
    let id = id.to_string();
    tokio::spawn(async move {
        if let Err(e) = work(&z, &internal, &id).await {
            update(&id, |r| {
                r.state = "failed".into();
                r.error = Some(e);
            });
        }
    });
    Ok(())
}

async fn work(z: &Zetlyn, internal: &Path, id: &str) -> Result<(), String> {
    let r = get(id).ok_or("no such repair")?;
    let dir = internal.join("repairs").join(id);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let apps = blockapps::list(z).await.map_err(|e| e.to_string())?;
    let flow = crate::domain::flow(z, &r.mandate).await.map_err(|e| e.to_string())?.ok_or("the mandate has no flow any more")?;
    // The folder Claude Code works in: the blocks' sources, the model steps' instructions.
    let mut before_hash = BTreeMap::new();
    for kind in &r.blocks {
        let a = apps.iter().find(|a| &a.kind == kind).ok_or("a block app of the repair is gone")?;
        let ap = a.approved.as_ref().ok_or("a block app of the repair is not approved any more")?;
        let app = blockapps::app_dir(kind, &ap.code_sha256)?;
        let to = dir.join("blocks").join(kind);
        copy(&app.join("source"), &to)?;
        for f in ["block.json", "tests.json"] {
            if app.join(f).exists() {
                std::fs::copy(app.join(f), to.join(f)).map_err(|e| e.to_string())?;
            }
        }
        before_hash.insert(kind.clone(), blockapps::code_hash(&to)?);
    }
    let settings_of = |sid: &str| flow.segments.iter().flat_map(|s| &s.blocks).find(|b| b.id == sid).and_then(|b| crate::skills::resolve(b).ok());
    // A fix goes into the skill only if it is one of yours and the step overrides none of what a
    // repair changes; a built-in skill, one of a block app, or a step with its own instructions
    // is fixed in the step, for this mandate (review 2027-01-01).
    let skill_of = |sid: &str| {
        let b = flow.segments.iter().flat_map(|s| &s.blocks).find(|b| b.id == sid && b.kind == "skill")?;
        let id = b.settings["skill"].as_str()?;
        let s = crate::skills::get(id)?;
        let ours = s.origin == "yours" || s.origin == "imported";
        let overrides = MODEL_KEYS.iter().any(|k| b.settings.get(*k).is_some());
        (ours && !overrides).then(|| id.to_string())
    };
    for sid in &r.model_steps {
        let (_, s) = settings_of(sid).ok_or("a step of the repair is gone from the flow")?;
        std::fs::create_dir_all(dir.join("steps")).map_err(|e| e.to_string())?;
        std::fs::write(dir.join("steps").join(format!("{sid}.json")), serde_json::to_string_pretty(&model_part(&s)).unwrap_or_default()).map_err(|e| e.to_string())?;
    }
    std::fs::write(dir.join("REPAIR.md"), &r.outgoing).map_err(|e| e.to_string())?;
    let mut last = String::new();
    crate::builder::claude(&dir, "Read REPAIR.md in this folder and do exactly what it says.", "repair.log", |step| {
        last = step.clone();
        progress(id, step);
    })
    .await?;
    let summary = last_words(&dir.join("repair.log")).unwrap_or(last);
    let cost = crate::builder::cost_in(&dir.join("repair.log"));
    update(id, |r| {
        r.cost = cost;
        r.state = "testing".into();
        r.summary = Some(summary.clone());
        r.progress.push("Zetlyn builds and runs the tests".into());
    });
    // Everything is checked before anything is applied.
    struct BlockFix {
        kind: String,
        package: PathBuf,
        before: Value,
        version: String,
        tests_added: usize,
    }
    let cases = |p: &Path| std::fs::read_to_string(p.join("tests.json")).ok().and_then(|t| serde_json::from_str::<Vec<Value>>(&t).ok()).map(|v| v.len()).unwrap_or(0);
    let mut fixes = vec![];
    for kind in &r.blocks {
        let src = dir.join("blocks").join(kind);
        let _ = std::fs::write(src.join("src/zetlyn_block.rs"), blockapps::HELPER_RS);
        if blockapps::code_hash(&src)? == before_hash[kind] {
            continue;
        }
        let a = apps.iter().find(|a| &a.kind == kind).unwrap();
        let ap = a.approved.as_ref().unwrap();
        // The version: one more than the one running (Zetlyn's, not Claude Code's).
        let mut m: Value = serde_json::from_str(&std::fs::read_to_string(src.join("block.json")).map_err(|e| e.to_string())?).map_err(|e| format!("block.json: {e}"))?;
        let version = next_version(&ap.manifest.version);
        m["version"] = json!(version);
        std::fs::write(src.join("block.json"), serde_json::to_string_pretty(&m).unwrap_or_default()).map_err(|e| e.to_string())?;
        progress(id, format!("Zetlyn builds {kind} version {version}"));
        let package = dir.join("packages").join(kind);
        let _ = std::fs::remove_dir_all(&package);
        std::fs::create_dir_all(dir.join("packages")).map_err(|e| e.to_string())?;
        let manifest = blockapps::pack(&src, &package).await?;
        if manifest.kind != *kind {
            return Err(format!("the repair renamed the block {kind}: not applied"));
        }
        let more: Vec<String> = blockapps::grants(&manifest).into_iter().filter(|g| !ap.grants.contains(g)).collect();
        let reach_before = serde_json::to_value(&ap.manifest.reaches).unwrap_or_default();
        let reach_now = serde_json::to_value(&manifest.reaches).unwrap_or_default();
        let test = blockapps::test_in(&package, &manifest).await?;
        if !test.ok {
            let tail: String = test.log.chars().rev().take(600).collect::<String>().chars().rev().collect();
            return Err(format!("The repaired {kind} does not pass its tests: not applied. {tail}"));
        }
        progress(id, format!("{kind}: tests pass"));
        if !more.is_empty() || reach_now != reach_before {
            // It wants to reach more: never by itself.
            blockapps::install(z, &package, "repair").await.map_err(|e| e.to_string())?;
            return Err(format!(
                "The repaired {kind} wants to reach more than before ({}): not applied by itself. It waits for your approval under Settings → Tools.",
                if reach_now != reach_before { serde_json::to_string(&manifest.reaches).unwrap_or_default() } else { more.join(", ") }
            ));
        }
        let tests_added = cases(&package).saturating_sub(cases(&blockapps::app_dir(kind, &ap.code_sha256)?));
        fixes.push(BlockFix { kind: kind.clone(), package, before: json!({ "sha": ap.code_sha256, "version": ap.manifest.version, "effects": ap.effects }), version, tests_added });
    }
    let mut step_fixes: Vec<(String, Value, Value)> = vec![];
    let model = crate::blocks::model_of(z).await.ok();
    for sid in &r.model_steps {
        let (kind, settings) = settings_of(sid).ok_or("a step of the repair is gone from the flow")?;
        let raw = std::fs::read_to_string(dir.join("steps").join(format!("{sid}.json"))).map_err(|e| e.to_string())?;
        let changed: Value = serde_json::from_str(&raw).map_err(|e| format!("steps/{sid}.json is not JSON any more: {e}"))?;
        if model_part(&changed) == model_part(&settings) {
            continue;
        }
        let after = merged(&settings, &changed);
        if after["examples"].as_array().is_none_or(|a| a.is_empty()) {
            return Err(format!("The change to step {sid} has no test examples, so it cannot be checked: not applied"));
        }
        let Some(m) = &model else {
            return Err("No local model is set up to check the changed step: not applied".into());
        };
        progress(id, format!("Zetlyn runs the test examples of step {sid} on the local model"));
        let req = BlockRequested { block: sid.clone(), block_type: kind.clone(), settings: after.clone(), mandate: r.mandate.clone(), kind: "record".into(), data: json!({}) };
        let spec = crate::entries::spec(&req, &kind).map_err(|e| format!("step {sid}: {e}"))?;
        match crate::entries::check(z, &req, m, &spec).await {
            Ok(Ok(())) => progress(id, format!("{sid}: test examples pass")),
            Ok(Err(e)) => return Err(format!("Step {sid} after the repair: {e}. Not applied.")),
            Err(e) => return Err(format!("Step {sid} could not be checked: {}", e.0)),
        }
        step_fixes.push((sid.clone(), model_part(&settings), model_part(&after)));
    }
    if fixes.is_empty() && step_fixes.is_empty() {
        return Err("Claude Code changed nothing.".into());
    }
    // Applied: the blocks (their key takes over the one before), then the steps. If the steps
    // cannot be set, the blocks go back to their version before: never half applied.
    let mut changes = vec![];
    let r_mandate = r.mandate.clone();
    for f in fixes {
        let p = blockapps::install(z, &f.package, "repair").await.map_err(|e| e.to_string())?;
        let effects: Option<Vec<String>> = f.before["effects"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect());
        blockapps::approve_with(z, &f.kind, &p.code_sha256, effects).await.map_err(|e| e.to_string())?;
        changes.push(Change { kind: "block".into(), target: f.kind.clone(), before: f.before, after: json!({ "sha": p.code_sha256, "version": f.version, "tests_added": f.tests_added }) });
    }
    // A step that uses one of your skills: the skill gets a new version (every flow with it
    // follows); any other step: the flow.
    let mut own = vec![];
    let mut step_result: Result<(), String> = Ok(());
    for (sid, before, after) in step_fixes {
        match skill_of(&sid) {
            Some(skill) => {
                let n = |v: &Value| v["examples"].as_array().map(|a| a.len()).unwrap_or(0);
                let tests_added = n(&after).saturating_sub(n(&before));
                match set_skill(z, &skill, &after).await {
                    Ok(s) => changes.push(Change { kind: "skill".into(), target: skill, before, after: json!({ "settings": after, "version": s, "tests_added": tests_added }) }),
                    Err(e) => {
                        step_result = Err(e);
                        break;
                    }
                }
            }
            None => own.push((sid, before, after)),
        }
    }
    if step_result.is_ok() && !own.is_empty() {
        match set_steps(z, &r_mandate, own.iter().map(|(s, _, a)| (s.clone(), a.clone())).collect()).await {
            Ok(()) => {
                for (sid, before, after) in own {
                    changes.push(Change { kind: "step".into(), target: sid, before, after });
                }
            }
            Err(e) => step_result = Err(e),
        }
    }
    if let Err(e) = step_result {
        // Back to how it was: the blocks and skills this repair changed already.
        for c in changes.iter().rev() {
            if c.kind == "block" {
                if let Some(sha) = c.before["sha"].as_str() {
                    if let Ok(dir) = blockapps::app_dir(&c.target, sha) {
                        if let Ok(p) = blockapps::install(z, &dir, "undo").await {
                            let effects: Option<Vec<String>> = c.before["effects"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect());
                            let _ = blockapps::approve_with(z, &c.target, &p.code_sha256, effects).await;
                        }
                    }
                }
            } else if c.kind == "skill" {
                let _ = set_skill(z, &c.target, &c.before).await;
            }
        }
        return Err(format!("{e}. Nothing was changed."));
    }
    let what: Vec<String> = changes
        .iter()
        .map(|c| match c.kind.as_str() {
            "block" => format!("{} version {}", c.target, c.after["version"].as_str().unwrap_or("")),
            "skill" => format!("skill {} version {}", c.target, c.after["version"]),
            _ => format!("step {}", c.target),
        })
        .collect();
    update(id, |r| {
        r.state = "applied".into();
        r.changes = changes;
        r.progress.push(format!("Applied: {}", what.join(", ")));
    });
    crate::briefing::notify("Zetlyn repaired a flow", &format!("{}. Undo on the mandate's Results.", summary.chars().take(150).collect::<String>())).await;
    Ok(())
}

/// Sets a model skill's instructions (a new version of it); every flow with it is set up again.
async fn set_skill(z: &Zetlyn, id: &str, part: &Value) -> Result<u32, String> {
    let mut s = crate::skills::get(id).ok_or(format!("the skill {id} is gone"))?;
    s.zetlyn.settings = merged(&s.zetlyn.settings, part);
    let s = crate::skills::save(s)?;
    crate::skills::changed(z, id).await?;
    Ok(s.version)
}

/// Sets the model-step keys of some steps in the mandate's flow as it is now.
async fn set_steps(z: &Zetlyn, mandate: &str, parts: Vec<(String, Value)>) -> Result<(), String> {
    let mut flow = crate::domain::flow(z, mandate).await.map_err(|e| e.to_string())?.ok_or("the mandate has no flow any more")?;
    for (sid, part) in parts {
        let b = flow.segments.iter_mut().flat_map(|s| s.blocks.iter_mut()).find(|b| b.id == sid).ok_or(format!("step {sid} is gone from the flow"))?;
        b.settings = merged(&b.settings, &part);
    }
    crate::domain::set_flow(z, mandate, flow).await.map_err(|e| e.to_string())
}

/// Takes an applied repair back: the block versions before it, the steps' instructions before it.
pub async fn undo(z: &Zetlyn, id: &str) -> Result<(), String> {
    let r = get(id).ok_or("no such repair")?;
    if r.state != "applied" {
        return Err("only an applied repair can be undone".into());
    }
    let mut steps = vec![];
    for c in &r.changes {
        if c.kind == "block" {
            let sha = c.before["sha"].as_str().ok_or("the version before is not known")?;
            let dir = blockapps::app_dir(&c.target, sha)?;
            let p = blockapps::install(z, &dir, "undo").await.map_err(|e| e.to_string())?;
            let effects: Option<Vec<String>> = c.before["effects"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect());
            blockapps::approve_with(z, &c.target, &p.code_sha256, effects).await.map_err(|e| e.to_string())?;
        } else if c.kind == "skill" {
            set_skill(z, &c.target, &c.before).await?;
        } else {
            steps.push((c.target.clone(), c.before.clone()));
        }
    }
    if !steps.is_empty() {
        set_steps(z, &r.mandate, steps).await?;
    }
    update(id, |r| {
        r.state = "undone".into();
        r.progress.push("Undone: back to how it was".into());
    });
    Ok(())
}

/// "2" → "3", "1.4" → "1.5", anything else gets ".1".
pub fn next_version(v: &str) -> String {
    let (head, last) = v.rsplit_once('.').map(|(h, l)| (format!("{h}."), l)).unwrap_or((String::new(), v));
    match last.parse::<u64>() {
        Ok(n) => format!("{head}{}", n + 1),
        Err(_) => format!("{v}.1"),
    }
}

/// Claude Code's final answer in its log (the `result` line).
fn last_words(log: &Path) -> Option<String> {
    let t = std::fs::read_to_string(log).ok()?;
    t.lines().rev().filter_map(|l| serde_json::from_str::<Value>(l).ok()).find(|v| v["type"] == "result").and_then(|v| v["result"].as_str().map(|s| s.trim().chars().take(600).collect()))
}

fn copy(from: &Path, to: &Path) -> Result<(), String> {
    std::fs::create_dir_all(to).map_err(|e| e.to_string())?;
    for e in std::fs::read_dir(from).map_err(|e| e.to_string())?.flatten() {
        let p = e.path();
        let t = to.join(e.file_name());
        if p.is_dir() {
            copy(&p, &t)?;
        } else {
            std::fs::copy(&p, &t).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_count_up() {
        assert_eq!(next_version("4"), "5");
        assert_eq!(next_version("1.4"), "1.5");
        assert_eq!(next_version("beta"), "beta.1");
    }

    #[test]
    fn a_repair_sees_and_changes_only_a_model_steps_instructions() {
        let s = json!({ "each": "warned", "into": "note", "instructions": "old", "never": "du", "examples": [1] });
        assert_eq!(model_part(&s), json!({ "instructions": "old", "never": "du", "examples": [1] }));
        let back = json!({ "instructions": "new", "examples": [1, 2], "each": "everything", "tickers": "X" });
        let m = merged(&s, &back);
        assert_eq!(m, json!({ "each": "warned", "into": "note", "instructions": "new", "examples": [1, 2] }), "each and into stay, never removed, nothing else added");
    }

    #[test]
    fn a_value_empty_everywhere_is_noticed() {
        let before = json!({ "facts": [{ "t": "A", "pc": 0.5 }, { "t": "B", "pc": 1.1 }, { "t": "C", "source": "none" }] });
        let now = json!({ "facts": [{ "t": "A", "pc": null }, { "t": "B", "pc": null }, { "t": "C", "source": "none" }] });
        let text = json!({ "facts": now["facts"].to_string() });
        assert_eq!(missing("facts", &text, &before).len(), 1, "a list as JSON text too");
        let m = missing("facts", &now, &before);
        assert_eq!(m.len(), 1);
        assert!(m[0].contains("pc is empty in all 2 entries of facts"), "{m:?}");
        assert!(missing("facts", &before, &before).is_empty());
        let one_left = json!({ "facts": [{ "t": "A", "pc": 0.4 }, { "t": "B", "pc": null }] });
        assert!(missing("facts", &one_left, &before).is_empty(), "one still has it: not everywhere");
    }
}
