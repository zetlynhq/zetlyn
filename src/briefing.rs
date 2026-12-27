//! The morning briefing: what today holds and what needs you, at a glance.
//!
//! Code gathers the facts (today's appointments from the calendars linked to each area, what waits
//! for you, problems, new results, goals and their days left); the model writes two or three
//! sentences on what matters today, in your language. Made when you look at Today and, each morning,
//! by the briefing mandate if you handed one over (2026-12-22: a mandate like any other), which can
//! tell you with a notification. Kept in memory only: it is made again
//! from what is stored, so nothing of your calendar goes into the log.

use std::{
    collections::HashMap,
    sync::{Mutex, OnceLock},
};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{
    calendar::{self, Event},
    domain::{self, Zetlyn},
    model, needs,
};

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Briefing {
    /// `YYYY-MM-DD`, local.
    pub day: String,
    /// The area it is for (empty: all).
    pub area: String,
    pub summary: String,
    pub today: Vec<Event>,
    /// Reminders due today (the Reminders app's, from the same store).
    #[serde(default)]
    pub reminders: Vec<Event>,
    /// The first appointment tomorrow, if any.
    pub tomorrow: Option<Event>,
    /// What waits for you, by kind (answer, problem, proposal, approve, learned, results).
    pub needs: HashMap<String, usize>,
    /// Goal areas: name, goal, days left.
    pub goals: Vec<Value>,
    /// Appointments today that overlap, in words ("09:00 Dentist overlaps 09:30 Call").
    #[serde(default)]
    pub clashes: Vec<String>,
    /// On Sundays (or when asked): what the coming week brings (USE-CASES X09).
    #[serde(default)]
    pub week: Vec<Value>,
    /// Why the calendar is missing, if it is.
    #[serde(default)]
    pub calendar_note: String,
    /// Unix seconds.
    pub made_at: i64,
}

fn cache() -> &'static Mutex<HashMap<String, Briefing>> {
    static C: OnceLock<Mutex<HashMap<String, Briefing>>> = OnceLock::new();
    C.get_or_init(Default::default)
}


/// This computer's offset from UTC in seconds at a moment (summer time included).
#[cfg(windows)]
pub fn offset_at(t: i64) -> i64 {
    jiff::Timestamp::from_second(t).map(|ts| jiff::tz::TimeZone::system().to_offset(ts).seconds() as i64).unwrap_or(0)
}

/// This computer's offset from UTC in seconds at a moment (summer time included).
#[cfg(unix)]
pub fn offset_at(t: i64) -> i64 {
    let t = t as libc::time_t;
    // SAFETY: localtime_r writes into the given struct only.
    unsafe {
        let mut tm: libc::tm = std::mem::zeroed();
        libc::localtime_r(&t, &mut tm);
        tm.tm_gmtoff as i64
    }
}

/// This computer's offset from UTC in seconds, now.
pub fn utc_offset() -> i64 {
    offset_at(calendar::unix_now())
}

/// The start of today (local midnight) as unix seconds, and today's local date.
pub fn today() -> (i64, String) {
    let now = calendar::unix_now();
    let off = utc_offset();
    let start = now - (now + off).rem_euclid(86_400);
    (start, crate::conversations::day(start + off))
}

/// Makes the briefing for an area (or all), the model's words included. Kept until `refresh`.
pub async fn get(z: &Zetlyn, area: &str, refresh: bool) -> Result<Briefing, kernable::BoxError> {
    let (start, day) = today();
    let key = format!("{day}|{area}");
    if !refresh {
        if let Some(b) = cache().lock().unwrap().get(&key) {
            return Ok(b.clone());
        }
    }
    let b = make(z, area, start, &day).await?;
    cache().lock().unwrap().insert(key, b.clone());
    Ok(b)
}

async fn make(z: &Zetlyn, area: &str, start: i64, day: &str) -> Result<Briefing, kernable::BoxError> {
    let o = domain::overview(z).await?;
    let by_area = calendar::by_area(z).await;
    let ids: Vec<String> = by_area.iter().filter(|(a, _)| area.is_empty() || a.as_str() == area).flat_map(|(_, v)| v.clone()).collect();
    let (today, tomorrow, note) = if !crate::access::allowed(crate::access::CALENDAR) {
        (vec![], None, crate::access::off_note("calendars"))
    } else if ids.is_empty() {
        (vec![], None, if by_area.is_empty() { "No calendar linked yet (Settings → Connections → Calendar).".to_string() } else { String::new() })
    } else {
        calendar::fresh(z, &ids).await;
        let ids2 = ids.clone();
        match tokio::task::spawn_blocking(move || (calendar::events(&ids2, start, start + 86_400), calendar::events(&ids2, start + 86_400, start + 2 * 86_400))).await? {
            (Ok(t), Ok(tm)) => {
                let used: Vec<calendar::Event> = t.iter().chain(tm.iter().filter(|e| !e.all_day && !e.reminder).take(1)).cloned().collect();
                calendar::record_use(z, &ids, &used, "used today's appointments (and tomorrow's first) for the briefing", "briefing", true).await;
                (t, tm.into_iter().find(|e| !e.all_day && !e.reminder), String::new())
            }
            (Err(e), _) | (_, Err(e)) => (vec![], None, e),
        }
    };
    let mut counts: HashMap<String, usize> = HashMap::new();
    for n in needs::gather(z).await? {
        if area.is_empty() || n.area.is_empty() || n.area == area {
            *counts.entry(n.kind.to_string()).or_default() += 1;
        }
    }
    let goals: Vec<Value> = o["spaces"]
        .as_object()
        .into_iter()
        .flatten()
        .filter(|(id, s)| s["kind"] == "goal" && (area.is_empty() || id.as_str() == area))
        .map(|(_, s)| {
            let until = s["until"].as_str().unwrap_or("");
            let left = days_until(until, day);
            json!({ "name": s["name"], "goal": s["goal"], "until": until, "days_left": left })
        })
        .collect();
    let (reminders, today): (Vec<Event>, Vec<Event>) = today.into_iter().partition(|e| e.reminder);
    let clashes: Vec<String> = calendar::clashes(&today).into_iter().map(|(i, j)| format!("{} {} overlaps {} {}", clock(today[i].start), today[i].title.trim(), clock(today[j].start), today[j].title.trim())).collect();
    // Sunday: the coming week too.
    let week = if crate::situation::weekday() == 6 { week_ahead(z).await } else { vec![] };
    let summary = summarize(z, &o, &today, &reminders, tomorrow.as_ref(), &counts, &goals, day, &clashes, &week).await;
    Ok(Briefing { day: day.into(), area: area.into(), summary, today, reminders, tomorrow, needs: counts, goals, clashes, week, calendar_note: note, made_at: calendar::unix_now() })
}

/// What the coming seven days bring: appointments and your world's dates, in order (USE-CASES X09).
pub async fn week_ahead(z: &Zetlyn) -> Vec<Value> {
    let mut items: Vec<Value> = crate::situation::ahead(z).await.unwrap_or_default().into_iter().filter(|a| a.when == "week").map(|a| json!({ "at": a.at, "title": a.title, "kind": a.kind, "note": a.note, "clash": a.clash })).collect();
    items.sort_by_key(|v| v["at"].as_i64().unwrap_or(0));
    items
}

fn days_until(until: &str, today: &str) -> Option<i64> {
    let d = |s: &str| -> Option<i64> {
        let p: Vec<i64> = s.split('-').filter_map(|x| x.parse().ok()).collect();
        if p.len() != 3 {
            return None;
        }
        // Days from civil date (Howard Hinnant's algorithm).
        let (y, m, dd) = (if p[1] <= 2 { p[0] - 1 } else { p[0] }, p[1], p[2]);
        let era = y.div_euclid(400);
        let yoe = y - era * 400;
        let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + dd - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        Some(era * 146_097 + doe)
    };
    Some(d(until)? - d(today)?)
}

pub fn clock(t: i64) -> String {
    let local = t + utc_offset();
    format!("{:02}:{:02}", local.rem_euclid(86_400) / 3600, local.rem_euclid(3600) / 60)
}

/// Two or three sentences from the model on what matters today. Facts only from the list.
#[allow(clippy::too_many_arguments)]
async fn summarize(z: &Zetlyn, o: &Value, today: &[Event], reminders: &[Event], tomorrow: Option<&Event>, counts: &HashMap<String, usize>, goals: &[Value], day: &str, clashes: &[String], week: &[Value]) -> String {
    let Some(m) = o["spaces"]["default"]["model"]["model"].as_str() else { return String::new() };
    let mut facts = format!("Today is {day}.\n");
    if today.is_empty() {
        facts.push_str("No appointments today.\n");
    }
    for e in today {
        facts.push_str(&format!("- appointment: {} {}{}\n", if e.all_day { "all day".into() } else { format!("{}–{}", clock(e.start), clock(e.end)) }, e.title, if e.location.is_empty() { String::new() } else { format!(" ({})", e.location) }));
    }
    if !reminders.is_empty() {
        facts.push_str(&format!("- reminders for today (to-dos, not appointments): {}\n", reminders.iter().map(|e| e.title.as_str()).collect::<Vec<_>>().join(", ")));
    }
    if let Some(e) = tomorrow {
        facts.push_str(&format!("- first appointment tomorrow: {} {}\n", clock(e.start), e.title));
    }
    for c in clashes {
        facts.push_str(&format!("- two appointments clash: {c}\n"));
    }
    if !week.is_empty() {
        facts.push_str("- the coming week (mention its most important points in one sentence):\n");
        for w in week.iter().take(12) {
            facts.push_str(&format!("  - {} {}\n", w["title"].as_str().unwrap_or(""), w["note"].as_str().unwrap_or("")));
        }
    }
    for (k, label) in [("problem", "problems"), ("answer", "things wait for the owner's answer"), ("proposal", "changes Zetlyn proposed"), ("approve", "approvals"), ("learned", "things Zetlyn learned about the owner to confirm"), ("results", "tasks have new results")] {
        if let Some(n) = counts.get(k) {
            facts.push_str(&format!("- {n} {label}\n"));
        }
    }
    for g in goals {
        facts.push_str(&format!("- goal \"{}\" ({}): {} days left\n", g["name"].as_str().unwrap_or(""), g["goal"].as_str().unwrap_or(""), g["days_left"]));
    }
    // The owner's language: from what Zetlyn learned about them, else German.
    let sample: String = crate::you::list(z, None).await.unwrap_or_default().iter().take(5).map(|s| s.text.clone()).collect::<Vec<_>>().join(" ");
    let language = whatlang::detect(&sample).filter(|i| i.is_reliable()).map(|i| i.lang().eng_name()).unwrap_or("German");
    let system = format!(
        "You are Zetlyn, a personal assistant. Write the owner's morning briefing: two or three short sentences, \
in {language}, addressed to them (du/you), on what matters today and what to do first. Use only the facts given; \
never invent appointments, times or numbers. No greeting line, no list."
    );
    let schema = json!({ "type": "object", "properties": { "text": { "type": "string" } }, "required": ["text"] });
    match model::ask_json_call(m, &system, &facts, schema).await.0 {
        Ok(v) => v["text"].as_str().unwrap_or("").trim().to_string(),
        Err(_) => String::new(),
    }
}

/// The next days' appointments of an area, for the model before it answers (calendar titles stay
/// on this computer; the conversation that holds them is sealed).
pub async fn upcoming_for_context(z: &Zetlyn, area: &str, days: i64) -> String {
    let ids = calendar::by_area(z).await.remove(area).unwrap_or_default();
    if ids.is_empty() || !crate::access::allowed(crate::access::CALENDAR) {
        return String::new();
    }
    let (start, _) = today();
    calendar::fresh(z, &ids).await;
    let Ok(Ok(all)) = tokio::task::spawn_blocking(move || calendar::events(&ids, start, start + days * 86_400)).await else { return String::new() };
    let asked = calendar::by_area(z).await.remove(area).unwrap_or_default();
    calendar::record_use(z, &asked, &all, &format!("used the next {days} days' appointments for an answer"), &format!("answer in {area}"), true).await;
    // Appointments of the coming days in time order; reminders only today's (there are many,
    // and they would crowd out the appointments).
    let mut list: Vec<Event> = all.into_iter().filter(|e| !e.reminder || e.start < start + 86_400).collect();
    list.sort_by_key(|e| (e.reminder, e.start, !e.all_day));
    list.sort_by_key(|e| e.start);
    if list.is_empty() {
        return String::new();
    }
    let now = calendar::unix_now();
    let mut out = format!(
        "APPOINTMENTS in the next {days} days (from the owner's calendar; reminders marked). It is now {} on {}: morning is before 12:00, afternoon 12:00–18:00, evening after 18:00; what ended before now is over:\n",
        clock(now),
        crate::conversations::day(now + utc_offset())
    );
    let names = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];
    for e in list.iter().take(80) {
        let d = crate::conversations::day(e.start + utc_offset());
        // Said plainly: the model mixes up bare dates.
        let n = (e.start - start).div_euclid(86_400);
        let rel = match n {
            0 => "TODAY".to_string(),
            1 => "TOMORROW".to_string(),
            _ => names[((start / 86_400 + n + 3).rem_euclid(7)) as usize].to_string(),
        };
        let when = if e.all_day { format!("{rel} {d} all day") } else { format!("{rel} {d} {}–{}", clock(e.start), clock(e.end)) };
        out.push_str(&format!("- {when} {}{}{}\n", e.title, if e.location.is_empty() { String::new() } else { format!(" ({})", e.location) }, if e.reminder { " [reminder]" } else { "" }));
    }
    out
}

/// When the briefing is made each morning, and whether a notification tells you.

/// Whether a notification tells you when something cannot wait (Settings → Notifications; kept in
/// the space's briefing settings, whose time is no longer used since the briefing is a mandate).
pub fn urgent_notify(o: &Value) -> bool {
    o["spaces"]["default"]["briefing"]["notify"].as_bool().unwrap_or(false)
}

/// The time of the briefing you handed over ("07:30"), if there is one that runs: a mandate whose
/// flow starts daily with the briefing step. Without one, no briefing is made on its own.
pub fn mandate_time(o: &Value) -> Option<String> {
    o["mandates"].as_object()?.values().filter(|m| m["paused"] != json!(true)).find_map(|m| {
        let seg = m["flow"]["segments"].as_array()?.first()?;
        let has = seg["blocks"].as_array()?.iter().any(|b| b["type"] == "briefing");
        has.then(|| seg["at"].as_str().unwrap_or("").to_string())
    })
}

/// A macOS notification (Notification Center), via osascript.
pub async fn notify(title: &str, text: &str) {
    // Test instances (use cases, walkthroughs) never put anything on the screen of the person
    // whose Mac runs them (2026-12-25: made-up briefings appeared in Notification Center).
    if std::env::var_os("ZETLYN_NO_NOTIFY").is_some() {
        return;
    }
    #[cfg(windows)]
    {
        let (title, text) = (title.to_string(), text.to_string());
        let _ = tokio::task::spawn_blocking(move || crate::win::notify(&title, &text)).await;
        return;
    }
    // Linux: the desktop's notifications (notify-send), where there is one.
    if cfg!(target_os = "linux") {
        let _ = tokio::process::Command::new("notify-send").args(["--app-name=Zetlyn", title, text]).status().await;
        return;
    }
    let esc = |s: &str| s.replace('\\', "\\\\").replace('"', "\\\"");
    let script = format!("display notification \"{}\" with title \"{}\"", esc(text), esc(title));
    let _ = tokio::process::Command::new("osascript").args(["-e", &script]).status().await;
}

/// Each minute: once the set time has come today, makes the briefing (and notifies, if wished).
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn days_are_counted_between_dates() {
        assert_eq!(days_until("2027-03-31", "2026-12-16"), Some(105));
        assert_eq!(days_until("2026-12-16", "2026-12-16"), Some(0));
        assert_eq!(days_until("", "2026-12-16"), None);
    }
}

#[cfg(test)]
mod mandate_tests {
    use serde_json::json;

    #[test]
    fn the_briefing_runs_only_as_a_mandate_you_handed_over() {
        let flow = |at: &str| json!({ "segments": [{ "id": "morning", "input": "tick", "blocks": [{ "id": "brief", "type": "briefing", "settings": {} }], "at": at }] });
        assert_eq!(super::mandate_time(&json!({ "mandates": {} })), None, "nothing handed over: no briefing");
        assert_eq!(super::mandate_time(&json!({ "mandates": { "m": { "flow": flow("07:30"), "paused": false } } })).as_deref(), Some("07:30"));
        assert_eq!(super::mandate_time(&json!({ "mandates": { "m": { "flow": flow("07:30"), "paused": true } } })), None, "a paused one does not run");
        assert_eq!(super::mandate_time(&json!({ "mandates": { "m": { "flow": { "segments": [{ "id": "x", "input": "mail", "blocks": [{ "id": "k", "type": "keep" }] }] } } } })), None);
    }
}
