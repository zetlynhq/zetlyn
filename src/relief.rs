//! What Zetlyn took off your hands (MILESTONE.md M0 0.6, decided 2026-12-28): one week, Monday to
//! Sunday, measured by what you no longer had to do yourself, not by how much Zetlyn ran.
//!
//! - **Responsibilities you handed over** (the main number): every running mandate and every date
//!   Zetlyn watches for you (contracts, promises, routines, what you wait for); *reliably* when the
//!   week had no missed run, no missed date and no open problem for it.
//! - **Taken over:** cases finished, set aside as not relevant, results kept, scheduled runs, matters
//!   closed.
//! - **Deadlines:** dates of the week kept (finished in time) or missed (passed while still open).
//! - **What it cost you:** questions, interruptions and reading, as `attention` counts them.
//! - **Time saved, estimated:** a fixed, visible estimate per thing done (`ESTIMATES`), minus what it
//!   cost you; never called measured.
//! - **Money saved:** estimated (the yearly fee of contracts whose notice deadline was kept) and
//!   proven (only what you confirmed: a contract cancelled or changed, with the amount), apart, per
//!   currency.

use std::collections::{BTreeMap, HashSet};

use serde_json::{Value, json};

use crate::{domain::Zetlyn, flows, world};

/// Minutes a person would have spent, per thing Zetlyn did: fixed and shown, so the estimate can be
/// checked (2026-12-28).
pub const ESTIMATES: [(&str, &str, u32); 6] = [
    ("mail", "a mail handled (read, sorted, its PDF filed)", 2),
    ("document", "a document or file handled", 3),
    ("run", "a scheduled run (a briefing, a watch, a report)", 5),
    ("aside", "something set aside as not relevant (you never had to look)", 1),
    ("result", "a result kept for you (found, summarised, drafted)", 2),
    ("date", "a date kept in mind until it was dealt with", 5),
];

fn minutes(kind: &str) -> u32 {
    ESTIMATES.iter().find(|e| e.0 == kind).map(|e| e.2).unwrap_or(0)
}

/// The Monday of the week a day lies in (days since 1970; 5 Jan 1970 was a Monday).
pub fn monday(day: i64) -> i64 {
    day - (day + 3).rem_euclid(7)
}

/// One week, from its Monday (local days).
pub async fn week(z: &Zetlyn, monday_day: i64) -> Result<Value, kernable::BoxError> {
    let off = crate::briefing::utc_offset();
    let today = world::today_days();
    let since = monday_day * 86_400 - off;
    // To Sunday night: what has not happened yet is simply not there (not cut at "now", which would
    // leave out what happened this very second).
    let until = since + 7 * 86_400;
    let last_day = (monday_day + 6).min(today);
    let in_week = |t: i64| t >= since && t < until;

    // Cases and runs.
    let items = flows::items(z, json!({})).await?;
    let (mut mails, mut docs, mut runs, mut aside, mut failed) = (0usize, 0usize, 0usize, 0usize, 0usize);
    let mut failed_mandates: HashSet<String> = HashSet::new();
    for i in items.iter().filter(|i| in_week(i.at)) {
        match (i.kind.as_str(), i.status.as_str()) {
            ("tick", "done") => runs += 1,
            (_, "failed" | "late") => {
                failed += 1;
                failed_mandates.insert(i.mandate.clone());
            }
            (_, "sorted out" | "declined") => aside += 1,
            ("mail", "done") => mails += 1,
            (_, "done") => docs += 1,
            _ => {}
        }
    }
    let results = crate::results::list(z, None, None).await?.into_iter().filter(|r| in_week(r.kept.at)).count();

    // Your world: dates of the week, matters closed, savings.
    let w = world::get(z).await?;
    let finished = |t: &world::ThingView| world::FINISHED.contains(&t.state.as_str());
    let (mut kept, mut missed, mut closed) = (vec![], vec![], 0usize);
    let mut estimated: BTreeMap<String, f64> = BTreeMap::new();
    let mut proven: BTreeMap<String, f64> = BTreeMap::new();
    for t in w.things.values() {
        if t.finished_at > 0 && in_week(t.finished_at) {
            closed += 1;
        }
        if let Some(s) = t.saving.as_ref().filter(|s| in_week(s.at)) {
            *proven.entry(if s.currency.is_empty() { "EUR".into() } else { s.currency.clone() }).or_default() += s.amount;
        }
        let Some((d, why)) = world::key_date(t) else { continue };
        if d < monday_day || d > last_day {
            continue;
        }
        // Kept: finished by the end of its day (finished before this was kept: counted as in time).
        let in_time = finished(t) && (t.finished_at == 0 || t.finished_at < (d + 1) * 86_400 - off);
        if in_time {
            kept.push(json!({ "id": t.id, "title": t.name, "why": why, "kind": t.kind, "cost": t.cost, "saving": t.saving }));
            if t.kind == "agreement" && t.cost.amount > 0.0 && t.saving.is_none() {
                *estimated.entry(if t.cost.currency.is_empty() { "EUR".into() } else { t.cost.currency.clone() }).or_default() += t.cost.yearly();
            }
        } else if d < today || (d == today && finished(t)) {
            missed.push(json!({ "id": t.id, "title": t.name, "why": why }));
        }
    }

    // Responsibilities: running mandates and watched dates.
    let o = crate::domain::overview(z).await?;
    let problems = crate::problems::list(z, None).await.unwrap_or_default();
    let mut resp = vec![];
    for (id, m) in o["mandates"].as_object().into_iter().flatten() {
        if m["paused"].as_bool() == Some(true) {
            continue;
        }
        let Ok(Some(flow)) = serde_json::from_value::<Option<flows::Flow>>(m["flow"].clone()) else { continue };
        // Only what was handed over by then: a past week is counted as it stood.
        if !flows::missing(&flow).is_empty() || m["flow_at"].as_i64().is_some_and(|t| t / 1000 >= until) {
            continue;
        }
        let open = problems.iter().any(|p| p.opened.mandate == *id);
        let why = if failed_mandates.contains(id) { "a run failed or was late this week" } else if open { "it has an open problem" } else { "" };
        resp.push(json!({ "kind": "mandate", "name": m["name"].as_str().unwrap_or(id), "go": format!("/mandates/{id}"), "reliably": why.is_empty(), "why": why }));
    }
    let missed_names: HashSet<String> = missed.iter().filter_map(|m| m["title"].as_str().map(String::from)).collect();
    for l in world::open_loops(&w, today) {
        let Some(t) = w.things.get(&l.id) else { continue };
        if world::key_date(t).is_none() || t.at >= until {
            continue;
        }
        let overdue = l.days.is_some_and(|d| d < 0);
        let why = if missed_names.contains(&l.name) || overdue { "its date passed while it was still open" } else { "" };
        resp.push(json!({ "kind": "date", "name": l.name, "go": format!("/world/{}", l.id), "reliably": why.is_empty(), "why": why }));
    }
    let reliably = resp.iter().filter(|r| r["reliably"] == true).count();

    // What it cost you.
    let spent: Vec<_> = crate::attention::since(z, since).await?.into_iter().filter(|s| s.e.at < until).collect();
    let count = |k: &str| spent.iter().filter(|s| s.e.kind == k).count();
    let cost_secs: u64 = spent.iter().map(|s| u64::from(s.e.seconds)).sum();

    // Time saved, estimated.
    let did = [("mail", mails), ("document", docs), ("run", runs), ("aside", aside), ("result", results), ("date", kept.len())];
    let gross: u64 = did.iter().map(|(k, n)| u64::from(minutes(k)) * *n as u64 * 60).sum();
    let net = gross as i64 - cost_secs as i64;

    Ok(json!({
        "monday": world::day_string(monday_day),
        "sunday": world::day_string(monday_day + 6),
        "complete": monday_day + 7 <= today,
        "responsibilities": { "total": resp.len(), "reliably": reliably, "list": resp },
        "taken_over": { "mails": mails, "documents": docs, "runs": runs, "set_aside": aside, "results": results, "closed": closed, "failed": failed },
        "deadlines": { "kept": kept, "missed": missed },
        "cost": { "decisions": count("decision"), "interruptions": count("interruption"), "reading": count("reading"), "seconds": cost_secs },
        "time": { "estimated_seconds": gross, "net_seconds": net, "estimates": ESTIMATES.iter().map(|(k, what, m)| json!({ "kind": k, "what": what, "minutes": m, "count": did.iter().find(|d| d.0 == *k).map(|d| d.1).unwrap_or(0) })).collect::<Vec<_>>() },
        "money": { "estimated": estimated, "proven": proven },
    }))
}

/// This week so far and the weeks before (newest first), with what the old Saturday review offered:
/// what matters next week and what you could hand over.
pub async fn report(z: &Zetlyn, weeks: i64) -> Result<Value, kernable::BoxError> {
    let this = monday(world::today_days());
    let mut list = vec![];
    for k in 0..weeks.clamp(1, 12) {
        list.push(week(z, this - 7 * k).await?);
    }
    let review = crate::situation::review(z, 7).await?;
    Ok(json!({ "weeks": list, "next": review["next"], "hand_over": review["hand_over"], "still_open": review["still_open"] }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn weeks_start_on_monday() {
        let mon = world::parse_day("2026-12-28").unwrap();
        assert_eq!(monday(mon), mon);
        assert_eq!(monday(mon + 6), mon, "Sunday belongs to the week before it");
        assert_eq!(monday(mon + 7), mon + 7);
        assert_eq!(minutes("date"), 5);
        assert_eq!(minutes("nothing"), 0);
    }

    #[test]
    fn a_fee_counts_over_a_year() {
        let c = |amount: f64, per: &str| world::Cost { amount, currency: "EUR".into(), per: per.into() };
        assert_eq!(c(39.99, "month").yearly(), 39.99 * 12.0);
        assert_eq!(c(100.0, "quarter").yearly(), 400.0);
        assert_eq!(c(120.0, "year").yearly(), 120.0);
        assert_eq!(c(50.0, "").yearly(), 50.0);
    }
}
