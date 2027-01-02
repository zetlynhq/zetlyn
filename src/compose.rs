//! A mandate in words (PRODUCT.md §7.6, phase 2 of the core plan, 2027-01-01): you say what should
//! be taken care of; the builder (Claude Code with your login, as a conversation: one session,
//! a turn per answer) asks only what it cannot know, reuses the skills there are, builds the ones
//! missing with their tests, and gives a plan. Zetlyn checks the plan, builds and tests the new
//! skills, and sets the mandate up paused. You see the plan card; "Try it" approves its new skills
//! (what they reach is on the card) and runs it once on your data with nothing kept or sent (the
//! dry run); "Start" lets it run.
//!
//! What goes to the builder: your words and answers, the skills' texts and the built-in steps;
//! never your data. It is shown before the first turn and goes on your OK.

use std::{
    path::{Path, PathBuf},
    sync::{Mutex, OnceLock},
};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{blockapps, domain::Zetlyn, flows, skills};

#[derive(Clone, Serialize, Deserialize, Default)]
pub struct Question {
    pub id: String,
    pub question: String,
    #[serde(default)]
    pub suggestions: Vec<String>,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Turn {
    /// `you` or `builder`.
    pub from: String,
    pub text: String,
    pub at: i64,
}

#[derive(Clone, Serialize, Deserialize, Default)]
pub struct NewSkill {
    pub id: String,
    pub name: String,
    /// `code` or `model`.
    pub kind: String,
    /// For a code skill: its block app's kind, package folder, what it reaches, its tests.
    #[serde(default)]
    pub app: String,
    #[serde(default)]
    pub package: String,
    #[serde(default)]
    pub reaches: Vec<String>,
    #[serde(default)]
    pub tests: usize,
    /// The skill as the builder wrote it (kept waiting until its app is approved).
    #[serde(default)]
    pub skill: Option<skills::Skill>,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Composition {
    pub id: String,
    pub wish: String,
    pub session: String,
    /// `draft` (shown, not sent), `asking`, `working`, `planned`, `trying`, `started`, `failed`,
    /// `cancelled`.
    pub state: String,
    pub outgoing: String,
    #[serde(default)]
    pub files: Vec<String>,
    #[serde(default)]
    pub turns: Vec<Turn>,
    #[serde(default)]
    pub questions: Vec<Question>,
    #[serde(default)]
    pub progress: Vec<String>,
    #[serde(default)]
    pub error: Option<String>,
    #[serde(default)]
    pub plan: Option<Value>,
    #[serde(default)]
    pub mandate: Option<String>,
    #[serde(default)]
    pub new_skills: Vec<NewSkill>,
    #[serde(default)]
    pub dry_runs: Vec<String>,
    /// What the builder's turns cost together.
    #[serde(default)]
    pub cost: Value,
    pub at: i64,
}

static DIR: OnceLock<PathBuf> = OnceLock::new();
static ALL: OnceLock<Mutex<Vec<Composition>>> = OnceLock::new();

fn all() -> &'static Mutex<Vec<Composition>> {
    ALL.get_or_init(Default::default)
}

fn now() -> i64 {
    crate::clock::system_now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

pub fn set_dir(data: &Path) {
    let _ = DIR.set(data.to_path_buf());
    let list: Vec<Composition> = std::fs::read_to_string(data.join("compositions.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    let list: Vec<Composition> = list
        .into_iter()
        .map(|mut c| {
            if c.state == "working" {
                c.state = "failed".into();
                c.error = Some("Zetlyn stopped while the builder worked: start again".into());
            }
            // The new skills of a plan not started yet still wait for their approval.
            if matches!(c.state.as_str(), "planned" | "trying") {
                for n in &c.new_skills {
                    if let Some(s) = &n.skill {
                        skills::set_pending(s.clone());
                    }
                }
            }
            c
        })
        .collect();
    *all().lock().unwrap() = list;
}

fn save() {
    let Some(dir) = DIR.get() else { return };
    if let Ok(t) = serde_json::to_string_pretty(&*all().lock().unwrap()) {
        let _ = std::fs::write(dir.join("compositions.json"), t);
    }
}

pub fn get(id: &str) -> Option<Composition> {
    all().lock().unwrap().iter().find(|c| c.id == id).cloned()
}

pub fn list() -> Vec<Composition> {
    let mut v: Vec<Composition> = all().lock().unwrap().iter().filter(|c| c.state != "cancelled").cloned().collect();
    v.sort_by(|a, b| b.at.cmp(&a.at));
    v
}

fn update(id: &str, f: impl FnOnce(&mut Composition)) {
    if let Some(c) = all().lock().unwrap().iter_mut().find(|c| c.id == id) {
        f(c);
    }
    save();
}

fn progress(id: &str, line: impl Into<String>) {
    let line = line.into();
    update(id, |c| {
        c.progress.push(line);
        let n = c.progress.len();
        if n > 30 {
            c.progress.drain(..n - 30);
        }
    });
}

const JOB: &str = r#"# Build a Zetlyn mandate

Zetlyn runs a person's recurring matters on their own computer. A **mandate** is the matter (its
goal and limits); a **process** is how it runs (a start and steps in order; a mandate can have
several); each **step** uses a **skill** (a reusable ability with a clear input and output) or a step
built into Zetlyn. You design the mandate from the person's words, reuse the skills there are, and
build the ones missing. You talk with the person through files, one turn at a time.

## What the person wants, in their words

{WISH}

## What there is

- `library/*.md`: the skills there are, each a SKILL.md with Zetlyn's part in `metadata`
  (`runs`, `settings`, `input`, `output`). Reuse them; a step names one by its id.
- `library/built-in.md`: the steps built into Zetlyn, their settings and what they give.
- `library/mcp.md`: the MCP servers the person connected and the tools a step may call on them.
- `library/zetlyn_block.rs`: the helper every code skill compiles in.

## Each turn ends with exactly one of these files

- `questions.json` when you need something only the person knows:
  `[{"id": "q1", "question": "...", "suggestions": ["...", "..."]}]`, at most three, each with
  suggestions; the person may always answer "you decide". Ask only what you cannot sensibly decide.
- `plan.json` when you can build it:
  ```json
  {"mandate": {"name": "...", "goal": "...", "limits": ["never sends without an OK"]},
   "processes": [{"name": "...",
                  "start": {"input": "tick", "at": "08:00", "weekdays_only": true},
                  "steps": [{"id": "read", "type": "mcp_tool", "settings": {}},
                            {"id": "match", "skill": "<skill id>", "settings": {}}]}],
   "new_skills": ["<skill id>"]}
  ```
  A start is `{"input": "tick", "at": "HH:MM", "weekdays_only": bool}` or `{"input": "tick", "at":
  "HH:MM", "days": "fri"}` (only those days: mon … sun, e.g. "mon,wed,fri") or `{"input": "tick",
  "every_minutes": n}` or `{"input": "mail", "all_mail": bool}` or `{"input": "folder", "folder":
  "/full/path"}`. A mail start takes only mail with PDFs unless `"all_mail": true`: set it whenever
  the mail itself is worked on (sorting, answering, summing up). After an `attachments` step each
  PDF goes on alone: the steps after it work on one PDF.

## New skills

A skill's id: lowercase letters, digits and dashes (`count-open-firms`). Every setting of a step
goes inside its `"settings"`, also `"each"`.

- A **model skill** (the local model judges one entry at a time: sorting into labels, or writing a
  short text): one file, `skills/<id>/SKILL.md`, with the Zetlyn part on one line:
  `metadata: {"zetlyn": {"runs": "model_sort" or "model_write", "settings": {...}, "input": [...],
  "output": [...]}}`. Settings: for sorting `labels`, `hints`; for writing `instructions`,
  `max_words`, `never` (words it must not use), `fallback` (the fixed text when a check fails, with
  `{field}` from the entry); both `show` (the entry's fields the model sees) and at least four
  made-up `examples` (`{"entry": {...}, "label": "..."}` or `{"entry": {...}, "contains":
  ["..."]}`). `contains` names facts the text must keep (a name, a number from the entry), never
  wording: a small local model phrases differently each time. A step using it names the list it
  goes through: `"settings": {"each": "<field>"}`.
- A **code skill** (anything calculated, fetched or parsed, also a whole list at once, e.g. the
  five best items of a feed): a Rust block app, exactly these files:
  ```
  skills/<id>/Cargo.toml          kernable-sdk =0.7.0, tokio, serde, serde_json, and what it
                                  needs, e.g. reqwest (default-features = false, features =
                                  ["rustls-tls", "json"]) to fetch, quick-xml to read a feed
  skills/<id>/src/main.rs         uses mod zetlyn_block; see library/zetlyn_block.rs
  skills/<id>/src/zetlyn_block.rs a copy of library/zetlyn_block.rs
  skills/<id>/block.json          see below
  skills/<id>/tests.json          at least two cases, made-up or public data
  skills/<id>/skills/<id>.md      its SKILL.md: runs = the kind, typed input and output
  ```
  block.json: `{"kind": "<id with underscores>", "name": "...", "does": "one sentence", "version":
  "1", "language": "rust", "input": "record", "output": "record", "timeout": "5m", "reaches":
  {"network": ["every host it talks to"], "files": false, "paths": []}, "settings": {}}`.
  Field types: `text`, `number`, `money`, `date`, `bool`, `list`, `record`, `any`; `"needed": true`
  for what it must have; `"setting": true` for an input that is a setting of the step (an address,
  a number), not a field an earlier step gives. Build and test from this folder, exactly so: `cargo build --release
  --manifest-path skills/<id>/Cargo.toml` and `cargo run --release --manifest-path
  skills/<id>/Cargo.toml -- --test` (no `cd`, nothing around them: only these are allowed).
  Zetlyn checks the JSON files itself.

## Rules

- Only files in this folder. No one's private data: made-up examples, public pages.
- Each step's inputs come from the start or an earlier step of the same process (names match).
- No step sends, pays, signs or deletes by itself; before a step that sends stands an `ask_you`.
- No `run_program` steps: the person's own scripts and programs are not part of a mandate (they
  may send, trade or change things outside Zetlyn); build skills for what they did instead.
- Reuse before building; one ability per new skill, small.
- End each turn with one sentence for the person.
"#;

/// The library the builder reads: the skills there are (texts only) and the built-in steps.
fn write_library(dir: &Path, mcp: &[crate::mcp::McpServerAdded]) -> Result<Vec<String>, String> {
    let lib = dir.join("library");
    std::fs::create_dir_all(&lib).map_err(|e| e.to_string())?;
    let mut files = vec![];
    for s in skills::list().into_iter().filter(skills::built) {
        std::fs::write(lib.join(format!("{}.md", s.id)), skills::render(&s)).map_err(|e| e.to_string())?;
        files.push(format!("library/{}.md", s.id));
    }
    let mut b = String::from("# Steps built into Zetlyn\n\n");
    for t in flows::built_ins().into_iter().filter(|t| t.group != "Start") {
        let gives = crate::plan::gives_of(&t.kind, &t.settings).map(|g| g.join(", ")).unwrap_or_else(|| "(not said)".into());
        b.push_str(&format!("## {} (`{}`)\n\n{}\n\nSettings: `{}` · gives: {}\n\n", t.name, t.kind, t.does, t.settings, gives));
    }
    std::fs::write(lib.join("built-in.md"), b).map_err(|e| e.to_string())?;
    files.push("library/built-in.md".into());
    std::fs::write(lib.join("zetlyn_block.rs"), blockapps::HELPER_RS).map_err(|e| e.to_string())?;
    files.push("library/zetlyn_block.rs".into());
    // The MCP servers you approved and the tools Zetlyn may call on them (only those that read):
    // names, what they say they do, their arguments. Nothing they returned.
    let mut m = String::from("# MCP servers you connected

A step calls one with `{\"type\": \"mcp_tool\", \"settings\": {\"server\": \"<name>\", \"tool\": \"<tool>\", \"arguments\": {...}, \"as\": \"<field for its answer>\"}}`; the answer is kept as text in that field (often JSON text).\n\n");
    for s in mcp.iter().filter(|s| s.approved) {
        m.push_str(&format!("## {}\n\n", s.name));
        for t in s.tools.iter().filter(|t| !t.changes()) {
            m.push_str(&format!("- `{}`: {} · arguments: `{}`\n", t.name, t.description.trim().replace('\n', " "), t.input_schema["properties"]));
        }
        m.push('\n');
    }
    std::fs::write(lib.join("mcp.md"), m).map_err(|e| e.to_string())?;
    files.push("library/mcp.md".into());
    Ok(files)
}

fn folder(internal: &Path, id: &str) -> PathBuf {
    internal.join("compose").join(id)
}

/// Prepares a mandate in words: what goes to the builder, shown; nothing sent.
pub fn prepare(internal: &Path, wish: &str, mcp: &[crate::mcp::McpServerAdded]) -> Result<Composition, String> {
    let wish = wish.trim().to_string();
    // A skill brought from another agent comes with its whole text.
    if wish.chars().count() < 10 || wish.len() > 100_000 {
        return Err("Say in a sentence or two what should be taken care of".into());
    }
    let id = format!("c{}", crate::clock::system_now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0));
    let dir = folder(internal, &id);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let files = write_library(&dir, mcp)?;
    let outgoing = JOB.replace("{WISH}", &wish);
    std::fs::write(dir.join("JOB.md"), &outgoing).map_err(|e| e.to_string())?;
    let c = Composition {
        id: id.clone(),
        wish,
        session: uuid(),
        state: "draft".into(),
        outgoing,
        files,
        turns: vec![],
        questions: vec![],
        progress: vec![],
        error: None,
        plan: None,
        mandate: None,
        new_skills: vec![],
        dry_runs: vec![],
        cost: Value::Null,
        at: now(),
    };
    {
        let mut a = all().lock().unwrap();
        a.retain(|x| x.state != "draft");
        a.push(c.clone());
    }
    save();
    Ok(c)
}

fn uuid() -> String {
    use sha2::{Digest, Sha256};
    let seed = format!("{:?}{}{:?}", crate::clock::system_now(), std::process::id(), std::thread::current().id());
    let h = hex::encode(Sha256::digest(seed.as_bytes()));
    format!("{}-{}-4{}-a{}-{}", &h[..8], &h[8..12], &h[13..16], &h[17..20], &h[20..32])
}

/// Your OK: the first turn goes to the builder.
pub async fn send(z: Zetlyn, internal: PathBuf, id: &str) -> Result<(), String> {
    let c = get(id).ok_or("no such mandate in words")?;
    if c.state != "draft" {
        return Err("this was sent already".into());
    }
    turn(z, internal, id, None).await
}

/// Your answer to the builder's questions: the next turn.
pub async fn answer(z: Zetlyn, internal: PathBuf, id: &str, text: &str) -> Result<(), String> {
    let c = get(id).ok_or("no such mandate in words")?;
    if c.state != "asking" {
        return Err("the builder is not waiting for an answer".into());
    }
    let text = text.trim();
    if text.is_empty() || text.len() > 4000 {
        return Err("Answer in a few words (\"you decide\" is fine)".into());
    }
    turn(z, internal, id, Some(text.to_string())).await
}

async fn turn(z: Zetlyn, internal: PathBuf, id: &str, answer: Option<String>) -> Result<(), String> {
    if !crate::access::allowed(crate::access::CLAUDE) {
        return Err(crate::access::off_note("Claude Code"));
    }
    if all().lock().unwrap().iter().any(|x| x.state == "working") {
        return Err("The builder is working on another mandate; wait for it".into());
    }
    let c = get(id).ok_or("no such mandate in words")?;
    let what = match &answer {
        Some(a) => format!("your answer to the builder ({a})"),
        None => "your words for a new mandate".into(),
    };
    crate::access::record(&z, crate::access::CLAUDE, &format!("was asked to build a mandate ({what} go to Anthropic, under your login)"), vec![answer.clone().unwrap_or(c.wish.clone())], "you").await;
    update(id, |c| {
        c.state = "working".into();
        c.questions.clear();
        c.error = None;
        if let Some(a) = &answer {
            c.turns.push(Turn { from: "you".into(), text: a.clone(), at: now() });
        }
        c.progress.push("The builder works".into());
    });
    let id = id.to_string();
    tokio::spawn(async move {
        if let Err(e) = run_turn(&z, &internal, &id, answer).await {
            update(&id, |c| {
                c.state = "failed".into();
                c.error = Some(e);
            });
        }
    });
    Ok(())
}

async fn run_turn(z: &Zetlyn, internal: &Path, id: &str, answer: Option<String>) -> Result<(), String> {
    let c = get(id).ok_or("no such mandate in words")?;
    let dir = folder(internal, id);
    let _ = std::fs::remove_file(dir.join("questions.json"));
    let _ = std::fs::remove_file(dir.join("plan.json"));
    let prompt = match &answer {
        None => "Read JOB.md in this folder and do exactly what it says.".to_string(),
        Some(a) => format!("The person answered:\n\n{a}\n\nGo on as JOB.md says: end this turn with questions.json or plan.json."),
    };
    let session = if answer.is_none() { vec!["--session-id".to_string(), c.session.clone()] } else { vec!["--resume".to_string(), c.session.clone()] };
    let mut last = String::new();
    crate::builder::claude_in_session(&dir, &prompt, &session, "compose.log", |step| {
        last = step.clone();
        progress(id, step);
    })
    .await?;
    let said = last_words(&dir.join("compose.log")).unwrap_or(last);
    let cost = crate::builder::cost_in(&dir.join("compose.log"));
    update(id, |c| {
        c.turns.push(Turn { from: "builder".into(), text: said.clone(), at: now() });
        c.cost = crate::builder::add_cost(&c.cost, &cost);
    });
    if let Ok(t) = std::fs::read_to_string(dir.join("questions.json")) {
        let qs: Vec<Question> = serde_json::from_str(&t).map_err(|e| format!("the builder's questions are not readable: {e}"))?;
        if !qs.is_empty() {
            update(id, |c| {
                c.state = "asking".into();
                c.questions = qs.into_iter().take(3).collect();
            });
            return Ok(());
        }
    }
    let t = std::fs::read_to_string(dir.join("plan.json")).map_err(|_| "The builder gave neither questions nor a plan.".to_string())?;
    let plan: Value = serde_json::from_str(&t).map_err(|e| format!("the builder's plan is not readable: {e}"))?;
    // The new model skills' test examples run on the local model first: the builder cannot run
    // it. What fails goes back to it, in the same session, up to twice (made-up examples only).
    let fails = model_checks(z, &dir, &plan).await;
    let rounds = get(id).map(|c| c.turns.iter().filter(|t| t.from == "zetlyn").count()).unwrap_or(0);
    if !fails.is_empty() && rounds < 2 {
        let note = format!("The test examples of the new model skills were run on the local model ({}). These failed:\n\n{}\n\nChange their instructions or examples so they pass on a small local model (keep what matters), then end the turn with plan.json again.", crate::blocks::model_of(z).await.map(|m| m).unwrap_or_default(), fails.join("\n"));
        update(id, |c| c.turns.push(Turn { from: "zetlyn".into(), text: format!("Its new skills' test examples failed on the local model; it gets them back to fix ({} failed).", fails.len()), at: now() }));
        progress(id, "The local model failed some test examples: the builder fixes them");
        return Box::pin(run_turn(z, &dir.parent().and_then(|p| p.parent()).map(Path::to_path_buf).unwrap_or_default(), id, Some(note))).await;
    }
    if !fails.is_empty() {
        return Err(format!("The new model skills still fail their test examples on the local model: {}", fails.join("; ")));
    }
    progress(id, "Zetlyn checks the plan, builds and tests the new skills");
    build_plan(z, &dir, id, plan).await
}

fn last_words(log: &Path) -> Option<String> {
    let t = std::fs::read_to_string(log).ok()?;
    t.lines().rev().filter_map(|l| serde_json::from_str::<Value>(l).ok()).find(|v| v["type"] == "result").and_then(|v| v["result"].as_str().map(|s| s.trim().chars().take(600).collect()))
}

/// The flow a plan describes: one part per process, a name on each, steps as skill or built-in.
pub fn flow_of(plan: &Value) -> Result<flows::Flow, String> {
    let procs = plan["processes"].as_array().filter(|p| !p.is_empty()).ok_or("the plan has no process")?;
    let mut segments = vec![];
    let mut seen = std::collections::HashSet::new();
    for (i, p) in procs.iter().enumerate() {
        let st = &p["start"];
        let input = st["input"].as_str().unwrap_or("tick");
        if !["tick", "mail", "folder"].contains(&input) {
            return Err(format!("process {}: a start is a schedule, mail or a folder", i + 1));
        }
        let mut blocks = vec![];
        for s in p["steps"].as_array().ok_or(format!("process {} has no steps", i + 1))? {
            let mut sid = s["id"].as_str().map(skills::slug).filter(|x| !x.is_empty()).unwrap_or_else(|| format!("s{}", blocks.len() + 1)).replace('-', "_");
            // Step ids are unique in the whole flow: the same id in another process gets its number.
            if seen.contains(&sid) {
                let base = sid.clone();
                sid = (2..).map(|n| format!("{base}_{n}")).find(|x| !seen.contains(x)).unwrap_or(base);
            }
            seen.insert(sid.clone());
            let mut settings = if s["settings"].is_object() { s["settings"].clone() } else { json!({}) };
            // A setting written beside "settings" (e.g. "each") counts as one of them.
            for (k, v) in s.as_object().into_iter().flatten() {
                if !["id", "skill", "type", "settings"].contains(&k.as_str()) && settings.get(k).is_none() {
                    settings[k] = v.clone();
                }
            }
            let kind = match (s["skill"].as_str(), s["type"].as_str()) {
                (Some(sk), _) => {
                    settings["skill"] = json!(skills::slug(sk));
                    "skill".to_string()
                }
                (None, Some(t)) => {
                    if flows::block_type(t).filter(|b| b.origin == "built-in").is_none() {
                        return Err(format!("step {sid}: {t} is not a step built into Zetlyn"));
                    }
                    if t == "run_program" {
                        return Err(format!("step {sid}: a builder's plan runs no program of yours (build a skill instead)"));
                    }
                    t.to_string()
                }
                _ => return Err(format!("step {sid} names neither a skill nor a built-in step")),
            };
            blocks.push(json!({ "id": sid, "type": kind, "settings": settings }));
        }
        // The mail's PDFs each go on alone: the steps after "attachments" are the process's part for
        // one PDF (as in the ready-made invoice flow), else every mail fails there (eval 2027-01-02).
        let per_pdf = blocks.iter().position(|b| b["type"] == "attachments").filter(|&a| a + 1 < blocks.len()).map(|a| blocks.split_off(a + 1));
        let mut seg = json!({ "id": format!("p{}", i + 1), "input": input, "name": p["name"].as_str().unwrap_or("Main"), "blocks": blocks });
        for k in ["at", "weekdays_only", "days", "every_minutes", "all_mail", "folder"] {
            if !st[k].is_null() {
                seg[k] = st[k].clone();
            }
        }
        if input == "tick" && st["at"].is_null() && st["every_minutes"].is_null() {
            seg["every_minutes"] = json!(1440);
        }
        segments.push(seg);
        if let Some(rest) = per_pdf {
            segments.push(json!({ "id": format!("p{}_file", i + 1), "input": "file", "blocks": rest }));
        }
    }
    serde_json::from_value(json!({ "segments": segments })).map_err(|e| format!("the plan's processes: {e}"))
}

/// The test examples of the plan's new model skills, run on the local model: what fails.
async fn model_checks(z: &Zetlyn, dir: &Path, plan: &Value) -> Vec<String> {
    let Ok(m) = crate::blocks::model_of(z).await else { return vec![] };
    let mut out = vec![];
    for sid in plan["new_skills"].as_array().into_iter().flatten().filter_map(Value::as_str) {
        let sdir = [sid.to_string(), skills::slug(sid), sid.replace('-', "_")].into_iter().map(|d| dir.join("skills").join(d)).find(|d| d.join("SKILL.md").is_file());
        let Some(sdir) = sdir else { continue };
        let Ok(s) = std::fs::read_to_string(sdir.join("SKILL.md")).map_err(|e| e.to_string()).and_then(|t| skills::parse(&t)) else { continue };
        if !["model_sort", "model_write"].contains(&s.zetlyn.runs.as_str()) {
            continue;
        }
        let mut settings = s.zetlyn.settings.clone();
        settings["each"] = json!("entries");
        let req = flows::BlockRequested { block: s.id.clone(), block_type: s.zetlyn.runs.clone(), settings, mandate: "builder".into(), kind: "record".into(), data: json!({}) };
        match crate::entries::spec(&req, &s.zetlyn.runs) {
            Err(e) => out.push(format!("- {}: {e}", s.id)),
            Ok(spec) => match crate::entries::check(z, &req, &m, &spec).await {
                Ok(Ok(())) => {}
                Ok(Err(e)) => out.push(format!("- {}: {e}", s.id)),
                Err(e) => out.push(format!("- {}: could not be checked ({})", s.id, e.0)),
            },
        }
    }
    out
}

/// A code skill's project as Zetlyn packs it, from what a builder wrote: its SKILL.md inside it
/// (also when written beside it), block.json with every field (the rest from the SKILL.md).
fn tidy_project(dir: &Path, sdir: &Path, sid: &str) -> Result<(), String> {
    let inner = sdir.join("skills");
    let has = std::fs::read_dir(&inner).into_iter().flatten().flatten().any(|e| e.path().extension().is_some_and(|x| x == "md"));
    if !has {
        let beside = [dir.join("skills").join(format!("{sid}.md")), sdir.join("SKILL.md"), dir.join("skills").join(format!("{}.md", skills::slug(sid)))].into_iter().find(|p| p.is_file());
        if let Some(p) = beside {
            std::fs::create_dir_all(&inner).map_err(|e| e.to_string())?;
            std::fs::copy(&p, inner.join(format!("{}.md", skills::slug(sid)))).map_err(|e| e.to_string())?;
        }
    }
    let about = std::fs::read_dir(&inner).into_iter().flatten().flatten().find(|e| e.path().extension().is_some_and(|x| x == "md")).and_then(|e| std::fs::read_to_string(e.path()).ok()).and_then(|t| skills::parse(&t).ok());
    let path = sdir.join("block.json");
    let mut m: Value = std::fs::read_to_string(&path).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(json!({}));
    let kind = m["kind"].as_str().map(String::from).unwrap_or_else(|| skills::slug(sid).replace('-', "_"));
    let defaults = json!({
        "kind": kind, "name": about.as_ref().map(|s| s.name.clone()).unwrap_or_else(|| sid.to_string()),
        "does": about.as_ref().map(|s| s.description.clone()).filter(|d| !d.is_empty()).unwrap_or_else(|| "A skill the builder made".into()),
        "version": "1", "language": "rust", "input": "record", "output": "record", "timeout": "5m", "settings": {},
    });
    for (k, v) in defaults.as_object().unwrap() {
        if m.get(k).is_none_or(|x| x.is_null()) {
            m[k] = v.clone();
        }
    }
    let r = m["reaches"].clone();
    m["reaches"] = json!({ "network": r["network"].as_array().cloned().unwrap_or_default(), "files": r["files"].as_bool().unwrap_or(false), "paths": r["paths"].as_array().cloned().unwrap_or_default() });
    std::fs::write(&path, serde_json::to_string_pretty(&m).unwrap_or_default()).map_err(|e| e.to_string())
}

async fn build_plan(z: &Zetlyn, dir: &Path, id: &str, plan: Value) -> Result<(), String> {
    let mut news: Vec<NewSkill> = vec![];
    let r = build_plan_checked(z, dir, id, plan, &mut news).await;
    if r.is_err() {
        // Nothing of a plan that failed stays: its new skills go.
        for n in &news {
            skills::drop_pending(&n.id);
        }
    }
    r
}

async fn build_plan_checked(z: &Zetlyn, dir: &Path, id: &str, plan: Value, news: &mut Vec<NewSkill>) -> Result<(), String> {
    // The new skills wait (code skills for your approval, model skills until the plan is checked).
    for sid in plan["new_skills"].as_array().into_iter().flatten().filter_map(Value::as_str) {
        let sdir = [sid.to_string(), skills::slug(sid), sid.replace('-', "_")].into_iter().map(|d| dir.join("skills").join(d)).find(|d| d.is_dir()).unwrap_or_else(|| dir.join("skills").join(sid));
        if sdir.join("Cargo.toml").exists() {
            tidy_project(dir, &sdir, sid)?;
            progress(id, format!("Zetlyn builds the new skill {sid} and runs its tests"));
            let pkg = dir.join("packages").join(sid);
            let _ = std::fs::remove_dir_all(&pkg);
            std::fs::create_dir_all(dir.join("packages")).map_err(|e| e.to_string())?;
            std::fs::write(sdir.join("src/zetlyn_block.rs"), blockapps::HELPER_RS).map_err(|e| e.to_string())?;
            let m = blockapps::pack(&sdir, &pkg).await.map_err(|e| format!("the new skill {sid}: {e}"))?;
            let test = blockapps::test_in(&pkg, &m).await?;
            if !test.ok {
                return Err(format!("The new skill {sid} does not pass its tests. {}", test.log.chars().rev().take(400).collect::<String>().chars().rev().collect::<String>()));
            }
            let brought = skills::from_package(&pkg, &m.kind)?;
            if brought.is_empty() {
                return Err(format!("the new skill {sid} brings no SKILL.md (skills/{sid}.md in its project)"));
            }
            let tests = std::fs::read_to_string(pkg.join("tests.json")).ok().and_then(|t| serde_json::from_str::<Vec<Value>>(&t).ok()).map(|v| v.len()).unwrap_or(0);
            let mut reaches = m.reaches.network.clone();
            if m.reaches.files {
                reaches.push("your documents in Zetlyn".into());
            }
            reaches.extend(m.reaches.paths.iter().cloned());
            for s in brought {
                if skills::get(&s.id).is_some_and(|o| o.origin != s.origin) {
                    return Err(format!("the new skill {} has the id of one there is", s.id));
                }
                skills::set_pending(s.clone());
                news.push(NewSkill { id: s.id.clone(), name: s.name.clone(), kind: "code".into(), app: m.kind.clone(), package: pkg.display().to_string(), reaches: reaches.clone(), tests, skill: Some(s) });
            }
        } else {
            let text = std::fs::read_to_string(sdir.join("SKILL.md")).map_err(|_| format!("the new skill {sid} has no SKILL.md"))?;
            let mut s = skills::parse(&text)?;
            if !["model_sort", "model_write"].contains(&s.zetlyn.runs.as_str()) {
                return Err(format!("the new skill {sid} is neither a model skill nor a block app"));
            }
            if skills::get(&s.id).is_some() {
                return Err(format!("there is a skill {} already", s.id));
            }
            s.origin = "yours".into();
            if let Some(p) = skills::contract_problem(&s) {
                return Err(format!("the new skill {}: {p}", s.id));
            }
            let tests = s.zetlyn.settings["examples"].as_array().map(|a| a.len()).unwrap_or(0);
            skills::set_pending(s.clone());
            news.push(NewSkill { id: s.id.clone(), name: s.name.clone(), kind: "model".into(), tests, skill: Some(s), ..Default::default() });
        }
    }
    let flow = flow_of(&plan)?;
    for b in flow.segments.iter().flat_map(|s| &s.blocks) {
        skills::resolve(b)?;
    }
    // Everything checked: the new model skills join the library.
    for n in news.iter().filter(|n| n.kind == "model") {
        if let Some(s) = &n.skill {
            skills::save(s.clone())?;
        }
    }
    // The mandate, paused until you start it.
    let name = plan["mandate"]["name"].as_str().unwrap_or("New mandate").trim().to_string();
    let goal = plan["mandate"]["goal"].as_str().unwrap_or("").trim().to_string();
    let limits: Vec<String> = plan["mandate"]["limits"].as_array().into_iter().flatten().filter_map(Value::as_str).map(String::from).collect();
    let goal = if limits.is_empty() { goal } else { format!("{goal} Limits: {}.", limits.join("; ")) };
    let needs = if flow.segments.iter().any(|s| s.input == "mail") { vec!["mail".to_string()] } else { vec![] };
    let m = crate::domain::MandateData { space: crate::domain::PERSONAL.into(), name, kind: "ongoing".into(), goal, needs };
    let mid = crate::domain::open_mandate(z, &m).await.map_err(|e| e.to_string())?;
    crate::domain::pause_mandate(z, &mid, true).await.map_err(|e| e.to_string())?;
    crate::domain::set_flow(z, &mid, flow).await.map_err(|e| e.to_string())?;
    let news = news.clone();
    update(id, |c| {
        c.state = "planned".into();
        c.plan = Some(plan);
        c.mandate = Some(mid);
        c.new_skills = news;
        c.progress.push("The plan is ready: look at it, try it, start it".into());
    });
    Ok(())
}

/// "Try it": the new skills are approved (you clicked, seeing what they reach), then each process
/// that runs on a schedule runs once on your data with nothing kept or sent.
pub async fn try_it(z: &Zetlyn, id: &str, effects: &std::collections::BTreeMap<String, Vec<String>>) -> Result<Vec<String>, String> {
    let c = get(id).ok_or("no such mandate in words")?;
    if !matches!(c.state.as_str(), "planned" | "trying") {
        return Err("there is no plan to try".into());
    }
    let mid = c.mandate.clone().ok_or("the plan has no mandate")?;
    for n in c.new_skills.iter().filter(|n| n.kind == "code") {
        // Approved before (an earlier "Try it"): its skills are in the library with it.
        let sha = blockapps::code_hash(Path::new(&n.package))?;
        let apps = blockapps::list(z).await.map_err(|e| e.to_string())?;
        if apps.iter().any(|a| a.kind == n.app && !a.removed && a.approved.as_ref().is_some_and(|x| x.code_sha256 == sha)) {
            for s in skills::from_package(Path::new(&n.package), &n.app)? {
                skills::save(s)?;
            }
            continue;
        }
        // What it does: reaching nothing outside, nothing outside; reaching the internet, what you
        // say on the page ("only reads" or "also sends or changes"), never assumed (review 2027-01-01).
        let named = if n.reaches.is_empty() {
            vec![]
        } else {
            effects.get(&n.app).cloned().ok_or(format!("Say what {} does on the internet ({}) before it is approved.", n.name, n.reaches.join(", ")))?
        };
        let p = blockapps::install(z, Path::new(&n.package), "builder").await.map_err(|e| e.to_string())?;
        blockapps::approve(z, &n.app, &p.code_sha256, &named).await.map_err(|e| e.to_string())?;
    }
    // The apps start; the flow is set up again with what they are now.
    for _ in 0..60 {
        let running = blockapps::status();
        if c.new_skills.iter().filter(|n| n.kind == "code").all(|n| running.get(&n.app).is_some_and(|r| r.state == "running")) {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    }
    tokio::time::sleep(std::time::Duration::from_secs(2)).await;
    if let Ok(Some(f)) = crate::domain::flow(z, &mid).await {
        flows::register(z, &mid, &f).await.map_err(|e| e.to_string())?;
    }
    let flow = crate::domain::flow(z, &mid).await.map_err(|e| e.to_string())?.ok_or("the mandate has no flow")?;
    let mut runs = vec![];
    for (_, seg) in flows::starts(&flow).into_iter().filter(|(_, s)| s.input == "tick") {
        runs.push(crate::blocks::dry_run(z, &mid, Some(&seg.id)).await.map_err(|e| e.to_string())?);
    }
    update(id, |c| {
        c.state = "trying".into();
        c.dry_runs = runs.clone();
    });
    Ok(runs)
}

/// "Start": the mandate runs. New code skills not approved yet are approved now too.
pub async fn start(z: &Zetlyn, id: &str, anyway: bool) -> Result<String, String> {
    let c = get(id).ok_or("no such mandate in words")?;
    if c.state == "planned" {
        try_it(z, id, &Default::default()).await?;
    }
    let c = get(id).ok_or("no such mandate in words")?;
    if c.state != "trying" {
        return Err("there is no plan to start".into());
    }
    let mid = c.mandate.clone().ok_or("the plan has no mandate")?;
    // A dry run that failed: started only on purpose ("Start anyway"). One still running is
    // waited for first (Start on a plan not tried yet; review 2027-01-01).
    if !anyway {
        for _ in 0..600 {
            let items = flows::items(z, json!({ "mandate": mid })).await.map_err(|e| e.to_string())?;
            if !items.iter().any(|i| c.dry_runs.contains(&i.id) && matches!(i.status.as_str(), "running" | "new")) {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_secs(1)).await;
        }
        let items = flows::items(z, json!({ "mandate": mid })).await.map_err(|e| e.to_string())?;
        if let Some(f) = items.iter().find(|i| c.dry_runs.contains(&i.id) && i.status == "failed") {
            let at = f.history.iter().rev().find(|h| h.outcome == flows::outcome::FAILED).map(|h| format!("{}: {}", h.block, h.note.chars().take(160).collect::<String>())).unwrap_or_default();
            return Err(format!("The dry run failed ({at}). Have it repaired first, or start anyway."));
        }
    }
    crate::domain::pause_mandate(z, &mid, false).await.map_err(|e| e.to_string())?;
    update(id, |c| c.state = "started".into());
    Ok(mid)
}

/// Stops a mandate in words before it started: its mandate goes, its new skills too.
pub async fn cancel(z: &Zetlyn, id: &str) -> Result<(), String> {
    let c = get(id).ok_or("no such mandate in words")?;
    if c.state == "started" {
        return Err("it runs already: pause or delete the mandate itself".into());
    }
    if c.state == "working" {
        return Err("the builder is working; wait for it".into());
    }
    if let Some(mid) = &c.mandate {
        let _ = crate::domain::delete_mandate(z, mid).await;
    }
    for n in &c.new_skills {
        skills::drop_pending(&n.id);
        if n.kind == "model" && skills::used_by(z, &n.id).await.is_empty() {
            let _ = skills::remove(&n.id, &[]);
        }
    }
    update(id, |c| c.state = "cancelled".into());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plan_becomes_named_processes_of_skill_and_built_in_steps() {
        let plan = json!({ "mandate": { "name": "Invoices" }, "processes": [
            { "name": "Mondays", "start": { "input": "tick", "at": "09:00", "weekdays_only": true }, "steps": [
                { "id": "read", "type": "keep", "settings": {} }, { "id": "match-payments", "skill": "match-payments", "settings": { "x": 1 } }] },
            { "name": "Daily check", "start": { "input": "tick" }, "steps": [{ "id": "k", "type": "keep" }] }] });
        let f = flow_of(&plan).unwrap();
        assert_eq!(f.segments.len(), 2);
        assert_eq!((f.segments[0].name.as_deref(), f.segments[0].at.as_deref(), f.segments[0].weekdays_only), (Some("Mondays"), Some("09:00"), true));
        assert_eq!(f.segments[0].blocks[1].kind, "skill");
        assert_eq!(f.segments[0].blocks[1].id, "match_payments");
        assert_eq!(f.segments[0].blocks[1].settings, json!({ "x": 1, "skill": "match-payments" }));
        assert_eq!(f.segments[1].every_minutes, Some(1440), "a schedule without a time: once a day");
        assert!(flow_of(&json!({ "processes": [{ "start": { "input": "tick" }, "steps": [{ "id": "x", "type": "teleport" }] }] })).is_err());
        let two = flow_of(&json!({ "processes": [{ "start": { "input": "tick" }, "steps": [{ "id": "read", "type": "keep" }] }, { "start": { "input": "tick" }, "steps": [{ "id": "read", "type": "keep" }] }] })).unwrap();
        assert_eq!(two.segments[1].blocks[0].id, "read_2", "the same id in another process is numbered, not refused");
        assert!(flow_of(&json!({ "processes": [] })).is_err());
        assert!(flow_of(&json!({ "processes": [{ "start": { "input": "tick" }, "steps": [{ "id": "x", "type": "run_program", "settings": { "program": "x" } }] }] })).unwrap_err().contains("runs no program"));
    }

    #[test]
    fn the_steps_after_attachments_work_on_each_pdf_in_the_same_process() {
        let plan = json!({ "processes": [
            { "name": "Invoices", "start": { "input": "mail" }, "steps": [{ "id": "pdfs", "type": "attachments" }, { "id": "sort", "skill": "sort-documents" }, { "id": "keep", "type": "keep" }] },
            { "name": "Brief", "start": { "input": "tick", "at": "08:00" }, "steps": [{ "id": "brief", "skill": "daily-brief" }] }] });
        let f = flow_of(&plan).unwrap();
        let shape: Vec<(&str, &str, Vec<&str>)> = f.segments.iter().map(|s| (s.id.as_str(), s.input.as_str(), s.blocks.iter().map(|b| b.id.as_str()).collect())).collect();
        assert_eq!(shape, vec![("p1", "mail", vec!["pdfs"]), ("p1_file", "file", vec!["sort", "keep"]), ("p2", "tick", vec!["brief"])]);
        let ps = flows::processes(&f);
        assert_eq!(ps.iter().map(|p| (p.name.as_str(), p.start, p.end)).collect::<Vec<_>>(), vec![("Invoices", 0, 2), ("Brief", 2, 3)], "the PDF part belongs to its process");
        assert_eq!(flows::next_part(&f, 0), Some(1));
        // Attachments as the last step: nothing to split off.
        let last = flow_of(&json!({ "processes": [{ "start": { "input": "mail" }, "steps": [{ "id": "pdfs", "type": "attachments" }] }] })).unwrap();
        assert_eq!(last.segments.len(), 1);
    }
}
