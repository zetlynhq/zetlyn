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
  A start is `{"input": "tick", "at": "HH:MM", "weekdays_only": bool}` or `{"input": "tick",
  "every_minutes": n}` or `{"input": "mail", "all_mail": bool}` or `{"input": "folder", "folder":
  "/full/path"}`.

## New skills, in `skills/<id>/`

- A **model skill** (the local model judges one entry at a time: sorting into labels, or writing a
  short text): `skills/<id>/SKILL.md` with `metadata: {"zetlyn": {"runs": "model_sort" or
  "model_write", "settings": {...}, "input": [...], "output": [...]}}` on one line. Settings: for
  sorting `labels`, `hints`; for writing `instructions`, `max_words`, `never`, `fallback`; both
  `show` and at least four made-up `examples` (`{"entry": {...}, "label": "..."}` or `{"entry":
  {...}, "contains": ["..."]}`). A step using it names the list it goes through: `"each": "<field>"`.
- A **code skill** (anything calculated, fetched or parsed): a Rust block app in `skills/<id>/`:
  `Cargo.toml` (kernable-sdk =0.7.0, tokio, serde, serde_json), `src/main.rs` using
  `src/zetlyn_block.rs` (copy it from `library/`), `block.json` (kind = the id with underscores,
  `reaches.network` naming every host), `tests.json` (at least two cases, made-up or public data),
  and `skills/<id>.md` declaring `runs` = the kind and typed fields (`text`, `number`, `money`,
  `date`, `bool`, `list`, `record`, `any`; `"needed": true` for what it must have). Build and test:
  `cargo build --release` and `cargo run --release -- --test`.

## Rules

- Only files in this folder. No one's private data: made-up examples, public pages.
- Each step's inputs come from the start or an earlier step of the same process (names match).
- No step sends, pays, signs or deletes by itself; before a step that sends stands an `ask_you`.
- Reuse before building; one ability per new skill, small.
- End each turn with one sentence for the person.
"#;

/// The library the builder reads: the skills there are (texts only) and the built-in steps.
fn write_library(dir: &Path) -> Result<Vec<String>, String> {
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
    Ok(files)
}

fn folder(internal: &Path, id: &str) -> PathBuf {
    internal.join("compose").join(id)
}

/// Prepares a mandate in words: what goes to the builder, shown; nothing sent.
pub fn prepare(internal: &Path, wish: &str) -> Result<Composition, String> {
    let wish = wish.trim().to_string();
    if wish.chars().count() < 10 || wish.len() > 4000 {
        return Err("Say in a sentence or two what should be taken care of".into());
    }
    let id = format!("c{}", crate::clock::system_now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0));
    let dir = folder(internal, &id);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let files = write_library(&dir)?;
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
    update(id, |c| c.turns.push(Turn { from: "builder".into(), text: said.clone(), at: now() }));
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
            let sid = s["id"].as_str().map(skills::slug).filter(|x| !x.is_empty()).unwrap_or_else(|| format!("s{}", blocks.len() + 1)).replace('-', "_");
            if !seen.insert(sid.clone()) {
                return Err(format!("two steps are called {sid}"));
            }
            let mut settings = if s["settings"].is_object() { s["settings"].clone() } else { json!({}) };
            let kind = match (s["skill"].as_str(), s["type"].as_str()) {
                (Some(sk), _) => {
                    settings["skill"] = json!(sk);
                    "skill".to_string()
                }
                (None, Some(t)) => {
                    if flows::block_type(t).filter(|b| b.origin == "built-in").is_none() {
                        return Err(format!("step {sid}: {t} is not a step built into Zetlyn"));
                    }
                    t.to_string()
                }
                _ => return Err(format!("step {sid} names neither a skill nor a built-in step")),
            };
            blocks.push(json!({ "id": sid, "type": kind, "settings": settings }));
        }
        let mut seg = json!({ "id": format!("p{}", i + 1), "input": input, "name": p["name"].as_str().unwrap_or("Main"), "blocks": blocks });
        for k in ["at", "weekdays_only", "every_minutes", "all_mail", "folder"] {
            if !st[k].is_null() {
                seg[k] = st[k].clone();
            }
        }
        if input == "tick" && st["at"].is_null() && st["every_minutes"].is_null() {
            seg["every_minutes"] = json!(1440);
        }
        segments.push(seg);
    }
    serde_json::from_value(json!({ "segments": segments })).map_err(|e| format!("the plan's processes: {e}"))
}

async fn build_plan(z: &Zetlyn, dir: &Path, id: &str, plan: Value) -> Result<(), String> {
    // The new skills: model skills join the library; code skills are packed and tested, and wait
    // for your approval.
    let mut news = vec![];
    for sid in plan["new_skills"].as_array().into_iter().flatten().filter_map(Value::as_str) {
        let sdir = dir.join("skills").join(sid);
        if sdir.join("Cargo.toml").exists() {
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
            let tests = s.zetlyn.settings["examples"].as_array().map(|a| a.len()).unwrap_or(0);
            let s = skills::save(s)?;
            news.push(NewSkill { id: s.id.clone(), name: s.name.clone(), kind: "model".into(), tests, ..Default::default() });
        }
    }
    let flow = flow_of(&plan)?;
    for b in flow.segments.iter().flat_map(|s| &s.blocks) {
        skills::resolve(b)?;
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
pub async fn try_it(z: &Zetlyn, id: &str) -> Result<Vec<String>, String> {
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
        let p = blockapps::install(z, Path::new(&n.package), "builder").await.map_err(|e| e.to_string())?;
        blockapps::approve(z, &n.app, &p.code_sha256, &["reads".to_string()]).await.map_err(|e| e.to_string())?;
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
pub async fn start(z: &Zetlyn, id: &str) -> Result<String, String> {
    let c = get(id).ok_or("no such mandate in words")?;
    if c.state == "planned" {
        try_it(z, id).await?;
    }
    let c = get(id).ok_or("no such mandate in words")?;
    if c.state != "trying" {
        return Err("there is no plan to start".into());
    }
    let mid = c.mandate.clone().ok_or("the plan has no mandate")?;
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
        assert!(flow_of(&json!({ "processes": [] })).is_err());
    }
}
