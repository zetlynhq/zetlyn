//! What each connection does, live (2026-12-23, founder: "Der Nutzer muss exakt wissen was
//! passiert"): its last read and what came of it, its next read, today's reads that changed
//! nothing, and today's requests to the outside. Kept in memory while Zetlyn runs; a finished day
//! goes into the connection's log as one entry (`access::DaySum`), also when Zetlyn stops.
//!
//! A read that changed something, every use of a connection's data and every sign-in or
//! withdrawal are entries of their own (`access::record_for`).

use std::{
    collections::HashMap,
    sync::{Mutex, OnceLock},
};

use serde::Serialize;

use crate::{access::DaySum, domain::Zetlyn};

/// A connection's last read.
#[derive(Clone, Debug, Serialize)]
pub struct Last {
    pub at: i64,
    pub ok: bool,
    /// What came of it, in words.
    pub note: String,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Live {
    pub last: Option<Last>,
    pub next: Option<i64>,
    /// Why it is not read now (no task works from it, access off), if so.
    pub idle: Option<String>,
    /// Today so far (since Zetlyn started, if it started today).
    pub today: DaySum,
    /// How much of what there is to read the last read has (calendars read, mails fetched).
    pub progress: Option<Progress>,
    /// When its data was last used (the Calendar app is read only when needed).
    pub used: Option<i64>,
    /// The tool the day's sums go under (`mail`, `calendar`).
    #[serde(skip)]
    tool: String,
}

/// "Synchronised": `done` of `total` (calendars read of those picked, mails fetched of those in the
/// look-back time), and what it holds, in words.
#[derive(Clone, Debug, Serialize)]
pub struct Progress {
    pub done: u64,
    pub total: u64,
    pub what: String,
}

fn live() -> &'static Mutex<HashMap<String, Live>> {
    static L: OnceLock<Mutex<HashMap<String, Live>>> = OnceLock::new();
    L.get_or_init(Default::default)
}

/// Finished days not yet in the log: (tool, connection, sums, end of the day).
fn finished() -> &'static Mutex<Vec<(String, String, DaySum, i64)>> {
    static F: OnceLock<Mutex<Vec<(String, String, DaySum, i64)>>> = OnceLock::new();
    F.get_or_init(Default::default)
}

/// When Zetlyn started: "today" counts from then.
pub fn started() -> i64 {
    static S: OnceLock<i64> = OnceLock::new();
    *S.get_or_init(now)
}

fn now() -> i64 {
    crate::calendar::unix_now()
}

/// This computer's day of a moment.
pub fn day_of(t: i64) -> String {
    crate::conversations::day(t + crate::briefing::utc_offset())
}

/// The connection's live state, its day turned over if a new one began.
fn with<R>(connection: &str, tool: &str, f: impl FnOnce(&mut Live) -> R) -> R {
    started();
    let today = day_of(now());
    let mut all = live().lock().unwrap();
    let l = all.entry(connection.to_string()).or_default();
    if !tool.is_empty() {
        l.tool = tool.into();
    }
    if l.today.day != today {
        let old = std::mem::replace(&mut l.today, DaySum { day: today, ..Default::default() });
        if !old.day.is_empty() && !old.is_empty() {
            finished().lock().unwrap().push((l.tool.clone(), connection.to_string(), old, now()));
        }
    }
    f(l)
}

/// Writes the finished days into the log.
async fn write_finished(z: &Zetlyn) {
    let done = std::mem::take(&mut *finished().lock().unwrap());
    for (tool, connection, sum, at) in done {
        crate::access::record_day(z, if tool.is_empty() { crate::access::CALENDAR } else { &tool }, &connection, sum, at).await;
    }
}

/// A read of a connection: `Ok(true)` changed something (the caller records what), `Ok(false)`
/// found nothing new (counted for the day), `Err`: what went wrong (an entry when it differs from
/// the last read's note, else counted). `next`: when it reads again.
pub async fn read(z: &Zetlyn, tool: &str, connection: &str, result: Result<bool, String>, note: &str, next: Option<i64>) {
    let t = now();
    let new_failure = with(connection, tool, |l| {
        l.next = next;
        l.idle = None;
        let before = l.last.as_ref().filter(|x| !x.ok).map(|x| x.note.clone());
        let (ok, note) = match &result {
            Ok(_) => (true, note.to_string()),
            Err(e) => (false, e.clone()),
        };
        match &result {
            Ok(false) => l.today.unchanged += 1,
            Err(_) => l.today.failed += 1,
            Ok(true) => {}
        }
        l.last = Some(Last { at: t, ok, note: note.clone() });
        result.is_err() && before.as_deref() != Some(note.as_str())
    });
    if let (true, Err(e)) = (new_failure, &result) {
        crate::access::record_for(z, tool, connection, &format!("could not read: {e}"), Some(0), vec![], "read").await;
    }
    write_finished(z).await;
}

/// Requests to the outside (the provider's interface, the mail server, a calendar link).
pub fn requests(connection: &str, n: u32) {
    with(connection, "", |l| l.today.requests += n);
}

/// How far the last read got (see `Progress`).
pub fn progress(connection: &str, done: u64, total: u64, what: String) {
    with(connection, "", |l| l.progress = Some(Progress { done: done.min(total), total, what }));
}

/// Its data was used (a briefing, an answer, Ahead, free times).
pub fn used(connection: &str) {
    let t = now();
    with(connection, "", |l| l.used = Some(t));
}

/// A fresh short-lived access asked of the provider.
pub fn renewed(connection: &str) {
    with(connection, "", |l| l.today.renewals += 1);
}

/// Why a connection is not read now, and when it would be next.
pub fn idle(connection: &str, tool: &str, why: &str, next: Option<i64>) {
    with(connection, tool, |l| {
        l.idle = Some(why.to_string());
        l.next = next;
    });
}

pub fn of(connection: &str) -> Live {
    with(connection, "", |l| l.clone())
}

/// A removed connection leaves nothing behind here.
pub fn forget(connection: &str) {
    live().lock().unwrap().remove(connection);
}

/// Zetlyn stops: today's sums go into the log so far (a start later today adds to them).
pub async fn flush(z: &Zetlyn) {
    let t = now();
    {
        let mut all = live().lock().unwrap();
        let mut f = finished().lock().unwrap();
        for (id, l) in all.iter_mut() {
            if !l.today.day.is_empty() && !l.today.is_empty() {
                let day = l.today.day.clone();
                f.push((l.tool.clone(), id.clone(), std::mem::replace(&mut l.today, DaySum { day, ..Default::default() }), t));
            }
        }
    }
    write_finished(z).await;
}

/// What changed between two reads of a calendar: each appointment by its key, with the line that
/// shows it. Lines `+ …` new, `~ …` changed, `− …` gone. Appointments that only moved in or out of
/// the window read (`from`..`to` of each read) are no change.
pub fn calendar_changes(old: &[(String, i64, i64, String)], new: &[(String, i64, i64, String)], old_to: i64, new_from: i64) -> Vec<String> {
    let o: HashMap<&str, (&i64, &i64, &String)> = old.iter().map(|(k, s, e, l)| (k.as_str(), (s, e, l))).collect();
    let n: HashMap<&str, (&i64, &i64, &String)> = new.iter().map(|(k, s, e, l)| (k.as_str(), (s, e, l))).collect();
    let mut out = vec![];
    for (k, s, _e, line) in new {
        match o.get(k.as_str()) {
            None if *s < old_to => out.push(format!("+ {line}")),
            Some((_, _, l)) if *l != line => out.push(format!("~ {line} (was {l})")),
            _ => {}
        }
    }
    for (k, _s, e, line) in old {
        if !n.contains_key(k.as_str()) && *e > new_from {
            out.push(format!("− {line}"));
        }
    }
    out
}

/// "+2 new, 1 changed, 1 gone" from the lines.
pub fn change_words(lines: &[String]) -> String {
    let c = |p: &str| lines.iter().filter(|l| l.starts_with(p)).count();
    let mut w = vec![];
    for (n, word) in [(c("+ "), "new"), (c("~ "), "changed"), (c("− "), "gone")] {
        if n > 0 {
            w.push(format!("{n} {word}"));
        }
    }
    w.join(", ")
}

/// An appointment as one line of the log: `Tue 2026-12-24 09:00 · Dentist`.
pub fn appointment_line(title: &str, start: i64, all_day: bool) -> String {
    // All-day ones start at this computer's midnight too; the offset of that moment (summer time).
    let l = start + crate::briefing::offset_at(start);
    let names = ["Thu", "Fri", "Sat", "Sun", "Mon", "Tue", "Wed"];
    let wd = names[l.div_euclid(86_400).rem_euclid(7) as usize];
    let day = crate::conversations::day(l);
    if all_day { format!("{wd} {day} · {title}") } else { format!("{wd} {day} {:02}:{:02} · {title}", l.rem_euclid(86_400) / 3600, l.rem_euclid(3600) / 60) }
}

/// Everything a connection's page says about what Zetlyn does with it: live state, what it holds,
/// where that sits, whom it asks outside, and the log.
pub async fn page(z: &Zetlyn, c: &crate::connections::ConnectionView) -> Result<serde_json::Value, kernable::BoxError> {
    use crate::connections::{GMAIL, GOOGLE_CALENDAR, ICS, IMAP, MACOS_CALENDAR, MACOS_MAIL};
    let mut holds: Vec<String> = vec![];
    let (where_, outside): (Vec<&str>, &str) = match c.set.type_.as_str() {
        GOOGLE_CALENDAR => {
            let (back, ahead) = crate::gcal::WINDOW;
            match crate::gcal::holds(&c.id) {
                Some(n) => holds.push(format!("{n} appointment{} of {} calendar{}, from {back} days back to {ahead} days ahead", if n == 1 { "" } else { "s" }, c.set.calendars.len(), if c.set.calendars.len() == 1 { "" } else { "s" })),
                None => holds.push("nothing yet: not read since Zetlyn started".into()),
            }
            (
                vec![
                    "The appointments: in memory only while Zetlyn runs, never written to disk; gone when Zetlyn stops or you remove this connection.",
                    "The lasting access Google gave Zetlyn: sealed in data/secrets.sealed; the short-lived access it renews: in memory only.",
                    "What each use read (the lines below): in Zetlyn's log, sealed; Settings → Tools → Calendars forgets it.",
                ],
                "Google's calendar interface (googleapis.com): one request per calendar every 15 minutes, read only; Google's sign-in service (oauth2.googleapis.com) about once an hour for a fresh short-lived access. Nothing of yours is sent, only which calendars to read.",
            )
        }
        ICS => {
            match crate::ical::about(&c.id) {
                Some((title, n, _)) => holds.push(format!("“{title}”: {n} event{} as written in the calendar (repeating ones once)", if n == 1 { "" } else { "s" })),
                None => holds.push("nothing yet: not read since Zetlyn started".into()),
            }
            (
                vec![
                    "The events: in memory only while Zetlyn runs, never written to disk; gone when Zetlyn stops or you remove this connection.",
                    "The secret link: sealed in data/secrets.sealed.",
                    "What each use read (the lines below): in Zetlyn's log, sealed; Settings → Tools → Calendars forgets it.",
                ],
                "The calendar's server, at its secret link: one request every 15 minutes, read only. Nothing of yours is sent.",
            )
        }
        MACOS_CALENDAR => {
            let titles: Vec<&str> = c.set.calendars.iter().map(|k| k.title.as_str()).collect();
            holds.push(format!("{} calendar{} of the Calendar app: {}", titles.len(), if titles.len() == 1 { "" } else { "s" }, titles.join(", ")));
            (
                vec![
                    "The appointments stay in the Calendar app. Zetlyn reads its data when it needs them (the briefing, an answer, Ahead, free times for an agent) and keeps none of them.",
                    "What each use read (the lines below): in Zetlyn's log, sealed; Settings → Tools → Calendars forgets it.",
                ],
                "None: the Calendar app's data is read on this Mac. The Calendar app itself syncs with its accounts, as always.",
            )
        }
        kind @ (IMAP | MACOS_MAIL | GMAIL) => {
            let mut seen = std::collections::HashSet::new();
            for i in crate::flows::items(z, serde_json::json!({ "kind": "mail" })).await.unwrap_or_default() {
                if i.data["connection"].as_str() == Some(c.id.as_str()) {
                    seen.insert(i.data["message"].as_i64().unwrap_or(0));
                }
            }
            holds.push(format!("{} mail{} entered into tasks", seen.len(), if seen.len() == 1 { "" } else { "s" }));
            holds.push(format!(
                "{}; new mail counts from {}",
                if c.set.mailboxes == "inbox" { "the inbox only" } else { "every mailbox of incoming mail" },
                match c.set.look_back_months {
                    0 => "the day it was connected".to_string(),
                    m => format!("{m} months before it was connected"),
                }
            ));
            if kind == GMAIL {
                holds.push(format!("account: {}", crate::oauth::account(&c.id).unwrap_or_else(|| "not signed in".into())));
                (
                    vec![
                        "Each new mail a task needs: kept whole (text and attachments) in Zetlyn's folder (data/files), not encrypted, as a mail app keeps its mails.",
                        "Subject, sender and mailbox: in Zetlyn's log (data/events.db), not encrypted.",
                        "The lasting access Google gave Zetlyn: sealed in data/secrets.sealed; the short-lived access it renews: in memory only.",
                        "What each use read (the lines below): in Zetlyn's log, sealed; Settings → Tools → Mail forgets it.",
                    ],
                    "Google's Gmail interface (gmail.googleapis.com), read only (gmail.readonly: Google refuses anything else): one request per look to list new mail, one per new mail it fetches; Google's sign-in service (oauth2.googleapis.com) about once an hour for a fresh short-lived access. Nothing of yours is sent, only which mail to list.",
                )
            } else if kind == MACOS_MAIL {
                holds.push(format!("account: {}", c.set.accounts.iter().map(|a| a.name.as_str()).collect::<Vec<_>>().join(", ")));
                (
                    vec![
                        "The mails stay in the Mail app; Zetlyn reads its files on this Mac.",
                        "For each mail that enters a task: subject, sender and mailbox in Zetlyn's log (data/events.db), not encrypted, as the Mail app keeps them.",
                        "A mail's text and PDFs, where a task reads them: in Zetlyn's folder (data/files), not encrypted.",
                        "What each use read (the lines below): in Zetlyn's log, sealed; Settings → Tools → Mail forgets it.",
                    ],
                    "None: the Mail app's files are read on this Mac. The Mail app itself fetches your mail, as always.",
                )
            } else {
                (
                    vec![
                        "Each new mail a task needs: kept whole (text and attachments) in Zetlyn's folder (data/files), not encrypted, as a mail app keeps its mails.",
                        "Subject, sender and mailbox: in Zetlyn's log (data/events.db), not encrypted.",
                        "The app password: sealed in data/secrets.sealed.",
                        "What each use read (the lines below): in Zetlyn's log, sealed; Settings → Tools → Mail forgets it.",
                    ],
                    "Your mail server: one login per look, read only. Zetlyn's mail client knows no command that changes a mailbox, and it never marks mail as read.",
                )
            }
        }
        _ => (vec![], ""),
    };
    // Google connections: how far the access reaches, and when Zetlyn writes.
    let mut outside = outside.to_string();
    if matches!(c.set.type_.as_str(), GMAIL | GOOGLE_CALENDAR) {
        let writes = c.set.writes() && crate::oauth::level(&c.id).as_deref() == Some("write");
        let what = if c.set.type_ == GMAIL { "puts a reply draft into your Gmail drafts (never sends)" } else { "adds an appointment to a calendar you picked (never changes or deletes one)" };
        holds.push(if writes { format!("access: read and write: Zetlyn {what} only when you press the button for it") } else { "access: read only".into() });
        if writes {
            outside.push_str(&format!(" Writes: Zetlyn {what}, one request each time you press the button."));
        }
    }
    let log = crate::access::connection_log(z, &c.id).await?;
    Ok(serde_json::json!({
        "live": of(&c.id),
        "started": started(),
        "holds": holds,
        "where": where_,
        "outside": outside,
        "log": log,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_real_changes_count_not_the_window_moving_on() {
        let a = |k: &str, s: i64, l: &str| (k.to_string(), s, s + 3600, l.to_string());
        let old = vec![a("old", 100, "past thing"), a("x", 5000, "Dentist 09:00"), a("y", 6000, "Choir"), a("gone", 7000, "Call")];
        // The window moved from 0..10000 to 4000..14000: "old" fell out, "far" came in at the end.
        let new = vec![a("x", 5000, "Dentist 10:00"), a("y", 6000, "Choir"), a("added", 8000, "Lunch"), a("far", 12000, "Far ahead")];
        let ch = calendar_changes(&old, &new, 10000, 4000);
        assert_eq!(ch, vec!["~ Dentist 10:00 (was Dentist 09:00)", "+ Lunch", "− Call"]);
        assert_eq!(change_words(&ch), "1 new, 1 changed, 1 gone");
        assert!(calendar_changes(&new, &new, 14000, 4000).is_empty());
    }

    #[test]
    fn unchanged_reads_are_summed_per_day_and_a_new_day_starts_fresh() {
        with("t1", "calendar", |l| {
            l.today.unchanged = 5;
            l.today.day = "2000-01-01".into();
        });
        // Touching it today closes the old day.
        requests("t1", 2);
        let l = of("t1");
        assert_eq!((l.today.unchanged, l.today.requests), (0, 2));
        assert_ne!(l.today.day, "2000-01-01");
        let f = finished().lock().unwrap();
        assert!(f.iter().any(|(t, c, s, _)| t == "calendar" && c == "t1" && s.day == "2000-01-01" && s.unchanged == 5));
    }
}
