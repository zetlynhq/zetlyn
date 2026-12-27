//! Google Calendar through a Google account (decided 2026-12-23): read-only, with the access
//! signing in gave (`oauth`). The calendars you picked are read every 15 minutes while Zetlyn
//! runs, from two days back to two months ahead, recurring events already expanded by Google;
//! the appointments are kept in memory only, in the shape the Calendar app's have
//! (`calendar::events` reads them by the ids `gcal:<connection>:<calendar>`).
//!
//! Only what changed (2026-12-27, founder: one reader per connection): a whole read gives Google's
//! sync token, and the next read of that calendar asks only for what changed since. Once a day it is
//! read whole again, as the window moves on (the token covers the window it began with), and when
//! Google no longer knows the token (410).

use std::{
    collections::HashMap,
    sync::{Mutex, OnceLock},
    time::Duration,
};

use serde::Serialize;
use serde_json::{Value, json};

use crate::{calendar::Event, domain::Zetlyn, mail::Problem};

pub const PREFIX: &str = "gcal:";
const BACK_DAYS: i64 = 2;
const AHEAD_DAYS: i64 = 62;

/// Google's calendar interface, or the tests' stand-in.
fn api() -> String {
    match std::env::var("ZETLYN_OAUTH_GOOGLE_BASE") {
        Ok(b) if !b.is_empty() => format!("{}/calendar/v3", b.trim_end_matches('/')),
        _ => "https://www.googleapis.com/calendar/v3".into(),
    }
}

fn client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder().connect_timeout(Duration::from_secs(10)).timeout(Duration::from_secs(30)).build().map_err(|e| e.to_string())
}

/// The id `calendar::events` knows a calendar of a connection by.
pub fn calendar_id(connection: &str, calendar: &str) -> String {
    format!("{PREFIX}{connection}:{calendar}")
}

#[derive(Clone, Debug, Serialize)]
pub struct GoogleCalendar {
    pub id: String,
    pub title: String,
    /// The account, as the Calendar app's list shows it.
    pub account: String,
    /// Yours, or shared with you (read only either way).
    pub owner: bool,
}

/// One request to Google Calendar, in the turn of `key` (a connection, or the account while signing
/// in): one at a time, and not while Google asks to wait (`turns`).
async fn get(key: &str, token: &str, url: &str) -> Result<Value, String> {
    crate::turns::request(key, || get_now(token, url)).await
}

async fn get_now(token: &str, url: &str) -> Result<Value, String> {
    let r = client()?.get(url).bearer_auth(token).send().await.map_err(|_| "Google cannot be reached".to_string())?;
    let st = r.status().as_u16();
    if (200..300).contains(&st) {
        return r.json().await.map_err(|e| e.to_string());
    }
    Err(status_note(st, &r.text().await.unwrap_or_default()))
}

/// Google's answer when it no longer knows where the last read ended: a whole read instead.
const EXPIRED: &str = "Google no longer knows where the last read ended";

/// What Google's refusal means, in words. A 403 is also how Google says "too many requests".
fn status_note(status: u16, body: &str) -> String {
    let v: Value = serde_json::from_str(body).unwrap_or_default();
    let reason = v["error"]["errors"][0]["reason"].as_str().or(v["error"]["status"].as_str()).unwrap_or("");
    match status {
        401 => "Google no longer allows access: sign in again".into(),
        429 => "Google asks Zetlyn to wait: it reads again in 15 minutes".into(),
        403 if reason.contains("RateLimit") || reason.contains("rateLimit") || reason == "quotaExceeded" || reason == "RESOURCE_EXHAUSTED" => "Google asks Zetlyn to wait: it reads again in 15 minutes".into(),
        403 => "Google does not allow reading this calendar".into(),
        404 => "this calendar is no longer there".into(),
        410 => EXPIRED.into(),
        s => format!("Google answered {s}"),
    }
}

/// The calendars of the account a token belongs to.
pub async fn calendars(token: &str, account: &str) -> Result<Vec<GoogleCalendar>, String> {
    let v = get(&format!("google:{account}"), token, &format!("{}/users/me/calendarList?maxResults=250", api())).await?;
    Ok(v["items"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|c| !c["deleted"].as_bool().unwrap_or(false))
        .map(|c| GoogleCalendar {
            id: c["id"].as_str().unwrap_or("").into(),
            title: c["summaryOverride"].as_str().or(c["summary"].as_str()).unwrap_or("Calendar").into(),
            account: account.into(),
            owner: c["accessRole"].as_str() == Some("owner"),
        })
        .filter(|c| !c.id.is_empty())
        .collect())
}

/// `2026-12-24T09:00:00+01:00`, `…Z`, with or without fractions, to unix seconds.
fn rfc3339(s: &str) -> Option<i64> {
    let day = crate::world::parse_day(s.get(0..10)?)?;
    let t = s.get(11..19)?;
    let secs = t.get(0..2)?.parse::<i64>().ok()? * 3600 + t.get(3..5)?.parse::<i64>().ok()? * 60 + t.get(6..8)?.parse::<i64>().ok()?;
    let rest = s[19..].trim_start_matches(|c: char| c == '.' || c.is_ascii_digit());
    let off = match rest {
        "Z" | "z" | "" => 0,
        o => {
            let sign = if o.starts_with('-') { -1 } else { 1 };
            sign * (o.get(1..3)?.parse::<i64>().ok()? * 3600 + o.get(4..6)?.parse::<i64>().ok()? * 60)
        }
    };
    Some(day * 86_400 + secs - off)
}

/// One Google event in the shape the Calendar app's have; all-day ones on this computer's days.
fn event(e: &Value, connection: &str, cal: &GoogleCalendar) -> Option<Event> {
    if e["status"].as_str() == Some("cancelled") {
        return None;
    }
    // An invitation you declined is no appointment of yours (2026-12-23, founder).
    if e["attendees"].as_array().is_some_and(|l| l.iter().any(|x| x["self"].as_bool() == Some(true) && x["responseStatus"].as_str() == Some("declined"))) {
        return None;
    }
    let when = |k: &str| -> Option<(i64, bool)> {
        if let Some(d) = e[k]["date"].as_str() {
            return Some((crate::ical::local(crate::world::parse_day(d)? * 86_400), true));
        }
        Some((rfc3339(e[k]["dateTime"].as_str()?)?, false))
    };
    let (start, all_day) = when("start")?;
    let (end, _) = when("end").unwrap_or((start, all_day));
    Some(Event {
        title: e["summary"].as_str().unwrap_or("(no title)").into(),
        start,
        end,
        all_day,
        location: e["location"].as_str().unwrap_or("").into(),
        calendar: calendar_id(connection, &cal.id),
        calendar_title: cal.title.clone(),
        reminder: false,
        uid: e["id"].as_str().unwrap_or("").into(),
    })
}

fn stamp(t: i64) -> String {
    format!("{}T{:02}:{:02}:00Z", crate::world::day_string(t.div_euclid(86_400)), t.rem_euclid(86_400) / 3600, t.rem_euclid(3600) / 60)
}

/// Where a calendar's last read ended (Google's sync token), when it was last read whole, and the
/// appointments it holds, by Google's event id.
#[derive(Clone)]
struct Synced {
    token: String,
    whole_at: i64,
    events: HashMap<String, Event>,
}

/// Per connection and calendar (`<connection>\0<calendar>`).
fn syncs() -> &'static Mutex<HashMap<String, Synced>> {
    static S: OnceLock<Mutex<HashMap<String, Synced>>> = OnceLock::new();
    S.get_or_init(Default::default)
}

/// How long a whole read stands before the next: the window moves on by a day.
const WHOLE_EVERY: i64 = 86_400;

/// The events of one calendar between two moments: only what changed since its last read when Google
/// still knows where that ended, else every page of the window.
async fn read(token: &str, connection: &str, cal: &GoogleCalendar, from: i64, to: i64) -> Result<Vec<Event>, String> {
    let key = format!("{connection}\0{}", cal.id);
    let now = crate::calendar::unix_now();
    let last = syncs().lock().unwrap().get(&key).cloned().filter(|s| !s.token.is_empty() && now - s.whole_at < WHOLE_EVERY);
    let synced = match last {
        Some(mut s) => match pages(token, connection, cal, Some(&s.token), from, to).await {
            Ok((items, next)) => {
                for e in &items {
                    let Some(id) = e["id"].as_str() else { continue };
                    // Cancelled, deleted or declined since: gone; else new or changed.
                    match event(e, connection, cal) {
                        Some(ev) => s.events.insert(id.to_string(), ev),
                        None => s.events.remove(id),
                    };
                }
                Some(Synced { token: next, ..s })
            }
            Err(e) if e == EXPIRED => None,
            Err(e) => return Err(e),
        },
        None => None,
    };
    let synced = match synced {
        Some(s) => s,
        None => {
            let (items, next) = pages(token, connection, cal, None, from, to).await?;
            let events = items.iter().filter_map(|e| Some((e["id"].as_str()?.to_string(), event(e, connection, cal)?))).collect();
            Synced { token: next, whole_at: now, events }
        }
    };
    // In time order, as Google gives them (the log lists what changed in this order).
    let mut out: Vec<Event> = synced.events.values().filter(|e| e.end > from && e.start < to).cloned().collect();
    out.sort_by(|a, b| (a.start, &a.uid).cmp(&(b.start, &b.uid)));
    syncs().lock().unwrap().insert(key, synced);
    Ok(out)
}

/// Every page of a calendar's events: those of the window (expanded, as Google gives single
/// events), or, with a sync token, those changed since (Google takes no window with a token). Google's
/// next sync token comes with the last page (none: the next read is whole again).
async fn pages(token: &str, connection: &str, cal: &GoogleCalendar, sync: Option<&str>, from: i64, to: i64) -> Result<(Vec<Value>, String), String> {
    let mut out = vec![];
    let mut page = String::new();
    for _ in 0..10 {
        let mut url = reqwest::Url::parse(&format!("{}/calendars/{}/events", api(), enc(&cal.id))).map_err(|e| e.to_string())?;
        match sync {
            Some(t) => url.query_pairs_mut().append_pair("syncToken", t),
            None => url.query_pairs_mut().append_pair("timeMin", &stamp(from)).append_pair("timeMax", &stamp(to)),
        };
        url.query_pairs_mut().append_pair("singleEvents", "true").append_pair("maxResults", "2500");
        if !page.is_empty() {
            url.query_pairs_mut().append_pair("pageToken", &page);
        }
        crate::activity::requests(connection, 1);
        let v = get(connection, token, url.as_str()).await?;
        out.extend(v["items"].as_array().into_iter().flatten().cloned());
        match v["nextPageToken"].as_str() {
            Some(p) if !p.is_empty() => page = p.into(),
            _ => return Ok((out, v["nextSyncToken"].as_str().unwrap_or("").to_string())),
        }
    }
    Ok((out, String::new()))
}

/// A calendar id in a path: Google's ids hold `@` and `#`.
fn enc(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-._~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

/// One read of a connection: when, the window it read, its appointments.
#[derive(Clone)]
struct Read {
    at: i64,
    to: i64,
    events: Vec<Event>,
}

/// Per connection: its last read.
fn cache() -> &'static Mutex<HashMap<String, Read>> {
    static C: OnceLock<Mutex<HashMap<String, Read>>> = OnceLock::new();
    C.get_or_init(Default::default)
}

/// The appointments of these calendars (`gcal:<connection>:<calendar>`) between two moments.
pub fn events(ids: &[String], from: i64, to: i64) -> Vec<Event> {
    let c = cache().lock().unwrap();
    c.values().flat_map(|r| r.events.iter()).filter(|e| ids.contains(&e.calendar) && e.end > from && e.start < to).cloned().collect()
}

/// When a connection was last read, and how many appointments it gave.
pub fn about(connection: &str) -> Option<(i64, usize)> {
    cache().lock().unwrap().get(connection).map(|r| (r.at, r.events.len()))
}

/// The window read: days back, days ahead.
pub const WINDOW: (i64, i64) = (BACK_DAYS, AHEAD_DAYS);

/// What the last read holds: appointments, and how many calendars.
pub fn holds(connection: &str) -> Option<usize> {
    cache().lock().unwrap().get(connection).map(|r| r.events.len())
}

/// The appointments as the log compares them: key, start, end, line.
fn keyed(evs: &[Event]) -> Vec<(String, i64, i64, String)> {
    evs.iter().map(|e| (format!("{}|{}", e.calendar, e.uid), e.start, e.end, format!("{} ({})", crate::activity::appointment_line(&e.title, e.start, e.all_day), e.calendar_title))).collect()
}

pub fn forget(connection: &str) {
    cache().lock().unwrap().remove(connection);
    let prefix = format!("{connection}\0");
    syncs().lock().unwrap().retain(|k, _| !k.starts_with(&prefix));
}

/// Reads one connection now: its picked calendars, through its account's access. An access Google
/// refuses (expired early) is renewed once before it counts as withdrawn. A calendar that cannot be
/// read (deleted, no longer shared) does not keep the others from being read: its note comes back
/// with what the others gave.
async fn read_connection(c: &crate::connections::ConnectionView, from: i64, to: i64) -> Result<(Vec<Event>, Vec<String>), String> {
    match read_with(c, from, to).await {
        Err(e) if e.contains("sign in again") => {
            crate::oauth::drop_access(&c.id);
            read_with(c, from, to).await
        }
        r => r,
    }
}

async fn read_with(c: &crate::connections::ConnectionView, from: i64, to: i64) -> Result<(Vec<Event>, Vec<String>), String> {
    let token = crate::oauth::access_token(&c.id).await?;
    let account = crate::oauth::account(&c.id).unwrap_or_default();
    let (mut out, mut notes) = (vec![], vec![]);
    for k in &c.set.calendars {
        let cal = GoogleCalendar { id: k.id.clone(), title: k.title.clone(), account: account.clone(), owner: false };
        match read(&token, &c.id, &cal, from, to).await {
            Ok(evs) => out.extend(evs),
            // The account's access, or Google itself: nothing else will work either.
            Err(e) if e.contains("sign in again") || e.contains("cannot be reached") => return Err(e),
            Err(e) => notes.push(format!("{}: {e}", k.title)),
        }
    }
    if !c.set.calendars.is_empty() && notes.len() == c.set.calendars.len() {
        return Err(notes.join("; "));
    }
    Ok((out, notes))
}

/// Adds an appointment to one of a connection's calendars (2026-12-24, founder: only for a
/// connection you allowed to write, only when you press the button for it). A whole day (`time`
/// none) or from `start` to `end` on that day, this computer's time. The new event's id.
pub async fn add_event(connection: &str, calendar: &str, title: &str, day: &str, time: Option<(&str, &str)>, location: &str) -> Result<String, String> {
    let d = crate::world::parse_day(day).ok_or("the date is not a date")?;
    let (start, end) = match time {
        None => (json!({ "date": day }), json!({ "date": crate::world::day_string(d + 1) })),
        Some((a, b)) => {
            let hm = |t: &str| -> Option<i64> { let (h, m) = t.split_once(':')?; let (h, m) = (h.parse::<i64>().ok()?, m.parse::<i64>().ok()?); (h < 24 && m < 60).then_some(h * 3600 + m * 60) };
            let (a, b) = (hm(a).ok_or("the start is not a time (HH:MM)")?, hm(b).ok_or("the end is not a time (HH:MM)")?);
            if b <= a {
                return Err("the end comes before the start".into());
            }
            // This computer's time on that day, summer time included (not today's offset).
            let at = |secs: i64| json!({ "dateTime": stamp(crate::ical::local(d * 86_400 + secs)) });
            (at(a), at(b))
        }
    };
    let token = crate::oauth::access_token(connection).await?;
    let body = json!({ "summary": title, "location": location, "start": start, "end": end, "description": "Added by Zetlyn, at your request." });
    crate::turns::request(connection, || add_event_now(connection, calendar, &token, body)).await
}

async fn add_event_now(connection: &str, calendar: &str, token: &str, body: Value) -> Result<String, String> {
    crate::activity::requests(connection, 1);
    let r = client()?.post(format!("{}/calendars/{}/events", api(), enc(calendar))).bearer_auth(token).json(&body).send().await.map_err(|_| "Google cannot be reached".to_string())?;
    let st = r.status().as_u16();
    if !(200..300).contains(&st) {
        let note = status_note(st, &r.text().await.unwrap_or_default());
        return Err(if st == 403 { "Google does not allow Zetlyn to add appointments here: sign in again and allow writing".into() } else { note });
    }
    let v: Value = r.json().await.map_err(|e| e.to_string())?;
    Ok(v["id"].as_str().unwrap_or("").to_string())
}

/// Reads every Google connection that is on, and records on each whether it worked.
pub async fn refresh(z: &Zetlyn) {
    refresh_only(z, |_| true).await;
}

/// Reads the Google connections `keep` names (`calendar::fresh`: those asked for now; the loop:
/// those asked for in the last day). One that nothing asks for is not read.
pub async fn refresh_only(z: &Zetlyn, keep: impl Fn(&str) -> bool) {
    // Calendar access switched off (or everything paused): Google is not asked either.
    let conns = crate::intake::of_kind(z, "calendar").await.unwrap_or_default();
    let google = conns.iter().filter(|c| c.set.type_ == crate::connections::GOOGLE_CALENDAR && keep(&c.id));
    if !crate::access::allowed(crate::access::CALENDAR) {
        for c in google.filter(|c| c.set.on) {
            crate::activity::idle(&c.id, crate::access::CALENDAR, &crate::access::off_note("calendars"), None);
        }
        return;
    }
    for c in google {
        if !c.set.on {
            forget(&c.id);
            continue;
        }
        let t = crate::calendar::unix_now();
        let (from, to) = (t - BACK_DAYS * 86_400, t + AHEAD_DAYS * 86_400);
        let next = Some(t + EVERY.as_secs() as i64);
        let problems = match read_connection(c, from, to).await {
            Ok((evs, notes)) => {
                let before = cache().lock().unwrap().insert(c.id.clone(), Read { at: t, to, events: evs.clone() });
                let note = format!("{} appointment{}{}", evs.len(), if evs.len() == 1 { "" } else { "s" }, notes.iter().map(|n| format!("; {n}")).collect::<String>());
                let changed = log_changes(z, &c.id, before.as_ref(), &evs, from).await;
                crate::activity::read(z, crate::access::CALENDAR, &c.id, Ok(changed), &note, next).await;
                let k = c.set.calendars.len() as u64;
                let day = |t: i64| crate::conversations::day(t + crate::briefing::utc_offset());
                crate::activity::progress(&c.id, k - notes.len() as u64, k, format!("{} appointment{} · {k} calendar{} · {} – {}", evs.len(), if evs.len() == 1 { "" } else { "s" }, if k == 1 { "" } else { "s" }, day(from), day(to)));
                notes.into_iter().map(|n| Problem::new("google", n)).collect()
            }
            Err(e) => {
                crate::activity::read(z, crate::access::CALENDAR, &c.id, Err(e.clone()), "", next).await;
                crate::activity::progress(&c.id, 0, c.set.calendars.len() as u64, String::new());
                vec![Problem::new("google", e)]
            }
        };
        let cmd = kernable::Submit::new(crate::domain::TOOLS, "connection", &c.id, "RecordCheck").data(json!({ "ok": problems.is_empty(), "problems": problems, "at": t }));
        let _ = z.submit(cmd).await;
    }
}

/// What a read changed, as an entry on the connection's page; the first read since Zetlyn started
/// lists what it gave. Whether there was something to record.
async fn log_changes(z: &Zetlyn, connection: &str, before: Option<&Read>, evs: &[Event], from: i64) -> bool {
    let (what, n, lines) = match before {
        None => (format!("read {} appointment{} (first read since Zetlyn started)", evs.len(), if evs.len() == 1 { "" } else { "s" }), evs.len(), keyed(evs).into_iter().map(|k| k.3).collect()),
        Some(b) => {
            let ch = crate::activity::calendar_changes(&keyed(&b.events), &keyed(evs), b.to, from);
            if ch.is_empty() {
                return false;
            }
            (format!("read: {}", crate::activity::change_words(&ch)), ch.len(), ch)
        }
    };
    crate::access::record_for(z, crate::access::CALENDAR, connection, &what, Some(n), lines, "read").await;
    true
}

const EVERY: Duration = Duration::from_secs(15 * 60);

/// Every 15 minutes, the connections something asked for in the last day (Today, Ahead, the
/// briefing, finding a date, a mandate); the others are not read (2026-12-27, founder: no reading
/// without a need).
pub fn start(z: Zetlyn) {
    tokio::spawn(async move {
        loop {
            tokio::time::sleep(EVERY).await;
            refresh_only(&z, |c| crate::calendar::wanted_within(c, 86_400)).await;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn google_times_are_read_with_their_offset() {
        let utc = rfc3339("2026-12-24T08:00:00Z").unwrap();
        assert_eq!(rfc3339("2026-12-24T09:00:00+01:00"), Some(utc));
        assert_eq!(rfc3339("2026-12-24T03:00:00.000-05:00"), Some(utc));
        assert_eq!(stamp(utc), "2026-12-24T08:00:00Z");
        assert_eq!(enc("family#x@group.calendar.google.com"), "family%23x%40group.calendar.google.com");
    }

    #[test]
    fn a_refusal_is_said_in_words() {
        let limit = r#"{"error":{"errors":[{"domain":"usageLimits","reason":"rateLimitExceeded"}],"code":403}}"#;
        assert!(status_note(403, limit).contains("wait"));
        assert!(status_note(403, r#"{"error":{"errors":[{"reason":"forbidden"}]}}"#).contains("does not allow"));
        assert!(status_note(429, "").contains("wait"));
        assert!(status_note(401, "").contains("sign in again"));
        assert!(status_note(404, "").contains("no longer there"));
    }

    #[test]
    fn a_google_event_becomes_an_appointment() {
        let cal = GoogleCalendar { id: "me@example.com".into(), title: "Tester".into(), account: "me@example.com".into(), owner: true };
        let e = json!({ "summary": "Dentist", "start": { "dateTime": "2026-12-24T09:00:00+01:00" }, "end": { "dateTime": "2026-12-24T10:00:00+01:00" }, "location": "Main St" });
        let a = event(&e, "g", &cal).unwrap();
        assert_eq!((a.title.as_str(), a.end - a.start, a.all_day, a.calendar.as_str()), ("Dentist", 3600, false, "gcal:g:me@example.com"));
        let day = json!({ "summary": "Holiday", "start": { "date": "2026-12-25" }, "end": { "date": "2026-12-26" } });
        assert!(event(&day, "g", &cal).unwrap().all_day);
        assert!(event(&json!({ "status": "cancelled", "start": { "date": "2026-12-25" } }), "g", &cal).is_none());
        let invited = |answer: &str| json!({ "summary": "Invited", "start": { "dateTime": "2026-12-24T09:00:00Z" }, "end": { "dateTime": "2026-12-24T10:00:00Z" },
            "attendees": [{ "email": "boss@example.com", "responseStatus": "declined" }, { "email": "me@example.com", "self": true, "responseStatus": answer }] });
        assert!(event(&invited("declined"), "g", &cal).is_none(), "declined by you: left out");
        assert!(event(&invited("accepted"), "g", &cal).is_some(), "declined by someone else: still yours");
        assert!(event(&invited("needsAction"), "g", &cal).is_some(), "not answered yet: still shown");
    }
}
