//! Open matters to the end (MILESTONE.md M1 1.1, decided 2026-12-28): what you wait for is followed
//! up until it is done, and done only with evidence.
//!
//! - **When to follow up:** a day after the date it was expected, else after the waiting time (seven
//!   days, or as set for the matter); the next one the waiting time after you sent the last.
//! - **Prepared, never sent:** Zetlyn writes the follow-up (the local model, in the matter's language;
//!   a plain text without a model) and, where a Gmail connection may write and the contact is an
//!   address, puts it into Gmail's drafts. Today shows it with the text, the draft, "I sent it", "It
//!   came" and "Later". You send it.
//! - **Stuck:** two follow-ups sent and still nothing after the waiting time: Today asks you what now
//!   (give up, wait longer, follow up once more).
//! - **Done** only with evidence: a mail that proves it (1.1b) or your word, kept on the matter.

use std::time::Duration;

use serde_json::{Value, json};

use crate::{
    domain::Zetlyn,
    world::{self, FollowUp, ThingView},
};

/// Days to wait before a follow-up when the matter says nothing else.
pub const WAIT_DAYS: i64 = 7;
/// Follow-ups before Zetlyn asks you what now.
pub const MAX_FOLLOW_UPS: usize = 2;

fn wait(t: &ThingView) -> i64 {
    if t.wait_days == 0 { WAIT_DAYS } else { i64::from(t.wait_days) }
}

fn day_of(t: i64) -> i64 {
    (t + crate::briefing::utc_offset()).div_euclid(86_400)
}

/// Something you wait for that is still open.
pub fn waiting(t: &ThingView) -> bool {
    t.kind == "waiting" && !world::FINISHED.contains(&t.state.as_str())
}

/// The follow-up prepared and not sent yet.
pub fn pending(t: &ThingView) -> Option<&FollowUp> {
    t.follow_ups.iter().rev().find(|f| f.sent_at == 0)
}

fn sent(t: &ThingView) -> Vec<&FollowUp> {
    t.follow_ups.iter().filter(|f| f.sent_at > 0).collect()
}

/// "Later" holds a matter back until its date.
fn held(t: &ThingView, today: i64) -> bool {
    world::parse_day(&t.next).is_some_and(|n| n > today)
}

/// The day a follow-up is due, if one is still to come: a day after the expected date, else after
/// the waiting time; then the waiting time after the last one you sent.
pub fn follow_up_day(t: &ThingView) -> Option<i64> {
    if !waiting(t) || pending(t).is_some() {
        return None;
    }
    let s = sent(t);
    if s.len() >= MAX_FOLLOW_UPS {
        return None;
    }
    Some(match s.last() {
        Some(f) => day_of(f.sent_at) + wait(t),
        None => match world::parse_day(&t.due) {
            Some(d) => d + 1,
            None => day_of(t.at) + wait(t),
        },
    })
}

/// Two follow-ups sent and still nothing after the waiting time: Zetlyn asks you what now.
pub fn stuck(t: &ThingView, today: i64) -> bool {
    let s = sent(t);
    waiting(t) && pending(t).is_none() && s.len() >= MAX_FOLLOW_UPS && s.last().is_some_and(|f| day_of(f.sent_at) + wait(t) <= today) && !held(t, today)
}

/// A follow-up due now (not held back by "Later").
pub fn due(t: &ThingView, today: i64) -> bool {
    follow_up_day(t).is_some_and(|d| d <= today) && !held(t, today)
}

/// The follow-up's text without a model: short, in German or English as the matter is written.
pub fn plain_text(t: &ThingView, number: usize) -> String {
    let german = whatlang::detect(&format!("{} {}", t.name, t.note)).is_some_and(|i| i.lang() == whatlang::Lang::Deu);
    let what = t.name.trim();
    match (german, number) {
        (true, 1) => format!("Guten Tag,\n\nich warte noch auf Folgendes: {what}. Können Sie mir bitte sagen, wann ich damit rechnen kann?\n\nVielen Dank und freundliche Grüße"),
        (true, _) => format!("Guten Tag,\n\nich hatte bereits nachgefragt und warte weiterhin auf: {what}. Bitte geben Sie mir kurz Bescheid, wie der Stand ist.\n\nVielen Dank und freundliche Grüße"),
        (false, 1) => format!("Hello,\n\nI am still waiting for the following: {what}. Could you let me know when I can expect it?\n\nThank you and kind regards"),
        (false, _) => format!("Hello,\n\nI already asked and am still waiting for: {what}. Please let me know where things stand.\n\nThank you and kind regards"),
    }
}

/// The follow-up's text: the local model writes it from the matter alone; without one, the plain text.
async fn write(z: &Zetlyn, t: &ThingView, number: usize) -> String {
    let model = crate::domain::overview(z).await.ok().and_then(|o| o["spaces"]["default"]["model"]["model"].as_str().map(String::from));
    let Some(model) = model else { return plain_text(t, number) };
    let facts = format!("What the owner waits for: {}\nNote: {}\nExpected by: {}\nFollow-up number: {number}", t.name, t.note, if t.due.is_empty() { "not said" } else { t.due.as_str() });
    let system = "You write a short, polite follow-up message for the owner, who is still waiting for something (a refund, a delivery, an answer). \
In the language the matter is written in. Three to five sentences, plain text, a greeting and a closing without a name. Use only the facts given; never invent order numbers, amounts or dates.";
    let schema = json!({ "type": "object", "properties": { "text": { "type": "string" } }, "required": ["text"] });
    match crate::model::ask_json_call(&model, system, &facts, schema).await.0 {
        Ok(v) => v["text"].as_str().map(str::trim).filter(|x| x.len() > 20).map(String::from).unwrap_or_else(|| plain_text(t, number)),
        Err(_) => plain_text(t, number),
    }
}

/// A Gmail connection that may write drafts: its id.
async fn writer(z: &Zetlyn) -> Option<String> {
    crate::intake::of_kind(z, "mail").await.ok()?.into_iter().find(|c| c.set.on && c.set.type_ == crate::connections::GMAIL && c.set.writes()).map(|c| c.id)
}

/// Prepares the next follow-up for a matter: its text, and a Gmail draft where Zetlyn may write and
/// the contact is an address. Never sent.
pub async fn prepare(z: &Zetlyn, t: &ThingView) -> Result<FollowUp, String> {
    let number = sent(t).len() + 1;
    let text = write(z, t, number).await;
    let to = t.contact.trim().to_string();
    let mut draft_link = String::new();
    if to.contains('@') {
        if let Some(c) = writer(z).await {
            let subject = if number == 1 { format!("Nachfrage: {}", t.name) } else { format!("Erneute Nachfrage: {}", t.name) };
            let msg = crate::gmail::reply_message(&to, &subject, None, &text);
            if crate::gmail::create_draft(&c, &msg, "").await.is_ok() {
                draft_link = format!("https://mail.google.com/mail/?authuser={}#drafts", crate::oauth::account(&c).unwrap_or_default());
            }
        }
    }
    let f = FollowUp { prepared_at: crate::calendar::unix_now(), text, to, draft_link, sent_at: 0 };
    let cmd = kernable::Submit::new(crate::domain::WORLD, "thing", &t.id, "PrepareFollowUp").data(&f);
    match z.submit(cmd).await.map_err(|e| e.to_string())? {
        kernable::Outcome::Committed(_) => Ok(f),
        kernable::Outcome::Rejected(r) => Err(r.message),
    }
}

/// Prepares every follow-up that is due. How many.
pub async fn check(z: &Zetlyn) -> Result<usize, String> {
    // One at a time: the hourly round and a check you start never prepare the same follow-up twice.
    static ONE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    let _one = ONE.lock().await;
    let w = world::get(z).await.map_err(|e| e.to_string())?;
    let today = world::today_days();
    let mut n = 0;
    for t in w.things.values().filter(|t| due(t, today)) {
        if prepare(z, t).await.is_ok() {
            n += 1;
        }
    }
    Ok(n)
}

/// A minute after start, then every hour: follow-ups that are due get prepared.
pub fn start(z: Zetlyn) {
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_secs(60)).await;
        loop {
            if !crate::access::paused() {
                let _ = check(&z).await;
            }
            tokio::time::sleep(Duration::from_secs(3600)).await;
        }
    });
}

/// "Follow up once more" after two: the next one now, beyond the usual two.
pub async fn again(z: &Zetlyn, id: &str) -> Result<Value, String> {
    static ONE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    let _one = ONE.lock().await;
    let w = world::get(z).await.map_err(|e| e.to_string())?;
    let t = w.things.get(id).filter(|t| waiting(t)).ok_or("no such open matter")?;
    if pending(t).is_some() {
        return Err("a follow-up is ready already".into());
    }
    let f = prepare(z, t).await?;
    Ok(serde_json::to_value(f).unwrap_or_default())
}

/* ---------- from mail (MILESTONE M1 1.1b) ---------- */

/// A mail's ids: its own Message-ID, and those it answers (In-Reply-To, References), without <>.
/// The addresses a mail went to (To, Cc), lower case.
pub fn recipients(raw: &[u8]) -> Vec<String> {
    let Some(m) = mail_parser::MessageParser::default().parse(raw) else { return vec![] };
    let mut out = vec![];
    for a in [m.to(), m.cc()].into_iter().flatten() {
        for x in a.iter() {
            if let Some(e) = x.address() {
                out.push(e.to_lowercase());
            }
        }
    }
    out
}

/// Whether an address belongs to a matter's contact: the same address, or the same domain.
pub fn same_party(address: &str, contact: &str) -> bool {
    let (a, c) = (address.trim().to_lowercase(), contact.trim().to_lowercase());
    if a.is_empty() || c.is_empty() {
        return false;
    }
    let dom = |x: &str| x.rsplit_once('@').map(|(_, d)| d.to_string()).unwrap_or_default();
    a == c || (!dom(&a).is_empty() && dom(&a) == dom(&c) && !matches!(dom(&a).as_str(), "gmail.com" | "googlemail.com" | "gmx.de" | "gmx.net" | "web.de" | "outlook.com" | "hotmail.com" | "icloud.com" | "me.com" | "yahoo.com" | "t-online.de"))
}

pub fn mail_ids(raw: &[u8]) -> (String, Vec<String>) {
    use mail_parser::HeaderValue;
    let Some(m) = mail_parser::MessageParser::default().parse(raw) else { return (String::new(), vec![]) };
    let list = |h: &HeaderValue| -> Vec<String> {
        match h {
            HeaderValue::Text(t) => vec![t.to_string()],
            HeaderValue::TextList(l) => l.iter().map(|x| x.to_string()).collect(),
            _ => vec![],
        }
    };
    let mut answers = list(m.in_reply_to());
    answers.extend(list(m.references()));
    (m.message_id().unwrap_or("").to_string(), answers)
}

/// By when, read by rule from a mail's text, never from the model (it made "bis Freitag" a Friday in
/// the past, 2026-12-28): the first date after "by", "until", "bis", "spätestens", counted from the
/// day the mail came.
pub fn deadline(text: &str, mail_day: i64) -> String {
    let low = text.to_lowercase();
    for w in ["by ", "until ", "before ", "bis zum ", "bis ", "spätestens "] {
        let mut from = 0;
        while let Some(i) = low[from..].find(w).map(|i| i + from) {
            let end = low.char_indices().map(|(k, _)| k).find(|k| *k >= i + w.len() + 28).unwrap_or(low.len());
            if let Some(day) = world::dates_in(&low[i..end], mail_day).0.into_iter().find(|d| *d >= mail_day) {
                return world::day_string(day);
            }
            from = i + w.len();
        }
    }
    String::new()
}

/// How much two names share: the part of the shorter one's words (of four letters or more) found in
/// the other.
pub fn overlap(a: &str, b: &str) -> f64 {
    let words = |x: &str| -> std::collections::HashSet<String> { x.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| w.chars().count() >= 4).map(String::from).collect() };
    let (wa, wb) = (words(a), words(b));
    let (small, big) = if wa.len() <= wb.len() { (&wa, &wb) } else { (&wb, &wa) };
    if small.is_empty() {
        return 0.0;
    }
    small.iter().filter(|w| big.contains(*w)).count() as f64 / small.len() as f64
}

/// The open matters a mail may settle or add to: what you wait for and what you owe.
fn open_matters(w: &world::World) -> Vec<&ThingView> {
    w.things.values().filter(|t| matches!(t.kind.as_str(), "waiting" | "commitment") && !world::FINISHED.contains(&t.state.as_str())).collect()
}

/// The first finished state of a kind (waiting: arrived, commitment: fulfilled).
fn done_state(kind: &str) -> &'static str {
    world::states(kind).iter().find(|s| world::FINISHED.contains(s)).copied().unwrap_or("fulfilled")
}

/// What a mail does to your open matters: your reply closes the request it answers (by its ids, no
/// model); else the local model reads it with the list of open matters and says which it settles
/// and which new ones it brings (a request to you, something you wait for, a promise you made).
/// What it did, in words, and as data.
pub async fn from_mail(z: &Zetlyn, model: Option<&str>, data: &Value, text: &str, take: bool, mandate: &str) -> Result<(String, Value), String> {
    let e = |x: kernable::BoxError| x.to_string();
    let sent = data["direction"] == "sent";
    let sender = data["sender"].as_str().unwrap_or("");
    let subject = data["subject"].as_str().unwrap_or("");
    let link = data["gmail_link"].as_str().unwrap_or("").to_string();
    let when = crate::world::day_string(day_of(data["received"].as_i64().unwrap_or(0)));
    let raw = match data["message"].as_i64() {
        Some(m) => z.kernable.data().get(crate::domain::WORK, &format!("imapmail/{m}")).await.map_err(|x| x.to_string())?.map(|f| f.data),
        None => None,
    };
    let (own_id, answers) = raw.as_deref().map(mail_ids).unwrap_or_default();
    // Your sent reply compared with Zetlyn's draft for the mail it answers (M2 2.2).
    if sent {
        crate::outcomes::reply_sent(z, &answers, text).await;
    }
    // Who the mail is with: its sender, or for sent mail its recipients. A mail closes only a
    // matter with the same party (whatever the model says), so your mail to Bernd never closes
    // what you owe Anna (seen 2026-12-28).
    let parties: Vec<String> = if sent { raw.as_deref().map(recipients).unwrap_or_default() } else { vec![sender.to_lowercase()] };
    let with_party = |t: &ThingView| t.contact.is_empty() || parties.iter().any(|p| same_party(p, &t.contact));
    let w = world::get(z).await.map_err(e)?;
    let open = open_matters(&w);
    let mut closed: Vec<String> = vec![];
    let mut added: Vec<String> = vec![];

    // 1. Your reply closes the request it answers: by its ids, no model.
    if sent {
        for t in open.iter().filter(|t| t.kind == "commitment" && !t.mail_ref.is_empty() && answers.iter().any(|a| a == &t.mail_ref)) {
            world::act(z, &t.id, "evidence", &json!({ "what": format!("your reply of {when}: {subject}"), "link": link, "state": done_state(&t.kind) })).await.map_err(e)?;
            closed.push(t.name.clone());
        }
    }

    // 2. The local model: which matters this mail settles, and which new ones it brings.
    if let Some(model) = model {
        let candidates: Vec<&&ThingView> = open.iter().filter(|t| if sent { t.kind == "commitment" } else { t.kind == "waiting" }).filter(|t| !closed.contains(&t.name) && with_party(t)).take(40).collect();
        let list: String = candidates.iter().enumerate().map(|(i, t)| format!("{}. {}{}\n", i + 1, t.name, if t.contact.is_empty() { String::new() } else { format!(" (with {})", t.contact) })).collect();
        let facts = format!(
            "Mail {} on {when}\n{}: {sender}\nSubject: {subject}\n\n{}\n\nOpen matters (number. what):\n{}",
            if sent { "you sent" } else { "you received" },
            if sent { "To" } else { "From" },
            text.chars().take(6000).collect::<String>(),
            if list.is_empty() { "none\n".to_string() } else { list }
        );
        let system = if sent {
            "You read a mail the owner sent, for their open matters. settles: the numbers of open matters this mail fulfils (the owner did what they promised, or answered what was asked), only if the mail clearly does it. new: every promise the owner makes in this mail, anything they say they will do or send (\"I'll send you the photos by Sunday\", \"ich schicke dir … bis …\"): kind promise, what (short, written in the same language as the mail: a German mail gives German words, e.g. \"Bernd die Fotos schicken\"), the address it was sent to. Never invent; an empty list when nothing fits."
        } else {
            "You read a mail the owner received, for their open matters. First settles: the numbers of open matters this mail settles. A mail from the party of an open matter saying it is done (the refund is issued or paid, the delivery has arrived or is on its way to be delivered today, the answer they waited for is given) settles it; that mail then brings nothing new about it. Only if the mail clearly says so. new: what this mail brings: a request to the owner that needs their action or answer (kind request), or something the owner now waits for from someone (an order confirmed, a refund or a delivery announced: kind waiting), with what (short, written in the same language as the mail: a German mail gives German words) and the address to ask. Newsletters and adverts bring nothing. Never invent; empty lists when nothing fits."
        };
        // Sent mail can only bring your promises; received mail requests and what you wait for.
        let kinds = if sent { json!(["promise"]) } else { json!(["request", "waiting"]) };
        let schema = json!({ "type": "object", "properties": {
            "settles": { "type": "array", "items": { "type": "integer" } },
            "new": { "type": "array", "items": { "type": "object", "properties": {
                "kind": { "enum": kinds }, "what": { "type": "string" }, "address": { "type": "string" } },
                "required": ["kind", "what", "address"] } } },
            "required": ["settles", "new"] });
        if let Ok(v) = crate::model::ask_json_call(model, system, &facts, schema).await.0 {
            for n in v["settles"].as_array().into_iter().flatten().filter_map(Value::as_u64) {
                let Some(t) = candidates.get((n as usize).wrapping_sub(1)) else { continue };
                let what = if sent { format!("your mail of {when}: {subject}") } else { format!("a mail from {sender} on {when}: {subject}") };
                world::act(z, &t.id, "evidence", &json!({ "what": what, "link": link, "state": done_state(&t.kind) })).await.map_err(e)?;
                closed.push(t.name.clone());
            }
            for n in v["new"].as_array().into_iter().flatten().take(3) {
                let what = n["what"].as_str().unwrap_or("").trim();
                if what.chars().count() < 4 {
                    continue;
                }
                // Not twice: what largely repeats an open matter is that matter, not a new one (the
                // model made a refund confirmation a new request once, 2026-12-28).
                if open.iter().any(|t| overlap(&t.name, what) >= 0.5) {
                    continue;
                }
                let kind = match (n["kind"].as_str(), sent) {
                    (Some("promise"), true) => "commitment",
                    (Some("request"), false) => "commitment",
                    (Some("waiting"), false) => "waiting",
                    _ => continue,
                };
                let name = if kind == "commitment" && !sent { format!("Reply to {}: {what}", data["sender_name"].as_str().filter(|x| !x.is_empty()).unwrap_or(sender)) } else { what.to_string() };
                let by = deadline(text, day_of(data["received"].as_i64().unwrap_or_else(crate::calendar::unix_now)));
                let a = world::Added { kind: kind.into(), name: name.clone(), note: format!("From {} mail of {when}: {subject}", if sent { "your" } else { "a" }), due: by, area: data["space"].as_str().unwrap_or("").to_string(), ..Default::default() };
                // Taken in, or proposed for you to confirm, as the mandate's level says (M2 2.1).
                let added_id = if take { world::add(z, &a).await } else { world::propose(z, &a.kind, &a.name, &a.note, &a.due, &a.area, mandate).await };
                let Ok(Some(id)) = added_id else { continue };
                // Who it is with: for your promise the mail's recipient, never the model's guess (it gave
                // the owner's own address, 2026-12-28); for a received mail the address to ask.
                let address = if sent { parties.first().cloned().unwrap_or_default() } else { n["address"].as_str().filter(|a| a.contains('@')).map(String::from).unwrap_or_else(|| sender.to_string()) };
                let mail_ref = if kind == "commitment" && !sent { own_id.clone() } else { String::new() };
                let _ = world::act(z, &id, "matter", &json!({ "contact": address, "mail_ref": mail_ref })).await;
                added.push(name);
            }
        }
    }
    let note = match (closed.is_empty(), added.is_empty()) {
        (true, true) => "No open matter in it".to_string(),
        _ => [(!closed.is_empty()).then(|| format!("closed: {}", closed.join(", "))), (!added.is_empty()).then(|| format!("new: {}", added.join(", ")))].into_iter().flatten().collect::<Vec<_>>().join(" · "),
    };
    Ok((note, json!({ "closed": closed, "added": added })))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn matter(due: &str, at_day: i64) -> ThingView {
        ThingView { id: "t".into(), kind: "waiting".into(), name: "Rückerstattung vom Shop".into(), state: "waiting".into(), due: due.into(), at: at_day * 86_400 + 43_200 - crate::briefing::utc_offset(), ..Default::default() }
    }

    #[test]
    fn a_follow_up_comes_after_the_expected_date_or_the_waiting_time() {
        let today = world::parse_day("2026-12-28").unwrap();
        let t = matter("2026-12-30", today);
        assert_eq!(follow_up_day(&t), Some(today + 3), "a day after the expected date");
        let t = matter("", today);
        assert_eq!(follow_up_day(&t), Some(today + 7), "else after seven days");
        let t = ThingView { wait_days: 3, ..matter("", today) };
        assert_eq!(follow_up_day(&t), Some(today + 3), "or the waiting time set");
        assert!(!due(&matter("", today), today));
        assert!(due(&matter("", today - 7), today));
    }

    #[test]
    fn prepared_once_then_after_you_sent_it_then_it_asks() {
        let today = world::parse_day("2026-12-28").unwrap();
        let mut t = matter("", today - 20);
        t.follow_ups.push(FollowUp { prepared_at: 1, text: "x".into(), ..Default::default() });
        assert_eq!(follow_up_day(&t), None, "one is ready: no second");
        t.follow_ups[0].sent_at = (today - 10) * 86_400;
        assert_eq!(follow_up_day(&t), Some(today - 3), "the waiting time after you sent it");
        t.follow_ups.push(FollowUp { prepared_at: 2, text: "y".into(), sent_at: (today - 8) * 86_400, ..Default::default() });
        assert_eq!(follow_up_day(&t), None, "two sent: no third by itself");
        assert!(stuck(&t, today), "it asks what now");
        let held = ThingView { next: world::day_string(today + 2), ..t.clone() };
        assert!(!stuck(&held, today), "Later holds it back");
        let done = ThingView { state: "arrived".into(), ..t };
        assert!(!stuck(&done, today) && follow_up_day(&done).is_none(), "done: nothing more");
    }

    #[test]
    fn a_mail_says_which_mail_it_answers() {
        let raw = b"From: me@example.com\r\nTo: anna@example.org\r\nSubject: Re: Photos\r\nMessage-ID: <r1@me>\r\nIn-Reply-To: <q1@anna>\r\nReferences: <q0@anna> <q1@anna>\r\n\r\nHere they are.";
        let (id, answers) = mail_ids(raw);
        assert_eq!(id, "r1@me");
        assert!(answers.contains(&"q1@anna".to_string()) && answers.contains(&"q0@anna".to_string()), "{answers:?}");
        assert_eq!(recipients(raw), vec!["anna@example.org".to_string()]);
        assert!(same_party("Service@Shop.example", "orders@shop.example"), "the same company");
        assert!(!same_party("bernd@gmail.com", "anna@gmail.com"), "a mail provider is no party");
        assert!(same_party("anna@example.org", "anna@example.org") && !same_party("", "anna@example.org"));
        assert!(overlap("Rückerstattung vom Schuhladen für die Schuhe", "Reply to Schuhladen: Rückerstattung für die Schuhe") >= 0.5);
        assert!(overlap("Send Bernd the photos", "Reply to Anna: tax documents") < 0.5);
        assert_eq!(done_state("waiting"), "arrived");
        assert_eq!(done_state("commitment"), "fulfilled");
    }

    #[test]
    fn a_deadline_comes_from_the_text_counted_from_the_mails_day() {
        let mon = world::parse_day("2026-12-28").unwrap();
        assert_eq!(deadline("Kannst du mir bis Freitag die Unterlagen schicken?", mon), "2027-01-01");
        assert_eq!(deadline("Please answer by 15 January 2027.", mon), "2027-01-15");
        assert_eq!(deadline("Ich habe am 3. Dezember bestellt.", mon), "", "a date that is no deadline");
    }

    #[test]
    fn the_plain_follow_up_speaks_the_matters_language() {
        let today = world::parse_day("2026-12-28").unwrap();
        assert!(plain_text(&matter("", today), 1).starts_with("Guten Tag"));
        let en = ThingView { name: "Refund from the shop for the returned shoes".into(), ..matter("", today) };
        assert!(plain_text(&en, 2).contains("already asked"));
    }
}
