//! Zetlyn's domain on kernable: spaces, mandates and documents (first cut). Knowledge, history and every
//! change are events; the event log versions them.

use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
};

use kernable::{App, Kernable, NewEvent, Options, Outcome, Query, Rejected, Submit, domain};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{flows::Flow, kernel::Kernel, reader::DocumentRead, workspace::Workspace};

/// Zetlyn's five domains, along its layers (decided 2026-12-21). An event of another domain is
/// named `<domain>.<Type>` where a listener reads it.
/// Execution: mandates, their runs (items), results, documents, knowledge, problems, conversations.
pub const WORK: &str = "work";
/// You and your world: areas, statements about you, people, projects, promises, views.
pub const WORLD: &str = "world";
/// What reaches you and when: attention spent, presence.
pub const ATTENTION: &str = "attention";
/// What Zetlyn reads from and runs: connections, tools, programs, MCP servers, block apps, setup.
pub const TOOLS: &str = "tools";
/// Representation: your agent, its contacts and exchanges, portraits and their messages.
pub const AGENT: &str = "agent";

#[derive(Clone, Default, Serialize, Deserialize)]
struct Space {
    created: bool,
    name: String,
}

#[derive(Clone, Default, Serialize, Deserialize)]
struct Mandate {
    opened: bool,
    space: String,
    name: String,
    paused: bool,
    deleted: bool,
}

/// You changed a mandate's name, goal or kind.
#[derive(Clone, Serialize, Deserialize)]
pub struct MandateChanged {
    pub name: String,
    pub goal: String,
    pub kind: String,
}

/// How long the mandate's finished runs stay in the list (days; 0: always). Results, documents
/// and the signed log are not touched.
#[derive(Clone, Serialize, Deserialize)]
pub struct KeepRunsSet {
    pub days: u32,
}

/// Finished runs stay 30 days unless the mandate says otherwise.
pub const KEEP_RUNS_DAYS: u32 = 30;

/// A mandate was paused, resumed or deleted, with when (unix seconds).
#[derive(Clone, Serialize, Deserialize)]
pub struct MandateStateChanged {
    pub at: i64,
}

/// A document: a file in the data store under `key`, its SHA-256 the aggregate's id.
#[derive(Clone, Default, Serialize, Deserialize)]
struct Document {
    added: bool,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct DocumentData {
    pub space: String,
    pub mandate: String,
    pub name: String,
    /// The file's key in the data store (domain `zetlyn`).
    pub key: String,
    pub sha256: String,
    pub size: u64,
    pub content_type: String,
    pub source: Source,
}

/// Where a document came from.
#[derive(Clone, Serialize, Deserialize)]
pub struct Source {
    /// `mail` for now.
    pub kind: String,
    pub account: String,
    pub mailbox: String,
    /// Mail's id of the message.
    pub message: i64,
    pub sender: String,
    pub sender_name: String,
    pub subject: String,
    /// Unix seconds.
    pub received: i64,
}

#[derive(Clone, Serialize, Deserialize)]
struct SpaceData {
    name: String,
    /// `personal`, `family`, `company`, `goal` or `other`.
    #[serde(default = "personal")]
    kind: String,
    /// For a goal: what it is, and by when (`YYYY-MM-DD`).
    #[serde(default)]
    goal: String,
    #[serde(default)]
    until: String,
}

fn check_area(a: &SpaceData) -> Result<(), Rejected> {
    if a.name.trim().is_empty() || a.name.len() > 80 {
        return Err(Rejected::new("an area needs a name (up to 80 characters)"));
    }
    if !AREA_KINDS.contains(&a.kind.as_str()) {
        return Err(Rejected::new("kind: personal, family, company, goal or other"));
    }
    if !a.until.is_empty() && !(a.until.len() == 10 && a.until.chars().enumerate().all(|(i, c)| if i == 4 || i == 7 { c == '-' } else { c.is_ascii_digit() })) {
        return Err(Rejected::new("until: a date like 2027-03-31"));
    }
    Ok(())
}

fn personal() -> String {
    "personal".into()
}

/// The kinds of areas of life.
pub const AREA_KINDS: [&str; 5] = ["personal", "family", "company", "goal", "other"];

/// The personal area: the space Zetlyn starts with (its id stays `default`).
pub const PERSONAL: &str = "default";

#[derive(Clone, Serialize, Deserialize)]
pub struct MandateData {
    pub space: String,
    pub name: String,
    pub kind: String,
    pub goal: String,
    /// What the mandate needs from outside, e.g. `mail`.
    #[serde(default)]
    pub needs: Vec<String>,
}

/// The model a space works with, set once the setup's test passed.
#[derive(Clone, Serialize, Deserialize)]
pub struct ModelSet {
    /// `builtin` (run inside Zetlyn) or `ollama`.
    pub provider: String,
    pub host: String,
    pub model: String,
    /// Where the space's data may go: `local-only` (built in, Ollama) or `leaves-this-computer` (a cloud
    /// model, set only with consent).
    pub data_rule: String,
    pub tokens_per_second: f64,
    /// Unix seconds.
    pub tested_at: i64,
}

/// What the dashboard shows, kept by the read model `overview`.
#[derive(Clone, Default, Serialize)]
struct Overview {
    spaces: BTreeMap<String, SpaceRow>,
    mandates: BTreeMap<String, MandateRow>,
}

#[derive(Clone, Serialize)]
struct SpaceRow {
    name: String,
    kind: String,
    goal: String,
    until: String,
    model: Option<ModelSet>,
    /// When the model was last set (milliseconds).
    model_at: i64,
    /// Text normalization before the model (see `normalize`).
    normalize: bool,
    /// The morning briefing: when, and whether a notification tells you.
    briefing: Value,
}

#[derive(Clone, Serialize)]
struct MandateRow {
    space: String,
    name: String,
    kind: String,
    goal: String,
    needs: Vec<String>,
    documents: usize,
    flow: Option<Flow>,
    paused: bool,
    keep_runs_days: u32,
    /// When its flow was last set (milliseconds): five answers under an older flow are no
    /// experience under this one (PRODUCT.md "Ready for more").
    flow_at: i64,
    /// Steps you let do alone (block id → your choice), from "Ready for more".
    alone: std::collections::BTreeMap<String, StepAlone>,
    /// How much it does on its own, per kind of action, where you set it (MILESTONE M2 2.1).
    levels: std::collections::BTreeMap<String, u8>,
}

/// Your level for one kind of action of a mandate (MILESTONE M2 2.1).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LevelSet {
    pub kind: String,
    pub level: u8,
}

/// Your answer to "Ready for more" for one step: `take` (do it alone, then tell me) or empty (keep
/// asking; counting starts again after `at`), with the conditions it was given under.
#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct StepAlone {
    pub block: String,
    pub answer: String,
    /// The flow's and the model's moments when you answered (milliseconds); either newer: asks again.
    pub flow_at: i64,
    pub model: String,
    pub at: i64,
}

/// A mandate's flow was set or changed.
#[derive(Clone, Serialize, Deserialize)]
pub struct FlowSet {
    pub flow: Flow,
}

#[derive(Clone)]
pub struct Zetlyn {
    pub kernable: Kernable,
}

impl Zetlyn {
    /// Submits a command. "Committed, but not every listener has caught up" (the blocks may be
    /// busy, e.g. while the model reads) is committed: the read models follow shortly.
    pub async fn submit(&self, cmd: Submit) -> Result<Outcome, kernable::Error> {
        match self.kernable.submit(cmd).await {
            Err(kernable::Error::NotSettled(events)) => Ok(Outcome::Committed(events)),
            other => other,
        }
    }
}

pub async fn connect(_ws: &Workspace, kernel: &Kernel) -> Result<Zetlyn, kernable::BoxError> {
    let d = domain(WORK);
    let world = domain(WORLD);
    let attention = domain(ATTENTION);
    let tools = domain(TOOLS);
    let agent = domain(AGENT);

    let space = world.aggregate("space", Space::default());
    space.apply("SpaceCreated", |s, data: SpaceData, _evt, _ctx| {
        s.created = true;
        s.name = data.name;
    });
    // Each start of Zetlyn is on record; its position tells when the read models have caught up.
    space.apply("ZetlynStarted", |_s, _e: Value, _evt, _ctx| {});
    space.apply("NormalizeSet", |_s, _e: Value, _evt, _ctx| {});
    space.apply("BriefingSet", |_s, _e: Value, _evt, _ctx| {});
    space.command("SetBriefing", |_s, e: Value, _cmd, _ctx| {
        let t = e["time"].as_str().unwrap_or("");
        let ok = t.is_empty() || (t.len() == 5 && &t[2..3] == ":" && t[..2].parse::<u8>().is_ok_and(|h| h < 24) && t[3..].parse::<u8>().is_ok_and(|m| m < 60));
        if !ok || !e["notify"].is_boolean() {
            return Err(Rejected::new("time like 07:30 (empty: off), notify true or false"));
        }
        Ok(vec![NewEvent::new("BriefingSet", e)])
    });
    space.command("SetNormalize", |_s, e: Value, _cmd, _ctx| {
        if !e["on"].is_boolean() {
            return Err(Rejected::new("on: true or false"));
        }
        Ok(vec![NewEvent::new("NormalizeSet", e)])
    });
    space.command("NoteStart", |_s, e: Value, _cmd, _ctx| Ok(vec![NewEvent::new("ZetlynStarted", e)]));
    space.apply("AreaChanged", |s, data: SpaceData, _evt, _ctx| s.name = data.name);
    space.command("ChangeArea", |s, data: SpaceData, _cmd, _ctx| {
        if !s.created {
            return Err(Rejected::new("no such area"));
        }
        check_area(&data)?;
        Ok(vec![NewEvent::new("AreaChanged", data)])
    });
    space.command("CreateSpace", |s, data: SpaceData, _cmd, _ctx| {
        if s.created {
            return Err(Rejected::new("space exists").code("exists"));
        }
        check_area(&data)?;
        if data.name.trim().is_empty() {
            return Err(Rejected::new("a space needs a name"));
        }
        Ok(vec![NewEvent::new("SpaceCreated", data)])
    });
    space.apply("ModelSet", |_s, _data: ModelSet, _evt, _ctx| {});
    space.command("SetModel", |s, data: ModelSet, _cmd, _ctx| {
        if !s.created {
            return Err(Rejected::new("no such space"));
        }
        // Local models keep everything here; a cloud model is set only with the person's consent,
        // recorded as its data rule (2026-12-22).
        let local = matches!(data.provider.as_str(), "builtin" | "ollama") && data.data_rule == "local-only";
        let cloud = matches!(data.provider.as_str(), "openai" | "anthropic" | "mistral") && data.data_rule == "leaves-this-computer";
        if !local && !cloud {
            return Err(Rejected::new("a model is built in, through Ollama, or in the cloud with consent"));
        }
        if data.model.trim().is_empty() {
            return Err(Rejected::new("which model?"));
        }
        Ok(vec![NewEvent::new("ModelSet", data)])
    });

    let mandate = d.aggregate("mandate", Mandate::default());
    mandate.apply("MandateOpened", |m, data: MandateData, _evt, _ctx| {
        m.opened = true;
        m.space = data.space;
        m.name = data.name;
    });
    mandate.apply("MandateChanged", |m, e: MandateChanged, _evt, _ctx| m.name = e.name);
    mandate.apply("MandatePaused", |m, _e: MandateStateChanged, _evt, _ctx| m.paused = true);
    mandate.apply("MandateResumed", |m, _e: MandateStateChanged, _evt, _ctx| m.paused = false);
    mandate.apply("MandateDeleted", |m, _e: MandateStateChanged, _evt, _ctx| m.deleted = true);
    let live = |m: &Mandate| -> Result<(), Rejected> {
        if !m.opened || m.deleted {
            return Err(Rejected::new("no such task"));
        }
        Ok(())
    };
    mandate.command("ChangeMandate", move |m, e: MandateChanged, _cmd, _ctx| {
        live(m)?;
        if !matches!(e.kind.as_str(), "one-off" | "ongoing") {
            return Err(Rejected::new("kind is one-off or ongoing"));
        }
        if e.name.trim().is_empty() || e.goal.trim().is_empty() {
            return Err(Rejected::new("a task needs a name and a goal"));
        }
        Ok(vec![NewEvent::new("MandateChanged", e)])
    });
    mandate.apply("KeepRunsSet", |_m, _e: KeepRunsSet, _evt, _ctx| {});
    mandate.command("SetKeepRuns", move |m, e: KeepRunsSet, _cmd, _ctx| {
        live(m)?;
        if e.days > 3650 {
            return Err(Rejected::new("at most 3650 days (0: always)"));
        }
        Ok(vec![NewEvent::new("KeepRunsSet", e)])
    });
    mandate.apply("LevelSet", |_m, _e: LevelSet, _evt, _ctx| {});
    mandate.command("SetLevel", move |m, e: LevelSet, _cmd, _ctx| {
        live(m)?;
        if !crate::autonomy::allowed(&e.kind, e.level) {
            return Err(Rejected::new("not a level this kind of action may have (sending, paying, signing and deleting never go past \"after your OK\")"));
        }
        Ok(vec![NewEvent::new("LevelSet", e)])
    });
    mandate.apply("StepAloneSet", |_m, _e: StepAlone, _evt, _ctx| {});
    mandate.command("SetStepAlone", move |m, e: StepAlone, _cmd, _ctx| {
        live(m)?;
        if !matches!(e.answer.as_str(), "take" | "") || e.block.is_empty() {
            return Err(Rejected::new("a step and take (or empty to keep asking)"));
        }
        Ok(vec![NewEvent::new("StepAloneSet", e)])
    });
    mandate.apply("MandateAreaSet", |_m, _e: Value, _evt, _ctx| {});
    mandate.command("SetMandateArea", move |m, e: Value, _cmd, _ctx| {
        live(m)?;
        if e["space"].as_str().is_none_or(|s| s.is_empty()) {
            return Err(Rejected::new("which area?"));
        }
        Ok(vec![NewEvent::new("MandateAreaSet", e)])
    });
    mandate.command("PauseMandate", move |m, e: MandateStateChanged, _cmd, _ctx| {
        live(m)?;
        if m.paused {
            return Ok(vec![]);
        }
        Ok(vec![NewEvent::new("MandatePaused", e)])
    });
    mandate.command("ResumeMandate", move |m, e: MandateStateChanged, _cmd, _ctx| {
        live(m)?;
        if !m.paused {
            return Ok(vec![]);
        }
        Ok(vec![NewEvent::new("MandateResumed", e)])
    });
    mandate.command("DeleteMandate", move |m, e: MandateStateChanged, _cmd, _ctx| {
        live(m)?;
        Ok(vec![NewEvent::new("MandateDeleted", e)])
    });
    mandate.command("OpenMandate", |m, data: MandateData, _cmd, _ctx| {
        if m.opened {
            return Err(Rejected::new("task exists").code("exists"));
        }
        if !matches!(data.kind.as_str(), "one-off" | "ongoing") {
            return Err(Rejected::new("kind is one-off or ongoing"));
        }
        if data.name.trim().is_empty() || data.goal.trim().is_empty() {
            return Err(Rejected::new("a task needs a name and a goal"));
        }
        Ok(vec![NewEvent::new("MandateOpened", data)])
    });
    mandate.apply("FlowSet", |_m, _f: FlowSet, _evt, _ctx| {});
    mandate.command("SetFlow", |m, f: FlowSet, _cmd, _ctx| {
        if !m.opened {
            return Err(Rejected::new("no such task"));
        }
        for seg in &f.flow.segments {
            for b in &seg.blocks {
                // A block app not approved yet is allowed: the flow waits for it (nothing enters).
                let plain = !b.kind.is_empty() && b.kind.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
                if crate::flows::block_type(&b.kind).is_none() && !plain {
                    return Err(Rejected::new(format!("unknown block type {}", b.kind)));
                }
            }
        }
        Ok(vec![NewEvent::new("FlowSet", f)])
    });

    let document = d.aggregate("document", Document::default());
    document.apply("DocumentAdded", |doc, _data: DocumentData, _evt, _ctx| {
        doc.added = true;
    });
    document.command("AddDocument", |doc, data: DocumentData, cmd, _ctx| {
        if doc.added {
            return Err(Rejected::new("document exists").code("exists"));
        }
        if cmd.aggregate_id != data.sha256 {
            return Err(Rejected::new("a document's id is its SHA-256"));
        }
        Ok(vec![NewEvent::new("DocumentAdded", data)])
    });
    // Reading again replaces the earlier reading; the log keeps both.
    document.apply("DocumentRead", |_doc, _data: DocumentRead, _evt, _ctx| {});
    document.command("ReadDocument", |doc, data: DocumentRead, _cmd, _ctx| {
        if !doc.added {
            return Err(Rejected::new("no such document"));
        }
        Ok(vec![NewEvent::new("DocumentRead", data)])
    });

    let state = Arc::new(Mutex::new(Overview::default()));
    let overview = d.read_model("overview");
    let st = Arc::clone(&state);
    overview.on("world.AreaChanged", move |data: SpaceData, evt, _ctx| {
        if let Some(s) = st.lock().unwrap().spaces.get_mut(&evt.aggregate_id) {
            s.name = data.name;
            s.kind = data.kind;
            s.goal = data.goal;
            s.until = data.until;
        }
        async { Ok(()) }
    });
    let st = Arc::clone(&state);
    overview.on("MandateAreaSet", move |e: Value, evt, _ctx| {
        if let (Some(m), Some(a)) = (st.lock().unwrap().mandates.get_mut(&evt.aggregate_id), e["space"].as_str()) {
            m.space = a.into();
        }
        async { Ok(()) }
    });
    let st = Arc::clone(&state);
    overview.on("world.SpaceCreated", move |data: SpaceData, evt, _ctx| {
        st.lock().unwrap().spaces.insert(evt.aggregate_id.clone(), SpaceRow { name: data.name, kind: data.kind, goal: data.goal, until: data.until, model: None, model_at: 0, normalize: false, briefing: Value::Null });
        async { Ok(()) }
    });
    let st = Arc::clone(&state);
    overview.on("world.ModelSet", move |data: ModelSet, evt, _ctx| {
        if let Some(s) = st.lock().unwrap().spaces.get_mut(&evt.aggregate_id) {
            s.model = Some(data);
            s.model_at = evt.created_at.0;
        }
        async { Ok(()) }
    });
    let st = Arc::clone(&state);
    overview.on("MandateOpened", move |data: MandateData, evt, _ctx| {
        st.lock().unwrap().mandates.insert(
            evt.aggregate_id.clone(),
            MandateRow { space: data.space, name: data.name, kind: data.kind, goal: data.goal, needs: data.needs, documents: 0, flow: None, paused: false, keep_runs_days: KEEP_RUNS_DAYS, flow_at: 0, alone: Default::default(), levels: Default::default() },
        );
        async { Ok(()) }
    });
    let st = Arc::clone(&state);
    overview.on("MandateChanged", move |e: MandateChanged, evt, _ctx| {
        if let Some(m) = st.lock().unwrap().mandates.get_mut(&evt.aggregate_id) {
            m.name = e.name;
            m.goal = e.goal;
            m.kind = e.kind;
        }
        async { Ok(()) }
    });
    for (event, paused) in [("MandatePaused", true), ("MandateResumed", false)] {
        let st = Arc::clone(&state);
        overview.on(event, move |_e: MandateStateChanged, evt, _ctx| {
            if let Some(m) = st.lock().unwrap().mandates.get_mut(&evt.aggregate_id) {
                m.paused = paused;
            }
            async { Ok(()) }
        });
    }
    let st = Arc::clone(&state);
    overview.on("world.BriefingSet", move |e: Value, evt, _ctx| {
        if let Some(s) = st.lock().unwrap().spaces.get_mut(&evt.aggregate_id) {
            s.briefing = e;
        }
        async { Ok(()) }
    });
    let st = Arc::clone(&state);
    overview.on("world.NormalizeSet", move |e: Value, evt, _ctx| {
        if let Some(s) = st.lock().unwrap().spaces.get_mut(&evt.aggregate_id) {
            s.normalize = e["on"].as_bool().unwrap_or(false);
        }
        async { Ok(()) }
    });
    // Seen, so a query can wait for the start's position (nothing to keep).
    overview.on("world.ZetlynStarted", |_e: Value, _evt, _ctx| async { Ok(()) });
    let st = Arc::clone(&state);
    overview.on("KeepRunsSet", move |e: KeepRunsSet, evt, _ctx| {
        if let Some(m) = st.lock().unwrap().mandates.get_mut(&evt.aggregate_id) {
            m.keep_runs_days = e.days;
        }
        async { Ok(()) }
    });
    let st = Arc::clone(&state);
    overview.on("LevelSet", move |e: LevelSet, evt, _ctx| {
        if let Some(m) = st.lock().unwrap().mandates.get_mut(&evt.aggregate_id) {
            m.levels.insert(e.kind.clone(), e.level);
        }
        async { Ok(()) }
    });
    let st = Arc::clone(&state);
    overview.on("StepAloneSet", move |e: StepAlone, evt, _ctx| {
        if let Some(m) = st.lock().unwrap().mandates.get_mut(&evt.aggregate_id) {
            m.alone.insert(e.block.clone(), e);
        }
        async { Ok(()) }
    });
    let st = Arc::clone(&state);
    overview.on("MandateDeleted", move |_e: MandateStateChanged, evt, _ctx| {
        st.lock().unwrap().mandates.remove(&evt.aggregate_id);
        async { Ok(()) }
    });
    let st = Arc::clone(&state);
    overview.on("FlowSet", move |f: FlowSet, evt, _ctx| {
        if let Some(m) = st.lock().unwrap().mandates.get_mut(&evt.aggregate_id) {
            m.flow = Some(f.flow);
            m.flow_at = evt.created_at.0;
        }
        async { Ok(()) }
    });
    let st = Arc::clone(&state);
    overview.on("DocumentAdded", move |data: DocumentData, _evt, _ctx| {
        if let Some(m) = st.lock().unwrap().mandates.get_mut(&data.mandate) {
            m.documents += 1;
        }
        async { Ok(()) }
    });
    let st = Arc::clone(&state);
    overview.query("Overview", move |_q: Value, _qry, _ctx| {
        let v = serde_json::to_value(&*st.lock().unwrap());
        async move { Ok(v?) }
    });

    // The documents, newest first by when they arrived.
    let docs: Arc<Mutex<Vec<DocumentRow>>> = Arc::default();
    let documents = d.read_model("documents");
    let dd = Arc::clone(&docs);
    documents.on("DocumentAdded", move |data: DocumentData, _evt, _ctx| {
        let mut v = dd.lock().unwrap();
        let at = v.partition_point(|x| x.data.source.received > data.source.received);
        v.insert(at, DocumentRow { data, read: None });
        async { Ok(()) }
    });
    let dd = Arc::clone(&docs);
    documents.on("DocumentRead", move |data: DocumentRead, evt, _ctx| {
        if let Some(row) = dd.lock().unwrap().iter_mut().find(|x| x.data.sha256 == evt.aggregate_id) {
            row.read = Some(data);
        }
        async { Ok(()) }
    });
    let dd = Arc::clone(&docs);
    documents.on("MandateDeleted", move |_e: MandateStateChanged, evt, _ctx| {
        dd.lock().unwrap().retain(|x| x.data.mandate != evt.aggregate_id);
        async { Ok(()) }
    });
    let dd = Arc::clone(&docs);
    documents.query("Documents", move |q: DocumentsQuery, _qry, _ctx| {
        let v: Vec<DocumentRow> = dd
            .lock()
            .unwrap()
            .iter()
            .filter(|x| q.mandate.as_ref().is_none_or(|m| &x.data.mandate == m))
            .cloned()
            .collect();
        async move { Ok(crate::domain::pack(serde_json::to_value(v)?)) }
    });

    crate::flows::register_domain(&d);
    crate::blocks::register(&d);
    crate::conversations::register(&d);
    crate::results::register(&d);
    crate::problems::register(&d);
    crate::you::register(&world);
    crate::world::register(&world);
    crate::attention::register(&attention);
    crate::situation::register(&attention);
    crate::connections::register(&tools);
    crate::blockapps::register(&tools);
    crate::mcp::register(&tools);
    crate::programs::register(&tools);
    crate::access::register(&tools);
    crate::onboarding::register(&tools);
    crate::a2a::register(&agent);
    crate::portrait::register(&agent);

    // With its domains, commands are sealed: their personal fields go to the vault, not the log.
    let all = [&d, &world, &attention, &tools, &agent];
    let connect = |key: std::path::PathBuf| -> Result<Kernable, kernable::BoxError> {
        let mut k = Kernable::new(Options::new(key).url(kernel.url.clone()))?;
        for x in all {
            k = k.with_domain(x);
        }
        Ok(k)
    };
    // One connection per card (see `CARDS`), each signing with its own narrow key.
    let mut cards = std::collections::HashMap::new();
    for name in CARDS {
        let path = crate::keys::card(&kernel.keys, &kernel.seed, name, &grants(name))?;
        cards.insert(name.to_string(), Zetlyn { kernable: connect(path)? });
    }
    // The blocks need their connection as soon as the reactors run.
    let _ = crate::blocks::ZETLYN.set(cards[WORK].clone());
    let _ = CARD.set(cards.clone());
    // Each domain runs as an app of its own, under its card: its reactors and read models can
    // write only what their card allows.
    let mut apps = Vec::new();
    for x in all {
        let app = cards[x.name()].kernable.app(App::new().service(&format!("zetlyn-{}", x.name())).domain(x))?;
        tokio::spawn({
            let app = app.clone();
            let name = x.name().to_string();
            async move {
                if let Err(e) = app.run().await {
                    eprintln!("zetlyn app {name} stopped: {e}");
                }
            }
        });
        apps.push(app);
    }
    for app in &apps {
        app.ready().await;
    }
    // What you do in Zetlyn's window: the full key (you may do everything).
    Ok(Zetlyn { kernable: connect(kernel.app_key())? })
}

/// Zetlyn's narrow keys ("cards", decided 2026-12-21, K2): one for each domain's background work
/// (its reactors, read models and processes), and one for each place where text from outside
/// comes in: other agents (`a2a`), messages left at a portrait (`portrait`), mail, files and
/// calendar links (`intake`). What you do in Zetlyn's window keeps the full key. All are
/// derived from the instance key; their rights are written here, not set anywhere.
pub const CARDS: [&str; 8] = [WORK, WORLD, ATTENTION, TOOLS, AGENT, "a2a", "portrait", "intake"];

static CARD: std::sync::OnceLock<std::collections::HashMap<String, Zetlyn>> = std::sync::OnceLock::new();

/// The connection with the card `name` (one of `CARDS`).
pub fn card(name: &str) -> Zetlyn {
    CARD.get().and_then(|c| c.get(name)).cloned().expect("the cards are made when Zetlyn connects")
}

/// What each card may do. Reading is wide (answers need context); writing is narrow.
pub fn grants(name: &str) -> Vec<String> {
    let v = |l: &[&str]| l.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    match name {
        // A domain's background work: everything in its own domain, reading everywhere.
        WORK | WORLD | ATTENTION | TOOLS | AGENT => {
            let mut g = vec![
                format!("submit={name}.*"),
                format!("run={name}.*"),
                format!("answer={name}.*"),
                format!("vault_erase={name}.*"),
                format!("manage=zetlyn-{name}"),
                "listen=*".into(),
                "query=*".into(),
                "vault_read=*".into(),
                "data_read=work.*".into(),
            ];
            if name == WORK {
                // Steps record what they read (a mail's text, a feed, the calendar for a briefing),
                // and the briefing's notification as an interruption on the Attention page (it was
                // refused: "key may not submit attention.RecordAttention", found 2026-12-25).
                // Open matters from mail (MILESTONE M1 1.1b, 2026-12-28): the "matters" step keeps what a
                // mail brings in Your world and closes what it proves done, with these commands only;
                // "My contracts" (M2 2.6) fills in a contract's terms and links it to its mandate.
                g.extend(v(&["process=work.*", "data_write=work.*", "submit=tools.RecordAccess,attention.RecordAttention,world.LearnThing,world.ConfirmThing,world.SetMatter,world.AddEvidence,world.SetThingState,world.CorrectThing,world.LinkThing"]));
            }
            g
        }
        // Other people's agents: only conversations with agents; reads your world to answer.
        // Free times: the calendars of your connections, and the record of reading them. Gift ideas:
        // which model is set up (the overview, which counts waiting items too).
        "a2a" => v(&["submit=agent.*,tools.RecordAccess", "query=agent.*,world.*,attention.*,tools.Connections,work.Overview,work.Items", "vault_read=agent.*,world.*"]),
        // Messages left at a portrait: only taken in, nothing else.
        "portrait" => v(&["submit=agent.ReceivePortraitMessage", "query=agent.*"]),
        // Mail, files, calendar links: new runs and what was read, nothing about agents or you.
        "intake" => v(&["submit=work.*,tools.RecordCheck,tools.RecordAccess", "query=*", "vault_read=work.*,tools.*", "data_read=work.*", "data_write=work.*"]),
        _ => Vec::new(),
    }
}

/// On the first start: the space "Default". Mandates come from what you ask for.
/// At each start: the default space (once), and the start on record. Gives the start's position
/// in the log: read models that reached it know everything from before (see `caught_up`).
pub async fn first_start(z: &Zetlyn) -> Result<u64, kernable::BoxError> {
    let space = Submit::new(WORLD, "space", PERSONAL, "CreateSpace").data(json!({ "name": "Personal", "kind": "personal" }));
    z.submit(space).await?;
    let e = json!({ "at": now(), "version": crate::VERSION });
    match z.submit(Submit::new(WORLD, "space", "default", "NoteStart").data(e)).await? {
        Outcome::Committed(events) => Ok(events.iter().map(|e| e.position).max().unwrap_or(0)),
        Outcome::Rejected(r) => Err(r.message.into()),
    }
}

/// Creates an area of life; its id comes from its name. The id.
pub async fn create_area(z: &Zetlyn, name: &str, kind: &str, goal: &str, until: &str) -> Result<String, kernable::BoxError> {
    let base: String = name.to_lowercase().chars().map(|c| if c.is_alphanumeric() { c } else { '-' }).collect::<String>().split('-').filter(|p| !p.is_empty()).collect::<Vec<_>>().join("-");
    let base = if base.is_empty() || base == PERSONAL { "area".to_string() } else { base.chars().take(40).collect() };
    for n in 1..100 {
        let id = if n == 1 { base.clone() } else { format!("{base}-{n}") };
        let data = json!({ "name": name.trim(), "kind": kind, "goal": goal.trim(), "until": until.trim() });
        match z.submit(Submit::new(WORLD, "space", &id, "CreateSpace").data(data)).await? {
            Outcome::Committed(_) => return Ok(id),
            Outcome::Rejected(r) if r.code == "exists" => continue,
            Outcome::Rejected(r) => return Err(r.message.into()),
        }
    }
    Err("too many areas with this name".into())
}

pub async fn change_area(z: &Zetlyn, id: &str, name: &str, kind: &str, goal: &str, until: &str) -> Result<(), kernable::BoxError> {
    let data = json!({ "name": name.trim(), "kind": kind, "goal": goal.trim(), "until": until.trim() });
    match z.submit(Submit::new(WORLD, "space", id, "ChangeArea").data(data)).await? {
        Outcome::Committed(_) => Ok(()),
        Outcome::Rejected(r) => Err(r.message.into()),
    }
}

/// Moves a task into another area (its mail and its knowledge go with it).
pub async fn set_mandate_area(z: &Zetlyn, mandate: &str, area: &str) -> Result<(), kernable::BoxError> {
    let o = overview(z).await?;
    if o["spaces"][area].is_null() {
        return Err("no such area".into());
    }
    mandate_command(z, mandate, "SetMandateArea", json!({ "space": area })).await
}

pub async fn set_normalize(z: &Zetlyn, on: bool) -> Result<(), kernable::BoxError> {
    match z.submit(Submit::new(WORLD, "space", "default", "SetNormalize").data(json!({ "on": on }))).await? {
        Outcome::Committed(_) => Ok(()),
        Outcome::Rejected(r) => Err(r.message.into()),
    }
}

/// The model for text normalization, if it is on and on this computer.
pub async fn normalizer(z: &Zetlyn) -> Option<&'static str> {
    let o = overview(z).await.ok()?;
    if o["spaces"]["default"]["normalize"].as_bool() != Some(true) {
        return None;
    }
    crate::llm::present(crate::normalize::MODEL).then_some(crate::normalize::MODEL)
}

/// Answers of read models above this size travel compressed: a query's answer and a listener's
/// message are limited to 4 MB on their way through the kernel (gRPC's default; kernable raises it
/// for files only). Found by the scale test (2026-12-21): Your world broke at about 5,500 things.
const PACK_ABOVE: usize = 512 * 1024;

/// A read model's answer, compressed (gzip, base64url) when it is large.
pub fn pack(v: Value) -> Value {
    let s = serde_json::to_vec(&v).unwrap_or_default();
    if s.len() <= PACK_ABOVE {
        return v;
    }
    use std::io::Write;
    let mut e = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    if e.write_all(&s).is_err() {
        return v;
    }
    match e.finish() {
        Ok(z) => json!({ "zetlyn_packed": crate::a2a::b64(&z) }),
        Err(_) => v,
    }
}

/// The answer as the read model gave it, unpacked if it travelled compressed.
pub fn unpack(v: Value) -> Result<Value, kernable::BoxError> {
    let Some(z) = v.get("zetlyn_packed").and_then(Value::as_str) else { return Ok(v) };
    use std::io::Read;
    let bytes = crate::a2a::unb64(z).ok_or("a packed answer that is not base64")?;
    let mut out = Vec::new();
    flate2::read::GzDecoder::new(bytes.as_slice()).read_to_end(&mut out)?;
    Ok(serde_json::from_slice(&out)?)
}

/// Asks a read model; a large answer is unpacked on the way (see `pack`).
pub async fn ask<T: serde::de::DeserializeOwned>(k: &Kernable, q: Query) -> Result<T, kernable::BoxError> {
    let v: Value = k.query(q).await?;
    Ok(serde_json::from_value(unpack(v)?)?)
}

/// A query answered only once its read model has seen everything up to Zetlyn's start.
pub fn caught_up(q: Query, position: u64) -> Query {
    q.min_position(position).timeout(std::time::Duration::from_secs(120))
}

/// Sets the model of a space.
pub async fn set_model(z: &Zetlyn, space: &str, m: &ModelSet) -> Result<(), kernable::BoxError> {
    match z.submit(Submit::new(WORLD, "space", space, "SetModel").data(m)).await? {
        Outcome::Committed(_) => Ok(()),
        Outcome::Rejected(r) => Err(r.message.into()),
    }
}

/// Opens a mandate; its id comes from its name. The id.
pub async fn open_mandate(z: &Zetlyn, m: &MandateData) -> Result<String, kernable::BoxError> {
    let base: String = m
        .name
        .to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { '-' })
        .collect::<String>()
        .split('-')
        .filter(|p| !p.is_empty())
        .collect::<Vec<_>>()
        .join("-");
    let base = if base.is_empty() { "mandate".to_string() } else { base.chars().take(60).collect() };
    for n in 1..100 {
        let id = if n == 1 { base.clone() } else { format!("{base}-{n}") };
        match z.submit(Submit::new(WORK, "mandate", &id, "OpenMandate").data(m)).await? {
            Outcome::Committed(_) => return Ok(id),
            Outcome::Rejected(r) if r.code == "exists" => continue,
            Outcome::Rejected(r) => return Err(r.message.into()),
        }
    }
    Err("too many tasks with this name".into())
}

/// The dashboard: spaces, mandates, and per mandate how many mails wait for your answer.
pub async fn overview(z: &Zetlyn) -> Result<Value, kernable::BoxError> {
    let mut o: Value = crate::domain::ask(&z.kernable, Query::new(WORK, "Overview")).await?;
    let waiting = crate::flows::items(z, json!({ "status": "waiting" })).await?;
    if let Some(ms) = o.get_mut("mandates").and_then(Value::as_object_mut) {
        for (id, m) in ms.iter_mut() {
            m["waiting"] = json!(waiting.iter().filter(|i| &i.mandate == id).count());
        }
    }
    Ok(o)
}

#[derive(Deserialize, Default)]
struct DocumentsQuery {
    #[serde(default)]
    mandate: Option<String>,
}

/// The documents, of one mandate or all, newest first.
/// A document with what reading it found, if it was read yet.
#[derive(Clone, Serialize, Deserialize)]
pub struct DocumentRow {
    #[serde(flatten)]
    pub data: DocumentData,
    pub read: Option<DocumentRead>,
}

pub async fn documents(z: &Zetlyn, mandate: Option<&str>) -> Result<Vec<DocumentRow>, kernable::BoxError> {
    let v = crate::domain::ask(&z.kernable, Query::new(WORK, "Documents").data(json!({ "mandate": mandate }))).await?;
    Ok(serde_json::from_value(v)?)
}

/// Records a document whose file is already in the data store. `Ok(false)` if it was known.
pub async fn add_document(z: &Zetlyn, doc: &DocumentData) -> Result<bool, kernable::BoxError> {
    let cmd = Submit::new(WORK, "document", &doc.sha256, "AddDocument").data(doc);
    match z.submit(cmd).await? {
        Outcome::Committed(_) => Ok(true),
        Outcome::Rejected(r) if r.code == "exists" => Ok(false),
        Outcome::Rejected(r) => Err(format!("document {} rejected: {}", doc.name, r.message).into()),
    }
}

/// Sets a mandate's flow and registers its processes.
pub async fn set_flow(z: &Zetlyn, mandate: &str, mut flow: Flow) -> Result<(), kernable::BoxError> {
    // A folder's files are new from when it was first set up: a changed flow keeps that time.
    // A folder's or mail's start: since when what comes counts as new (mail from before only as
    // far back as the mandate says), kept when the flow changes and still starts the same way.
    if let Some(seg) = flow.segments.first_mut().filter(|s| (s.input == "folder" || s.input == "mail") && s.since.is_none()) {
        let before = self::flow(z, mandate).await?.and_then(|f| f.segments.into_iter().next()).filter(|s| s.input == seg.input && s.folder == seg.folder).and_then(|s| s.since);
        seg.since = Some(before.unwrap_or_else(|| crate::clock::system_now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)));
    }
    let f = FlowSet { flow };
    match z.submit(Submit::new(WORK, "mandate", mandate, "SetFlow").data(&f)).await? {
        Outcome::Committed(_) => crate::flows::register(z, mandate, &f.flow).await,
        Outcome::Rejected(r) => Err(r.message.into()),
    }
}

/// A mandate's flow, if it has one.
pub async fn flow(z: &Zetlyn, mandate: &str) -> Result<Option<Flow>, kernable::BoxError> {
    let o = overview(z).await?;
    Ok(serde_json::from_value(o["mandates"][mandate]["flow"].clone()).ok().flatten())
}

/// Registers the processes of every flow (on start: the kernel keeps them, this only makes sure
/// the newest version is there and active).
/// Registers every mandate's flow as it is now: asked only once the overview has caught up with
/// the start, so a flow changed just before is never registered in an older version.
pub async fn register_flows(z: &Zetlyn, start: u64) -> Result<(), kernable::BoxError> {
    let o: Value = crate::domain::ask(&z.kernable, caught_up(Query::new(WORK, "Overview"), start)).await?;
    for (id, m) in o["mandates"].as_object().into_iter().flatten() {
        if let Ok(Some(f)) = serde_json::from_value::<Option<Flow>>(m["flow"].clone()) {
            if let Err(e) = crate::flows::register(z, id, &f).await {
                eprintln!("flow of {id}: {e}");
            }
        }
    }
    Ok(())
}

fn now() -> i64 {
    crate::clock::system_now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

async fn mandate_command(z: &Zetlyn, id: &str, command: &str, data: Value) -> Result<(), kernable::BoxError> {
    match z.submit(Submit::new(WORK, "mandate", id, command).data(data)).await? {
        Outcome::Committed(_) => Ok(()),
        Outcome::Rejected(r) => Err(r.message.into()),
    }
}

/// Your level for one kind of action of a mandate (MILESTONE M2 2.1).
pub async fn set_level(z: &Zetlyn, id: &str, e: &LevelSet) -> Result<(), kernable::BoxError> {
    mandate_command(z, id, "SetLevel", serde_json::to_value(e)?).await
}

/// Your answer to "Ready for more" for one step of a mandate.
pub async fn set_step_alone(z: &Zetlyn, id: &str, e: &StepAlone) -> Result<(), kernable::BoxError> {
    mandate_command(z, id, "SetStepAlone", serde_json::to_value(e)?).await
}

pub async fn set_keep_runs(z: &Zetlyn, id: &str, days: u32) -> Result<(), kernable::BoxError> {
    mandate_command(z, id, "SetKeepRuns", json!({ "days": days })).await
}

pub async fn change_mandate(z: &Zetlyn, id: &str, c: &MandateChanged) -> Result<(), kernable::BoxError> {
    mandate_command(z, id, "ChangeMandate", serde_json::to_value(c)?).await
}

/// Paused: the mandate takes nothing new (no new mail, no scheduled runs); what runs finishes.
pub async fn pause_mandate(z: &Zetlyn, id: &str, paused: bool) -> Result<(), kernable::BoxError> {
    mandate_command(z, id, if paused { "PauseMandate" } else { "ResumeMandate" }, json!({ "at": now() })).await
}

/// Deletes a mandate: what waits for your answer ends as not needed, its documents' files and
/// texts leave the data store (unless another mandate keeps the same file), and it is gone from
/// Zetlyn. The signed log keeps its history.
pub async fn delete_mandate(z: &Zetlyn, id: &str) -> Result<usize, kernable::BoxError> {
    for item in crate::flows::items(z, json!({ "mandate": id, "status": "waiting" })).await? {
        let a = crate::flows::ItemAnswered { take: false, by: "closed".into(), always: false };
        let _ = crate::flows::answer(z, &item.id, &a).await;
    }
    let all = documents(z, None).await?;
    let mut removed = 0;
    for d in all.iter().filter(|d| d.data.mandate == id) {
        let shared = all.iter().any(|o| o.data.mandate != id && o.data.sha256 == d.data.sha256);
        if !shared {
            if z.kernable.data().delete(WORK, &d.data.key).await.unwrap_or(false) {
                removed += 1;
            }
            let _ = z.kernable.data().delete(WORK, &format!("texts/{}", d.data.sha256)).await;
        }
    }
    mandate_command(z, id, "DeleteMandate", json!({ "at": now() })).await?;
    Ok(removed)
}

#[cfg(test)]
mod pack_tests {
    use serde_json::json;

    #[test]
    fn a_large_answer_travels_packed_and_comes_back_whole() {
        let big = json!({ "things": (0..20_000).map(|i| json!({ "id": format!("t-{i}"), "name": format!("Made-up thing {i}"), "note": "x".repeat(40) })).collect::<Vec<_>>() });
        let packed = super::pack(big.clone());
        assert!(packed.get("zetlyn_packed").is_some());
        assert!(serde_json::to_vec(&packed).unwrap().len() < serde_json::to_vec(&big).unwrap().len() / 5, "it shrinks a lot");
        assert_eq!(super::unpack(packed).unwrap(), big);
        let small = json!({ "a": 1 });
        assert_eq!(super::pack(small.clone()), small, "small answers stay as they are");
    }
}

#[cfg(test)]
mod grant_tests {
    /// What another agent's side must read to answer at all (found 2026-12-23/24: without these
    /// the kernel refused the reads, free times never saw a calendar and gift ideas never had a
    /// model), and that it still may not write outside its own domain.
    #[test]
    fn another_agents_side_reads_what_its_answers_need() {
        let g = super::grants("a2a");
        let query = g.iter().find(|p| p.starts_with("query=")).unwrap();
        for q in ["tools.Connections", "work.Overview", "work.Items", "world.*"] {
            assert!(query.split(['=', ',']).any(|x| x == q), "a2a may read {q}");
        }
        let submit = g.iter().find(|p| p.starts_with("submit=")).unwrap();
        assert_eq!(submit, "submit=agent.*,tools.RecordAccess");
    }
}
