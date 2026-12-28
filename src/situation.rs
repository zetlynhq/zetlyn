//! The attention layer (PRODUCT.md §7.1, "Calm Delegation UX"): shared logic, in code, that turns
//! Zetlyn's whole state into what the person should see now. Not a screen and not an agent.
//!
//! - **Routing:** every candidate gets a level and a reason: interrupt now, needs you, next
//!   briefing, background, history only. Only code decides; confirmed dates win.
//! - **Attention contract:** every open loop has a defined next handling (a check, an awaited
//!   event, an escalation or a pause). Seen is not resolved.
//! - **Coverage:** whether Zetlyn can confirm it has everything in view, never "all fine" for
//!   want of news.
//! - **Perspectives:** Taken care of, Ahead, the week in review.
//! - **Presence:** normal, focused, away, back. It changes what is shown, never rights or duties.

use std::{
    collections::{BTreeMap, HashMap, HashSet},
    sync::{Arc, Mutex},
};

use kernable::{Domain, NewEvent, Query, Rejected, Submit};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{
    domain::{self, ATTENTION, Zetlyn},
    flows,
    needs::Need,
    world::{self, Loop, ThingView},
};

/* ---------- routing ---------- */

/// A need with its level and the reason, in words ("always explainable").
#[derive(Serialize)]
pub struct Routed {
    #[serde(flatten)]
    pub need: Need,
    /// `interrupt`, `needs_you`, `next_briefing`.
    pub level: &'static str,
    pub why: String,
}

/// Kinds of things whose confirmed date is yours to keep: when it comes, it interrupts.
const YOURS: [&str; 4] = ["commitment", "decision", "agreement", "opportunity"];

/// The level of a need, and why. Code only: the model never moves anything down.
pub fn route(n: &Need, loops: &HashMap<String, Loop>) -> (&'static str, String) {
    match n.kind {
        "due" => {
            let l = n.refs["thing"].as_str().and_then(|t| loops.get(t));
            match l {
                Some(l) if YOURS.contains(&l.kind.as_str()) && l.days.is_some_and(|d| d <= 0) => {
                    ("interrupt", format!("A date you confirmed is {}.", if l.days == Some(0) { "today".to_string() } else { format!("{} day(s) past", -l.days.unwrap_or(0)) }))
                }
                // A contract one week before the last day to give notice: the second reminder, with a
                // notification (decided 2026-12-28, M2 2.6).
                Some(l) if l.kind == "agreement" && l.days.is_some_and(|d| d <= 7) => ("interrupt", format!("{} left to give notice.", match l.days { Some(1) => "One day".to_string(), Some(7) => "One week".into(), d => format!("{} days", d.unwrap_or(0)) })),
                Some(l) if l.next.is_empty() => ("needs_you", format!("Its date comes within its lead time{}.", if l.by.is_empty() { String::new() } else { format!(" ({})", l.by) })),
                _ => ("needs_you", "You asked to be reminded today.".into()),
            }
        }
        "follow_up" => ("needs_you", "What you wait for has not come: a follow-up is ready, you send it.".into()),
        "stuck" => ("needs_you", "Two follow-ups and still nothing: only you decide what now.".into()),
        "closed" => ("needs_you", "A mail closed it; say so if it was wrong.".into()),
        "raise" => ("needs_you", "Only you give it more room.".into()),
        "shared_due" => ("needs_you", "A date or task in a shared matter is close.".into()),
        "shared" => ("next_briefing", "Others changed a shared matter; nothing waits on you.".into()),
        "meet" => ("needs_you", "Answers came to your invitation; only you fix the time.".into()),
        "sovereign_failed" => ("needs_you", "A check before sending failed, so nothing left this computer; only you can fix the provider's settings.".into()),
        "unusual" => ("needs_you", "A debit worth a look in your bank statements; only you know whether it is right.".into()),
        "unpaid" => ("needs_you", "A bill's due date has passed and no booking pays it.".into()),
        "recurring" => ("next_briefing", "Found in your statements; nothing waits on it.".into()),
        "disagree" => ("needs_you", "Two of your mails or documents say different things; only you know which is right.".into()),
        "problem" => ("needs_you", "Something went wrong; what depends on it waits until it is fixed.".into()),
        "answer" => ("needs_you", "Only you can answer this; the case waits for you.".into()),
        "approve" => ("needs_you", "Nothing runs until you approve it.".into()),
        "proposal" => ("needs_you", "A change waits for your yes.".into()),
        "agent" => ("needs_you", "Only you decide what Zetlyn tells another agent.".into()),
        "agent_answer" => ("needs_you", "An answer you asked another agent for has come.".into()),
        // Anyone can leave one (within limits): it waits for the briefing, never interrupts.
        "portrait_message" => ("next_briefing", "A message left on your public profile; answering is yours, when you like.".into()),
        "learned" => ("next_briefing", "To confirm when you have a moment; knowing never makes Zetlyn act.".into()),
        "ready" => ("next_briefing", "An offer to save your attention; nothing waits on it.".into()),
        _ => ("next_briefing", "New results to look at; nothing waits on them.".into()),
    }
}

pub async fn routed(z: &Zetlyn) -> Result<Vec<Routed>, kernable::BoxError> {
    let w = world::get(z).await?;
    let loops: HashMap<String, Loop> = world::open_loops(&w, world::today_days()).into_iter().map(|l| (l.id.clone(), l)).collect();
    let mut out: Vec<Routed> = crate::needs::gather(z)
        .await?
        .into_iter()
        .map(|n| {
            let (level, why) = route(&n, &loops);
            Routed { need: n, level, why }
        })
        .collect();
    let rank = |l: &str| match l {
        "interrupt" => 0,
        "needs_you" => 1,
        _ => 2,
    };
    // Stable: within a level, the order needs gave (most pressing kind first).
    out.sort_by_key(|r| rank(r.level));
    Ok(out)
}

/* ---------- the attention contract ---------- */

/// How Zetlyn handles an open loop: derived, never filled in by you.
#[derive(Clone, Debug, Serialize)]
pub struct Contract {
    /// What is expected to come of it.
    pub expected: String,
    /// Where it stands, in words.
    pub state: String,
    /// Who has the ball: you, others, Zetlyn.
    pub holder: &'static str,
    /// By when (YYYY-MM-DD), if a date is known.
    pub by: String,
    /// The next check (YYYY-MM-DD); empty only while it waits for an event.
    pub next_check: String,
    /// The next handling, in words: never empty.
    pub handling: String,
    pub inform: String,
    pub escalate: String,
    pub close: String,
}

/// Every how many days an open loop without a date comes up again, in the week in review.
pub const ROLLING: i64 = 14;

pub fn contract(t: &ThingView, l: &Loop, today: i64) -> Contract {
    let finished: Vec<&str> = world::states(&t.kind).iter().copied().filter(|s| world::FINISHED.contains(s)).collect();
    let key = world::key_date(t);
    let next = world::parse_day(&t.next);
    let lead = world::lead(&t.kind);
    // The next check: your "Later" date; else its key date less the lead time; else, without any
    // date, every two weeks from when it was learned (in the week in review).
    let (check, handling) = if let Some(n) = next {
        if n <= today {
            (Some(today), format!("It needs you now: you asked to be reminded {}.", human(n, today)))
        } else {
            (Some(n), format!("Zetlyn brings it back {}, as you asked.", human(n, today)))
        }
    } else if let Some((d, why)) = &key {
        let c = d - lead;
        if l.due_now {
            (Some(today), format!("It needs you now: {why} {}.", human(*d, today)))
        } else if c < today {
            // A check that has passed is never left standing: what holds it back is said.
            (Some(today), if t.new { format!("Its date passed ({why} {}). Confirm it is right, and it goes to Needs you.", human(*d, today)) } else { format!("Its date passed ({why} {}); it comes to Needs you.", human(*d, today)) })
        } else {
            (Some(c), format!("Zetlyn checks it {} ({why} {}).", human(c, today), human(*d, today)))
        }
    } else if !t.condition.is_empty() {
        (None, format!("Zetlyn waits for: {}.", t.condition))
    } else {
        let from = t.at.div_euclid(86_400);
        let k = ((today - from) as f64 / ROLLING as f64).ceil().max(1.0) as i64;
        let c = from + k * ROLLING;
        (Some(c), format!("No date yet: it comes up in your week in review around {}.", human(c, today)))
    };
    let holder = l.ball;
    let state = match (t.kind.as_str(), holder) {
        ("waiting", _) => "Waiting for others".to_string(),
        (_, "zetlyn") => "Zetlyn looks after it".into(),
        (_, "you") => format!("Open with you ({})", t.state),
        _ => t.state.clone(),
    };
    Contract {
        expected: if t.note.is_empty() { t.name.clone() } else { t.note.clone() },
        state,
        holder,
        by: key.as_ref().map(|(d, _)| world::day_string(*d)).unwrap_or_default(),
        next_check: check.map(world::day_string).unwrap_or_default(),
        handling,
        inform: match t.kind.as_str() {
            "waiting" => "When it arrives, or when its date passes without it.".into(),
            "agreement" => "Before the last day to give notice.".into(),
            "routine" | "asset" => "When it is due again.".into(),
            _ => "When its date comes near.".into(),
        },
        escalate: match &key {
            Some((d, _)) => format!("If it is still open {}, it goes to Needs you.", human(*d, today)),
            None => "If it stays open, it comes up in your week in review.".into(),
        },
        close: if finished.is_empty() { "When you say it is done.".into() } else { format!("When it is {}.", finished.join(" or ")) },
    }
}

/* ---------- presence ---------- */

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PresenceSet {
    /// `normal`, `focus`, `away`.
    pub mode: String,
    /// For `away`: until when (YYYY-MM-DD); empty: until you say.
    #[serde(default)]
    pub until: String,
    pub at: i64,
}

#[derive(Clone, Default, Serialize)]
struct PresenceView {
    mode: String,
    until: String,
    since: i64,
    /// When the last absence began, for "while you were away".
    away_since: i64,
}

pub fn register(d: &Domain) {
    let a = d.aggregate("presence", Value::Null);
    a.apply("PresenceSet", |_s, _e: PresenceSet, _evt, _ctx| {});
    a.command("SetPresence", |_s, e: PresenceSet, _cmd, _ctx| {
        if !matches!(e.mode.as_str(), "normal" | "focus" | "away") {
            return Err(Rejected::new("a mode is normal, focus or away"));
        }
        if !e.until.is_empty() && world::parse_day(&e.until).is_none() {
            return Err(Rejected::new("until: a date like 2027-01-06"));
        }
        Ok(vec![NewEvent::new("PresenceSet", e)])
    });
    let view: Arc<Mutex<PresenceView>> = Arc::default();
    let rm = d.read_model("presence");
    let v = Arc::clone(&view);
    rm.on("PresenceSet", move |e: PresenceSet, _evt, _ctx| {
        let mut g = v.lock().unwrap();
        if e.mode == "away" && g.mode != "away" {
            g.away_since = e.at;
        }
        g.mode = e.mode;
        g.until = e.until;
        g.since = e.at;
        async { Ok(()) }
    });
    let v = Arc::clone(&view);
    rm.query("Presence", move |_q: Value, _qry, _ctx| {
        let g = serde_json::to_value(&*v.lock().unwrap());
        async move { Ok(g?) }
    });
}

pub async fn set_presence(z: &Zetlyn, mode: &str, until: &str) -> Result<(), kernable::BoxError> {
    let e = PresenceSet { mode: mode.into(), until: until.into(), at: now() };
    match z.submit(Submit::new(ATTENTION, "presence", "you", "SetPresence").data(&e)).await? {
        kernable::Outcome::Committed(_) => Ok(()),
        kernable::Outcome::Rejected(r) => Err(r.message.into()),
    }
}

/// The mode in effect: `normal`, `focus`, `away`, or `back` (an absence whose end has passed, until
/// you say you are back). With the start of the last absence.
pub async fn presence(z: &Zetlyn) -> (String, String, i64) {
    let v = crate::domain::ask(&z.kernable, Query::new(ATTENTION, "Presence")).await.unwrap_or(Value::Null);
    let mode = v["mode"].as_str().filter(|m| !m.is_empty()).unwrap_or("normal").to_string();
    let until = v["until"].as_str().unwrap_or("").to_string();
    let away_since = v["away_since"].as_i64().unwrap_or(0);
    if mode == "away" && world::parse_day(&until).is_some_and(|u| u < world::today_days()) {
        return ("back".into(), until, away_since);
    }
    (mode, until, away_since)
}

/// What a mode shows of the routed needs: interrupts always; in focus only problems and what is
/// due; away only interrupts. The rest is held back, never dropped.
pub fn shown_in(mode: &str, r: &Routed) -> bool {
    match (mode, r.level) {
        (_, "interrupt") => true,
        ("away", _) => false,
        ("focus", "needs_you") => matches!(r.need.kind, "problem" | "due"),
        (_, "needs_you") => true,
        _ => false,
    }
}

/* ---------- coverage ---------- */

#[derive(Serialize)]
pub struct Source {
    pub name: String,
    /// `ok`, `stale`, `problem`, `off`, `unused`.
    pub status: &'static str,
    pub note: String,
    pub last: Option<i64>,
}

/// Can you rely on Zetlyn having everything in view right now? Confirmed only from fresh checks.
pub async fn coverage(z: &Zetlyn) -> Result<Value, kernable::BoxError> {
    let o = domain::overview(z).await?;
    let now = now();
    let last_runs = crate::blocks::last_runs(z).await.unwrap_or_default();
    let mut total = 0;
    let mut working = 0;
    let mut paused = vec![];
    let mut late = vec![];
    for (id, m) in o["mandates"].as_object().into_iter().flatten() {
        total += 1;
        let name = m["name"].as_str().unwrap_or(id).to_string();
        if m["paused"].as_bool() == Some(true) {
            paused.push(name);
            continue;
        }
        let Ok(Some(flow)) = serde_json::from_value::<Option<flows::Flow>>(m["flow"].clone()) else { continue };
        if !flows::missing(&flow).is_empty() {
            continue;
        }
        working += 1;
        // A scheduled run that should have happened over ten minutes ago and did not: a late check.
        if let Some(seg) = flow.segments.first().filter(|s| s.input == "tick") {
            if let Some(last) = last_runs.get(id) {
                let due = crate::blocks::next_run(seg, Some(*last));
                if due < now - 600 {
                    late.push(json!({ "mandate": id, "name": name, "since": due }));
                }
            }
        }
    }
    let w = world::get(z).await?;
    let loops = world::open_loops(&w, world::today_days());
    let problems = crate::problems::list(z, None).await.unwrap_or_default();
    let mut sources = vec![];
    // Mail: each connection's cycle; a look older than twice the longest cycle is not confirmed.
    let mails: Vec<_> = crate::intake::of_kind(z, "mail").await.unwrap_or_default().into_iter().filter(|c| c.set.on).collect();
    if mails.is_empty() {
        sources.push(Source { name: "Mail".into(), status: "unused", note: "No mail connection is on.".into(), last: None });
    } else {
        let look = crate::access::look(crate::access::MAIL);
        let longest = mails.iter().map(|c| i64::from(c.set.every_minutes) * 60).max().unwrap_or(300);
        let bad = mails.iter().find(|c| c.ok == Some(false));
        let (status, note) = if let Some(c) = bad {
            ("problem", c.problems.first().map(|p| p.message.clone()).unwrap_or_else(|| "It cannot be read.".into()))
        } else if !crate::access::allowed(crate::access::MAIL) {
            ("off", "Its access is off.".into())
        } else {
            match &look {
                Some(l) if now - l.at <= 2 * longest + 120 => ("ok", l.note.clone()),
                Some(l) => ("stale", format!("Not checked since {}; Zetlyn cannot confirm what is new.", ago(now - l.at))),
                None => ("stale", "No check yet since Zetlyn started; the first comes within a minute.".into()),
            }
        };
        sources.push(Source { name: "Mail".into(), status, note, last: look.map(|l| l.at) });
    }
    // Calendar: read when needed; confirmed if the Calendar app can be read now.
    let cal_on = !crate::calendar::by_area(z).await.is_empty();
    if !cal_on {
        sources.push(Source { name: "Calendar".into(), status: "unused", note: "No calendar connection reads a calendar.".into(), last: None });
    } else {
        let look = crate::access::look(crate::access::CALENDAR);
        // Google and calendar links: their last read must have worked (use case C15, 2026-12-25: a
        // calendar Google no longer gave was still "confirmed"). The Calendar app is asked only
        // if a connection reads it.
        let cals: Vec<_> = crate::intake::of_kind(z, "calendar").await.unwrap_or_default().into_iter().filter(|c| c.set.on).collect();
        let failing = cals.iter().find(|c| c.set.type_ != crate::connections::MACOS_CALENDAR && (c.ok == Some(false) || crate::intake::signed_out(c).is_some()));
        let app = cals.iter().any(|c| c.set.type_ == crate::connections::MACOS_CALENDAR);
        let readable = if app { tokio::task::spawn_blocking(crate::calendar::calendars).await.ok().map(|r| r.map(|_| ())) } else { Some(Ok(())) };
        let (status, note) = match readable {
            _ if !crate::access::allowed(crate::access::CALENDAR) => ("off", "Its access is off.".to_string()),
            _ if failing.is_some() => {
                let c = failing.unwrap();
                let why = crate::intake::signed_out(c).or_else(|| c.problems.first().map(|p| p.message.clone())).unwrap_or_else(|| "its last read failed".into());
                ("problem", format!("“{}” could not be read: {why}. What it showed before is not confirmed.", c.set.name))
            }
            Some(Ok(())) => ("ok", "Read when needed: for the briefing and before answers.".to_string()),
            Some(Err(e)) => ("problem", if e.contains("unable to open") { "It cannot be read: Full Disk Access is missing.".to_string() } else { e }),
            None => ("problem", "It cannot be read.".to_string()),
        };
        sources.push(Source { name: "Calendar".into(), status, note, last: look.map(|l| l.at) });
    }
    // Feeds and web pages: a mandate's feed that keeps failing is not reachable.
    for p in problems.iter().filter(|p| p.opened.kind == "failed") {
        let name = o["mandates"][&p.opened.mandate]["name"].as_str().unwrap_or(&p.opened.mandate).to_string();
        sources.push(Source { name: format!("Source of {name}"), status: "problem", note: format!("Not reachable since {} ago: {}", ago(now - p.since), first_sentence(&p.opened.detail)), last: Some(p.since) });
    }
    let unconfirmed: Vec<&Source> = sources.iter().filter(|s| matches!(s.status, "stale" | "problem")).collect();
    let confirmed = unconfirmed.is_empty() && late.is_empty();
    Ok(json!({
        "confirmed": confirmed,
        "headline": if confirmed { "Zetlyn is looking after things." } else { "Zetlyn cannot confirm everything right now." },
        "reason": unconfirmed.first().map(|s| format!("{}: {}", s.name, s.note)).or_else(|| late.first().map(|l| format!("{} did not run when it should have.", l["name"].as_str().unwrap_or("")))).unwrap_or_default(),
        "mandates": { "total": total, "working": working, "paused": paused },
        "loops": loops.len(),
        "late": late,
        "problems": problems.len(),
        "sources": sources,
        "at": now,
    }))
}

/* ---------- Taken care of ---------- */

#[derive(Serialize)]
pub struct Matter {
    pub id: String,
    /// `loop` or `mandate`.
    pub kind: &'static str,
    pub title: String,
    /// What kind of thing, in words.
    pub what: String,
    /// `needs_you`, `running`, `waiting`, `watched`, `paused`.
    pub group: &'static str,
    pub state: String,
    pub who: String,
    pub next: String,
    pub views: Vec<String>,
    pub area: String,
    pub go: String,
}

pub async fn care(z: &Zetlyn) -> Result<Vec<Matter>, kernable::BoxError> {
    let o = domain::overview(z).await?;
    let w = world::get(z).await?;
    let today = world::today_days();
    let mut out = vec![];
    for l in world::open_loops(&w, today) {
        let Some(t) = w.things.get(&l.id) else { continue };
        let c = contract(t, &l, today);
        let group = if l.due_now { "needs_you" } else { match l.ball { "others" => "waiting", "zetlyn" => "running", _ => "watched" } };
        out.push(Matter {
            id: l.id.clone(),
            kind: "loop",
            title: l.name.clone(),
            what: kind_word(&t.kind).into(),
            group,
            state: c.state,
            who: match l.ball { "others" => "Others".into(), "zetlyn" => "Zetlyn".into(), _ => "You, Zetlyn watches the date".into() },
            next: c.handling,
            views: t.views.clone(),
            area: t.area.clone(),
            go: format!("/world/{}", l.id),
        });
    }
    let waiting: HashMap<String, usize> = flows::items(z, json!({ "status": "waiting" })).await?.into_iter().fold(HashMap::new(), |mut m, i| {
        *m.entry(i.mandate).or_default() += 1;
        m
    });
    let problems: Vec<String> = crate::problems::list(z, None).await.unwrap_or_default().into_iter().map(|p| p.opened.mandate).collect();
    let last_runs = crate::blocks::last_runs(z).await.unwrap_or_default();
    for (id, m) in o["mandates"].as_object().into_iter().flatten() {
        let flow = serde_json::from_value::<Option<flows::Flow>>(m["flow"].clone()).ok().flatten();
        let start = flow.as_ref().and_then(|f| f.segments.first().cloned());
        let w8 = waiting.get(id).copied().unwrap_or(0);
        let probs = problems.iter().filter(|p| *p == id).count();
        let paused = m["paused"].as_bool() == Some(true);
        let group = if paused { "paused" } else if w8 + probs > 0 { "needs_you" } else { "running" };
        let next = match &start {
            Some(s) if s.input == "tick" => format!("Next run {}.", when(crate::blocks::next_run(s, last_runs.get(id).copied()))),
            Some(s) if s.input == "mail" => "With each new mail.".into(),
            Some(s) if s.input == "folder" => "With each new file.".into(),
            Some(_) => "When something comes in.".into(),
            None => "Not set up yet.".into(),
        };
        let state = if paused {
            "Paused: nothing runs".to_string()
        } else if probs > 0 {
            format!("{probs} problem(s)")
        } else if w8 > 0 {
            format!("{w8} wait(s) for your answer")
        } else {
            "Runs as agreed".to_string()
        };
        out.push(Matter {
            id: id.clone(),
            kind: "mandate",
            title: m["name"].as_str().unwrap_or(id).to_string(),
            what: "Mandate".into(),
            group,
            state,
            who: "Zetlyn".into(),
            next,
            views: w.frames.get(id).map(|f| f.views.clone()).unwrap_or_default(),
            area: m["space"].as_str().unwrap_or("default").to_string(),
            go: format!("/mandates/{id}"),
        });
    }
    Ok(out)
}

fn kind_word(kind: &str) -> &'static str {
    match kind {
        "commitment" => "Promise",
        "waiting" => "Waiting for",
        "decision" => "Decision",
        "agreement" => "Contract",
        "asset" => "Something you own",
        "routine" => "Routine",
        "opportunity" => "Opportunity",
        _ => "Matter",
    }
}

/// How close a date must be to show on Today even beyond its three cards: today, tomorrow and the
/// day after (overdue ones too).
pub const CLOSE_DAYS: i64 = 2;

/// Of Ahead's dates (promises, notice periods, what you wait for), those close at hand that no card
/// shows (`carded`: their pages), and the first date after them, each with its day in words.
fn close_and_next(ahead: &[AheadItem], carded: &HashSet<String>, today: i64, off: i64) -> (Vec<Value>, Value) {
    let item = |a: &AheadItem, d: i64| json!({ "title": a.title, "day": human(d, today), "note": a.note, "go": a.go, "overdue": d < today });
    let mut close = vec![];
    let mut next = Value::Null;
    for a in ahead.iter().filter(|a| a.kind == "date" && a.at != 0 && !carded.contains(&a.go)) {
        let d = (a.at + off).div_euclid(86_400);
        if d <= today + CLOSE_DAYS {
            close.push(item(a, d));
        } else if next.is_null() {
            next = item(a, d);
        }
    }
    (close, next)
}

/* ---------- Ahead ---------- */

#[derive(Serialize)]
pub struct AheadItem {
    /// `overdue`, `today`, `week`, `month`, `later`, `undated`.
    pub when: &'static str,
    /// Unix seconds of its moment (0: no date).
    pub at: i64,
    pub title: String,
    /// `appointment`, `reminder`, `date`, `result`, `waiting`.
    pub kind: &'static str,
    pub note: String,
    pub go: String,
    /// Another appointment it overlaps with (its title), if any.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub clash: String,
}

pub async fn ahead(z: &Zetlyn) -> Result<Vec<AheadItem>, kernable::BoxError> {
    let today = world::today_days();
    let off = crate::briefing::utc_offset();
    let start = today * 86_400 - off;
    let bucket = |d: i64| if d < today { "overdue" } else if d == today { "today" } else if d <= today + 7 { "week" } else if d <= today + 30 { "month" } else { "later" };
    let mut out = vec![];
    // Appointments: today and the next seven days (reminders only today).
    let ids: Vec<String> = crate::calendar::by_area(z).await.into_values().flatten().collect();
    if !ids.is_empty() && crate::access::allowed(crate::access::CALENDAR) {
        if let Some(events) = week_of(z, &ids, start).await {
            let mut clash: std::collections::HashMap<usize, String> = Default::default();
            for (i, j) in crate::calendar::clashes(&events) {
                clash.entry(i).or_insert_with(|| events[j].title.trim().to_string());
                clash.entry(j).or_insert_with(|| events[i].title.trim().to_string());
            }
            for (k, e) in events.into_iter().enumerate().filter(|(_, e)| !e.reminder || e.start < start + 86_400) {
                let d = (e.start + off).div_euclid(86_400);
                out.push(AheadItem {
                    when: bucket(d),
                    at: e.start,
                    title: e.title.trim().to_string(),
                    kind: if e.reminder { "reminder" } else { "appointment" },
                    note: if e.all_day { "all day".into() } else { crate::briefing::clock(e.start) },
                    go: String::new(),
                    clash: clash.get(&k).cloned().unwrap_or_default(),
                });
            }
        }
    }
    // Your world's dates: promises, what you wait for, notice periods, routines.
    let w = world::get(z).await?;
    for l in world::open_loops(&w, today) {
        let Some(t) = w.things.get(&l.id) else { continue };
        match world::key_date(t) {
            Some((d, why)) => out.push(AheadItem { when: bucket(d), at: d * 86_400 - off, title: l.name.clone(), kind: "date", note: why, go: format!("/world/{}", l.id), clash: String::new() }),
            None => out.push(AheadItem {
                when: "undated",
                at: 0,
                title: l.name.clone(),
                kind: "waiting",
                note: if t.condition.is_empty() { kind_word(&t.kind).to_lowercase() } else { t.condition.clone() },
                go: format!("/world/{}", l.id),
                clash: String::new(),
            }),
        }
    }
    // Expected results: each scheduled mandate's next run within the week, once a day at most.
    let o = domain::overview(z).await?;
    let last_runs = crate::blocks::last_runs(z).await.unwrap_or_default();
    for (id, m) in o["mandates"].as_object().into_iter().flatten() {
        if m["paused"].as_bool() == Some(true) {
            continue;
        }
        let Ok(Some(flow)) = serde_json::from_value::<Option<flows::Flow>>(m["flow"].clone()) else { continue };
        let Some(seg) = flow.segments.first().filter(|s| s.input == "tick" && (s.at.is_some() || s.every_minutes.unwrap_or(0) >= 720)) else { continue };
        let n = crate::blocks::next_run(seg, last_runs.get(id).copied());
        let d = (n + off).div_euclid(86_400);
        if d <= today + 7 {
            out.push(AheadItem { when: bucket(d), at: n, title: m["name"].as_str().unwrap_or(id).to_string(), kind: "result", note: format!("expected result, {}", crate::briefing::clock(n)), go: format!("/mandates/{id}"), clash: String::new() });
        }
    }
    out.sort_by_key(|i| (i.at == 0, i.at));
    Ok(out)
}

/// The next eight days' appointments, read at most every ten minutes (Today asks often; each read
/// is recorded once, not on every page load). Read again when the calendars or the day change.
type WeekCache = Option<(i64, String, Vec<crate::calendar::Event>)>;
static WEEK: std::sync::OnceLock<Mutex<WeekCache>> = std::sync::OnceLock::new();

/// "Refresh" on Today: Ahead reads the calendars again instead of its copy of up to ten minutes
/// (use case C9: an appointment cancelled at Google stayed in Ahead).
pub fn forget_week() {
    if let Some(c) = WEEK.get() {
        *c.lock().unwrap() = None;
    }
}

async fn week_of(z: &Zetlyn, ids: &[String], start: i64) -> Option<Vec<crate::calendar::Event>> {
    let cache = WEEK.get_or_init(Mutex::default);
    let key = format!("{start}|{}", ids.join(","));
    if let Some((at, k, ev)) = cache.lock().unwrap().as_ref() {
        if *k == key && now() - at < 600 {
            return Some(ev.clone());
        }
    }
    crate::calendar::fresh(z, ids).await;
    let ids2 = ids.to_vec();
    let events = tokio::task::spawn_blocking(move || crate::calendar::events(&ids2, start, start + 8 * 86_400)).await.ok()?.ok()?;
    crate::calendar::record_use(z, ids, &events, "used the next 7 days' appointments for Ahead", "Ahead", true).await;
    *cache.lock().unwrap() = Some((now(), key, events.clone()));
    Some(events)
}

/* ---------- the week in review ---------- */

pub async fn review(z: &Zetlyn, days: i64) -> Result<Value, kernable::BoxError> {
    let now = now();
    let since = now - days * 86_400;
    let items = flows::items(z, json!({})).await?;
    let recent: Vec<_> = items.iter().filter(|i| i.at >= since).collect();
    let done = recent.iter().filter(|i| i.status == "done").count();
    let results = crate::results::list(z, None, None).await?.into_iter().filter(|r| r.kept.at >= since).collect::<Vec<_>>();
    let att = crate::attention::summary(z, days).await?;
    let problems = crate::problems::list(z, None).await.unwrap_or_default().len();
    let o = domain::overview(z).await?;
    let name = |m: &str| o["mandates"][m]["name"].as_str().unwrap_or(m).to_string();
    // What changed: results per mandate.
    let mut per: BTreeMap<String, usize> = BTreeMap::new();
    for r in &results {
        *per.entry(r.kept.mandate.clone()).or_default() += 1;
    }
    let changed: Vec<String> = per.iter().map(|(m, n)| format!("{}: {n} new result(s)", name(m))).collect();
    // What matters next week.
    let next: Vec<String> = ahead(z).await.unwrap_or_default().into_iter().filter(|a| matches!(a.when, "overdue" | "today" | "week") && !matches!(a.kind, "appointment" | "reminder")).take(8).map(|a| format!("{} ({}{})", a.title, a.note, if a.when == "overdue" { ", overdue" } else { "" })).collect();
    // What you could hand over: what you looked at by hand three times or more.
    let mut looks: HashMap<(String, String), u32> = HashMap::new();
    for r in att["recent"].as_array().into_iter().flatten() {
        if r["kind"] == "reading" && r["task"].as_str().is_some_and(|t| t != "Not about one task") {
            *looks.entry((r["task"].as_str().unwrap_or("").to_string(), r["label"].as_str().unwrap_or("").to_string())).or_default() += 1;
        }
    }
    let mut hand: Vec<String> = looks
        .into_iter()
        .filter(|(_, n)| *n >= 3)
        .map(|((task, label), n)| format!("You looked at “{task}” by hand {n} times ({}). Zetlyn could tell you only when something changes.", label.to_lowercase()))
        .collect();
    hand.sort();
    // Open loops without a date that came up again (the rolling check).
    let w = world::get(z).await?;
    let today = world::today_days();
    let still: Vec<String> = world::open_loops(&w, today)
        .into_iter()
        .filter(|l| l.days.is_none() && l.next.is_empty())
        .filter_map(|l| {
            let t = w.things.get(&l.id)?;
            let age = today - t.at.div_euclid(86_400);
            (age >= ROLLING).then(|| format!("{} (open for {age} days)", l.name))
        })
        .collect();
    Ok(json!({
        "days": days,
        "processed": recent.len(),
        "done": done,
        "results": results.len(),
        "decisions": att["total"]["decisions"],
        "problems": problems,
        "changed": changed,
        "next": next,
        "hand_over": hand,
        "still_open": still,
    }))
}

/* ---------- What I did ---------- */

/// What Zetlyn did across every mandate, per day and mandate, newest first: kept, answered,
/// failed, ran. Each line leads to the mandate's own record (level 3).
pub async fn did(z: &Zetlyn, days: i64) -> Result<Value, kernable::BoxError> {
    let since = now() - days * 86_400;
    let off = crate::briefing::utc_offset();
    let o = domain::overview(z).await?;
    let name = |m: &str| o["mandates"][m]["name"].as_str().unwrap_or(m).to_string();
    // (day, mandate) → counts and a few titles
    let mut by: BTreeMap<(i64, String), (usize, usize, usize, usize, usize, Vec<String>)> = BTreeMap::new();
    let mut late: BTreeMap<(i64, String), String> = BTreeMap::new();
    for i in flows::items(z, json!({})).await?.into_iter().filter(|i| i.at >= since) {
        if let Some(d) = i.data["late_since"].as_str() {
            late.insert(((i.at + off).div_euclid(86_400), i.mandate.clone()), d.to_string());
        }
        let e = by.entry(((i.at + off).div_euclid(86_400), i.mandate.clone())).or_default();
        match (i.kind.as_str(), i.status.as_str()) {
            ("tick", _) => e.0 += 1,
            (_, "done") => e.1 += 1,
            (_, "failed" | "late") => e.2 += 1,
            (_, "sorted out" | "declined") => e.3 += 1,
            _ => {}
        }
    }
    for r in crate::results::list(z, None, None).await?.into_iter().filter(|r| r.kept.at >= since) {
        let e = by.entry(((r.kept.at + off).div_euclid(86_400), r.kept.mandate.clone())).or_default();
        e.4 += 1;
        if e.5.len() < 3 {
            e.5.push(r.kept.title.chars().take(70).collect());
        }
    }
    let mut out: BTreeMap<i64, Vec<Value>> = BTreeMap::new();
    for ((day, m), (runs, done, failed, sorted, kept, titles)) in by {
        let mut parts = vec![];
        if runs > 0 { parts.push(format!("ran {runs} time(s)")); }
        if let Some(d) = late.get(&(day, m.clone())) { parts.push(format!("ran late: missed since {d} while this computer was off")); }
        if kept > 0 { parts.push(format!("kept {kept} result(s)")); }
        if done > 0 { parts.push(format!("finished {done} case(s)")); }
        if sorted > 0 { parts.push(format!("set {sorted} aside as not relevant")); }
        if failed > 0 { parts.push(format!("{failed} failed")); }
        if parts.is_empty() { continue; }
        out.entry(day).or_default().push(json!({ "mandate": m, "name": name(&m), "text": parts.join(", "), "titles": titles, "failed": failed }));
    }
    Ok(json!(out.into_iter().rev().map(|(d, list)| json!({ "day": world::day_string(d), "entries": list })).collect::<Vec<_>>()))
}

/* ---------- Activity: what happened, by day ---------- */

/// What happened in the last `days` days, newest day first: what Zetlyn did (per mandate), what
/// you decided, what passed between your agent and others. `who`: all, zetlyn, you, agents.
pub async fn activity(z: &Zetlyn, days: i64, who: &str) -> Result<Value, kernable::BoxError> {
    let since = now() - days * 86_400;
    let off = crate::briefing::utc_offset();
    let day_of = |t: i64| world::day_string((t + off).div_euclid(86_400));
    let mut by_day: BTreeMap<String, Vec<Value>> = BTreeMap::new();
    if matches!(who, "all" | "zetlyn") {
        for d in did(z, days).await?.as_array().into_iter().flatten() {
            let day = d["day"].as_str().unwrap_or("").to_string();
            for e in d["entries"].as_array().into_iter().flatten() {
                let titles: Vec<String> = e["titles"].as_array().into_iter().flatten().filter_map(|t| t.as_str().map(String::from)).collect();
                by_day.entry(day.clone()).or_default().push(json!({ "at": 0, "who": "zetlyn", "title": e["name"], "detail": format!("{}{}", e["text"].as_str().unwrap_or(""), if titles.is_empty() { String::new() } else { format!(" · {}", titles.join(" · ")) }), "go": format!("/mandates/{}/record", e["mandate"].as_str().unwrap_or("")), "bad": e["failed"].as_u64().unwrap_or(0) > 0 }));
            }
        }
    }
    if matches!(who, "all" | "you") {
        let o = domain::overview(z).await?;
        for s in crate::attention::since(z, since).await.unwrap_or_default() {
            let Some((_, kind, _, label)) = crate::attention::ask(&s.e.ask) else { continue };
            if kind != "decision" {
                continue;
            }
            let task = o["mandates"][&s.e.task]["name"].as_str().unwrap_or("").to_string();
            let mut title = label.to_string();
            if let Some(f) = title.get_mut(0..1) {
                f.make_ascii_uppercase();
            }
            let detail = [s.e.what.clone(), task].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(" · ");
            let go = if s.e.task.is_empty() { String::new() } else { format!("/mandates/{}", s.e.task) };
            by_day.entry(day_of(s.e.at)).or_default().push(json!({ "at": s.e.at, "who": "you", "title": title, "detail": detail, "go": go }));
        }
    }
    if matches!(who, "all" | "agents") {
        for e in crate::a2a::activity(z, since).await {
            by_day.entry(day_of(e["at"].as_i64().unwrap_or(0))).or_default().push(e);
        }
    }
    let mut out = vec![];
    for (day, mut list) in by_day.into_iter().rev() {
        list.sort_by_key(|e| std::cmp::Reverse(e["at"].as_i64().unwrap_or(0)));
        out.push(json!({ "day": day, "entries": list }));
    }
    Ok(json!(out))
}

/* ---------- the whole situation, for Today ---------- */

pub async fn situation(z: &Zetlyn) -> Result<Value, kernable::BoxError> {
    let (mode, until, away_since) = presence(z).await;
    let all = routed(z).await?;
    let interrupt = all.iter().filter(|r| r.level == "interrupt").count();
    let needs = all.iter().filter(|r| r.level == "needs_you").count();
    let briefing: Vec<&Routed> = all.iter().filter(|r| r.level == "next_briefing").collect();
    let shown: Vec<&Routed> = all.iter().filter(|r| shown_in(&mode, r)).collect();
    let held = all.iter().filter(|r| r.level != "next_briefing" && !shown_in(&mode, r)).count();
    let care = care(z).await.unwrap_or_default();
    let mut groups: BTreeMap<&str, usize> = BTreeMap::new();
    for m in &care {
        *groups.entry(m.group).or_default() += 1;
    }
    let ahead = ahead(z).await.unwrap_or_default();
    let mut when: BTreeMap<&str, usize> = BTreeMap::new();
    for a in &ahead {
        *when.entry(a.when).or_default() += 1;
    }
    let today_appointments = ahead.iter().filter(|a| a.when == "today" && a.kind == "appointment").count();
    // Back from an absence: what happened meanwhile.
    let away = if mode == "back" && away_since > 0 {
        let days = ((now() - away_since) / 86_400).max(1);
        Some(review(z, days).await?)
    } else {
        None
    };
    let loops = care.iter().filter(|m| m.kind == "loop").count();
    let mandates = care.iter().filter(|m| m.kind == "mandate").count();
    let while_away = if mode == "away" { while_away(z, &until).await } else { Value::Null };
    // Today never hides anything (MILESTONE M0 0.4): dates close at hand that no card shows yet, and
    // the next date after them, so Today can say "nothing due before …".
    // A matter with a card of its own (due, a follow-up ready, still no answer) is not shown twice.
    let carded: HashSet<String> = all.iter().filter(|r| matches!(r.need.kind, "due" | "follow_up" | "stuck")).filter_map(|r| r.need.refs["thing"].as_str().map(|t| format!("/world/{t}"))).collect();
    let (close, next_date) = close_and_next(&ahead, &carded, world::today_days(), crate::briefing::utc_offset());
    let since = since_look(z).await;
    Ok(json!({
        "presence": { "mode": mode, "until": until, "away_since": away_since },
        "sovereign": crate::sovereign::today(),
        "counts": { "interrupt": interrupt, "needs_you": needs, "next_briefing": briefing.iter().map(|r| if r.need.kind == "results" { r.need.refs["count"].as_u64().unwrap_or(1) as usize } else { 1 }).sum::<usize>(), "held_back": held, "appointments_today": today_appointments },
        "needs": shown,
        "briefing": briefing,
        "care": { "groups": groups, "mandates": mandates, "loops": loops },
        "ahead": when,
        "close": close,
        "next_date": next_date,
        "coverage": coverage(z).await?,
        "away": away,
        "while_away": while_away,
        "since": since,
        // Monday: what Zetlyn took off your hands last week (MILESTONE M0 0.6), instead of Saturday's review.
        "relief_day": weekday() == 0,
        // Zetlyn was off (or the computer slept) and what was checked late (MILESTONE M0 0.3).
        "was_off": crate::uptime::unseen(),
    }))
}

/* ---------- interrupt now ---------- */

/// Every five minutes: what reached "interrupt now" and was not told yet becomes a macOS
/// notification, once, if you turned notifications on (Settings → Notifications). Presence never holds
/// it back; the pause of everything does.
pub fn start(z: Zetlyn) {
    tokio::spawn(async move {
        let mut told: std::collections::HashSet<String> = Default::default();
        loop {
            tokio::time::sleep(std::time::Duration::from_secs(300)).await;
            if crate::access::paused() {
                continue;
            }
            let Ok(o) = domain::overview(&z).await else { continue };
            if !crate::briefing::urgent_notify(&o) {
                continue;
            }
            let Ok(all) = routed(&z).await else { continue };
            let fresh: Vec<(String, String)> = all
                .iter()
                .filter(|r| r.level == "interrupt")
                // A contract's last week is told once, not each day of it.
                .filter(|r| told.insert(format!("{}|{}|{}", r.need.refs["thing"].as_str().unwrap_or(""), r.need.title, if r.need.refs["kind"] == "agreement" && !r.why.contains("past") { "week".to_string() } else { world::today_days().to_string() })))
                .map(|r| (r.need.title.clone(), r.why.clone()))
                .collect();
            // Many at once are one interruption, not many (C17), and it is counted as one.
            if let Some((title, text)) = bundle(&fresh) {
                crate::briefing::notify(&title, &text).await;
                // Paired phones too, woken with an empty push: no content leaves (MILESTONE M0 0.5).
                let _ = crate::devices::wake().await;
                crate::attention::record(&z, "notification", &format!("{} thing(s) that cannot wait", fresh.len()), "", "", "mac").await;
            }
        }
    });
}

/// One notification for what reached "interrupt now" in one look: the thing itself if one, else how
/// many with their names (USE-CASES C17).
pub fn bundle(fresh: &[(String, String)]) -> Option<(String, String)> {
    match fresh {
        [] => None,
        [(title, why)] => Some(("Zetlyn: this cannot wait".into(), format!("{title}. {why}"))),
        many => Some((format!("Zetlyn: {} things cannot wait", many.len()), many.iter().take(4).map(|(t, _)| t.as_str()).collect::<Vec<_>>().join(" · ") + if many.len() > 4 { " · …" } else { "" })),
    }
}

/* ---------- small helpers ---------- */

fn now() -> i64 {
    crate::calendar::unix_now()
}

/// 0 Monday … 6 Sunday, here.
pub fn weekday() -> i64 {
    (world::today_days() + 3).rem_euclid(7)
}

fn ago(secs: i64) -> String {
    match secs {
        s if s < 90 => "a minute".into(),
        s if s < 3600 => format!("{} minutes", s / 60),
        s if s < 2 * 86_400 => format!("{} hours", s / 3600),
        s => format!("{} days", s / 86_400),
    }
}

fn first_sentence(s: &str) -> String {
    s.split_inclusive(['.', '!', '?']).next().unwrap_or(s).trim().to_string()
}

/// A day for people: "today", "tomorrow", "on Mon", "on 18 Dec" (ISO only inside).
fn human(d: i64, today: i64) -> String {
    const M: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    match d - today {
        0 => "today".into(),
        1 => "tomorrow".into(),
        -1 => "yesterday".into(),
        2..=6 => format!("on {}", ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"][((d + 3).rem_euclid(7)) as usize]),
        _ => {
            let s = world::day_string(d);
            let p: Vec<&str> = s.split('-').collect();
            let m = p.get(1).and_then(|m| m.parse::<usize>().ok()).unwrap_or(1);
            let same_year = world::day_string(today).get(..4) == s.get(..4);
            format!("on {} {}{}", p.get(2).map(|d| d.trim_start_matches('0')).unwrap_or(""), M[(m - 1).min(11)], if same_year { String::new() } else { format!(" {}", p[0]) })
        }
    }
}

/// "today 07:30", "Mon 07:30", "18 Dec".
fn when(t: i64) -> String {
    let off = crate::briefing::utc_offset();
    let d = (t + off).div_euclid(86_400) - world::today_days();
    let clock = crate::briefing::clock(t);
    match d {
        0 => format!("today {clock}"),
        1 => format!("tomorrow {clock}"),
        2..=6 => format!("{} {clock}", ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"][((world::today_days() + d + 3).rem_euclid(7)) as usize]),
        _ => world::day_string(world::today_days() + d),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn thing(kind: &str, due: &str, next: &str, condition: &str, at_day: i64) -> ThingView {
        ThingView {
            id: format!("t-{kind}-{due}-{next}-{at_day}"),
            kind: kind.into(),
            name: format!("{kind} thing"),
            note: String::new(),
            condition: condition.into(),
            quote: String::new(),
            area: "default".into(),
            views: vec![],
            due: due.into(),
            notice: if kind == "agreement" { "3 months".into() } else { String::new() },
            every: if matches!(kind, "routine" | "asset") { "every 12 months".into() } else { String::new() },
            life_event: false,
            next: next.into(),
            last: String::new(),
            state: world::states(kind)[0].into(),
            new: false,
            links: vec![],
            from: serde_json::from_value(json!({ "kind": "you" })).unwrap(),
            at: at_day * 86_400,
            sensitive: false,
            conflict: String::new(),
            ..Default::default()
        }
    }

    /// The scale test's core: 500 open loops of every kind and date, and each has a defined next
    /// handling (no open loop without one), and none is routed below "needs you" when it is due.
    #[test]
    fn no_open_loop_without_a_next_handling() {
        let today = world::today_days();
        let kinds = ["commitment", "waiting", "decision", "agreement", "asset", "routine", "opportunity"];
        let mut w = world::World::default();
        for i in 0..500 {
            let k = kinds[i % kinds.len()];
            let due = match i % 5 {
                0 => String::new(),
                1 => world::day_string(today - (i as i64 % 9)),
                2 => world::day_string(today + (i as i64 % 40)),
                3 => world::day_string(today + 400),
                _ => world::day_string(today + 1),
            };
            let next = if i % 11 == 0 { world::day_string(today + 3) } else { String::new() };
            let cond = if i % 13 == 0 { "once the notary answers" } else { "" };
            let t = thing(k, &due, &next, cond, today - (i as i64 % 60));
            w.things.insert(format!("{}-{i}", t.id), ThingView { id: format!("{}-{i}", t.id), ..t });
        }
        let loops = world::open_loops(&w, today);
        assert_eq!(loops.len(), 500);
        let by_id: HashMap<String, Loop> = loops.iter().map(|l| (l.id.clone(), l.clone())).collect();
        for l in &loops {
            let c = contract(&w.things[&l.id], l, today);
            assert!(!c.handling.is_empty(), "{} has no handling", l.id);
            assert!(!c.next_check.is_empty() || c.handling.starts_with("Zetlyn waits for"), "{} has neither a check nor an awaited event", l.id);
            // No check lies in the past.
            assert!(world::parse_day(&c.next_check).is_none_or(|d| d >= today), "{} has a past check {}", l.id, c.next_check);
            if l.due_now {
                let n = Need { kind: "due", mandate: String::new(), mandate_name: String::new(), area: String::new(), title: l.name.clone(), detail: String::new(), at: 0, refs: json!({ "thing": l.id }) };
                let (level, why) = route(&n, &by_id);
                assert!(matches!(level, "interrupt" | "needs_you"), "{} routed to {level}", l.id);
                assert!(!why.is_empty());
            }
        }
    }

    #[test]
    fn a_confirmed_date_of_yours_that_has_come_interrupts() {
        let today = world::today_days();
        let mut w = world::World::default();
        let t = thing("commitment", &world::day_string(today), "", "", today - 5);
        w.things.insert(t.id.clone(), t.clone());
        let l = world::open_loops(&w, today).pop().unwrap();
        let loops: HashMap<String, Loop> = [(l.id.clone(), l)].into();
        let n = Need { kind: "due", mandate: String::new(), mandate_name: String::new(), area: String::new(), title: t.name.clone(), detail: String::new(), at: 0, refs: json!({ "thing": t.id }) };
        assert_eq!(route(&n, &loops).0, "interrupt");
        // Results and things learned wait for the next briefing.
        let r = Need { kind: "results", refs: json!({ "count": 3 }), ..n };
        assert_eq!(route(&r, &loops).0, "next_briefing");
    }

    #[test]
    fn today_shows_dates_close_at_hand_and_the_next_one() {
        let today = world::parse_day("2026-12-20").unwrap();
        let date = |title: &str, d: i64, go: &str| AheadItem { when: "week", at: d * 86_400, title: title.into(), kind: "date", note: "notice period".into(), go: go.into(), clash: String::new() };
        let appt = AheadItem { kind: "appointment", ..date("Dentist", today, "") };
        let ahead = vec![date("Old promise", today - 1, "/world/a"), appt, date("Shown on a card", today, "/world/b"), date("Notice", today + 2, "/world/c"), date("Later", today + 5, "/world/d"), date("Even later", today + 9, "/world/e")];
        let carded: HashSet<String> = ["/world/b".to_string()].into();
        let (close, next) = close_and_next(&ahead, &carded, today, 0);
        let titles: Vec<&str> = close.iter().filter_map(|c| c["title"].as_str()).collect();
        assert_eq!(titles, ["Old promise", "Notice"], "close at hand, overdue too; not what a card shows, no appointments");
        assert_eq!(close[0]["overdue"], true);
        assert_eq!(next["title"], "Later", "the first date after them");
    }

    #[test]
    fn dates_are_said_for_people() {
        let today = world::parse_day("2026-12-20").unwrap(); // a Sunday
        assert_eq!(human(today, today), "today");
        assert_eq!(human(today + 1, today), "tomorrow");
        assert_eq!(human(today - 1, today), "yesterday");
        assert_eq!(human(today + 3, today), "on Wed");
        assert_eq!(human(today + 11, today), "on 31 Dec");
        assert_eq!(human(world::parse_day("2027-01-05").unwrap(), today), "on 5 Jan 2027");
    }

    #[test]
    fn away_shows_only_interrupts_and_focus_only_the_pressing() {
        let n = |kind: &'static str, level: &'static str| Routed { need: Need { kind, mandate: String::new(), mandate_name: String::new(), area: String::new(), title: String::new(), detail: String::new(), at: 0, refs: json!({}) }, level, why: String::new() };
        assert!(shown_in("away", &n("due", "interrupt")));
        assert!(!shown_in("away", &n("answer", "needs_you")));
        assert!(shown_in("focus", &n("problem", "needs_you")));
        assert!(!shown_in("focus", &n("approve", "needs_you")));
        assert!(shown_in("normal", &n("approve", "needs_you")));
        assert!(!shown_in("normal", &n("results", "next_briefing")));
    }
}

/* ---------- away and since you last looked (USE-CASES X01, X05) ---------- */

/// What falls into an absence until `until` (YYYY-MM-DD): dated things and appointments of the
/// coming days up to then, and the mandates that will wait for your answer meanwhile.
async fn while_away(z: &Zetlyn, until: &str) -> Value {
    let Some(end) = world::parse_day(until) else { return Value::Null };
    let off = crate::briefing::utc_offset();
    let last = (end + 1) * 86_400 - off;
    let items: Vec<Value> = ahead(z).await.unwrap_or_default().into_iter().filter(|a| a.at > 0 && a.at < last && matches!(a.kind, "appointment" | "date")).map(|a| json!({ "at": a.at, "title": a.title, "kind": a.kind, "note": a.note })).collect();
    let o = domain::overview(z).await.unwrap_or(Value::Null);
    let asking: Vec<String> = o["mandates"].as_object().into_iter().flatten()
        .filter(|(_, m)| m["paused"].as_bool() != Some(true) && m["flow"]["segments"].as_array().is_some_and(|s| s.iter().any(|g| g["blocks"].as_array().is_some_and(|b| b.iter().any(|x| x["type"] == "ask_you")))))
        .map(|(_, m)| m["name"].as_str().unwrap_or("").to_string()).collect();
    json!({ "until": until, "items": items, "will_ask": asking })
}

static LOOK_FILE: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();

/// Where the moment you last looked at Today is kept (a plain number in the data folder).
pub fn set_dir(dir: &std::path::Path) {
    let _ = LOOK_FILE.set(dir.join("looked"));
}

fn last_look() -> i64 {
    LOOK_FILE.get().and_then(|p| std::fs::read_to_string(p).ok()).and_then(|s| s.trim().parse().ok()).unwrap_or(0)
}

/// You looked at Today now: what is new counts from here.
pub fn looked() {
    if let Some(p) = LOOK_FILE.get() {
        let _ = std::fs::write(p, now().to_string());
    }
}

/// What changed since you last looked: new results, problems, finished runs, answers of other agents.
async fn since_look(z: &Zetlyn) -> Value {
    let at = last_look();
    if at == 0 {
        return json!({ "at": 0 });
    }
    let results = crate::results::list(z, None, None).await.unwrap_or_default().into_iter().filter(|r| r.kept.at > at).count();
    let problems = crate::problems::list(z, None).await.unwrap_or_default().into_iter().filter(|p| p.opened.at > at).count();
    let runs = flows::items(z, json!({})).await.unwrap_or_default().into_iter().filter(|i| i.at > at && i.parent.is_none() && matches!(i.status.as_str(), "done" | "split")).count();
    let agents = crate::a2a::overview(z).await.ok().and_then(|v| v["exchanges"].as_array().cloned()).unwrap_or_default().into_iter()
        .filter(|x| x["updated"].as_i64().unwrap_or(0) > at && x["direction"] == "out" && x["state"] == "answered").count();
    json!({ "at": at, "results": results, "problems": problems, "runs": runs, "agents": agents })
}

#[cfg(test)]
mod bundle_tests {
    #[test]
    fn many_interruptions_are_one() {
        let one = vec![("Steuer".to_string(), "today".to_string())];
        assert_eq!(super::bundle(&one).unwrap().0, "Zetlyn: this cannot wait");
        let many: Vec<(String, String)> = (0..6).map(|i| (format!("T{i}"), String::new())).collect();
        let (t, x) = super::bundle(&many).unwrap();
        assert_eq!(t, "Zetlyn: 6 things cannot wait");
        assert!(x.ends_with("…") && x.contains("T0"));
        assert!(super::bundle(&[]).is_none());
    }
}
