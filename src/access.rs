//! What Zetlyn reaches, and when: every tool's accesses, and your switch to take access away.
//!
//! - A **tool** is anything Zetlyn uses to read or act: the Mail app, the Calendar app, the web
//!   (feeds and pages), each program, each MCP server, Claude Code. Its id: `mail`, `calendar`,
//!   `web`, `claude-code`, `program:<name>`, `mcp:<name>`.
//! - Every access that read or did something is an event (`ToolAccessed`: what, how many, for
//!   which task); the things read (subjects, appointment titles, addresses) are **sealed** and go
//!   with "Forget its history" (`AccessForgotten`, erasing). A look that found nothing (the mail
//!   check every 5 minutes) is only kept in memory as "last checked", with the next one.
//! - An access of a connection's data (a mail account, a calendar) also names the connection, so
//!   its page lists what Zetlyn did with it (2026-12-23, founder: "maximum transparency"); reads
//!   that changed nothing are summed per day (`DaySum`, see `activity`).
//! - **Off** (`ToolSwitched`): code checks it before every access; nothing of that tool runs until
//!   you allow it again.

use std::{
    collections::{BTreeMap, HashMap},
    sync::{Arc, Mutex, OnceLock},
};

use kernable::{Domain, NewEvent, Query, Submit};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::domain::{TOOLS, Zetlyn};

pub const MAIL: &str = "mail";
pub const CALENDAR: &str = "calendar";
pub const WEB: &str = "web";
pub const FILES: &str = "files";
/// The verified outside model (sovereign inference): each step sent, never its content.
pub const SOVEREIGN: &str = "sovereign";
/// Websites in Zetlyn's own browser window (M4 4.1): each run and the pages it visited.
pub const WEBSITES: &str = "websites";
pub const CLAUDE: &str = "claude-code";
/// Other people's agents (A2A).
pub const AGENTS: &str = "agents";
/// Not a tool: the one switch that pauses everything (every access off, no mandate runs).
pub const EVERYTHING: &str = "everything";

pub fn program(name: &str) -> String {
    format!("program:{name}")
}

pub fn mcp(name: &str) -> String {
    format!("mcp:{name}")
}

/// Accesses kept per tool in the view (the log keeps all).
const KEEP: usize = 200;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ToolAccessed {
    pub tool: String,
    /// What it did, in words: "found new mail", "read a mail's text", "read appointments", …
    pub what: String,
    pub count: usize,
    /// What was read or done, one line each (sealed; empty once forgotten: the vault gives null).
    #[serde(default, deserialize_with = "or_empty")]
    pub items: Vec<String>,
    /// For which task (its id), or "briefing", "answer", "settings", "you".
    pub by: String,
    pub at: i64,
    /// The connection whose data it read (its page lists it), if any.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub connection: String,
    /// A day's sum of the reads that changed nothing (no entry each); only on a connection's page.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub day: Option<DaySum>,
}

/// One day of a connection: reads that found nothing new, reads that failed, and Zetlyn's
/// requests to the outside (the provider, the mail server, the calendar link).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct DaySum {
    /// `YYYY-MM-DD`, this computer's day.
    pub day: String,
    pub unchanged: u32,
    #[serde(default)]
    pub failed: u32,
    #[serde(default)]
    pub requests: u32,
    /// Fresh short-lived accesses asked of the provider (signed-in accounts).
    #[serde(default)]
    pub renewals: u32,
}

impl DaySum {
    pub fn is_empty(&self) -> bool {
        self.unchanged == 0 && self.failed == 0 && self.requests == 0 && self.renewals == 0
    }

    fn add(&mut self, o: &DaySum) {
        self.unchanged += o.unchanged;
        self.failed += o.failed;
        self.requests += o.requests;
        self.renewals += o.renewals;
    }
}

/// A connection's log as its page shows it: newest first, a day's sums merged into one entry.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ConnectionLog {
    pub entries: Vec<ToolAccessed>,
    pub total: usize,
}

fn or_empty<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<String>, D::Error> {
    Ok(Option::<Vec<String>>::deserialize(d)?.unwrap_or_default())
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ToolSwitched {
    pub on: bool,
    pub at: i64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ToolView {
    pub off: bool,
    pub switched_at: Option<i64>,
    pub accesses: Vec<ToolAccessed>,
    pub total: usize,
}

#[derive(Clone, Default, Serialize, Deserialize)]
struct Tool {
    off: bool,
}

/// What the last look found, and when the next one comes (memory only: since Zetlyn started).
#[derive(Clone, Debug, Serialize)]
pub struct Look {
    pub at: i64,
    pub note: String,
    pub next: Option<i64>,
}

fn looks() -> &'static Mutex<HashMap<String, Look>> {
    static L: OnceLock<Mutex<HashMap<String, Look>>> = OnceLock::new();
    L.get_or_init(Mutex::default)
}

/// Which tools are off (kept in step with the view, so a check needs no query).
fn offs() -> &'static Mutex<HashMap<String, bool>> {
    static O: OnceLock<Mutex<HashMap<String, bool>>> = OnceLock::new();
    O.get_or_init(Mutex::default)
}

pub fn register(d: &Domain) {
    // The things read are personal data of the tool's history: forgetting it erases them.
    let subject = |_: &Value, id: &str| id.to_owned();
    d.command("RecordAccess").personal(&["items"], subject);
    d.event("ToolAccessed", 1).personal(&["items"], subject);
    d.event("AccessForgotten", 1).erases(subject);

    let tool = d.aggregate("tool", Tool::default());
    tool.apply("ToolSwitched", |t, e: ToolSwitched, _evt, _ctx| t.off = !e.on);
    tool.command("RecordAccess", |_t, e: ToolAccessed, _cmd, _ctx| Ok(vec![NewEvent::new("ToolAccessed", e)]));
    tool.command("SwitchTool", |_t, e: ToolSwitched, _cmd, _ctx| Ok(vec![NewEvent::new("ToolSwitched", e)]));
    tool.command("ForgetAccess", |_t, e: Value, _cmd, _ctx| Ok(vec![NewEvent::new("AccessForgotten", json!({ "at": e["at"] }))]));

    let view: Arc<Mutex<BTreeMap<String, ToolView>>> = Arc::default();
    let logs: Arc<Mutex<BTreeMap<String, ConnectionLog>>> = Arc::default();
    let rm = d.read_model("tools");
    let (v, cl) = (Arc::clone(&view), Arc::clone(&logs));
    rm.on("ToolAccessed", move |e: ToolAccessed, evt, _ctx| {
        if !e.connection.is_empty() {
            log_entry(cl.lock().unwrap().entry(e.connection.clone()).or_default(), e.clone());
        }
        // A day's sums belong to the connection's page only.
        if e.day.is_none() {
            let mut all = v.lock().unwrap();
            let t = all.entry(evt.aggregate_id.clone()).or_default();
            t.total += 1;
            t.accesses.insert(0, e);
            t.accesses.truncate(KEEP);
        }
        async { Ok(()) }
    });
    let v = Arc::clone(&view);
    rm.on("ToolSwitched", move |e: ToolSwitched, evt, _ctx| {
        let mut all = v.lock().unwrap();
        let t = all.entry(evt.aggregate_id.clone()).or_default();
        t.off = !e.on;
        t.switched_at = Some(e.at);
        offs().lock().unwrap().insert(evt.aggregate_id.clone(), !e.on);
        async { Ok(()) }
    });
    let (v, cl) = (Arc::clone(&view), Arc::clone(&logs));
    rm.on("AccessForgotten", move |_e: Value, evt, _ctx| {
        if let Some(t) = v.lock().unwrap().get_mut(&evt.aggregate_id) {
            t.accesses.clear();
            t.total = 0;
        }
        // The tool's history goes from every connection's page too (the day's sums hold no data read).
        for l in cl.lock().unwrap().values_mut() {
            let before = l.entries.len();
            l.entries.retain(|e| e.tool != evt.aggregate_id || e.day.is_some());
            l.total -= before - l.entries.len();
        }
        async { Ok(()) }
    });
    rm.on("world.ZetlynStarted", |_e: Value, _evt, _ctx| async { Ok(()) });
    let v = Arc::clone(&view);
    rm.query("Tools", move |_q: Value, _qry, _ctx| {
        let all = v.lock().unwrap().clone();
        async move { Ok(crate::domain::pack(serde_json::to_value(all)?)) }
    });
    let cl = Arc::clone(&logs);
    rm.query("ConnectionLog", move |q: Value, _qry, _ctx| {
        let l = cl.lock().unwrap().get(q["connection"].as_str().unwrap_or("")).cloned().unwrap_or_default();
        async move { Ok(crate::domain::pack(serde_json::to_value(l)?)) }
    });
}

/// Puts an entry on a connection's page: a day's sums go into the entry of that day if there is
/// one (Zetlyn stopped and started again that day).
fn log_entry(l: &mut ConnectionLog, e: ToolAccessed) {
    if let Some(d) = &e.day {
        if let Some(old) = l.entries.iter_mut().find(|x| x.day.as_ref().is_some_and(|o| o.day == d.day) && x.tool == e.tool) {
            old.day.as_mut().unwrap().add(d);
            old.at = old.at.max(e.at);
            return;
        }
    }
    l.total += 1;
    // Newest first; a day's sums are written when the day is over, so they go by their time.
    let at = l.entries.iter().position(|x| x.at <= e.at).unwrap_or(l.entries.len());
    l.entries.insert(at, e);
    l.entries.truncate(KEEP);
}

/// A connection's page: what Zetlyn read, used and asked from outside, newest first.
pub async fn connection_log(z: &Zetlyn, connection: &str) -> Result<ConnectionLog, kernable::BoxError> {
    Ok(serde_json::from_value(crate::domain::ask(&z.kernable, Query::new(TOOLS, "ConnectionLog").data(json!({ "connection": connection }))).await?)?)
}

fn now() -> i64 {
    crate::clock::system_now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

/// Whether Zetlyn may use the tool now (you did not switch it off).
pub fn allowed(tool: &str) -> bool {
    let o = offs().lock().unwrap();
    !o.get(tool).copied().unwrap_or(false) && !o.get(EVERYTHING).copied().unwrap_or(false)
}

/// Whether you paused everything.
pub fn paused() -> bool {
    offs().lock().unwrap().get(EVERYTHING).copied().unwrap_or(false)
}

/// The sentence for a refused access.
pub fn off_note(name: &str) -> String {
    if paused() {
        return "Everything is paused: resume it with the switch at the top of every page".into();
    }
    format!("Access to {name} is off: allow it again in Settings → Tools")
}

/// Records an access that read or did something. Never fails the work it describes.
pub async fn record(z: &Zetlyn, tool: &str, what: &str, items: Vec<String>, by: &str) {
    record_for(z, tool, "", what, None, items, by).await;
}

/// Records an access of one connection's data; `count`: how many things, when more than listed
/// (none: the items listed).
pub async fn record_for(z: &Zetlyn, tool: &str, connection: &str, what: &str, count: Option<usize>, items: Vec<String>, by: &str) {
    let n = count.unwrap_or(items.len());
    let items: Vec<String> = items.into_iter().map(|i| i.chars().take(300).collect()).take(50).collect();
    let e = ToolAccessed { tool: tool.into(), what: what.into(), count: n, items, by: by.into(), at: now(), connection: connection.into(), day: None };
    if let Err(err) = z.submit(Submit::new(TOOLS, "tool", tool, "RecordAccess").data(&e)).await {
        eprintln!("access: {tool}: {err}");
    }
    looked(tool, what, None);
}

/// Records a finished day of a connection (reads that changed nothing, requests).
pub async fn record_day(z: &Zetlyn, tool: &str, connection: &str, sum: DaySum, at: i64) {
    let what = sum_words(&sum);
    let e = ToolAccessed { tool: tool.into(), what, count: 0, items: vec![], by: "read".into(), at, connection: connection.into(), day: Some(sum) };
    if let Err(err) = z.submit(Submit::new(TOOLS, "tool", tool, "RecordAccess").data(&e)).await {
        eprintln!("access: {tool}: {err}");
    }
}

/// A day's sums in words (the page builds its own from the numbers).
pub fn sum_words(s: &DaySum) -> String {
    let mut p = vec![];
    if s.unchanged > 0 {
        p.push(format!("read {} time{}, nothing changed", s.unchanged, if s.unchanged == 1 { "" } else { "s" }));
    }
    if s.failed > 0 {
        p.push(format!("{} read{} failed", s.failed, if s.failed == 1 { "" } else { "s" }));
    }
    if s.requests > 0 {
        p.push(format!("{} request{} to the outside", s.requests, if s.requests == 1 { "" } else { "s" }));
    }
    if s.renewals > 0 {
        p.push(format!("access renewed {} time{}", s.renewals, if s.renewals == 1 { "" } else { "s" }));
    }
    p.join(" · ")
}

/// Records a look in memory only (it found nothing worth a log entry), and when the next comes.
pub fn looked(tool: &str, note: &str, next: Option<i64>) {
    let mut l = looks().lock().unwrap();
    let keep_next = l.get(tool).and_then(|x| x.next);
    l.insert(tool.into(), Look { at: now(), note: note.into(), next: next.or(keep_next) });
}

pub fn look(tool: &str) -> Option<Look> {
    looks().lock().unwrap().get(tool).cloned()
}

pub async fn switch(z: &Zetlyn, tool: &str, on: bool) -> Result<(), kernable::BoxError> {
    z.submit(Submit::new(TOOLS, "tool", tool, "SwitchTool").data(&ToolSwitched { on, at: now() })).await?;
    offs().lock().unwrap().insert(tool.into(), !on);
    Ok(())
}

pub async fn forget(z: &Zetlyn, tool: &str) -> Result<(), kernable::BoxError> {
    z.submit(Submit::new(TOOLS, "tool", tool, "ForgetAccess").data(json!({ "at": now() }))).await?;
    Ok(())
}

/// At start, once the view has everything from before: the switches are known before any access.
pub async fn load(z: &Zetlyn, position: u64) -> Result<(), kernable::BoxError> {
    let all: BTreeMap<String, ToolView> = serde_json::from_value(crate::domain::ask(&z.kernable, crate::domain::caught_up(Query::new(TOOLS, "Tools"), position)).await?)?;
    let mut o = offs().lock().unwrap();
    for (id, t) in all {
        o.insert(id, t.off);
    }
    Ok(())
}

pub async fn views(z: &Zetlyn) -> Result<BTreeMap<String, ToolView>, kernable::BoxError> {
    let all: BTreeMap<String, ToolView> = serde_json::from_value(crate::domain::ask(&z.kernable, Query::new(TOOLS, "Tools")).await?)?;
    // The switches as the log has them (after a start, before anything changed).
    let mut o = offs().lock().unwrap();
    for (id, t) in &all {
        o.entry(id.clone()).or_insert(t.off);
    }
    Ok(all)
}

/// One task that uses a tool, and when it next runs.
#[derive(Clone, Debug, Serialize)]
pub struct Use {
    pub mandate: String,
    pub name: String,
    pub area: String,
    /// How it runs, in words.
    pub when: String,
    pub next: Option<i64>,
    pub paused: bool,
}

/// A tool as Settings shows it.
#[derive(Clone, Debug, Serialize)]
pub struct ToolInfo {
    pub id: String,
    pub name: String,
    /// `mac` (reads or runs on this computer), `outside` (reads from outside), `sends` (sends out).
    pub reach: String,
    pub what: String,
    /// When Zetlyn uses it, in words.
    pub when: String,
    pub set_up: bool,
    /// Can be switched off here (block apps are taken away by removing them).
    pub switchable: bool,
    pub off: bool,
    pub switched_at: Option<i64>,
    /// For programs, MCP servers, block apps: approved, waiting, changed since.
    pub approval: Option<String>,
    pub uses: Vec<Use>,
    pub last: Option<ToolAccessed>,
    pub look: Option<Look>,
    pub next: Option<i64>,
    pub total: usize,
    pub accesses: Vec<ToolAccessed>,
    /// For programs, MCP servers, block apps: what it does, as you named it (`None`: not named).
    pub effects: Option<Vec<String>>,
    /// Whether its effects are named by you here (programs, MCP servers, block apps).
    pub names_effects: bool,
    /// An MCP server on the internet: its address, and whether Zetlyn is signed in to it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub remote: Option<Remote>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Remote {
    pub url: String,
    pub signed_in: bool,
}

/// Every tool Zetlyn has or can use, with how and when it is used. `detail`: with its accesses.
pub async fn list(z: &Zetlyn, detail: Option<&str>) -> Result<Vec<ToolInfo>, kernable::BoxError> {
    let views = views(z).await?;
    let o = crate::domain::overview(z).await?;
    let last = crate::blocks::last_runs(z).await?;
    let names: BTreeMap<String, String> = o["spaces"].as_object().into_iter().flatten().map(|(k, v)| (k.clone(), v["name"].as_str().unwrap_or(k).to_string())).collect();
    // Each task's flow: which tools its blocks use, and when it runs.
    let mut uses: BTreeMap<String, Vec<Use>> = BTreeMap::new();
    for (id, m) in o["mandates"].as_object().into_iter().flatten() {
        let Ok(Some(flow)) = serde_json::from_value::<Option<crate::flows::Flow>>(m["flow"].clone()) else { continue };
        let Some(first) = flow.segments.first() else { continue };
        let paused = m["paused"].as_bool() == Some(true);
        let (when, next) = match first.input.as_str() {
            "mail" => ("with each new mail (looked for every 5 minutes)".to_string(), None),
            "folder" => (format!("with each new file in {} (looked for every 5 minutes)", first.folder.as_deref().unwrap_or("")), None),
            _ => {
                let when = match &first.at {
                    Some(at) => format!("{} at {at}", if first.weekdays_only { "Monday to Friday" } else { "every day" }),
                    None => {
                        let e = first.every_minutes.unwrap_or(360);
                        if e % 1440 == 0 { format!("every {} day(s)", e / 1440) } else if e % 60 == 0 { format!("every {} hour(s)", e / 60) } else { format!("every {e} minutes") }
                    }
                };
                (when, (!paused).then(|| crate::blocks::next_run(first, last.get(id).copied())))
            }
        };
        let area = m["space"].as_str().unwrap_or(crate::domain::PERSONAL).to_string();
        let u = Use { mandate: id.clone(), name: m["name"].as_str().unwrap_or(id).to_string(), area: names.get(&area).cloned().unwrap_or(area), when, next, paused };
        let mut tools: Vec<String> = vec![];
        if first.input == "mail" {
            tools.push(MAIL.into());
        }
        if first.input == "folder" {
            tools.push(FILES.into());
        }
        // A skill step counts as what it runs.
        let flow = crate::skills::resolved(&flow);
        for b in flow.segments.iter().flat_map(|s| s.blocks.iter()) {
            match b.kind.as_str() {
                "model_sort" | "model_read" | "model_write" if first.input == "mail" => tools.push(MAIL.into()),
                "fetch_feed" => tools.push(WEB.into()),
                "briefing" => tools.push(CALENDAR.into()),
                "run_program" => tools.push(program(b.settings["program"].as_str().unwrap_or(""))),
                "mcp_tool" => tools.push(mcp(b.settings["server"].as_str().unwrap_or(""))),
                k if !crate::blocks::BUILT_IN.contains(&k) => tools.push(format!("app:{k}")),
                _ => {}
            }
        }
        tools.sort();
        tools.dedup();
        for t in tools {
            uses.entry(t).or_default().push(u.clone());
        }
    }

    let mut out = vec![];
    let remotes: HashMap<String, Remote> = crate::mcp::servers(z)
        .await
        .unwrap_or_default()
        .into_iter()
        .filter_map(|s| crate::mcp::remote(&s.command).map(|u| (mcp(&s.name), Remote { url: u.to_string(), signed_in: crate::mcp::signed_in(&s.name) })))
        .collect();
    let mut push = |id: String, name: String, reach: &str, what: String, when: String, set_up: bool, switchable: bool, approval: Option<String>, extra: Vec<Use>| {
        let v = views.get(&id).cloned().unwrap_or_default();
        let mut u = uses.remove(&id).unwrap_or_default();
        u.extend(extra);
        let look = look(&id);
        let next = u.iter().filter_map(|x| x.next).min().or(look.as_ref().and_then(|l| l.next));
        let want = detail == Some(id.as_str());
        out.push(ToolInfo {
            name,
            reach: reach.into(),
            what,
            when,
            set_up,
            switchable,
            // Pause everything shows every switchable tool as off.
            off: v.off || (switchable && paused()),
            switched_at: v.switched_at,
            approval,
            uses: u,
            last: v.accesses.first().cloned(),
            look,
            next,
            total: v.total,
            accesses: if want { v.accesses } else { vec![] },
            effects: crate::effects::named_for(&id),
            names_effects: id.starts_with("program:") || id.starts_with("mcp:") || id.starts_with("app:"),
            remote: remotes.get(&id).cloned(),
            id,
        });
    };

    let conns: Vec<_> = crate::intake::of_kind(z, "mail").await.unwrap_or_default().into_iter().filter(|c| c.set.on).collect();
    // Mail accounts (IMAP) and Google accounts (Gmail) are read from outside; the Mail app on this Mac.
    let mail_outside = conns.iter().any(|c| c.set.type_ != crate::connections::MACOS_MAIL);
    push(
        MAIL.into(),
        "Mail".into(),
        if mail_outside { "outside" } else { "mac" },
        format!(
            "Reads incoming mail of the mail connections: from the Mail app's own files on this Mac, from a mail account (IMAP) or from a Google account (Gmail): senders, subjects and, where a task asks, a mail's text and PDFs. Never sends, moves, marks or deletes; puts a reply draft into Gmail only when you press the button, for a Google account you allowed to write. {}",
            if conns.is_empty() { "No mail connection is on.".to_string() } else { format!("{} mail connection(s) on.", conns.len()) }
        ),
        "each mail connection on its own cycle, while a task works from it".into(),
        !conns.is_empty(),
        true,
        None,
        vec![],
    );
    let by_area = crate::calendar::by_area(z).await;
    // Calendar links and Google accounts are read from outside; the Calendar app on this Mac.
    let cal_conns: Vec<_> = crate::intake::of_kind(z, "calendar").await.unwrap_or_default().into_iter().filter(|c| c.set.on).collect();
    let outside = cal_conns.iter().any(|c| c.set.type_ != crate::connections::MACOS_CALENDAR);
    let cal_uses: Vec<Use> = by_area
        .keys()
        .map(|a| Use { mandate: String::new(), name: "Answers in this area".into(), area: names.get(a).cloned().unwrap_or(a.clone()), when: "before each answer".into(), next: None, paused: false })
        .collect();
    push(
        CALENDAR.into(),
        "Calendars".into(),
        if outside { "outside" } else { "mac" },
        format!("Reads the appointments of the calendars linked to an area: from the Calendar app's own data on this Mac (also its scheduled reminders), from calendar links, from Google accounts. Writes nothing, except an appointment you add yourself to a Google calendar you allowed to write; invitations you declined are left out. {} calendar(s) linked.", by_area.values().map(Vec::len).sum::<usize>()),
        "the Calendar app for a morning briefing you handed over, before answering in an area with calendars, and when Settings lists the calendars; calendar links and Google accounts every 15 minutes".into(),
        !by_area.is_empty(),
        true,
        None,
        cal_uses,
    );
    push(
        FILES.into(),
        "Folders on this computer".into(),
        "mac",
        "Reads the files (PDFs, scans, text) in the folders a task starts from, subfolders included. Never changes, moves, renames or deletes a file.".into(),
        "every 5 minutes, while a task works from a folder".into(),
        true,
        true,
        None,
        vec![],
    );
    {
        let s = crate::sovereign::settings();
        let on = crate::sovereign::has_key() && !s.areas.is_empty();
        push(
            SOVEREIGN.into(),
            "Verified outside model".into(),
            "sends",
            format!("Sends a model step's text to {} ({}) only after Zetlyn checked, on this computer, the hardware report and that the provider runs exactly its published code; a failed check sends nothing. Only in the areas you switched it on for, only for steps you marked or that the model on this computer failed; health and feelings never. Each step sent is listed here, never its content.", "Tinfoil", crate::sovereign::model(&s)),
            "only for those steps; never in the background".into(),
            on,
            true,
            None,
            vec![],
        );
    }
    push(
        WEBSITES.into(),
        "Websites in Zetlyn's window".into(),
        "outside",
        format!("Does what you said on the websites you added, in Zetlyn's own browser window (you log in there yourself; Zetlyn never sees a password). Never logs in, pays, signs, deletes, cancels or sends a form; only your sites; at most 15 steps. Each run and the pages it opened are listed here, never their content. {} site(s).", crate::websites::sites().len()),
        "only for the mandates and tries you start".into(),
        !crate::websites::sites().is_empty(),
        true,
        None,
        vec![],
    );
    push(
        WEB.into(),
        "Web pages and feeds".into(),
        "outside",
        "Reads the RSS and Atom feeds and web pages a task names (no login, no cookies). The address is visible to the site; nothing of yours is sent.".into(),
        "when a task that reads a feed runs".into(),
        true,
        true,
        None,
        vec![],
    );
    for p in crate::programs::list(z).await.unwrap_or_default() {
        let unchanged = crate::programs::scripts(std::path::Path::new(&p.folder)).ok().is_some_and(|s| crate::programs::fingerprint(&p.folder, &p.command, &s) == p.fingerprint);
        let approval = Some(if !p.approved { "waits for your approval" } else if !unchanged { "changed since you approved it" } else { "approved" }.to_string());
        push(
            program(&p.name),
            p.title.clone(),
            "mac",
            {
                let takes = crate::programs::params(&p.command);
                format!(
                    "Runs `{}` in {} as you, with no input{}; Zetlyn keeps its output. Programs of the same folder run one at a time. It cannot see what the program does.",
                    p.command.join(" "),
                    p.folder,
                    if takes.is_empty() { String::new() } else { format!("; it takes {} from the item (one plain word each, e.g. from \"For each\")", takes.iter().map(|t| format!("{{{t}}}")).collect::<Vec<_>>().join(", ")) }
                )
            },
            "when a task that runs it runs".into(),
            true,
            true,
            approval,
            vec![],
        );
    }
    for s in crate::mcp::servers(z).await.unwrap_or_default() {
        push(
            mcp(&s.name),
            format!("MCP server {}", s.name),
            "outside",
            match crate::mcp::remote(&s.command) {
                Some(url) => format!("On the internet at {url}; tools: {}. What it can do is what your account at that service allows: Zetlyn calls only the tools listed here.", s.tools.iter().map(|t| t.name.as_str()).collect::<Vec<_>>().join(", ")),
                None => format!("Started with `{}`; tools: {}. What it reaches depends on the server: it runs as you.", s.command.join(" "), s.tools.iter().map(|t| t.name.as_str()).collect::<Vec<_>>().join(", ")),
            },
            "when a task calls one of its tools".into(),
            true,
            true,
            Some(if s.approved { "approved" } else { "waits for your approval" }.into()),
            vec![],
        );
    }
    for a in crate::blockapps::list(z).await.unwrap_or_default().into_iter().filter(|a| !a.removed) {
        push(
            format!("app:{}", a.kind),
            a.manifest.name.clone(),
            "mac",
            format!("{} Its own key lets it take only its own requests; on this computer it runs as you.", a.manifest.does),
            "while Zetlyn runs (a service), for each item a task gives it".into(),
            true,
            false,
            Some(if a.approved.is_some() { "approved" } else { "waits for your approval" }.into()),
            vec![],
        );
    }
    push(
        CLAUDE.into(),
        "Claude Code".into(),
        "sends",
        "Builds new building blocks when you ask. What you describe goes to Anthropic; never your mail, documents or what Zetlyn knows about you.".into(),
        "only when you ask it to build a block".into(),
        true,
        true,
        None,
        vec![],
    );
    Ok(out)
}
