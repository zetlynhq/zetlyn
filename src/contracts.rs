//! My contracts (MILESTONE M2 2.6, decided 2026-12-28): contracts found in new mail and in a folder
//! of contract documents, watched in Your world with their end and notice period.
//!
//! - Each mail or document is read the archive's way (`archive::extract`): the same question, the
//!   same rules on the answer. Only contracts, insurances, subscriptions, memberships, leases and
//!   loans with a counterpart count.
//! - A contract not known yet is proposed to Your world ("found, please confirm"); taken in at once
//!   only at the mandate's level 4 for Your world. One known already gets a missing end or notice
//!   period filled in; another end than the one you confirmed is kept beside it for you to decide,
//!   never taken over silently.
//! - Reminders come from Your world: four weeks before the last day to give notice on Today, one
//!   week before with a notification (`world::lead`, `situation::route`).
//! - Ending one: a notice letter drafted for you to check and send yourself (`notice_letter`).
//!   Never sent, never signed.

use serde_json::{Value, json};

use crate::{domain::Zetlyn, world};

/// The kinds that are a contract you can keep or end.
const KINDS: [&str; 6] = ["insurance", "contract", "subscription", "membership", "lease", "loan"];

/// Letters and digits only, lower case: "HUK-Coburg" and "Huk Coburg" are the same.
fn squash(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

/// Whether a thing in Your world is the contract with this counterpart.
pub fn same_counterpart(thing_name: &str, counterpart: &str) -> bool {
    let c = squash(counterpart);
    c.chars().count() >= 3 && squash(thing_name).contains(&c)
}

/// What the model is shown: a mail with its sender, date and subject (and its first PDF), or a
/// document with its name.
pub fn prompt(data: &Value, text: &str, pdf: &str) -> String {
    let body: String = text.chars().take(2_000).collect();
    if data["message"].is_null() {
        let name = data["name"].as_str().unwrap_or("document");
        let doc: String = text.chars().take(3_000).collect();
        return format!("Document: {name}\n\n{doc}");
    }
    let day = data["date"].as_i64().or(data["at"].as_i64()).map(crate::conversations::day).unwrap_or_default();
    let pdf: String = pdf.chars().take(1_500).collect();
    format!(
        "From: {} <{}>\nDate: {day}\nSubject: {}\n\n{body}{}",
        data["sender_name"].as_str().unwrap_or(""),
        data["sender"].as_str().unwrap_or(""),
        data["subject"].as_str().unwrap_or(""),
        if pdf.is_empty() { String::new() } else { format!("\n\n--- first PDF ---\n{pdf}") }
    )
}

/// The contract a reading found, as Your world keeps it; `None` if it is not one.
#[derive(Debug, PartialEq)]
pub struct Found {
    pub name: String,
    pub counterpart: String,
    /// When it ends or next renews (YYYY-MM-DD), moved on by its term if passed; may be empty.
    pub due: String,
    pub notice: String,
    pub every: String,
    pub cost: world::Cost,
}

pub fn found(v: &serde_json::Map<String, Value>, today: i64) -> Option<Found> {
    if v.get("signal").and_then(Value::as_str) != Some("obligation") {
        return None;
    }
    let kind = v.get("obligation_kind").and_then(Value::as_str).filter(|k| KINDS.contains(k))?;
    let counterpart = v.get("counterpart").and_then(Value::as_str).map(str::trim).filter(|c| c.chars().count() >= 2)?.to_string();
    let term = v.get("renews_every").and_then(Value::as_str).unwrap_or("");
    let due = v
        .get("end_or_renewal_date")
        .and_then(Value::as_str)
        .and_then(world::parse_day)
        .map(|d| if term.is_empty() { d } else { crate::archive::next_date(d, term, today) })
        .filter(|d| world::plausible_due(&world::day_string(*d), today))
        .map(world::day_string)
        .unwrap_or_default();
    let notice = v.get("notice_days").and_then(Value::as_i64).map(crate::archive::notice_text).unwrap_or_default();
    let amount = v.get("amount").and_then(Value::as_f64).unwrap_or(0.0);
    let per = match v.get("period").and_then(Value::as_str) {
        Some("monthly") => "month",
        Some("quarterly") => "quarter",
        Some("yearly") => "year",
        _ => "",
    };
    let currency = v.get("currency").and_then(Value::as_str).filter(|c| *c != "other").unwrap_or("").to_string();
    Some(Found {
        name: format!("{} · {counterpart}", crate::archive::kind_label(kind)),
        counterpart,
        due,
        notice,
        every: crate::archive::every_text(term).to_string(),
        cost: if per.is_empty() || amount <= 0.0 { world::Cost::default() } else { world::Cost { amount, currency, per: per.into() } },
    })
}

/// One mail or document for "My contracts": what it says about a contract goes into Your world.
/// Returns the step's note and data.
pub async fn from_item(z: &Zetlyn, model: &str, data: &Value, text: &str, pdf: &str, take: bool, mandate: &str, area: &str) -> Result<(String, Value), String> {
    let shown = prompt(data, text, pdf);
    let v = crate::archive::extract(model, &shown).await?;
    let today = world::today_days();
    let Some(f) = found(&v, today) else {
        return Ok(("Nothing about a contract in it".into(), json!({ "contract": null })));
    };
    let w = world::get(z).await.map_err(|e| e.to_string())?;
    let known = w.things.values().find(|t| t.kind == "agreement" && !world::FINISHED.contains(&t.state.as_str()) && same_counterpart(&t.name, &f.counterpart));
    let quote: String = text.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(160).collect();
    if let Some(t) = known {
        let id = t.id.clone();
        // What it lacked is filled in; another end than yours is kept beside it, for you.
        let fill_due = t.due.is_empty() && !f.due.is_empty();
        let fill_notice = t.notice.is_empty() && !f.notice.is_empty();
        let fill_every = t.every.is_empty() && !f.every.is_empty();
        if fill_due || fill_notice || fill_every {
            // Filled in from a mail, not by you: it asks for your OK again, with what was added.
            let pick = |fill: bool, new: &str, old: &str| if fill { new.to_string() } else { old.to_string() };
            world::fill(z, &id, &pick(fill_due, &f.due, &t.due), &pick(fill_notice, &f.notice, &t.notice), &pick(fill_every, &f.every, &t.every)).await.map_err(|e| e.to_string())?;
            return Ok((format!("{}: {} filled in", t.name, [fill_due.then_some("its end"), fill_notice.then_some("its notice period"), fill_every.then_some("its term")].into_iter().flatten().collect::<Vec<_>>().join(", ")), json!({ "contract": id, "filled": true })));
        }
        if !f.due.is_empty() && !t.due.is_empty() && f.due != t.due {
            world::disagree(z, &id, &f.due, &quote).await.map_err(|e| e.to_string())?;
            return Ok((format!("{}: this says it ends {}, Your world says {}; you decide", t.name, f.due, t.due), json!({ "contract": id, "disagrees": f.due })));
        }
        return Ok((format!("{}: known already, nothing new", t.name), json!({ "contract": id })));
    }
    let note = format!("Found in a {} by “My contracts”.", if data["message"].is_null() { "document" } else { "mail" });
    let id = world::propose_terms(z, "agreement", &f.name, &note, &f.due, (&f.notice, &f.every, f.cost.clone()), area, mandate).await.map_err(|e| e.to_string())?;
    let Some(id) = id else {
        return Ok((format!("{}: known already", f.name), json!({ "contract": null })));
    };
    let _ = world::act(z, &id, "link", &json!({ "to": format!("mandate:{mandate}") })).await;
    if take {
        world::act(z, &id, "confirm", &json!({})).await.map_err(|e| e.to_string())?;
    }
    Ok((
        format!("{} {}{}", f.name, if take { "taken into Your world" } else { "found; it waits for your OK in Your world" }, if f.due.is_empty() { String::new() } else { format!(" (ends or renews {})", f.due) }),
        json!({ "contract": id, "new": true }),
    ))
}

/// A notice letter for a contract: written by rule from what Your world knows, in German or English,
/// for you to check, complete and send yourself. Zetlyn never sends or signs it.
pub fn notice_letter(t: &world::ThingView, german: bool) -> (String, String) {
    let who = t.name.split_once(" · ").map(|(_, c)| c).unwrap_or(&t.name).trim().to_string();
    let end = world::parse_day(&t.due).map(world::day_string);
    if german {
        let date = end.as_deref().map(|d| format!("{}.{}.{}", &d[8..10], &d[5..7], &d[..4]));
        let subject = format!("Kündigung: {}", t.name);
        let text = format!(
            "Sehr geehrte Damen und Herren,\n\nhiermit kündige ich meinen Vertrag bei {who} fristgerecht zum nächstmöglichen Termin{}.\n\nVertrags- bzw. Kundennummer: [bitte ergänzen]\n\nBitte bestätigen Sie mir die Kündigung und das Vertragsende schriftlich. Einer Verlängerung oder einem neuen Angebot widerspreche ich.\n\nMit freundlichen Grüßen\n[Ihr Name]\n[Ihre Anschrift]",
            date.map(|d| format!(", nach meinen Unterlagen zum {d}")).unwrap_or_default()
        );
        return (subject, text);
    }
    let subject = format!("Notice of termination: {}", t.name);
    let text = format!(
        "Dear Sir or Madam,\n\nI hereby give notice to terminate my contract with {who} at the next possible date{}.\n\nContract or customer number: [please add]\n\nPlease confirm the termination and the end date in writing. I do not agree to an extension or a new offer.\n\nKind regards\n[Your name]\n[Your address]",
        end.map(|d| format!(", which by my records is {d}")).unwrap_or_default()
    );
    (subject, text)
}

/// The language a contract is in, as far as its words tell: German when they look German.
pub fn looks_german(t: &world::ThingView) -> bool {
    let words = format!(" {} {} {} ", t.name, t.note, t.quote).to_lowercase();
    [" der ", " die ", " und ", "versicherung", "vertrag", "kündigung", "mitgliedschaft", "ä", "ö", "ü", "ß"].iter().any(|w| words.contains(w))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn map(v: Value) -> serde_json::Map<String, Value> {
        v.as_object().cloned().unwrap()
    }

    #[test]
    fn a_contract_is_found_with_its_terms_and_a_passed_renewal_moves_on() {
        let today = world::parse_day("2026-12-28").unwrap();
        let v = map(json!({ "signal": "obligation", "obligation_kind": "insurance", "counterpart": "HUK-Coburg", "amount": 120.5, "currency": "EUR", "period": "yearly", "renews_every": "yearly", "end_or_renewal_date": "2026-12-01", "notice_days": 90 }));
        let f = found(&v, today).unwrap();
        assert_eq!(f.name, "Insurance · HUK-Coburg");
        assert_eq!(f.due, "2027-12-01", "a renewal passed moves on by its term");
        assert_eq!(f.notice, "3 months");
        assert_eq!(f.every, "every 12 months");
        assert_eq!((f.cost.amount, f.cost.per.as_str()), (120.5, "year"));
    }

    #[test]
    fn bills_requests_and_obligations_without_a_counterpart_are_not_contracts() {
        let today = world::parse_day("2026-12-28").unwrap();
        assert!(found(&map(json!({ "signal": "bill", "obligation_kind": null, "counterpart": "Stadtwerke" })), today).is_none());
        assert!(found(&map(json!({ "signal": "obligation", "obligation_kind": "tax", "counterpart": "Finanzamt" })), today).is_none());
        assert!(found(&map(json!({ "signal": "obligation", "obligation_kind": "contract", "counterpart": null })), today).is_none());
    }

    #[test]
    fn the_same_counterpart_in_other_spelling_is_the_same_contract() {
        assert!(same_counterpart("Insurance · HUK-Coburg", "Huk Coburg"));
        assert!(!same_counterpart("Insurance · HUK-Coburg", "Allianz"));
        assert!(!same_counterpart("Contract · O2", "O"), "too short to tell");
    }

    #[test]
    fn the_notice_letter_names_the_end_and_never_signs() {
        let mut t = world::ThingView { id: "x".into(), kind: "agreement".into(), name: "Contract · FitBox Studio".into(), due: "2027-03-31".into(), notice: "1 month".into(), ..Default::default() };
        let (s, de) = notice_letter(&t, true);
        assert!(s.starts_with("Kündigung") && de.contains("zum 31.03.2027") && de.contains("FitBox Studio") && de.contains("[Ihr Name]"));
        t.due = String::new();
        let (_, en) = notice_letter(&t, false);
        assert!(en.contains("next possible date.") && en.contains("[Your name]"));
    }
}
