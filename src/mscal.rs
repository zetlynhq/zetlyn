//! The Outlook calendar through a Microsoft account (MILESTONE M2 2.5b): read only (`Calendars.Read`),
//! with the access signing in gave (`oauth`). The calendars you picked are read every 15 minutes while
//! something asks for them, from two days back to two months ahead, recurring events already expanded
//! by Microsoft (`calendarView`), times asked in UTC; kept in memory only, in the shape the Calendar
//! app's have (`calendar::events` reads them by the ids `mscal:<connection>:<calendar>`). Cancelled
//! events and invitations you declined are left out.

use std::{
    collections::HashMap,
    sync::{Mutex, OnceLock},
    time::Duration,
};

use serde::Serialize;
use serde_json::{Value, json};

use crate::{calendar::Event, domain::Zetlyn, mail::Problem};

pub const PREFIX: &str = "mscal:";
const BACK_DAYS: i64 = 2;
const AHEAD_DAYS: i64 = 62;
const EVERY: Duration = Duration::from_secs(15 * 60);

fn api() -> String {
    match std::env::var("ZETLYN_OAUTH_MICROSOFT_BASE") {
        Ok(b) if !b.is_empty() => format!("{}/v1.0/me", b.trim_end_matches('/')),
        _ => "https://graph.microsoft.com/v1.0/me".into(),
    }
}

fn client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder().connect_timeout(Duration::from_secs(10)).timeout(Duration::from_secs(30)).build().map_err(|e| e.to_string())
}

pub fn calendar_id(connection: &str, calendar: &str) -> String {
    format!("{PREFIX}{connection}:{calendar}")
}

#[derive(Clone, Debug, Serialize)]
pub struct OutlookCalendar {
    pub id: String,
    pub title: String,
    pub account: String,
    pub owner: bool,
}

fn status_note(status: u16) -> String {
    match status {
        401 => "Microsoft no longer allows access: sign in again".into(),
        429 | 503 => "Microsoft asks Zetlyn to wait: it reads again in 15 minutes".into(),
        403 => "Microsoft does not allow reading this calendar".into(),
        404 => "this calendar is no longer there".into(),
        s => format!("Microsoft answered {s}"),
    }
}

async fn get(key: &str, token: &str, url: &str) -> Result<Value, String> {
    let (t, u) = (token.to_string(), url.to_string());
    crate::turns::request(key, || async move {
        // Times in UTC, so they read the same everywhere.
        let r = client()?.get(&u).bearer_auth(&t).header("Prefer", "outlook.timezone=\"UTC\"").send().await.map_err(|_| "Microsoft cannot be reached".to_string())?;
        let st = r.status().as_u16();
        if (200..300).contains(&st) { r.json().await.map_err(|e| e.to_string()) } else { Err(status_note(st)) }
    })
    .await
}

/// The calendars of the account a token belongs to.
pub async fn calendars(token: &str, account: &str) -> Result<Vec<OutlookCalendar>, String> {
    let v = get(&format!("microsoft:{account}"), token, &format!("{}/calendars?$select=id,name,owner,canEdit&$top=100", api())).await?;
    Ok(v["value"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|c| OutlookCalendar {
            id: c["id"].as_str().unwrap_or("").into(),
            title: c["name"].as_str().unwrap_or("Calendar").into(),
            account: account.into(),
            owner: c["owner"]["address"].as_str().is_some_and(|a| a.eq_ignore_ascii_case(account)),
        })
        .filter(|c| !c.id.is_empty())
        .collect())
}

/// `2026-12-24T08:00:00.0000000` (UTC, as asked) to unix seconds.
fn utc(s: &str) -> Option<i64> {
    let day = crate::world::parse_day(s.get(0..10)?)?;
    let t = s.get(11..19)?;
    Some(day * 86_400 + t.get(0..2)?.parse::<i64>().ok()? * 3600 + t.get(3..5)?.parse::<i64>().ok()? * 60 + t.get(6..8)?.parse::<i64>().ok()?)
}

fn stamp(t: i64) -> String {
    format!("{}T{:02}:{:02}:00Z", crate::world::day_string(t.div_euclid(86_400)), t.rem_euclid(86_400) / 3600, t.rem_euclid(3600) / 60)
}

/// One Outlook event in the shape the Calendar app's have; all-day ones on this computer's days.
fn event(e: &Value, connection: &str, cal: &OutlookCalendar) -> Option<Event> {
    if e["isCancelled"].as_bool() == Some(true) || e["responseStatus"]["response"].as_str() == Some("declined") {
        return None;
    }
    let all_day = e["isAllDay"].as_bool() == Some(true);
    let (start, end) = (utc(e["start"]["dateTime"].as_str()?)?, utc(e["end"]["dateTime"].as_str().unwrap_or(""))?);
    // An all-day event's day as written, on this computer's day.
    let (start, end) = if all_day { (crate::ical::local(start.div_euclid(86_400) * 86_400), crate::ical::local(end.div_euclid(86_400) * 86_400)) } else { (start, end) };
    Some(Event {
        title: e["subject"].as_str().filter(|s| !s.is_empty()).unwrap_or("(no title)").into(),
        start,
        end,
        all_day,
        location: e["location"]["displayName"].as_str().unwrap_or("").into(),
        calendar: calendar_id(connection, &cal.id),
        calendar_title: cal.title.clone(),
        reminder: false,
        uid: e["iCalUId"].as_str().or(e["id"].as_str()).unwrap_or("").into(),
    })
}

struct Read {
    at: i64,
    events: Vec<Event>,
}

fn cache() -> &'static Mutex<HashMap<String, Read>> {
    static C: OnceLock<Mutex<HashMap<String, Read>>> = OnceLock::new();
    C.get_or_init(Default::default)
}

pub fn events(ids: &[String], from: i64, to: i64) -> Vec<Event> {
    cache().lock().unwrap().values().flat_map(|r| r.events.iter()).filter(|e| ids.contains(&e.calendar) && e.end > from && e.start < to).cloned().collect()
}

pub fn about(connection: &str) -> Option<(i64, usize)> {
    cache().lock().unwrap().get(connection).map(|r| (r.at, r.events.len()))
}

pub fn forget(connection: &str) {
    cache().lock().unwrap().remove(connection);
}

async fn read_connection(c: &crate::connections::ConnectionView, from: i64, to: i64) -> Result<(Vec<Event>, Vec<String>), String> {
    let token = crate::oauth::access_token(&c.id).await?;
    let account = crate::oauth::account(&c.id).unwrap_or_default();
    let mut out = vec![];
    let mut notes = vec![];
    for k in &c.set.calendars {
        let cal = OutlookCalendar { id: k.id.clone(), title: k.title.clone(), account: account.clone(), owner: true };
        let mut url = reqwest::Url::parse(&format!("{}/calendars/{}/calendarView", api(), k.id)).map_err(|e| e.to_string())?;
        url.query_pairs_mut()
            .append_pair("startDateTime", &stamp(from))
            .append_pair("endDateTime", &stamp(to))
            .append_pair("$select", "id,iCalUId,subject,start,end,isAllDay,isCancelled,location,responseStatus")
            .append_pair("$top", "500");
        let mut next = Some(url.to_string());
        let mut failed = None;
        for _ in 0..20 {
            let Some(u) = next.take() else { break };
            crate::activity::requests(&c.id, 1);
            match get(&c.id, &token, &u).await {
                Ok(v) => {
                    out.extend(v["value"].as_array().into_iter().flatten().filter_map(|e| event(e, &c.id, &cal)));
                    next = v["@odata.nextLink"].as_str().map(String::from);
                }
                Err(e) if e.contains("sign in again") => return Err(e),
                Err(e) => {
                    failed = Some(e);
                    break;
                }
            }
        }
        if let Some(e) = failed {
            notes.push(format!("{}: {e}", k.title));
        }
    }
    Ok((out, notes))
}

pub async fn refresh(z: &Zetlyn) {
    refresh_only(z, |_| true).await;
}

/// Reads the Outlook calendar connections `keep` names.
pub async fn refresh_only(z: &Zetlyn, keep: impl Fn(&str) -> bool) {
    let conns = crate::intake::of_kind(z, "calendar").await.unwrap_or_default();
    let mine = conns.iter().filter(|c| c.set.type_ == crate::connections::OUTLOOK_CALENDAR && keep(&c.id));
    if !crate::access::allowed(crate::access::CALENDAR) {
        for c in mine.filter(|c| c.set.on) {
            crate::activity::idle(&c.id, crate::access::CALENDAR, &crate::access::off_note("calendars"), None);
        }
        return;
    }
    for c in mine {
        if !c.set.on {
            forget(&c.id);
            continue;
        }
        let t = crate::calendar::unix_now();
        let (from, to) = (t - BACK_DAYS * 86_400, t + AHEAD_DAYS * 86_400);
        let next = Some(t + EVERY.as_secs() as i64);
        let problems = match read_connection(c, from, to).await {
            Ok((evs, notes)) => {
                let first = cache().lock().unwrap().insert(c.id.clone(), Read { at: t, events: evs.clone() }).is_none();
                let note = format!("{} appointment{}{}", evs.len(), if evs.len() == 1 { "" } else { "s" }, notes.iter().map(|n| format!("; {n}")).collect::<String>());
                if first {
                    crate::access::record_for(z, crate::access::CALENDAR, &c.id, &format!("read {} appointment{} (first read since Zetlyn started)", evs.len(), if evs.len() == 1 { "" } else { "s" }), Some(evs.len()), vec![], "read").await;
                }
                crate::activity::read(z, crate::access::CALENDAR, &c.id, Ok(first), &note, next).await;
                notes.into_iter().map(|n| Problem::new("microsoft", n)).collect()
            }
            Err(e) => {
                crate::activity::read(z, crate::access::CALENDAR, &c.id, Err(e.clone()), "", next).await;
                vec![Problem::new("microsoft", e)]
            }
        };
        let cmd = kernable::Submit::new(crate::domain::TOOLS, "connection", &c.id, "RecordCheck").data(json!({ "ok": problems.is_empty(), "problems": problems, "at": t }));
        let _ = z.submit(cmd).await;
    }
}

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
    fn an_outlook_event_becomes_an_appointment() {
        let cal = OutlookCalendar { id: "AQMk-cal".into(), title: "Calendar".into(), account: "me@outlook.example".into(), owner: true };
        let e = json!({ "id": "e1", "subject": "Dentist", "start": { "dateTime": "2026-12-24T08:00:00.0000000" }, "end": { "dateTime": "2026-12-24T09:00:00.0000000" }, "location": { "displayName": "Main St" } });
        let a = event(&e, "c", &cal).unwrap();
        assert_eq!((a.title.as_str(), a.end - a.start, a.all_day, a.calendar.as_str(), a.location.as_str()), ("Dentist", 3600, false, "mscal:c:AQMk-cal", "Main St"));
        assert_eq!(a.start, crate::world::parse_day("2026-12-24").unwrap() * 86_400 + 8 * 3600, "UTC as asked");
        let day = json!({ "subject": "Holiday", "isAllDay": true, "start": { "dateTime": "2026-12-25T00:00:00.0000000" }, "end": { "dateTime": "2026-12-26T00:00:00.0000000" } });
        assert!(event(&day, "c", &cal).unwrap().all_day);
        assert!(event(&json!({ "isCancelled": true, "start": { "dateTime": "2026-12-25T00:00:00" }, "end": { "dateTime": "2026-12-25T01:00:00" } }), "c", &cal).is_none());
        let declined = json!({ "subject": "Invited", "responseStatus": { "response": "declined" }, "start": { "dateTime": "2026-12-24T09:00:00" }, "end": { "dateTime": "2026-12-24T10:00:00" } });
        assert!(event(&declined, "c", &cal).is_none(), "declined by you: left out");
        assert!(status_note(401).contains("sign in again") && status_note(429).contains("wait"));
    }
}
