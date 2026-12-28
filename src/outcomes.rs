//! What came of it (MILESTONE M2 2.2): for each mandate and kind of action, whether what Zetlyn did
//! worked out, so it learns from results rather than piling up context.
//!
//! - **Derived from what is recorded:** decisions taken as suggested or not (its steps' history), things
//!   it put into Your world and whether you kept them, open matters closed with evidence or on your
//!   word, given up, how long they took and how many follow-ups, savings you confirmed.
//! - **Kept as it happens** (`data/outcomes.jsonl`, plain, yours only), where nothing else records it:
//!   a proposed thing you did not want (forgetting erases the thing itself), a draft used (copied, or
//!   put into Gmail), and how your sent reply compares with Zetlyn's draft: sent as drafted, edited
//!   or rewritten (your sent mail read on this computer, 1.1b; only the score is kept, never the text).
//! - Nothing here acts; trust per kind of action (2.3) is built on it.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::domain::Zetlyn;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Outcome {
    pub at: i64,
    pub mandate: String,
    /// The kind of action (as in `autonomy`): decide, world, drafts, …
    pub kind: String,
    /// What came of it: "not wanted", "copied", "into gmail", "sent as drafted", "edited", "rewritten".
    pub outcome: String,
    /// How close your sent reply was to the draft (0–1), for drafts.
    #[serde(default)]
    pub score: Option<f64>,
    /// The item or thing it is about.
    #[serde(default)]
    pub about: String,
}

static DIR: OnceLock<PathBuf> = OnceLock::new();

pub fn set_dir(data: &Path) {
    let _ = DIR.set(data.to_path_buf());
}

pub fn all() -> Vec<Outcome> {
    let Some(d) = DIR.get() else { return vec![] };
    std::fs::read_to_string(d.join("outcomes.jsonl")).unwrap_or_default().lines().filter_map(|l| serde_json::from_str(l).ok()).collect()
}

pub fn add(o: &Outcome) {
    let Some(d) = DIR.get() else { return };
    let p = d.join("outcomes.jsonl");
    let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&p) else { return };
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o600));
    }
    let _ = writeln!(f, "{}", serde_json::to_string(o).unwrap_or_default());
}

fn now() -> i64 {
    crate::calendar::unix_now()
}

/// Once: an outcome for an item or thing is kept a single time.
fn add_once(o: Outcome) {
    if !all().iter().any(|x| x.about == o.about && x.kind == o.kind && x.outcome == o.outcome) {
        add(&o);
    }
}

/// A draft used: copied, or put into Gmail.
pub fn draft_used(mandate: &str, item: &str, how: &str) {
    add_once(Outcome { at: now(), mandate: mandate.into(), kind: "drafts".into(), outcome: how.into(), score: None, about: item.into() });
}

/// A thing a mandate proposed that you did not want (forgotten while still new).
pub fn not_wanted(mandate: &str, thing: &str) {
    if !mandate.is_empty() {
        add_once(Outcome { at: now(), mandate: mandate.into(), kind: "world".into(), outcome: "not wanted".into(), score: None, about: thing.into() });
    }
}

/// What you wrote yourself in a reply: its lines without the quoted mail ("> …", and everything from
/// "On … wrote:" / "Am … schrieb" on).
pub fn own_words(text: &str) -> String {
    let mut out = vec![];
    for l in text.lines() {
        let t = l.trim();
        let low = t.to_lowercase();
        if (low.starts_with("on ") && low.ends_with("wrote:")) || (low.starts_with("am ") && low.contains("schrieb")) || low.starts_with("-----original message") || low.starts_with("von:") {
            break;
        }
        if !t.starts_with('>') {
            out.push(t);
        }
    }
    out.join("\n").trim().to_string()
}

/// How close two texts are, by their words (0: nothing shared, 1: the same words).
pub fn similarity(a: &str, b: &str) -> f64 {
    let words = |x: &str| -> std::collections::BTreeMap<String, usize> {
        let mut m = std::collections::BTreeMap::new();
        for w in x.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()) {
            *m.entry(w.to_string()).or_default() += 1;
        }
        m
    };
    let (wa, wb) = (words(a), words(b));
    let total: usize = wa.values().sum::<usize>() + wb.values().sum::<usize>();
    if total == 0 {
        return 0.0;
    }
    let common: usize = wa.iter().map(|(w, n)| (*n).min(*wb.get(w).unwrap_or(&0))).sum();
    2.0 * common as f64 / total as f64
}

pub fn draft_verdict(score: f64) -> &'static str {
    if score >= 0.8 {
        "sent as drafted"
    } else if score >= 0.4 {
        "edited"
    } else {
        "rewritten"
    }
}

/// Your sent reply compared with Zetlyn's draft for the mail it answers (only the score is kept).
pub async fn reply_sent(z: &Zetlyn, answers: &[String], sent_text: &str) {
    if answers.is_empty() {
        return;
    }
    let Ok(o) = crate::domain::overview(z).await else { return };
    let mine = own_words(sent_text);
    for mid in o["mandates"].as_object().map(|m| m.keys().cloned().collect::<Vec<_>>()).unwrap_or_default() {
        let Ok(items) = crate::flows::items(z, json!({ "mandate": mid })).await else { continue };
        for i in items {
            let (Some(draft), Some(id)) = (i.data["draft"].as_str().filter(|d| !d.trim().is_empty()), i.data["message_id"].as_str()) else { continue };
            if answers.iter().any(|a| a == id) {
                let score = (similarity(draft, &mine) * 100.0).round() / 100.0;
                add_once(Outcome { at: now(), mandate: mid.clone(), kind: "drafts".into(), outcome: draft_verdict(score).into(), score: Some(score), about: i.id.clone() });
            }
        }
    }
}

/// "Not now" to raising a kind's level: no new suggestion for 30 days (MILESTONE M2 2.3).
pub fn not_now(mandate: &str, kind: &str) {
    add(&Outcome { at: now(), mandate: mandate.into(), kind: "trust".into(), outcome: "not now".into(), score: None, about: kind.into() });
}

pub fn said_not_now(mandate: &str, kind: &str) -> bool {
    all().iter().any(|o| o.mandate == mandate && o.kind == "trust" && o.outcome == "not now" && o.about == kind && now() - o.at < 30 * 86_400)
}

/// What came of each mandate's actions, by kind (one mandate, or all).
pub async fn summary(z: &Zetlyn, only: Option<&str>) -> Result<Value, kernable::BoxError> {
    let o = crate::domain::overview(z).await?;
    let w = crate::world::get(z).await?;
    let kept = all();
    let mut out = serde_json::Map::new();
    for (mid, m) in o["mandates"].as_object().into_iter().flatten() {
        if only.is_some_and(|x| x != mid) {
            continue;
        }
        let items = crate::flows::items(z, json!({ "mandate": mid })).await.unwrap_or_default();
        let notes: Vec<&str> = items.iter().flat_map(|i| i.history.iter()).map(|h| h.note.as_str()).collect();
        // Since its flow or the model last changed (milliseconds, as the steps' history): experience
        // under an older flow is no experience under this one (as "Ready for more").
        let model_at = o["spaces"][m["space"].as_str().unwrap_or("default")]["model_at"].as_i64().unwrap_or(0);
        let since = m["flow_at"].as_i64().unwrap_or(0).max(model_at);
        let recent: Vec<&str> = items.iter().flat_map(|i| i.history.iter()).filter(|h| h.at > since).map(|h| h.note.as_str()).collect();
        let decide = json!({
            "accepted": notes.iter().filter(|n| n.starts_with("taken by you")).count(),
            "declined": notes.iter().filter(|n| n.starts_with("not needed by you")).count(),
            "alone": notes.iter().filter(|n| n.starts_with("Taken alone") || n.starts_with("Taken on its own")).count(),
            "recent_accepted": recent.iter().filter(|n| n.starts_with("taken by you")).count(),
            "recent_declined": recent.iter().filter(|n| n.starts_with("not needed by you")).count(),
        });
        let things: Vec<&crate::world::ThingView> = w.things.values().filter(|t| t.from.mandate == *mid).collect();
        let of = |kind: &str, what: &str| kept.iter().filter(|k| k.mandate == *mid && k.kind == kind && k.outcome == what).count();
        let world = json!({ "kept": things.iter().filter(|t| !t.new).count(), "waiting": things.iter().filter(|t| t.new).count(), "not_wanted": of("world", "not wanted"),
                             "contracts": things.iter().any(|t| matches!(t.kind.as_str(), "agreement" | "decision")) });
        let drafts = json!({
            "made": items.iter().filter(|i| i.data["draft"].as_str().is_some_and(|d| !d.trim().is_empty())).count(),
            "copied": of("drafts", "copied"), "into_gmail": of("drafts", "into gmail"),
            "sent_as_drafted": of("drafts", "sent as drafted"), "edited": of("drafts", "edited"), "rewritten": of("drafts", "rewritten"),
        });
        let matters: Vec<&&crate::world::ThingView> = things.iter().filter(|t| !t.contact.is_empty() || !t.follow_ups.is_empty() || !t.evidence.is_empty()).collect();
        let finished: Vec<&&&crate::world::ThingView> = matters.iter().filter(|t| t.finished_at > 0).collect();
        let by_mail = finished.iter().filter(|t| t.evidence.last().is_some_and(|e| e.kind == "mail")).count();
        let given_up = finished.iter().filter(|t| t.state == "given up" || t.state == "dropped").count();
        let days: Vec<i64> = finished.iter().map(|t| (t.finished_at - t.at).max(0) / 86_400).collect();
        let saved: f64 = things.iter().filter_map(|t| t.saving.as_ref().map(|s| s.amount)).sum();
        let matters_v = json!({
            "open": matters.len() - finished.len(), "closed_by_mail": by_mail, "closed_by_you": finished.len() - by_mail - given_up, "given_up": given_up,
            "days_to_close": if days.is_empty() { Value::Null } else { json!(days.iter().sum::<i64>() as f64 / days.len() as f64) },
            "follow_ups": matters.iter().map(|t| t.follow_ups.len()).sum::<usize>(),
        });
        out.insert(mid.clone(), json!({ "name": m["name"], "decide": decide, "world": world, "drafts": drafts, "matters": matters_v, "saved": saved }));
    }
    Ok(Value::Object(out))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sent_reply_is_compared_by_your_own_words_only() {
        let draft = "Hallo Anna,\nich schicke dir die Unterlagen bis Freitag.\nViele Grüße";
        let sent = "Hallo Anna,\nich schicke dir die Unterlagen bis Freitag.\nViele Grüße\n\nAm 20.12.2026 schrieb Anna:\n> Kannst du mir die Unterlagen schicken?";
        assert_eq!(own_words(sent), "Hallo Anna,\nich schicke dir die Unterlagen bis Freitag.\nViele Grüße");
        let s = similarity(draft, &own_words(sent));
        assert!(s > 0.99, "{s}");
        assert_eq!(draft_verdict(s), "sent as drafted");
        let edited = similarity(draft, "Hallo Anna, die Unterlagen kommen erst nächste Woche, sorry. Viele Grüße");
        assert_eq!(draft_verdict(edited), "edited", "{edited}");
        assert_eq!(draft_verdict(similarity(draft, "Klar, mache ich.")), "rewritten");
        assert_eq!(own_words("Thanks!\n\nOn Mon, Dec 21, Anna wrote:\n> photos?"), "Thanks!");
    }
}
