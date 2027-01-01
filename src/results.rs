//! Results: what a mandate keeps from its runs (block "Keep"), apart from the runs.
//!
//! A result is its own aggregate, so cleaning up runs never takes results with it. Its id comes
//! from the mandate and the result's link (else its title): the same tender found again is not
//! kept twice. When it comes back with another text (a daily report run again the same day), it
//! is replaced by the newer one and is new again. You mark a result as `new` → `seen` → `pursue`
//! or `dismissed`, with a note.

use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
};

use kernable::{Domain, NewEvent, Outcome, Query, Rejected, Submit};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::domain::{WORK, MandateStateChanged, Zetlyn};

pub const STATES: [&str; 4] = ["new", "seen", "pursue", "dismissed"];

#[derive(Clone, Default, Serialize, Deserialize)]
struct ResultState {
    kept: bool,
    /// What it says (`content`), to tell a result found again from one that changed.
    #[serde(default)]
    content: String,
}

/// A result's text, as compared between runs: its summary and why. Data such as the time of the
/// run differ every time and do not count.
fn content(e: &ResultKept) -> String {
    hex::encode(Sha256::digest(format!("{}\n{}", e.summary.trim(), e.why.trim()).as_bytes()))
}

/// What keeping did.
#[derive(Debug, PartialEq)]
pub enum Kept {
    New,
    /// Kept before, with another text: replaced by the newer one.
    Updated,
    /// Kept before, the same: found again.
    Again,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ResultKept {
    pub mandate: String,
    pub title: String,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub summary: String,
    /// Why it was kept: the model's reason, if a block gave one.
    #[serde(default)]
    pub why: String,
    /// The fields a block found out (date, label, amounts …), as they were.
    #[serde(default)]
    pub data: Value,
    /// The run item it came from, and the run that found it.
    pub item: String,
    #[serde(default)]
    pub run: Option<String>,
    /// Unix seconds.
    pub at: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ResultMarked {
    /// `new`, `seen`, `pursue` or `dismissed`.
    pub state: String,
    #[serde(default)]
    pub note: Option<String>,
    pub at: i64,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct ResultView {
    pub id: String,
    #[serde(flatten)]
    pub kept: ResultKept,
    pub state: String,
    pub note: String,
    /// When its state last changed.
    pub marked_at: Option<i64>,
}

#[derive(Deserialize, Default)]
struct ResultsQuery {
    mandate: Option<String>,
    id: Option<String>,
    state: Option<String>,
}

/// A result's id: the mandate and the hash of its link, else of its title.
pub fn result_id(mandate: &str, url: &str, title: &str) -> String {
    let key = if url.trim().is_empty() { title.trim().to_lowercase() } else { url.trim().to_string() };
    format!("{mandate}:{}", &hex::encode(Sha256::digest(key.as_bytes()))[..16])
}

pub fn register(d: &Domain) {
    let result = d.aggregate("result", ResultState::default());
    result.apply("ResultKept", |s, e: ResultKept, _evt, _ctx| {
        s.kept = true;
        s.content = content(&e);
    });
    result.apply("ResultUpdated", |s, e: ResultKept, _evt, _ctx| s.content = content(&e));
    result.command("KeepResult", |s, e: ResultKept, _cmd, _ctx| {
        if e.title.trim().is_empty() && e.url.trim().is_empty() {
            return Err(Rejected::new("a result needs a title or a link"));
        }
        if s.kept {
            if s.content == content(&e) {
                return Err(Rejected::new("this result is kept already").code("exists"));
            }
            return Ok(vec![NewEvent::new("ResultUpdated", e)]);
        }
        Ok(vec![NewEvent::new("ResultKept", e)])
    });
    result.apply("ResultMarked", |_s, _e: ResultMarked, _evt, _ctx| {});
    result.command("MarkResult", |s, e: ResultMarked, _cmd, _ctx| {
        if !s.kept {
            return Err(Rejected::new("no such result"));
        }
        if !STATES.contains(&e.state.as_str()) {
            return Err(Rejected::new("state: new, seen, pursue or dismissed"));
        }
        Ok(vec![NewEvent::new("ResultMarked", e)])
    });

    // The results, newest first.
    let rows: Arc<Mutex<BTreeMap<String, ResultView>>> = Arc::default();
    let rm = d.read_model("results");
    let r = Arc::clone(&rows);
    rm.on("ResultKept", move |e: ResultKept, evt, _ctx| {
        r.lock().unwrap().insert(evt.aggregate_id.clone(), ResultView { id: evt.aggregate_id.clone(), kept: e, state: "new".into(), note: String::new(), marked_at: None });
        async { Ok(()) }
    });
    let r = Arc::clone(&rows);
    rm.on("ResultUpdated", move |e: ResultKept, evt, _ctx| {
        // The newer text and data; new again, so you see it changed; your note stays. What you
        // dismissed stays dismissed (a reworded brief of the same thing is no reason to ask again).
        if let Some(v) = r.lock().unwrap().get_mut(&evt.aggregate_id) {
            v.kept = e;
            if v.state != "dismissed" {
                v.state = "new".into();
                v.marked_at = None;
            }
        }
        async { Ok(()) }
    });
    let r = Arc::clone(&rows);
    rm.on("ResultMarked", move |e: ResultMarked, evt, _ctx| {
        if let Some(v) = r.lock().unwrap().get_mut(&evt.aggregate_id) {
            v.state = e.state;
            if let Some(n) = e.note {
                v.note = n;
            }
            v.marked_at = Some(e.at);
        }
        async { Ok(()) }
    });
    let r = Arc::clone(&rows);
    rm.on("MandateDeleted", move |_e: MandateStateChanged, evt, _ctx| {
        r.lock().unwrap().retain(|_, v| v.kept.mandate != evt.aggregate_id);
        async { Ok(()) }
    });
    let r = Arc::clone(&rows);
    rm.query("Results", move |q: ResultsQuery, _qry, _ctx| {
        let mut v: Vec<ResultView> = r
            .lock()
            .unwrap()
            .values()
            .filter(|x| q.mandate.as_ref().is_none_or(|m| &x.kept.mandate == m))
            .filter(|x| q.id.as_ref().is_none_or(|i| &x.id == i))
            .filter(|x| q.state.as_ref().is_none_or(|s| &x.state == s))
            .cloned()
            .collect();
        v.sort_by(|a, b| b.kept.at.cmp(&a.kept.at).then(a.kept.title.cmp(&b.kept.title)));
        async move { Ok(crate::domain::pack(serde_json::to_value(v)?)) }
    });
}

/// Keeps a result: new, replaced by a newer text, or found again. Once per run item (a retried
/// step keeps it once); another run's item is asked again.
pub async fn keep(z: &Zetlyn, e: &ResultKept) -> Result<Kept, kernable::BoxError> {
    let id = result_id(&e.mandate, &e.url, &e.title);
    match z.submit(Submit::new(WORK, "result", &id, "KeepResult").id(format!("keep-{id}-{}", e.item)).data(e)).await? {
        Outcome::Committed(ev) if ev.iter().any(|x| x.event_type == "ResultUpdated") => Ok(Kept::Updated),
        Outcome::Committed(_) => Ok(Kept::New),
        Outcome::Rejected(r) if r.code == "exists" => Ok(Kept::Again),
        Outcome::Rejected(r) => Err(r.message.into()),
    }
}

/// Keeps what a block sorted out, because you say it fits after all. With `remember`, the
/// correction becomes knowledge of the mandate, so the model sees it next time. The result's id.
pub async fn keep_anyway(z: &Zetlyn, item: &crate::flows::ItemView, remember: bool) -> Result<String, kernable::BoxError> {
    if item.status != "sorted out" {
        return Err("only what was sorted out can be kept anyway".into());
    }
    let d = &item.data;
    let s = |k: &str| d[k].as_str().unwrap_or("").trim().to_string();
    let title = [s("title"), s("subject"), s("name")].into_iter().find(|x| !x.is_empty()).unwrap_or_else(|| item.id.clone());
    let mut data = d.clone();
    if let Some(o) = data.as_object_mut() {
        for k in ["items", "kept", "model_error", "text_key", "text_sha256"] {
            o.remove(k);
        }
    }
    let why = s("why");
    let e = ResultKept {
        mandate: item.mandate.clone(),
        title: title.clone(),
        url: s("url"),
        summary: [s("brief"), s("summary")].into_iter().find(|x| !x.is_empty()).unwrap_or_default(),
        why: format!("Kept by you, although sorted out{}", if why.is_empty() { String::new() } else { format!(": {why}") }),
        data,
        item: item.id.clone(),
        run: item.parent.clone(),
        at: now(),
    };
    let id = result_id(&e.mandate, &e.url, &e.title);
    keep(z, &e).await?;
    mark(z, &id, "seen", None).await?;
    if remember {
        let lesson = format!(
            "\"{title}\" fits this mandate although it was sorted out{}. Things like it should be kept.",
            if why.is_empty() { String::new() } else { format!(" (the reason given was: {why})") }
        );
        crate::conversations::remember_correction(z, &item.mandate, &lesson, &format!("result:{id}")).await?;
    }
    Ok(id)
}

pub async fn list(z: &Zetlyn, mandate: Option<&str>, state: Option<&str>) -> Result<Vec<ResultView>, kernable::BoxError> {
    let v = crate::domain::ask(&z.kernable, Query::new(WORK, "Results").data(json!({ "mandate": mandate, "state": state }))).await?;
    Ok(serde_json::from_value(v)?)
}

pub async fn mark(z: &Zetlyn, id: &str, state: &str, note: Option<String>) -> Result<(), kernable::BoxError> {
    let e = ResultMarked { state: state.into(), note, at: now() };
    match z.submit(Submit::new(WORK, "result", id, "MarkResult").data(&e)).await? {
        Outcome::Committed(_) => Ok(()),
        Outcome::Rejected(r) => Err(r.message.into()),
    }
}

/// New results per mandate (for the dashboard and the overview).
pub async fn new_counts(z: &Zetlyn) -> Result<BTreeMap<String, usize>, kernable::BoxError> {
    let mut c = BTreeMap::new();
    for r in list(z, None, Some("new")).await? {
        *c.entry(r.kept.mandate).or_default() += 1;
    }
    Ok(c)
}

fn now() -> i64 {
    crate::clock::system_now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_same_link_is_the_same_result() {
        assert_eq!(result_id("m", "https://a/1", "A"), result_id("m", " https://a/1 ", "B"));
        assert_ne!(result_id("m", "https://a/1", "A"), result_id("other", "https://a/1", "A"));
        assert_eq!(result_id("m", "", "Seminar Software"), result_id("m", "", "seminar software "));
    }
}
