//! Problems across all mandates: what went wrong and still needs a look, in one place.
//!
//! One problem per cause (its id says what and where: a block of a mandate that fails, the model,
//! the Mail app, a block app), with how often it happened. It opens when the cause appears and
//! closes by itself when the cause is gone: the block passes again, the model answers, the app
//! runs. You can also dismiss it; if the cause comes back, it opens again.
//!
//! - `failed`: a block of a mandate's flow failed (closed when the block passes again).
//! - `late`: a block did not answer in time (closed when it passes again).
//! - `block_app`: a block app was refused or keeps restarting (closed when it runs).
//! - `model`: the model does not answer (closed when it does).
//! - `mail`: the Mail app cannot be read any more (closed when it can).
//! - `signin`: a Google connection that is on is signed out at Google (closed when it reads again).

use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
};

use kernable::{Domain, NewEvent, Query, Rejected, Submit};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{
    domain::{self, WORK, MandateStateChanged, Zetlyn},
    flows::{self, BlockCompleted, BlockLate, outcome},
};

#[derive(Clone, Default, Serialize, Deserialize)]
struct Problem {
    open: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ProblemOpened {
    /// `failed`, `late`, `block_app`, `model`, `mail`.
    pub kind: String,
    /// The mandate it belongs to; empty for the space (model, Mail, block apps).
    #[serde(default)]
    pub mandate: String,
    /// What it is about: a block id, an app's kind, `model`, `mail`.
    pub subject: String,
    /// One line for you.
    pub title: String,
    #[serde(default)]
    pub detail: String,
    /// The item it happened to last, for "Try again" and the link to its run.
    #[serde(default)]
    pub item: Option<String>,
    pub at: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ProblemResolved {
    /// `itself` (the cause is gone) or `you` (dismissed).
    pub by: String,
    pub at: i64,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct ProblemView {
    pub id: String,
    #[serde(flatten)]
    pub opened: ProblemOpened,
    /// When it first opened (this time), and how often it happened since.
    pub since: i64,
    pub times: u32,
    /// The items it happened to (newest last, at most 50), for "Try all again".
    pub items: Vec<String>,
}

/// A problem's id: what and where.
pub fn problem_id(kind: &str, mandate: &str, subject: &str) -> String {
    let m = if mandate.is_empty() { "space" } else { mandate };
    format!("{kind}:{m}:{subject}")
}

pub fn register(d: &Domain) {
    let p = d.aggregate("problem", Problem::default());
    p.apply("ProblemOpened", |s, _e: ProblemOpened, _evt, _ctx| s.open = true);
    p.command("OpenProblem", |_s, e: ProblemOpened, _cmd, _ctx| Ok(vec![NewEvent::new("ProblemOpened", e)]));
    p.apply("ProblemResolved", |s, _e: ProblemResolved, _evt, _ctx| s.open = false);
    p.command("ResolveProblem", |s, e: ProblemResolved, _cmd, _ctx| {
        if !s.open {
            return Err(Rejected::new("this problem is not open").code("not_open"));
        }
        Ok(vec![NewEvent::new("ProblemResolved", e)])
    });

    // Open problems, newest first.
    let rows: Arc<Mutex<BTreeMap<String, ProblemView>>> = Arc::default();
    let rm = d.read_model("problems");
    let o = Arc::clone(&rows);
    rm.on("ProblemOpened", move |e: ProblemOpened, evt, _ctx| {
        let mut m = o.lock().unwrap();
        match m.get_mut(&evt.aggregate_id) {
            Some(v) => {
                v.times += 1;
                if let Some(i) = &e.item {
                    if !v.items.contains(i) {
                        v.items.push(i.clone());
                        if v.items.len() > 50 {
                            v.items.remove(0);
                        }
                    }
                }
                v.opened = e;
            }
            None => {
                let items = e.item.iter().cloned().collect();
                m.insert(evt.aggregate_id.clone(), ProblemView { id: evt.aggregate_id.clone(), since: e.at, times: 1, items, opened: e });
            }
        }
        async { Ok(()) }
    });
    let o = Arc::clone(&rows);
    rm.on("ProblemResolved", move |_e: ProblemResolved, evt, _ctx| {
        o.lock().unwrap().remove(&evt.aggregate_id);
        async { Ok(()) }
    });
    let o = Arc::clone(&rows);
    rm.on("MandateDeleted", move |_e: MandateStateChanged, evt, _ctx| {
        o.lock().unwrap().retain(|_, v| v.opened.mandate != evt.aggregate_id);
        async { Ok(()) }
    });
    let o = Arc::clone(&rows);
    rm.query("Problems", move |q: Value, _qry, _ctx| {
        let mandate = q["mandate"].as_str().map(String::from);
        let mut v: Vec<ProblemView> = o.lock().unwrap().values().filter(|x| mandate.as_ref().is_none_or(|m| &x.opened.mandate == m)).cloned().collect();
        v.sort_by(|a, b| b.opened.at.cmp(&a.opened.at));
        async move { Ok(crate::domain::pack(serde_json::to_value(v)?)) }
    });

    // A block that fails or is late opens a problem; the same block passing again closes it.
    d.reactor("problem-watch").on("BlockCompleted", |c: BlockCompleted, evt, _ctx| {
        let item = evt.aggregate_id.clone();
        async move {
            let Some(z) = crate::blocks::ZETLYN.get() else { return Err("Zetlyn is not connected yet".into()) };
            let Some(i) = flows::items(z, json!({ "id": item })).await?.into_iter().next() else { return Ok(()) };
            // A step the gate held back is no problem: it shows in "What I did" (decided 2026-12-17).
            if c.outcome == outcome::FAILED && c.data["held"].is_object() {
                return Ok(());
            }
            if c.outcome == outcome::FAILED {
                let title = format!("“{}” failed", block_name(z, &i.mandate, &c.block).await);
                open(z, "failed", &i.mandate, &c.block, &title, &c.note, Some(&item)).await?;
            } else {
                // Only what is open is closed (most blocks pass, and nothing is open for them).
                let open: Vec<String> = list(z, Some(&i.mandate)).await?.into_iter().map(|p| p.id).collect();
                for kind in ["failed", "late"] {
                    let id = problem_id(kind, &i.mandate, &c.block);
                    if open.contains(&id) {
                        resolve(z, &id, "itself").await?;
                    }
                }
            }
            Ok(())
        }
    });
    d.reactor("problem-watch-late").on("BlockLate", |l: BlockLate, evt, _ctx| {
        let item = evt.aggregate_id.clone();
        async move {
            let Some(z) = crate::blocks::ZETLYN.get() else { return Err("Zetlyn is not connected yet".into()) };
            let Some(i) = flows::items(z, json!({ "id": item })).await?.into_iter().next() else { return Ok(()) };
            let name = block_name(z, &i.mandate, &l.block).await;
            let title = format!("“{name}” did not answer in time");
            open(z, "late", &i.mandate, &l.block, &title, "The flow waited for it as long as the block's timeout and gave up on this item.", Some(&item)).await?;
            Ok(())
        }
    });
}

/// A block's name in a mandate's flow, for the title.
async fn block_name(z: &Zetlyn, mandate: &str, block: &str) -> String {
    let kind = domain::flow(z, mandate).await.ok().flatten().and_then(|f| f.segments.iter().flat_map(|s| s.blocks.iter()).find(|b| b.id == block).map(|b| b.kind.clone()));
    let kind = kind.unwrap_or_else(|| block.to_string());
    flows::block_type(&kind).map(|t| t.name).unwrap_or(kind)
}

/// Opens a problem, or counts it once more if it is open.
pub async fn open(z: &Zetlyn, kind: &str, mandate: &str, subject: &str, title: &str, detail: &str, item: Option<&str>) -> Result<(), kernable::BoxError> {
    let e = ProblemOpened { kind: kind.into(), mandate: mandate.into(), subject: subject.into(), title: title.into(), detail: detail.into(), item: item.map(String::from), at: now() };
    // A redelivered event opens it once: the item and the kind make the command's id.
    let mut cmd = Submit::new(WORK, "problem", &problem_id(kind, mandate, subject), "OpenProblem").data(&e);
    if let Some(i) = item {
        cmd = cmd.id(format!("problem-{kind}-{i}-{subject}"));
    }
    z.submit(cmd).await?;
    Ok(())
}

/// Closes a problem if it is open.
pub async fn resolve(z: &Zetlyn, id: &str, by: &str) -> Result<bool, kernable::BoxError> {
    let e = ProblemResolved { by: by.into(), at: now() };
    Ok(matches!(z.submit(Submit::new(WORK, "problem", id, "ResolveProblem").data(&e)).await?, kernable::Outcome::Committed(_)))
}

pub async fn list(z: &Zetlyn, mandate: Option<&str>) -> Result<Vec<ProblemView>, kernable::BoxError> {
    Ok(serde_json::from_value(crate::domain::ask(&z.kernable, Query::new(WORK, "Problems").data(json!({ "mandate": mandate }))).await?)?)
}

/// Opens or closes a space-wide problem by whether it is there now.
async fn set(z: &Zetlyn, kind: &str, subject: &str, now_bad: Option<(String, String)>, open_ids: &[String]) -> Result<(), kernable::BoxError> {
    let id = problem_id(kind, "", subject);
    match now_bad {
        Some((title, detail)) if !open_ids.contains(&id) => open(z, kind, "", subject, &title, &detail, None).await,
        None if open_ids.contains(&id) => resolve(z, &id, "itself").await.map(|_| ()),
        _ => Ok(()),
    }
}

/// Looks at the model, the Mail app and the block apps.
pub async fn check(z: &Zetlyn) -> Result<(), kernable::BoxError> {
    let open_ids: Vec<String> = list(z, None).await?.into_iter().map(|p| p.id).collect();
    let o = domain::overview(z).await?;
    // The model: a built-in one whose file is here, or Ollama running with the space's model.
    if let Some(model) = o["spaces"]["default"]["model"]["model"].as_str() {
        let s = crate::model::status().await;
        let bad = if model.starts_with(crate::llm::PREFIX) {
            (!crate::llm::present(model)).then(|| (format!("The model {model} is gone"), "Its file is no longer on this computer: get it again or choose another (Settings → Models).".to_string()))
        } else if !s.running {
            Some(("The model does not answer".to_string(), "Ollama is not running. Mandates wait until it works again: start Ollama (Space settings → Model).".to_string()))
        } else if !s.models.iter().any(|m| m.name == model) {
            Some((format!("The model {model} is gone"), "It is no longer on this computer: download it again or choose another (Space settings → Model).".to_string()))
        } else {
            None
        };
        set(z, "model", "model", bad, &open_ids).await?;
    }
    // The Mail app, only if a connection reads from it: a Gmail or IMAP connection is no reason to
    // look into the Mail app's folder (2026-12-27, founder: with only Gmail, macOS asked for Mail).
    let mail_app = crate::intake::of_kind(z, "mail").await.unwrap_or_default().iter().any(|c| c.set.on && c.set.type_ == crate::connections::MACOS_MAIL);
    if mail_app && crate::access::allowed(crate::access::MAIL) {
        let readable = tokio::task::spawn_blocking(crate::mail::check_store).await?;
        let bad = readable.err().map(|p| ("The Mail app cannot be read".to_string(), p.message));
        set(z, "mail", "mail", bad, &open_ids).await?;
    } else {
        // No Mail app connection (any more): an old problem about it is gone.
        set(z, "mail", "mail", None, &open_ids).await?;
    }
    // Google connections that must sign in again (2026-12-25, founder: plain to see, also on Today).
    let conns = crate::intake::connections(z).await.unwrap_or_default();
    for c in &conns {
        let bad = (c.set.on).then(|| crate::intake::signed_out(c)).flatten().map(|why| {
            let why = why.replace("the provider", "Google");
            (format!("“{}” is signed out at Google", c.set.name), format!("{}. Zetlyn reads nothing from it until you sign in again (Settings → Connections → {}).", why.trim_end_matches(": sign in again"), c.set.name))
        });
        set(z, "signin", &c.id, bad, &open_ids).await?;
    }
    // A mandate that works from mail while no mail connection of its area is on: it does nothing,
    // and says so (use case C20, 2026-12-25: its connection removed, nothing said a word).
    if let Some(ms) = o["mandates"].as_object() {
        for (mid, m) in ms {
            let seg: Option<crate::flows::Segment> = serde_json::from_value(m["flow"]["segments"][0].clone()).ok();
            let from_mail = seg.as_ref().is_some_and(|g| g.input == "mail");
            let mail_on: Vec<_> = conns.iter().filter(|c| c.set.kind == "mail" && c.set.on).cloned().collect();
            // One of the connections it reads is a mail connection that is on.
            let has = seg.as_ref().is_some_and(|g| crate::intake::reads(g, m["space"].as_str().unwrap_or("default"), &mail_on).iter().any(|id| mail_on.iter().any(|c| &c.id == id)));
            let id = problem_id("mail", mid, "connection");
            let name = m["name"].as_str().unwrap_or(mid);
            if from_mail && !m["paused"].as_bool().unwrap_or(false) && !has {
                if !open_ids.contains(&id) {
                    open(z, "mail", mid, "connection", &format!("“{name}” has no mail to read"),
                        "No mail connection of its area is on, so it does nothing. Add or switch on one in Settings → Connections → Mail, or pause it.", None).await?;
                }
            } else if open_ids.contains(&id) {
                resolve(z, &id, "itself").await?;
            }
        }
    }
    // A removed connection's problem goes with it.
    for id in open_ids.iter().filter(|i| i.starts_with("signin:space:")) {
        if !conns.iter().any(|c| format!("signin:space:{}", c.id) == **id) {
            resolve(z, id, "itself").await?;
        }
    }
    // Block apps: refused, or restarting again and again.
    for (kind, r) in crate::blockapps::status() {
        let bad = match r.state.as_str() {
            "refused" => Some((format!("Block app “{kind}” does not start"), r.note.clone())),
            "restarting" if r.restarts >= 3 => Some((format!("Block app “{kind}” keeps stopping"), format!("Restarted {} times. {}", r.restarts, r.note))),
            _ => None,
        };
        let id = problem_id("block_app", "", &kind);
        if bad.is_none() && r.state != "running" && open_ids.contains(&id) {
            continue;
        }
        set(z, "block_app", &kind, bad, &open_ids).await?;
    }
    Ok(())
}

/// Looks every minute.
pub fn start(z: Zetlyn) {
    tokio::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_secs(10)).await;
        loop {
            if let Err(e) = check(&z).await {
                eprintln!("problems: {e}");
            }
            tokio::time::sleep(std::time::Duration::from_secs(60)).await;
        }
    });
}

fn now() -> i64 {
    crate::clock::system_now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_problem_is_one_per_cause() {
        assert_eq!(problem_id("failed", "tenders", "feed"), "failed:tenders:feed");
        assert_eq!(problem_id("model", "", "model"), "model:space:model");
    }
}
