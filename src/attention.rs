//! Your attention: what Zetlyn costs you (decided 2026-12-17, PRODUCT.md §3 "Attention").
//!
//! - Every ask is one event (`AttentionSpent`), of three kinds counted apart: an *interruption*
//!   (a bubble, a notification, later a chat message: counted even if ignored), a *decision*
//!   (answer, approve, apply or discard, set a problem aside, mark a result, allow a held step),
//!   *reading* (the briefing, a result, a draft, a run).
//! - How long: a **fixed estimate per kind of ask**, not measured time, so it is the same on every
//!   channel (the page today, a chat later).
//! - Per decision: whether you went with Zetlyn's suggestion (`confirmed`) or not (`changed`);
//!   when changed, an optional reason (`AttentionReasoned`).
//! - What it was about and your reasons are **sealed** (subject `attention`); the numbers stay
//!   readable. Decisions are recorded where they happen (the server), not by the page.

use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
};

use kernable::{Domain, NewEvent, Query, Submit};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::domain::{ATTENTION, Zetlyn};

/// The kinds of ask: what it is, which kind of attention, and its fixed estimate in seconds.
pub const ASKS: [(&str, &str, u32, &str); 19] = [
    ("bubble", "interruption", 5, "a note beside the button"),
    ("notification", "interruption", 15, "a notification on the computer"),
    ("message", "interruption", 15, "a chat message"),
    ("answer", "decision", 30, "answered a question of a run"),
    ("proposal", "decision", 60, "applied or discarded a proposal"),
    ("approve", "decision", 120, "approved a program, MCP server or block app"),
    ("problem", "decision", 60, "set a problem aside"),
    ("result", "decision", 20, "marked a result"),
    ("results", "decision", 30, "marked several results"),
    ("keep_anyway", "decision", 30, "kept what Zetlyn sorted out"),
    ("allow_once", "decision", 60, "allowed a held-back step once"),
    ("you", "decision", 20, "confirmed or corrected what Zetlyn learned about you"),
    ("wrong", "decision", 30, "said a result was wrong"),
    ("phone", "decision", 20, "decided on your phone"),
    ("briefing", "reading", 60, "read the morning briefing"),
    ("result_open", "reading", 30, "looked at a result"),
    ("draft", "reading", 90, "read a reply draft"),
    ("run", "reading", 60, "looked at a run"),
    ("problems", "reading", 20, "looked at problems"),
];

/// The asks a page may report itself (what only it sees: a bubble, what you opened).
pub const FROM_PAGE: [&str; 6] = ["bubble", "briefing", "result_open", "draft", "run", "problems"];

pub fn ask(ask: &str) -> Option<(&'static str, &'static str, u32, &'static str)> {
    ASKS.iter().copied().find(|a| a.0 == ask)
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AttentionSpent {
    /// One of `ASKS`.
    pub ask: String,
    /// `interruption`, `decision`, `reading`.
    pub kind: String,
    /// What it was about, in a few words (sealed; null once forgotten).
    #[serde(default, deserialize_with = "or_empty")]
    pub what: String,
    /// The task (empty: none in particular).
    #[serde(default)]
    pub task: String,
    /// The task's area (empty: none in particular).
    #[serde(default)]
    pub area: String,
    /// `page` today; a chat later.
    pub channel: String,
    /// The fixed estimate for this kind of ask.
    pub seconds: u32,
    /// For a decision: `confirmed` (as Zetlyn suggested), `changed`, or empty (nothing suggested).
    #[serde(default)]
    pub verdict: String,
    pub at: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AttentionReasoned {
    #[serde(default, deserialize_with = "or_empty")]
    pub reason: String,
    pub at: i64,
}

fn or_empty<'de, D: serde::Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    Ok(Option::<String>::deserialize(d)?.unwrap_or_default())
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Spent {
    pub id: String,
    #[serde(flatten)]
    pub e: AttentionSpent,
    #[serde(default)]
    pub reason: String,
}

#[derive(Clone, Default, Serialize, Deserialize)]
struct Ask {
    recorded: bool,
    reasoned: bool,
}

/// Asks kept in the view (the log keeps all).
const KEEP: usize = 20_000;

pub fn register(d: &Domain) {
    let subject = |_: &Value, _: &str| "attention".to_owned();
    d.command("RecordAttention").personal(&["what"], subject);
    d.event("AttentionSpent", 1).personal(&["what"], subject);
    d.command("GiveReason").personal(&["reason"], subject);
    d.event("AttentionReasoned", 1).personal(&["reason"], subject);

    let a = d.aggregate("attention", Ask::default());
    a.apply("AttentionSpent", |s, _e: AttentionSpent, _evt, _ctx| s.recorded = true);
    a.apply("AttentionReasoned", |s, _e: AttentionReasoned, _evt, _ctx| s.reasoned = true);
    a.command("RecordAttention", |s, e: AttentionSpent, _cmd, _ctx| {
        if s.recorded {
            return Ok(vec![]);
        }
        Ok(vec![NewEvent::new("AttentionSpent", e)])
    });
    a.command("GiveReason", |s, e: AttentionReasoned, _cmd, _ctx| {
        if !s.recorded {
            return Err(kernable::Rejected::new("no such ask"));
        }
        Ok(vec![NewEvent::new("AttentionReasoned", e)])
    });

    let view: Arc<Mutex<Vec<Spent>>> = Arc::default();
    let rm = d.read_model("attention");
    let v = Arc::clone(&view);
    rm.on("AttentionSpent", move |e: AttentionSpent, evt, _ctx| {
        let mut g = v.lock().unwrap();
        g.push(Spent { id: evt.aggregate_id.clone(), e, reason: String::new() });
        if g.len() > KEEP {
            let over = g.len() - KEEP;
            g.drain(..over);
        }
        async { Ok(()) }
    });
    let v = Arc::clone(&view);
    rm.on("AttentionReasoned", move |e: AttentionReasoned, evt, _ctx| {
        if let Some(s) = v.lock().unwrap().iter_mut().rev().find(|s| s.id == evt.aggregate_id) {
            s.reason = e.reason;
        }
        async { Ok(()) }
    });
    let v = Arc::clone(&view);
    rm.query("Attention", move |q: Value, _qry, _ctx| {
        let since = q["since"].as_i64().unwrap_or(0);
        let list: Vec<Spent> = v.lock().unwrap().iter().filter(|s| s.e.at >= since).cloned().collect();
        async move { Ok(crate::domain::pack(serde_json::to_value(list)?)) }
    });
}

fn now() -> i64 {
    crate::clock::system_now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

/// Records an ask; its id (for a reason). Never fails the work it describes.
pub async fn record(z: &Zetlyn, kind_of_ask: &str, what: &str, task: &str, verdict: &str, channel: &str) -> Option<String> {
    let (a, kind, seconds, _) = ask(kind_of_ask)?;
    let area = if task.is_empty() {
        String::new()
    } else {
        crate::domain::overview(z).await.ok().and_then(|o| o["mandates"][task]["space"].as_str().map(String::from)).unwrap_or_default()
    };
    let at = now();
    let id = format!("att-{}-{:x}", at, rand_part());
    let e = AttentionSpent {
        ask: a.into(),
        kind: kind.into(),
        what: what.chars().take(200).collect(),
        task: task.into(),
        area,
        channel: channel.into(),
        seconds,
        verdict: if matches!(verdict, "confirmed" | "changed") { verdict.into() } else { String::new() },
        at,
    };
    match z.submit(Submit::new(ATTENTION, "attention", &id, "RecordAttention").data(&e)).await {
        Ok(_) => Some(id),
        Err(err) => {
            eprintln!("attention: {err}");
            None
        }
    }
}

fn rand_part() -> u64 {
    use std::hash::{BuildHasher, Hasher};
    let mut h = std::collections::hash_map::RandomState::new().build_hasher();
    h.write_u128(crate::clock::system_now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0));
    h.finish()
}

/// Your reason for a changed decision (optional; at most 500 characters).
pub async fn reason(z: &Zetlyn, id: &str, reason: &str) -> Result<(), kernable::BoxError> {
    let r = reason.trim();
    if r.is_empty() {
        return Ok(());
    }
    let e = AttentionReasoned { reason: r.chars().take(500).collect(), at: now() };
    match z.submit(Submit::new(ATTENTION, "attention", id, "GiveReason").data(&e)).await? {
        kernable::Outcome::Committed(_) => Ok(()),
        kernable::Outcome::Rejected(r) => Err(r.message.into()),
    }
}

#[derive(Default, Serialize)]
pub struct Counts {
    pub interruptions: u32,
    pub decisions: u32,
    pub reading: u32,
    pub seconds: u32,
    pub confirmed: u32,
    pub changed: u32,
}

impl Counts {
    fn add(&mut self, s: &AttentionSpent) {
        match s.kind.as_str() {
            "interruption" => self.interruptions += 1,
            "decision" => self.decisions += 1,
            _ => self.reading += 1,
        }
        self.seconds += s.seconds;
        match s.verdict.as_str() {
            "confirmed" => self.confirmed += 1,
            "changed" => self.changed += 1,
            _ => {}
        }
    }
}

/// Every ask since `since`, oldest first (for Activity: what you decided).
pub async fn since(z: &Zetlyn, since: i64) -> Result<Vec<Spent>, kernable::BoxError> {
    Ok(serde_json::from_value(crate::domain::ask(&z.kernable, Query::new(ATTENTION, "Attention").data(json!({ "since": since }))).await?)?)
}

/// The attention page: the last `days` days, in total, per task and per kind of ask, with the
/// reasons you gave and the latest asks.
pub async fn summary(z: &Zetlyn, days: i64) -> Result<Value, kernable::BoxError> {
    let since = now() - days.clamp(1, 365) * 86400;
    let list: Vec<Spent> = serde_json::from_value(crate::domain::ask(&z.kernable, Query::new(ATTENTION, "Attention").data(json!({ "since": since }))).await?)?;
    let o = crate::domain::overview(z).await?;
    let mut total = Counts::default();
    let mut by_task: BTreeMap<String, Counts> = BTreeMap::new();
    let mut by_ask: BTreeMap<String, Counts> = BTreeMap::new();
    for s in &list {
        total.add(&s.e);
        by_task.entry(s.e.task.clone()).or_default().add(&s.e);
        by_ask.entry(s.e.ask.clone()).or_default().add(&s.e);
    }
    let name = |t: &str| if t.is_empty() { "Not about one task".to_string() } else { o["mandates"][t]["name"].as_str().unwrap_or(t).to_string() };
    let area = |t: &str| o["mandates"][t]["space"].as_str().and_then(|a| o["spaces"][a]["name"].as_str()).unwrap_or("").to_string();
    let mut tasks: Vec<Value> = by_task.into_iter().map(|(t, c)| json!({ "task": t, "name": name(&t), "area": area(&t), "counts": c })).collect();
    tasks.sort_by_key(|t| std::cmp::Reverse(t["counts"]["seconds"].as_u64().unwrap_or(0)));
    let asks: Vec<Value> = by_ask
        .into_iter()
        .map(|(a, c)| {
            let (_, kind, seconds, label) = ask(&a).unwrap_or(("", "", 0, ""));
            json!({ "ask": a, "kind": kind, "estimate": seconds, "label": label, "counts": c })
        })
        .collect();
    let reasons: Vec<Value> = list.iter().rev().filter(|s| !s.reason.is_empty()).take(50).map(|s| json!({ "at": s.e.at, "task": name(&s.e.task), "what": s.e.what, "ask": s.e.ask, "reason": s.reason })).collect();
    let recent: Vec<Value> = list
        .iter()
        .rev()
        .take(100)
        .map(|s| json!({ "id": s.id, "at": s.e.at, "ask": s.e.ask, "kind": s.e.kind, "label": ask(&s.e.ask).map(|a| a.3).unwrap_or(""), "what": s.e.what, "task": name(&s.e.task), "seconds": s.e.seconds, "verdict": s.e.verdict, "channel": s.e.channel, "reason": s.reason }))
        .collect();
    Ok(json!({ "days": days, "since": since, "total": total, "tasks": tasks, "asks": asks, "reasons": reasons, "recent": recent, "estimates": ASKS.iter().map(|a| json!({ "ask": a.0, "kind": a.1, "seconds": a.2, "label": a.3 })).collect::<Vec<_>>() }))
}
