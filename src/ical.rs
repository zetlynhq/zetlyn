//! Calendar links (iCal, decided 2026-12-20): a calendar read from its secret iCal address, as
//! Google, iCloud and Outlook give one. Read-only by nature: the address can only be read from.
//! The address is a secret (`secrets`), fetched every 15 minutes while Zetlyn runs; the events
//! are kept in memory only. A calendar of such a connection has the id `ics:<connection>`.

use std::{
    collections::HashMap,
    sync::{Mutex, OnceLock},
    time::Duration,
};

use crate::calendar::Event;

/// Fetched events per connection: (when fetched, title of the calendar, events).
fn cache() -> &'static Mutex<HashMap<String, (i64, String, Vec<Vevent>)>> {
    static C: OnceLock<Mutex<HashMap<String, (i64, String, Vec<Vevent>)>>> = OnceLock::new();
    C.get_or_init(Default::default)
}

pub const PREFIX: &str = "ics:";

/// One VEVENT as written, with its repetition.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Vevent {
    pub uid: String,
    pub title: String,
    pub location: String,
    pub start: i64,
    pub end: i64,
    pub all_day: bool,
    pub rrule: Option<String>,
    pub exdates: Vec<i64>,
    /// A changed occurrence of a repeating event (RECURRENCE-ID): its original start.
    pub recurrence_id: Option<i64>,
    pub cancelled: bool,
    /// The attendees who declined (addresses, lowercase): an invitation you declined is no
    /// appointment of yours (2026-12-23, founder).
    pub declined: Vec<String>,
}

/// Unfolds lines (a line that starts with a space goes on the one before).
fn lines(text: &str) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for l in text.split('\n').map(|l| l.trim_end_matches('\r')) {
        if (l.starts_with(' ') || l.starts_with('\t')) && !out.is_empty() {
            out.last_mut().unwrap().push_str(&l[1..]);
        } else {
            out.push(l.to_string());
        }
    }
    out
}

fn unescape(v: &str) -> String {
    v.replace("\\n", " ").replace("\\N", " ").replace("\\,", ",").replace("\\;", ";").replace("\\\\", "\\")
}

/// A date or date-time with its parameters: unix seconds, and whether it is a whole day.
/// Times with a TZID are taken in the zone of this computer (the common case: your own calendar);
/// `Z` is UTC.
fn when(params: &str, v: &str) -> Option<(i64, bool)> {
    let v = v.trim();
    let day = |s: &str| -> Option<i64> { crate::world::parse_day(&format!("{}-{}-{}", s.get(0..4)?, s.get(4..6)?, s.get(6..8)?)) };
    if params.contains("VALUE=DATE") && !params.contains("VALUE=DATE-TIME") || v.len() == 8 {
        return Some((local(day(v)? * 86_400), true));
    }
    let d = day(v)?;
    let t = v.get(9..15)?;
    let secs = t.get(0..2)?.parse::<i64>().ok()? * 3600 + t.get(2..4)?.parse::<i64>().ok()? * 60 + t.get(4..6)?.parse::<i64>().ok()?;
    let naive = d * 86_400 + secs;
    Some((if v.ends_with('Z') { naive } else { local(naive) }, false))
}

/// Wall-clock seconds in this computer's zone to unix seconds.
pub(crate) fn local(naive: i64) -> i64 {
    #[cfg(test)]
    {
        naive - 3600
    }
    #[cfg(all(not(test), windows))]
    {
        let wall = jiff::Timestamp::from_second(naive).map(|t| t.to_zoned(jiff::tz::TimeZone::UTC).datetime());
        wall.ok().and_then(|dt| jiff::tz::TimeZone::system().to_ambiguous_zoned(dt).compatible().ok()).map_or(naive, |z| z.timestamp().as_second())
    }
    #[cfg(all(not(test), unix))]
    {
        let mut t: libc::time_t = naive as libc::time_t;
        let mut tm: libc::tm = unsafe { std::mem::zeroed() };
        unsafe { libc::gmtime_r(&mut t, &mut tm) };
        tm.tm_isdst = -1;
        let u = unsafe { libc::mktime(&mut tm) };
        if u == -1 { naive } else { u as i64 }
    }
}

/// The events of an iCal text.
pub fn parse(text: &str) -> (String, Vec<Vevent>) {
    let mut title = String::new();
    let mut out = vec![];
    let mut cur: Option<Vevent> = None;
    let mut dur: Option<i64> = None;
    for l in lines(text) {
        let Some((head, value)) = l.split_once(':') else { continue };
        let (name, params) = head.split_once(';').unwrap_or((head, ""));
        match (name.to_uppercase().as_str(), cur.as_mut()) {
            ("X-WR-CALNAME", None) => title = unescape(value),
            ("BEGIN", None) if value.eq_ignore_ascii_case("VEVENT") => {
                cur = Some(Vevent::default());
                dur = None;
            }
            ("END", Some(_)) if value.eq_ignore_ascii_case("VEVENT") => {
                let mut e = cur.take().unwrap();
                if e.end <= e.start {
                    e.end = e.start + dur.unwrap_or(if e.all_day { 86_400 } else { 3600 });
                }
                if e.start > 0 {
                    out.push(e);
                }
            }
            ("UID", Some(e)) => e.uid = value.to_string(),
            ("SUMMARY", Some(e)) => e.title = unescape(value),
            ("LOCATION", Some(e)) => e.location = unescape(value),
            ("STATUS", Some(e)) => e.cancelled = value.eq_ignore_ascii_case("CANCELLED"),
            ("ATTENDEE", Some(e)) if params.to_uppercase().split(';').any(|p| p == "PARTSTAT=DECLINED") => {
                let v = value.trim();
                let a = if v.len() > 7 && v[..7].eq_ignore_ascii_case("mailto:") { &v[7..] } else { v };
                e.declined.push(a.trim().to_lowercase());
            }
            ("DTSTART", Some(e)) => {
                if let Some((t, d)) = when(params, value) {
                    e.start = t;
                    e.all_day = d;
                }
            }
            ("DTEND", Some(e)) => e.end = when(params, value).map(|x| x.0).unwrap_or(0),
            ("DURATION", Some(_)) => dur = duration(value),
            ("RRULE", Some(e)) => e.rrule = Some(value.to_uppercase()),
            ("EXDATE", Some(e)) => e.exdates.extend(value.split(',').filter_map(|v| when(params, v).map(|x| x.0))),
            ("RECURRENCE-ID", Some(e)) => e.recurrence_id = when(params, value).map(|x| x.0),
            _ => {}
        }
    }
    (title, out)
}

/// `PT1H30M`, `P1D`: seconds.
fn duration(v: &str) -> Option<i64> {
    let mut n = 0i64;
    let mut total = 0i64;
    for c in v.trim().trim_start_matches(['+', '-']).chars() {
        match c {
            '0'..='9' => n = n * 10 + c.to_digit(10)? as i64,
            'W' => (total, n) = (total + n * 7 * 86_400, 0),
            'D' => (total, n) = (total + n * 86_400, 0),
            'H' => (total, n) = (total + n * 3600, 0),
            'M' => (total, n) = (total + n * 60, 0),
            'S' => (total, n) = (total + n, 0),
            _ => {}
        }
    }
    Some(total)
}

/// The starts of an event's occurrences between two moments: DAILY, WEEKLY (with BYDAY),
/// MONTHLY (same day of month) and YEARLY, with INTERVAL, COUNT and UNTIL. Rules beyond those
/// count only their first occurrence.
pub fn occurrences(e: &Vevent, from: i64, to: i64) -> Vec<i64> {
    let Some(rule) = &e.rrule else { return if e.start < to && e.end > from { vec![e.start] } else { vec![] } };
    let get = |k: &str| rule.split(';').find_map(|p| p.strip_prefix(&format!("{k}=")).map(String::from));
    let interval: i64 = get("INTERVAL").and_then(|x| x.parse().ok()).unwrap_or(1).max(1);
    let count: Option<usize> = get("COUNT").and_then(|x| x.parse().ok());
    let until: Option<i64> = get("UNTIL").and_then(|u| when(if u.len() == 8 { "VALUE=DATE" } else { "" }, &u).map(|x| x.0 + if u.len() == 8 { 86_399 } else { 0 }));
    let len = e.end - e.start;
    let days: Vec<i64> = get("BYDAY")
        .map(|b| {
            b.split(',')
                .filter_map(|d| match d.trim_start_matches(|c: char| c == '+' || c == '-' || c.is_ascii_digit()) {
                    "MO" => Some(0),
                    "TU" => Some(1),
                    "WE" => Some(2),
                    "TH" => Some(3),
                    "FR" => Some(4),
                    "SA" => Some(5),
                    "SU" => Some(6),
                    _ => None,
                })
                .collect()
        })
        .unwrap_or_default();
    let freq = get("FREQ").unwrap_or_default();
    let mut out = vec![];
    let mut n = 0usize;
    let weekday = |t: i64| (t.div_euclid(86_400) + 3).rem_euclid(7); // 1970-01-01 was a Thursday (3)
    let mut push = |t: i64, out: &mut Vec<i64>| -> bool {
        if until.is_some_and(|u| t > u) || count.is_some_and(|c| n >= c) {
            return false;
        }
        n += 1;
        if t < to && t + len > from && !e.exdates.contains(&t) {
            out.push(t);
        }
        t < to
    };
    match freq.as_str() {
        "DAILY" => {
            let mut t = e.start;
            while push(t, &mut out) {
                t += interval * 86_400;
            }
        }
        "WEEKLY" => {
            let week0 = e.start - weekday(e.start) * 86_400;
            let wd: Vec<i64> = if days.is_empty() { vec![weekday(e.start)] } else { let mut d = days.clone(); d.sort(); d };
            let mut w = 0;
            'weeks: loop {
                for d in &wd {
                    let t = week0 + (w * interval * 7 + d) * 86_400;
                    if t < e.start {
                        continue;
                    }
                    if !push(t, &mut out) {
                        break 'weeks;
                    }
                }
                w += 1;
                if w > 5000 {
                    break;
                }
            }
        }
        "MONTHLY" | "YEARLY" => {
            let s = crate::world::day_string(e.start.div_euclid(86_400));
            let (y, m, d): (i64, i64, i64) = (s[..4].parse().unwrap_or(1970), s[5..7].parse().unwrap_or(1), s[8..10].parse().unwrap_or(1));
            let secs = e.start.rem_euclid(86_400);
            let step = if freq == "YEARLY" { 12 * interval } else { interval };
            let mut k = 0;
            while k < 12 * 200 {
                let mm = m - 1 + k * step;
                let (yy, mo) = (y + mm.div_euclid(12), mm.rem_euclid(12) + 1);
                k += 1;
                // A month without that day (the 31st in April) has no occurrence.
                let Some(day) = crate::world::parse_day(&format!("{yy:04}-{mo:02}-{d:02}")) else { continue };
                if !push(day * 86_400 + secs, &mut out) {
                    break;
                }
            }
        }
        _ => {
            push(e.start, &mut out);
        }
    }
    out
}

/// The events of these connections' links between two moments, in the shape the Calendar app's
/// give, changed and cancelled occurrences taken into account.
pub fn events(connections: &[String], from: i64, to: i64) -> Vec<Event> {
    let c = cache().lock().unwrap();
    let mut out = vec![];
    for id in connections {
        let Some((_, title, evs)) = c.get(id) else { continue };
        let moved: Vec<(&str, i64)> = evs.iter().filter_map(|e| e.recurrence_id.map(|r| (e.uid.as_str(), r))).collect();
        let me = own();
        let you = |a: &String| me.contains(a) || *a == title.trim().to_lowercase();
        for e in evs.iter().filter(|e| !e.cancelled || e.recurrence_id.is_some()) {
            // Cancelled, or declined by you (a changed occurrence declined hides the original too).
            if e.cancelled || e.declined.iter().any(you) {
                continue;
            }
            for t in occurrences(e, from, to) {
                if e.rrule.is_some() && moved.contains(&(e.uid.as_str(), t)) {
                    continue;
                }
                out.push(Event { title: e.title.clone(), start: t, end: t + (e.end - e.start), all_day: e.all_day, location: e.location.clone(), calendar: format!("{PREFIX}{id}"), calendar_title: title.clone(), reminder: false, uid: format!("{}@{t}", e.uid) });
            }
        }
    }
    out
}

/// The title the link gave its calendar, and how many events it has.
pub fn about(connection: &str) -> Option<(String, usize, i64)> {
    cache().lock().unwrap().get(connection).map(|(at, t, e)| (t.clone(), e.len(), *at))
}

/// Fetches one link now. `webcal://` is read as `https://`; only https (or this computer).
pub async fn fetch(connection: &str, link: &str) -> Result<usize, String> {
    crate::turns::request(connection, || fetch_now(connection, link)).await
}

async fn fetch_now(connection: &str, link: &str) -> Result<usize, String> {
    let url = link.trim().replacen("webcal://", "https://", 1);
    let local = url.starts_with("http://127.0.0.1") || url.starts_with("http://localhost");
    if !url.starts_with("https://") && !local {
        return Err("a calendar link starts with https:// or webcal://".into());
    }
    let r = reqwest::Client::builder().timeout(Duration::from_secs(30)).build().map_err(|e| e.to_string())?.get(&url).send().await.map_err(|_| "the calendar link cannot be reached".to_string())?;
    if !r.status().is_success() {
        return Err(format!("the calendar link answered {}: is it still valid?", r.status().as_u16()));
    }
    let text = r.text().await.map_err(|e| e.to_string())?;
    if !text.contains("BEGIN:VCALENDAR") {
        return Err("this link is not an iCal calendar".into());
    }
    let (title, evs) = parse(&text);
    let n = evs.len();
    cache().lock().unwrap().insert(connection.to_string(), (crate::calendar::unix_now(), title, evs));
    Ok(n)
}

/// Your own addresses (mail accounts, Google accounts): which attendee of an invitation is you.
fn own_list() -> &'static Mutex<std::collections::HashSet<String>> {
    static O: std::sync::OnceLock<Mutex<std::collections::HashSet<String>>> = std::sync::OnceLock::new();
    O.get_or_init(Default::default)
}

fn own() -> std::collections::HashSet<String> {
    own_list().lock().unwrap().clone()
}

/// Learns your own addresses from the connections: the Mail app's accounts, mail logins, Google
/// accounts.
pub async fn learn_own(z: &crate::domain::Zetlyn) {
    let mut set = std::collections::HashSet::new();
    for c in crate::intake::connections(z).await.unwrap_or_default() {
        set.extend(c.set.accounts.iter().flat_map(|a| a.addresses.iter().map(|x| x.trim().to_lowercase())));
        if let Some(u) = c.set.server.as_ref().map(|s| s.user.trim().to_lowercase()).filter(|u| u.contains('@')) {
            set.insert(u);
        }
        if let Some(a) = crate::oauth::account(&c.id) {
            set.insert(a.to_lowercase());
        }
    }
    *own_list().lock().unwrap() = set;
}

pub fn forget(connection: &str) {
    cache().lock().unwrap().remove(connection);
}

/// Every 15 minutes, the calendar links something asked for in the last day (see `gcal::start`).
pub fn start(z: crate::domain::Zetlyn) {
    tokio::spawn(async move {
        loop {
            tokio::time::sleep(Duration::from_secs(15 * 60)).await;
            refresh_only(&z, |c| crate::calendar::wanted_within(c, 86_400)).await;
        }
    });
}

pub async fn refresh(z: &crate::domain::Zetlyn) {
    refresh_only(z, |_| true).await;
}

/// Fetches the calendar links `keep` names (see `gcal::refresh_only`).
pub async fn refresh_only(z: &crate::domain::Zetlyn, keep: impl Fn(&str) -> bool) {
    let links: Vec<_> = crate::intake::of_kind(z, "calendar").await.unwrap_or_default().into_iter().filter(|c| c.set.on && c.set.type_ == crate::connections::ICS && keep(&c.id)).collect();
    if !crate::access::allowed(crate::access::CALENDAR) {
        for c in &links {
            crate::activity::idle(&c.id, crate::access::CALENDAR, &crate::access::off_note("calendars"), None);
        }
        return;
    }
    learn_own(z).await;
    for c in links {
        let Some(link) = crate::secrets::get(&c.id) else { continue };
        let before = cache().lock().unwrap().get(&c.id).map(|(_, _, e)| e.clone());
        crate::activity::requests(&c.id, 1);
        let r = fetch(&c.id, &link).await;
        let next = Some(crate::calendar::unix_now() + 15 * 60);
        match &r {
            Ok(n) => {
                let after = cache().lock().unwrap().get(&c.id).map(|(_, _, e)| e.clone()).unwrap_or_default();
                let changed = log_changes(z, &c.id, before.as_deref(), &after).await;
                crate::activity::read(z, crate::access::CALENDAR, &c.id, Ok(changed), &format!("{n} event{}", if *n == 1 { "" } else { "s" }), next).await;
                let title = about(&c.id).map(|a| a.0).unwrap_or_default();
                crate::activity::progress(&c.id, 1, 1, format!("{n} event{} · “{title}”", if *n == 1 { "" } else { "s" }));
            }
            Err(e) => {
                crate::activity::read(z, crate::access::CALENDAR, &c.id, Err(e.clone()), "", next).await;
                crate::activity::progress(&c.id, 0, 1, String::new());
            }
        }
        let problems = match &r {
            Ok(_) => vec![],
            Err(e) => vec![crate::mail::Problem::new("ics", e.clone())],
        };
        let _ = z.submit(kernable::Submit::new(crate::domain::TOOLS, "connection", &c.id, "RecordCheck").data(serde_json::json!({ "ok": r.is_ok(), "problems": problems, "at": crate::calendar::unix_now() }))).await;
    }
}

/// The events as the log compares them: one per event as written (a repeating one once).
fn keyed(evs: &[Vevent]) -> Vec<(String, i64, i64, String)> {
    evs.iter()
        .map(|e| {
            let mut line = crate::activity::appointment_line(&e.title, e.start, e.all_day);
            if e.rrule.is_some() {
                line.push_str(" (repeats)");
            }
            if e.cancelled {
                line.push_str(" (cancelled)");
            }
            (format!("{}|{}", e.uid, e.recurrence_id.unwrap_or(0)), e.start, e.end, line)
        })
        .collect()
}

/// What a fetch changed, as an entry on the connection's page; the first fetch since Zetlyn
/// started lists what it gave. Whether there was something to record.
async fn log_changes(z: &crate::domain::Zetlyn, connection: &str, before: Option<&[Vevent]>, after: &[Vevent]) -> bool {
    let (what, n, lines) = match before {
        None => (format!("read {} event{} (first read since Zetlyn started)", after.len(), if after.len() == 1 { "" } else { "s" }), after.len(), keyed(after).into_iter().map(|k| k.3).collect()),
        Some(b) => {
            let ch = crate::activity::calendar_changes(&keyed(b), &keyed(after), i64::MAX, i64::MIN);
            if ch.is_empty() {
                return false;
            }
            (format!("read: {}", crate::activity::change_words(&ch)), ch.len(), ch)
        }
    };
    crate::access::record_for(z, crate::access::CALENDAR, connection, &what, Some(n), lines, "read").await;
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    const CAL: &str = "BEGIN:VCALENDAR\r\nX-WR-CALNAME:Family\r\nBEGIN:VEVENT\r\nUID:a\r\nSUMMARY:Dentist\\, Dr. Weiß\r\nDTSTART;TZID=Europe/Berlin:20261222T093000\r\nDTEND;TZID=Europe/Berlin:20261222T100000\r\nLOCATION:Hauptstr. 1\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nUID:b\r\nSUMMARY:Choir\r\nDTSTART:20261201T180000Z\r\nDURATION:PT2H\r\nRRULE:FREQ=WEEKLY;BYDAY=TU,TH;UNTIL=20261231T235959Z\r\nEXDATE:20261222T180000Z\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nUID:b\r\nRECURRENCE-ID:20261224T180000Z\r\nSUMMARY:Choir (Christmas)\r\nDTSTART:20261224T160000Z\r\nDTEND:20261224T170000Z\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nUID:c\r\nSUMMARY:Holiday\r\nDTSTART;VALUE=DATE:20261225\r\nDTEND;VALUE=DATE:20261227\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nUID:d\r\nSUMMARY:Rent\r\nDTSTART;VALUE=DATE:20260131\r\nRRULE:FREQ=MONTHLY;COUNT=12\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nUID:e\r\nSUMMARY:Cancelled call\r\nSTATUS:CANCELLED\r\nDTSTART:20261221T100000Z\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n";

    fn at(s: &str) -> i64 {
        // `2026-12-22 08:30` UTC
        crate::world::parse_day(&s[..10]).unwrap() * 86_400 + s[11..13].parse::<i64>().unwrap() * 3600 + s[14..16].parse::<i64>().unwrap() * 60
    }

    #[test]
    fn a_calendar_link_is_read_with_its_repetitions() {
        let (title, evs) = parse(CAL);
        assert_eq!(title, "Family");
        assert_eq!(evs[0].title, "Dentist, Dr. Weiß");
        // Tests take this computer's zone as UTC+1.
        assert_eq!(evs[0].start, at("2026-12-22 08:30"));
        cache().lock().unwrap().insert("fam".into(), (0, title, evs));
        let all = events(&["fam".into()], at("2026-12-14 00:00"), at("2027-01-01 00:00"));
        let titles: Vec<(&str, i64)> = all.iter().map(|e| (e.title.as_str(), e.start)).collect();
        // Choir: Tue/Thu in the second half of December, the 22nd taken out, the 24th moved.
        let choir: Vec<i64> = titles.iter().filter(|(t, _)| *t == "Choir").map(|x| x.1).collect();
        assert_eq!(choir, vec![at("2026-12-15 18:00"), at("2026-12-17 18:00"), at("2026-12-29 18:00"), at("2026-12-31 18:00")]);
        assert!(titles.contains(&("Choir (Christmas)", at("2026-12-24 16:00"))));
        let holiday = all.iter().find(|e| e.title == "Holiday").unwrap();
        assert!(holiday.all_day && holiday.end - holiday.start == 2 * 86_400);
        assert!(!titles.iter().any(|(t, _)| *t == "Cancelled call"));
        assert_eq!(all.iter().find(|e| e.title == "Dentist, Dr. Weiß").unwrap().calendar, "ics:fam");
        // Monthly on the 31st: months without one are left out; 12 counted.
        let rent = events(&["fam".into()], at("2026-01-01 00:00"), at("2028-01-01 00:00")).into_iter().filter(|e| e.title == "Rent").count();
        assert_eq!(rent, 12);
    }

    #[test]
    fn an_invitation_you_declined_is_left_out() {
        let ev = |uid: &str, who: &str, answer: &str| format!("BEGIN:VEVENT\r\nUID:{uid}\r\nSUMMARY:{uid}\r\nDTSTART:20261222T100000Z\r\nDTEND:20261222T110000Z\r\nATTENDEE;CN=Boss;PARTSTAT=DECLINED:mailto:boss@example.com\r\nATTENDEE;CUTYPE=INDIVIDUAL;PARTSTAT={answer};CN=Me:mailto:{who}\r\nEND:VEVENT\r\n");
        let text = format!("BEGIN:VCALENDAR\r\nX-WR-CALNAME:Me@Example.com\r\n{}{}{}{}END:VCALENDAR\r\n",
            ev("declined-by-me", "me@example.com", "DECLINED"), ev("accepted", "me@example.com", "ACCEPTED"),
            ev("declined-by-other-me", "Other.Me@Example.org", "DECLINED"), ev("declined-by-stranger", "x@example.net", "DECLINED"));
        let (title, evs) = parse(&text);
        assert_eq!(evs[0].declined, vec!["boss@example.com", "me@example.com"]);
        cache().lock().unwrap().insert("inv".into(), (0, title, evs));
        own_list().lock().unwrap().insert("other.me@example.org".into());
        let mut left: Vec<String> = events(&["inv".into()], at("2026-12-22 00:00"), at("2026-12-23 00:00")).into_iter().map(|e| e.title).collect();
        left.sort();
        // You: the calendar's own address (its name), or an address of yours Zetlyn knows.
        assert_eq!(left, vec!["accepted", "declined-by-stranger"]);
    }
}
