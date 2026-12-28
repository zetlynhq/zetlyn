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
    fn the_plain_follow_up_speaks_the_matters_language() {
        let today = world::parse_day("2026-12-28").unwrap();
        assert!(plain_text(&matter("", today), 1).starts_with("Guten Tag"));
        let en = ThingView { name: "Refund from the shop for the returned shoes".into(), ..matter("", today) };
        assert!(plain_text(&en, 2).contains("already asked"));
    }
}
