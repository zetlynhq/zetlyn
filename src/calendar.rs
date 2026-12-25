//! The Calendar app on this Mac, read-only: its local store
//! (`~/Library/Group Containers/group.com.apple.calendar/Calendar.sqlitedb`), opened read-only,
//! like Mail's. Recurring events come from the store's occurrence cache. Nothing is written.
//!
//! Which calendars count, and for which area of life, is yours to say (`CalendarsLinked`): a
//! work calendar to Company A, the family calendar to Family, the rest to Personal or not at all.

use std::{collections::BTreeMap, path::PathBuf};

use rusqlite::{Connection, OpenFlags};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::domain::Zetlyn;

/// Seconds between 1970-01-01 and 2001-01-01 (the store counts from 2001).
const APPLE_EPOCH: i64 = 978_307_200;

fn store() -> PathBuf {
    PathBuf::from(std::env::var("HOME").unwrap_or_default()).join("Library/Group Containers/group.com.apple.calendar/Calendar.sqlitedb")
}

fn open() -> Result<Connection, String> {
    let path = store();
    let uri = format!("file:{}?mode=ro", path.display());
    Connection::open_with_flags(uri, OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_URI).map_err(|e| {
        if !path.exists() {
            "The Calendar app has no data on this Mac.".to_string()
        } else {
            format!("The Calendar app's data cannot be read ({e}). The program that starts Zetlyn needs Full Disk Access (System Settings → Privacy & Security).")
        }
    })
}

/// A calendar of the Calendar app.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CalendarInfo {
    /// Its UUID in the store.
    pub id: String,
    pub title: String,
    /// The account it belongs to (iCloud, Google, On My Mac, …).
    pub account: String,
    /// Events in the last and next 30 days, so you see which ones matter.
    pub events: i64,
}

/// One occurrence of an event.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Event {
    pub title: String,
    /// Unix seconds.
    pub start: i64,
    pub end: i64,
    pub all_day: bool,
    #[serde(default)]
    pub location: String,
    pub calendar: String,
    pub calendar_title: String,
    /// A reminder (from the Reminders app, which keeps its scheduled ones in the same store),
    /// not an appointment.
    #[serde(default)]
    pub reminder: bool,
    /// Its id where the source gives one (Google, calendar links): what tells a changed
    /// appointment from a new one.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub uid: String,
}

/// The calendars, with how many events each has around now. Blocking.
pub fn calendars() -> Result<Vec<CalendarInfo>, String> {
    let db = open()?;
    let now = unix_now() - APPLE_EPOCH;
    let mut st = db
        .prepare(
            "SELECT c.UUID, c.title, COALESCE(s.name, ''),
               (SELECT count(*) FROM OccurrenceCache o WHERE o.calendar_id = c.ROWID AND o.occurrence_date BETWEEN ?1 - 2592000 AND ?1 + 2592000)
             FROM Calendar c LEFT JOIN Store s ON s.ROWID = c.store_id
             WHERE c.UUID IS NOT NULL AND (c.supported_entity_types IS NULL OR c.supported_entity_types != 8)
             ORDER BY s.name, c.title",
        )
        .map_err(|e| e.to_string())?;
    let rows = st
        .query_map([now], |r| Ok(CalendarInfo { id: r.get(0)?, title: r.get::<_, Option<String>>(1)?.unwrap_or_default(), account: r.get(2)?, events: r.get(3)? }))
        .map_err(|e| e.to_string())?;
    Ok(rows.filter_map(Result::ok).filter(|c| !c.title.is_empty()).collect())
}

/// The events of the given calendars between two moments (unix seconds), recurring ones
/// included, in order. Blocking.
pub fn events(calendar_ids: &[String], from: i64, to: i64) -> Result<Vec<Event>, String> {
    // Calendar links (`ics:<connection>`) come from what they gave when last fetched.
    let (links, app): (Vec<&String>, Vec<&String>) = calendar_ids.iter().partition(|i| i.starts_with(crate::ical::PREFIX));
    let mut out = crate::ical::events(&links.iter().map(|i| i[crate::ical::PREFIX.len()..].to_string()).collect::<Vec<_>>(), from, to);
    // Google accounts' calendars (`gcal:<connection>:<calendar>`) from what they gave when last read.
    let (google, app): (Vec<&String>, Vec<&String>) = app.into_iter().partition(|i| i.starts_with(crate::gcal::PREFIX));
    out.extend(crate::gcal::events(&google.into_iter().cloned().collect::<Vec<_>>(), from, to));
    if !app.is_empty() {
        out.extend(app_events(&app.into_iter().cloned().collect::<Vec<_>>(), from, to)?);
    }
    out.sort_by_key(|e| (!e.all_day, e.start));
    let mut seen = std::collections::HashSet::new();
    Ok(out.into_iter().filter(|e| seen.insert((e.title.trim().to_lowercase(), e.start, e.end, e.reminder))).collect())
}

/// The Calendar app's events of the given calendars: not cancelled ones (status 3), not invitations
/// you declined (your attendee entry's status 3, as EventKit counts: 2 accepted, 3 declined).
fn app_events(calendar_ids: &[String], from: i64, to: i64) -> Result<Vec<Event>, String> {
    if calendar_ids.is_empty() {
        return Ok(vec![]);
    }
    let db = open()?;
    let marks = (0..calendar_ids.len()).map(|i| format!("?{}", i + 3)).collect::<Vec<_>>().join(",");
    let sql = format!(
        "SELECT ci.summary, o.occurrence_date, COALESCE(o.occurrence_end_date, o.occurrence_date + (ci.end_date - ci.start_date)), ci.all_day,
                COALESCE(l.title, ''), c.UUID, c.title, COALESCE(s.type, 0)
         FROM OccurrenceCache o
         JOIN CalendarItem ci ON ci.ROWID = o.event_id
         JOIN Calendar c ON c.ROWID = o.calendar_id
         LEFT JOIN Store s ON s.ROWID = c.store_id
         LEFT JOIN Location l ON l.ROWID = ci.location_id
         LEFT JOIN Participant me ON me.ROWID = ci.self_attendee_id
         WHERE c.UUID IN ({marks}) AND o.occurrence_date < ?2 AND COALESCE(o.occurrence_end_date, o.occurrence_date + (ci.end_date - ci.start_date)) > ?1
           AND COALESCE(ci.hidden, 0) = 0 AND COALESCE(ci.status, 0) != 3 AND COALESCE(me.status, 0) != 3
         ORDER BY ci.all_day DESC, o.occurrence_date"
    );
    let mut st = db.prepare(&sql).map_err(|e| e.to_string())?;
    let mut params: Vec<Box<dyn rusqlite::ToSql>> = vec![Box::new((from - APPLE_EPOCH) as f64), Box::new((to - APPLE_EPOCH) as f64)];
    for id in calendar_ids {
        params.push(Box::new(id.clone()));
    }
    let rows = st
        .query_map(rusqlite::params_from_iter(params.iter().map(|p| p.as_ref())), |r| {
            Ok(Event {
                title: r.get::<_, Option<String>>(0)?.unwrap_or_default(),
                start: r.get::<_, f64>(1)? as i64 + APPLE_EPOCH,
                end: r.get::<_, f64>(2)? as i64 + APPLE_EPOCH,
                all_day: r.get::<_, Option<i64>>(3)?.unwrap_or(0) == 1,
                location: r.get(4)?,
                calendar: r.get(5)?,
                calendar_title: r.get::<_, Option<String>>(6)?.unwrap_or_default(),
                // Store type 6: the Reminders app's scheduled reminders.
                reminder: r.get::<_, i64>(7)? == 6,
                uid: String::new(),
            })
        })
        .map_err(|e| e.to_string())?;
    // The same appointment in two calendars (two accounts) counts once.
    let mut seen = std::collections::HashSet::new();
    Ok(rows.filter_map(Result::ok).filter(|e| seen.insert((e.title.trim().to_lowercase(), e.start, e.end, e.reminder))).collect())
}

/// The calendars each area reads: those of its Calendar connections that are on.
pub async fn by_area(z: &Zetlyn) -> BTreeMap<String, Vec<String>> {
    let mut m: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for c in crate::intake::of_kind(z, "calendar").await.unwrap_or_default().into_iter().filter(|c| c.set.on) {
        let ids = m.entry(c.set.area.clone()).or_default();
        if c.set.type_ == crate::connections::ICS {
            ids.push(format!("{}{}", crate::ical::PREFIX, c.id));
        }
        for k in c.set.calendars {
            let id = if c.set.type_ == crate::connections::GOOGLE_CALENDAR { crate::gcal::calendar_id(&c.id, &k.id) } else { k.id };
            if !ids.contains(&id) {
                ids.push(id);
            }
        }
    }
    m.retain(|_, v| !v.is_empty());
    m
}

/// Which connection each calendar id (as `by_area` gives them) belongs to.
pub async fn owners(z: &Zetlyn) -> BTreeMap<String, String> {
    let mut m = BTreeMap::new();
    for c in crate::intake::of_kind(z, "calendar").await.unwrap_or_default().into_iter().filter(|c| c.set.on) {
        if c.set.type_ == crate::connections::ICS {
            m.insert(format!("{}{}", crate::ical::PREFIX, c.id), c.id.clone());
        }
        for k in &c.set.calendars {
            let id = if c.set.type_ == crate::connections::GOOGLE_CALENDAR { crate::gcal::calendar_id(&c.id, &k.id) } else { k.id.clone() };
            m.entry(id).or_insert_with(|| c.id.clone());
        }
    }
    m
}

/// Records a use of appointments: one entry on each connection whose calendars were read (also
/// when they gave none), listing what it gave (`list` false: only how many, as for free times).
pub async fn record_use(z: &Zetlyn, ids: &[String], events: &[Event], what: &str, by: &str, list: bool) {
    let owners = owners(z).await;
    let mut per: BTreeMap<&str, Vec<&Event>> = BTreeMap::new();
    for id in ids {
        if let Some(c) = owners.get(id) {
            per.entry(c.as_str()).or_default();
        }
    }
    for e in events {
        if let Some(c) = owners.get(&e.calendar) {
            per.entry(c.as_str()).or_default().push(e);
        }
    }
    for (c, evs) in per {
        crate::activity::used(c);
        let items = if list { evs.iter().map(|e| crate::activity::appointment_line(&e.title, e.start, e.all_day)).collect() } else { vec![] };
        crate::access::record_for(z, crate::access::CALENDAR, c, what, Some(evs.len()), items, by).await;
    }
}

/// Whether any Calendar connection is on and reads a calendar.
pub async fn linked(z: &Zetlyn) -> bool {
    !by_area(z).await.is_empty()
}

pub fn unix_now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

/// The Calendar app's calendars, each with the connections that read it, for Settings.
pub async fn overview(z: &Zetlyn) -> Value {
    let conns = crate::intake::of_kind(z, "calendar").await.unwrap_or_default();
    if !crate::access::allowed(crate::access::CALENDAR) {
        return json!({ "ok": false, "off": true, "problem": crate::access::off_note("the Calendar app") });
    }
    crate::access::looked(crate::access::CALENDAR, "listed the calendars for Settings", None);
    match tokio::task::spawn_blocking(calendars).await {
        Ok(Ok(list)) => {
            let rows: Vec<Value> = list
                .into_iter()
                .map(|c| {
                    let used: Vec<&str> = conns.iter().filter(|k| k.set.calendars.iter().any(|x| x.id == c.id)).map(|k| k.id.as_str()).collect();
                    json!({ "id": c.id, "title": c.title, "account": c.account, "events": c.events, "connections": used })
                })
                .collect();
            json!({ "ok": true, "calendars": rows })
        }
        Ok(Err(e)) => json!({ "ok": false, "problem": e }),
        Err(e) => json!({ "ok": false, "problem": e.to_string() }),
    }
}

/// Appointments that overlap in time (timed ones, not reminders, not the same entry twice): pairs
/// of indexes into `events` (use case, 2026-12-25: clashes between your calendars).
pub fn clashes(events: &[Event]) -> Vec<(usize, usize)> {
    let mut out = vec![];
    for (i, a) in events.iter().enumerate() {
        if a.all_day || a.reminder {
            continue;
        }
        for (j, b) in events.iter().enumerate().skip(i + 1) {
            if b.all_day || b.reminder || (a.uid == b.uid && !a.uid.is_empty() && a.calendar == b.calendar) {
                continue;
            }
            if a.start < b.end && b.start < a.end {
                out.push((i, j));
            }
        }
    }
    out
}

#[cfg(test)]
mod clash_tests {
    use super::*;
    fn ev(uid: &str, s: i64, e: i64) -> Event {
        Event { title: uid.into(), start: s, end: e, all_day: false, location: String::new(), calendar: "c".into(), calendar_title: String::new(), reminder: false, uid: uid.into() }
    }
    #[test]
    fn overlapping_appointments_clash() {
        let e = vec![ev("a", 0, 3600), ev("b", 1800, 5400), ev("c", 5400, 7200)];
        assert_eq!(clashes(&e), vec![(0, 1)]);
    }
}
