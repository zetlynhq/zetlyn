//! The morning briefing: what today holds and what needs you, at a glance.
//!
//! Code gathers the facts (today's appointments from the calendars linked to each area, what waits
//! for you, problems, new results, goals and their days left); the model writes two or three
//! sentences on what matters today, in your language. Made each morning at the time you set (and
//! whenever you ask), optionally with a macOS notification. Kept in memory only: it is made again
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

/// When today's briefing for all areas was made, if it was.
pub fn made_today() -> Option<i64> {
    let (_, day) = today();
    cache().lock().unwrap().get(&format!("{day}|")).map(|b| b.made_at)
}

/// This computer's offset from UTC in seconds, now.
pub fn utc_offset() -> i64 {
    let t = calendar::unix_now() as libc::time_t;
    // SAFETY: localtime_r writes into the given struct only.
    unsafe {
        let mut tm: libc::tm = std::mem::zeroed();
        libc::localtime_r(&t, &mut tm);
        tm.tm_gmtoff as i64
    }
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
        (vec![], None, crate::access::off_note("the Calendar app"))
    } else if ids.is_empty() {
        (vec![], None, if by_area.is_empty() { "No calendar linked yet (Settings → Connections → Calendar).".to_string() } else { String::new() })
    } else {
        let ids2 = ids.clone();
        match tokio::task::spawn_blocking(move || (calendar::events(&ids2, start, start + 86_400), calendar::events(&ids2, start + 86_400, start + 2 * 86_400))).await? {
            (Ok(t), Ok(tm)) => {
                let items = t.iter().map(|e| format!("{} · {}", clock(e.start), e.title)).chain(tm.iter().take(1).map(|e| format!("tomorrow {} · {}", clock(e.start), e.title))).collect();
                crate::access::record(z, crate::access::CALENDAR, "read today's appointments for the briefing", items, "briefing").await;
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
    let summary = summarize(z, &o, &today, &reminders, tomorrow.as_ref(), &counts, &goals, day).await;
    Ok(Briefing { day: day.into(), area: area.into(), summary, today, reminders, tomorrow, needs: counts, goals, calendar_note: note, made_at: calendar::unix_now() })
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
async fn summarize(z: &Zetlyn, o: &Value, today: &[Event], reminders: &[Event], tomorrow: Option<&Event>, counts: &HashMap<String, usize>, goals: &[Value], day: &str) -> String {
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
    let Ok(Ok(all)) = tokio::task::spawn_blocking(move || calendar::events(&ids, start, start + days * 86_400)).await else { return String::new() };
    crate::access::record(z, crate::access::CALENDAR, &format!("read the next {days} days' appointments before answering"), all.iter().map(|e| format!("{} · {}", crate::conversations::day(e.start + utc_offset()), e.title)).collect(), &format!("answer in {area}")).await;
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
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Settings {
    /// `HH:MM`, local; empty: off.
    pub time: String,
    pub notify: bool,
}

pub fn settings_from(o: &Value) -> Settings {
    let b = &o["spaces"]["default"]["briefing"];
    Settings { time: b["time"].as_str().unwrap_or("07:30").to_string(), notify: b["notify"].as_bool().unwrap_or(false) }
}

/// A macOS notification (Notification Center), via osascript.
pub async fn notify(title: &str, text: &str) {
    let esc = |s: &str| s.replace('\\', "\\\\").replace('"', "\\\"");
    let script = format!("display notification \"{}\" with title \"{}\"", esc(text), esc(title));
    let _ = tokio::process::Command::new("osascript").args(["-e", &script]).status().await;
}

/// Each minute: once the set time has come today, makes the briefing (and notifies, if wished).
pub fn start(z: Zetlyn) {
    tokio::spawn(async move {
        let mut done: Option<String> = None;
        loop {
            tokio::time::sleep(std::time::Duration::from_secs(60)).await;
            let Ok(o) = domain::overview(&z).await else { continue };
            let s = settings_from(&o);
            let (start, day) = today();
            if s.time.is_empty() || done.as_deref() == Some(day.as_str()) || crate::access::paused() {
                continue;
            }
            let (h, m) = s.time.split_once(':').map(|(h, m)| (h.parse::<i64>().unwrap_or(7), m.parse::<i64>().unwrap_or(30))).unwrap_or((7, 30));
            if calendar::unix_now() < start + h * 3600 + m * 60 {
                continue;
            }
            match get(&z, "", true).await {
                Ok(b) => {
                    done = Some(day);
                    if s.notify {
                        let waiting: usize = b.needs.values().sum();
                        let line = if b.summary.is_empty() { format!("{} appointment(s) and {} reminder(s) today, {waiting} thing(s) wait for you.", b.today.len(), b.reminders.len()) } else { b.summary.clone() };
                        notify("Zetlyn · your day", &line).await;
                        crate::attention::record(&z, "notification", "morning briefing", "", "", "mac").await;
                    }
                }
                Err(e) => eprintln!("briefing: {e}"),
            }
        }
    });
}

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
