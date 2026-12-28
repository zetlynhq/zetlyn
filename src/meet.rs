//! Finding a time with people who have no Zetlyn (MILESTONE M3 3.1, decided 2026-12-28).
//!
//! - **You make an invitation:** a title, your first name, a note, and the times you offer. Zetlyn
//!   suggests them from your free times (busy times of all your calendars only); you pick or change.
//! - **A link you send yourself:** the invitation is sealed with a key that lives only in the link's
//!   fragment, and left at the relay (`zetlyn-relay`'s `meet`); Zetlyn gives you a ready text (and a
//!   Gmail draft where you allowed it). Zetlyn never sends it.
//! - **Answers** come sealed to a key only this Zetlyn holds; Zetlyn takes them from the relay every
//!   few minutes while an invitation is open, and names the time that suits the most on Today.
//! - **You confirm:** the page then shows the agreed time to everyone who opens it again; you get a
//!   short confirmation text to send, and can put it into your calendar.
//! - Kept in `data/meet/<id>.sealed` (sealed with this computer's key: the link's key and the answer
//!   key are in it), with the answers: other people's names and notes, nothing else.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use zetlyn_relay::core::{b64, drop_public, open_web, random, seal_sym, unb64};

use crate::domain::Zetlyn;

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Slot {
    pub start: i64,
    pub end: i64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Answer {
    /// The browser's id for its answer: a changed answer replaces the earlier one.
    pub aid: String,
    pub name: String,
    /// The slots that suit (indexes); none: none suits.
    pub yes: Vec<usize>,
    #[serde(default)]
    pub note: String,
    pub at: i64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Invite {
    pub id: String,
    /// The link's key (base64url): never sent to the relay.
    pub key: String,
    /// The owner's token for the relay (only its hash is there).
    pub token: String,
    /// The secret half of the answer key.
    pub answer_secret: String,
    pub title: String,
    pub from: String,
    #[serde(default)]
    pub note: String,
    pub slots: Vec<Slot>,
    /// How many people you invite (0: not said); when that many answered, Today says so.
    #[serde(default)]
    pub expect: usize,
    pub created: i64,
    pub until: i64,
    /// `open`, `agreed`, `cancelled`, `withdrawn`.
    pub state: String,
    #[serde(default)]
    pub answers: Vec<Answer>,
    #[serde(default)]
    pub chosen: Option<usize>,
    /// Answers you have seen (their count when you last looked), for Today.
    #[serde(default)]
    pub seen: usize,
    pub relay: String,
}

static DIR: OnceLock<PathBuf> = OnceLock::new();

pub fn set_dir(data: &Path) {
    let _ = DIR.set(data.join("meet"));
}

fn dir() -> PathBuf {
    DIR.get().cloned().unwrap_or_else(|| PathBuf::from("data/meet"))
}

fn now() -> i64 {
    crate::calendar::unix_now()
}

fn id_ok(id: &str) -> bool {
    id.len() == 22 && unb64(id).is_some_and(|b| b.len() == 16)
}

/// The relay: zetlyn.com, or the tests' (`ZETLYN_RELAY_URL`).
pub fn relay() -> String {
    std::env::var("ZETLYN_RELAY_URL").ok().filter(|u| !u.is_empty()).unwrap_or_else(|| "https://zetlyn.com".into()).trim_end_matches('/').to_string()
}

pub fn save(i: &Invite) -> Result<(), String> {
    std::fs::create_dir_all(dir()).map_err(|e| e.to_string())?;
    let sealed = crate::sealed::seal(&serde_json::to_vec(i).map_err(|e| e.to_string())?)?;
    std::fs::write(dir().join(format!("{}.sealed", i.id)), sealed).map_err(|e| e.to_string())
}

pub fn get(id: &str) -> Option<Invite> {
    if !id_ok(id) {
        return None;
    }
    let b = std::fs::read(dir().join(format!("{id}.sealed"))).ok()?;
    serde_json::from_slice(&crate::sealed::open(&b).ok()?).ok()
}

pub fn list() -> Vec<Invite> {
    let mut out: Vec<Invite> = std::fs::read_dir(dir())
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| e.path().file_stem().map(|s| s.to_string_lossy().into_owned()))
        .filter_map(|id| get(&id))
        .collect();
    out.sort_by_key(|i| -i.created);
    out
}

pub fn link(i: &Invite) -> String {
    format!("{}/t/#{}.{}", i.relay, i.id, i.key)
}

/* ---------- times ---------- */

/// Your free times as slots, from the busy times of all your calendars (never a title): weekday
/// evenings, weekend late mornings and afternoons, in the next `days` days; at most `max`.
pub async fn suggest(z: &Zetlyn, days: i64, max: usize) -> Option<Vec<Slot>> {
    let w = crate::a2a::free_windows(z, days, "looked for free times for an invitation you are making (busy times only)").await?;
    let off = crate::briefing::utc_offset();
    Some(w.into_iter().take(max).map(|(d, h1, h2)| Slot { start: d * 86_400 - off + h1 * 3600, end: d * 86_400 - off + h2 * 3600 }).collect())
}

/// How many say yes to each slot, and the best: the most yeses, the earliest on a tie.
pub fn tally(i: &Invite) -> (Vec<usize>, Option<usize>) {
    let mut n = vec![0usize; i.slots.len()];
    for a in &i.answers {
        for &y in &a.yes {
            if let Some(c) = n.get_mut(y) {
                *c += 1;
            }
        }
    }
    let best = n.iter().enumerate().filter(|(_, c)| **c > 0).max_by(|a, b| a.1.cmp(b.1).then(b.0.cmp(&a.0))).map(|(k, _)| k);
    (n, best)
}

/// "Friday 9 January, 18:00–21:00", in this computer's time.
pub fn when(s: &Slot) -> String {
    let off = crate::briefing::utc_offset();
    let (a, b) = (s.start + off, s.end + off);
    let d = a.div_euclid(86_400);
    let day = crate::world::day_string(d);
    const WD: [&str; 7] = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];
    const MO: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
    let m: usize = day[5..7].parse().unwrap_or(1);
    let hm = |t: i64| format!("{:02}:{:02}", t.rem_euclid(86_400) / 3600, t.rem_euclid(3600) / 60);
    format!("{} {} {}, {}–{}", WD[((d + 3).rem_euclid(7)) as usize], day[8..10].trim_start_matches('0'), MO[m.saturating_sub(1).min(11)], hm(a), hm(b))
}

/* ---------- the relay ---------- */

fn http() -> reqwest::Client {
    reqwest::Client::builder().timeout(std::time::Duration::from_secs(20)).build().unwrap_or_default()
}

fn key_of(i: &Invite) -> Result<[u8; 32], String> {
    unb64(&i.key).and_then(|k| k.try_into().ok()).ok_or("the invitation's key is damaged".into())
}

fn token_hash(t: &str) -> String {
    use sha2::Digest;
    hex::encode(sha2::Sha256::digest(t.as_bytes()))
}

/// Makes an invitation and leaves it, sealed, at the relay.
pub async fn create(title: &str, from: &str, note: &str, slots: Vec<Slot>, days: i64, expect: usize) -> Result<Invite, String> {
    let title: String = title.trim().chars().take(120).collect();
    let from: String = from.trim().chars().take(40).collect();
    if title.is_empty() || from.is_empty() {
        return Err("a title and your first name".into());
    }
    let mut slots: Vec<Slot> = slots.into_iter().filter(|s| s.end > s.start && s.end - s.start <= 24 * 3600 && s.start > now()).collect();
    slots.sort_by_key(|s| s.start);
    slots.dedup();
    if slots.is_empty() || slots.len() > 12 {
        return Err("between 1 and 12 times, in the future".into());
    }
    let days = days.clamp(1, 60);
    let (mut idb, mut key, mut tok, mut sec) = ([0u8; 16], [0u8; 32], [0u8; 32], [0u8; 32]);
    random(&mut idb);
    random(&mut key);
    random(&mut tok);
    random(&mut sec);
    let mut i = Invite {
        id: b64(&idb),
        key: b64(&key),
        token: b64(&tok),
        answer_secret: b64(&sec),
        title,
        from,
        note: note.trim().chars().take(400).collect(),
        slots,
        expect: expect.min(50),
        created: now(),
        until: now() + days * 86_400,
        state: "open".into(),
        relay: relay(),
        ..Default::default()
    };
    let blob = seal_sym(&key, json!({ "v": 1, "title": i.title, "from": i.from, "note": i.note, "slots": i.slots, "answer": b64(&drop_public(&sec)) }).to_string().as_bytes())?;
    let r = http().post(format!("{}/api/t", i.relay)).json(&json!({ "id": i.id, "token_hash": token_hash(&i.token), "blob": blob, "days": days })).send().await.map_err(|e| format!("the relay cannot be reached: {e}"))?;
    if !r.status().is_success() {
        return Err(format!("the relay refused it: {}", r.text().await.unwrap_or_default()));
    }
    i.until = r.json::<Value>().await.ok().and_then(|v| v["until"].as_i64()).unwrap_or(i.until);
    save(&i)?;
    Ok(i)
}

/// Takes the answers that came for an open invitation; a changed answer replaces the earlier one.
/// Returns how many new or changed answers came.
pub async fn take(i: &mut Invite) -> Result<usize, String> {
    if i.state != "open" {
        return Ok(0);
    }
    let r = http().post(format!("{}/api/t/{}/take", i.relay, i.id)).json(&json!({ "token": i.token })).send().await.map_err(|e| e.to_string())?;
    if r.status() == reqwest::StatusCode::NOT_FOUND {
        i.state = "withdrawn".into();
        save(i)?;
        return Ok(0);
    }
    let v: Value = r.json().await.map_err(|e| e.to_string())?;
    let sec: [u8; 32] = unb64(&i.answer_secret).and_then(|k| k.try_into().ok()).ok_or("the answer key is damaged")?;
    let mut n = 0;
    for a in v["answers"].as_array().into_iter().flatten() {
        let Ok(plain) = open_web(&sec, a["sealed"].as_str().unwrap_or("")) else { continue };
        let Ok(x) = serde_json::from_slice::<Value>(&plain) else { continue };
        let ans = Answer {
            aid: x["aid"].as_str().unwrap_or("").chars().take(40).collect(),
            name: x["name"].as_str().unwrap_or("").trim().chars().take(60).collect(),
            yes: x["yes"].as_array().into_iter().flatten().filter_map(|y| y.as_u64()).map(|y| y as usize).filter(|y| *y < i.slots.len()).collect(),
            note: x["note"].as_str().unwrap_or("").trim().chars().take(300).collect(),
            at: a["at"].as_i64().unwrap_or_else(now),
        };
        if ans.aid.is_empty() || ans.name.is_empty() {
            continue;
        }
        i.answers.retain(|o| o.aid != ans.aid);
        i.answers.push(ans);
        n += 1;
    }
    if n > 0 {
        save(i)?;
    }
    Ok(n)
}

/// Sets the agreed time: the page shows it to everyone who opens the link again.
pub async fn confirm(i: &mut Invite, slot: usize, note: &str) -> Result<(), String> {
    let s = i.slots.get(slot).cloned().ok_or("no such time")?;
    let blob = seal_sym(&key_of(i)?, json!({ "start": s.start, "end": s.end, "note": note.trim().chars().take(300).collect::<String>() }).to_string().as_bytes())?;
    outcome(i, &blob).await?;
    i.state = "agreed".into();
    i.chosen = Some(slot);
    save(i)
}

/// It does not take place: the page says so.
pub async fn cancel(i: &mut Invite, note: &str) -> Result<(), String> {
    let blob = seal_sym(&key_of(i)?, json!({ "cancelled": true, "note": note.trim().chars().take(300).collect::<String>() }).to_string().as_bytes())?;
    outcome(i, &blob).await?;
    i.state = "cancelled".into();
    save(i)
}

async fn outcome(i: &Invite, blob: &str) -> Result<(), String> {
    let r = http().post(format!("{}/api/t/{}/outcome", i.relay, i.id)).json(&json!({ "token": i.token, "blob": blob })).send().await.map_err(|e| format!("the relay cannot be reached: {e}"))?;
    if r.status().is_success() { Ok(()) } else { Err(format!("the relay refused it: {}", r.text().await.unwrap_or_default())) }
}

/// Withdraws it: everything about it leaves the relay; kept here as withdrawn.
pub async fn withdraw(i: &mut Invite) -> Result<(), String> {
    let r = http().post(format!("{}/api/t/{}/withdraw", i.relay, i.id)).json(&json!({ "token": i.token })).send().await.map_err(|e| e.to_string())?;
    if !r.status().is_success() && r.status() != reqwest::StatusCode::NOT_FOUND {
        return Err(format!("the relay refused it: {}", r.text().await.unwrap_or_default()));
    }
    i.state = "withdrawn".into();
    save(i)
}

/// The text you send with the link (Zetlyn never sends it).
pub fn invitation_text(i: &Invite) -> String {
    format!("Hi! When would suit you for “{}”? Tick the times that work for you here: {}\n\n{}", i.title, link(i), i.from)
}

/// The text you send once it is agreed.
pub fn confirmation_text(i: &Invite) -> String {
    let s = i.chosen.and_then(|c| i.slots.get(c)).map(when).unwrap_or_default();
    format!("It is settled: “{}” on {}. The page shows it too: {}\n\n{}", i.title, s, link(i), i.from)
}

/// Takes the answers of every open invitation every three minutes; an ended one is closed.
pub fn start() {
    tokio::spawn(async {
        loop {
            tokio::time::sleep(std::time::Duration::from_secs(180)).await;
            poll().await;
        }
    });
}

pub async fn poll() -> usize {
    let mut n = 0;
    for mut i in list().into_iter().filter(|i| i.state == "open") {
        if i.until < now() {
            i.state = "withdrawn".into();
            let _ = save(&i);
            continue;
        }
        n += take(&mut i).await.unwrap_or(0);
    }
    n
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inv() -> Invite {
        Invite { slots: vec![Slot { start: 100, end: 200 }, Slot { start: 300, end: 400 }, Slot { start: 500, end: 600 }], ..Default::default() }
    }

    #[test]
    fn the_best_time_has_the_most_yeses_and_the_earliest_wins_a_tie() {
        let mut i = inv();
        assert_eq!(tally(&i).1, None);
        i.answers = vec![Answer { aid: "a".into(), name: "Ana".into(), yes: vec![1, 2], ..Default::default() }, Answer { aid: "b".into(), name: "Ben".into(), yes: vec![2, 1], ..Default::default() }, Answer { aid: "c".into(), name: "Cy".into(), yes: vec![], ..Default::default() }];
        assert_eq!(tally(&i), (vec![0, 2, 2], Some(1)));
        i.answers.push(Answer { aid: "d".into(), name: "Di".into(), yes: vec![2], ..Default::default() });
        assert_eq!(tally(&i).1, Some(2));
    }

    #[test]
    fn the_texts_carry_the_link_and_the_time() {
        let mut i = inv();
        i.title = "Dinner".into();
        i.from = "Artur".into();
        i.relay = "https://zetlyn.com".into();
        i.id = "abc".into();
        i.key = "k".into();
        assert!(invitation_text(&i).contains("https://zetlyn.com/t/#abc.k") && invitation_text(&i).ends_with("Artur"));
        i.chosen = Some(0);
        assert!(confirmation_text(&i).contains("settled"));
    }
}
