//! Getting started: the trust ladder (decided 2026-12-17, PRODUCT.md "Onboarding").
//!
//! - Seven rungs, each optional and useful on its own: what Zetlyn promises, your week in your
//!   words, the calendar, mail envelopes, mail texts by kind, the first mandates, pause everything.
//!   Which rung you took or skipped is an event (`OnboardingStepDone`); the first one starts
//!   week 1.
//! - Before any access is given, Zetlyn shows what it would see: counts and three examples, read
//!   on this computer and kept nowhere (the look itself is recorded under Connections, like every read).
//! - After 7 days Today shows a look back once (`LookBackDismissed` puts it away). During week 1
//!   Today keeps "Pause everything" in sight.
//! - Pause everything is the access switch `everything` (`access::EVERYTHING`): every access is
//!   off and no mandate runs until you resume.

use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    sync::{Arc, Mutex},
};

use kernable::{Domain, NewEvent, Query, Rejected, Submit};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{
    access, briefing, calendar,
    connections::{self, AccountLink, CalendarLink, ConnectionSet, EVERY_SPACE, MACOS_CALENDAR, MACOS_MAIL, SenderRuleSet},
    domain::{self, TOOLS, Zetlyn},
    intake, mail,
};

/// The rungs, in order: id and name.
pub const STEPS: [(&str, &str); 8] = [
    ("demo", "See it at work (a demo)"),
    ("promises", "What Zetlyn promises"),
    ("week", "Tell me about your week"),
    ("calendar", "Your calendar"),
    ("envelopes", "Mail: only the envelopes"),
    ("texts", "Mail: texts by kind"),
    ("mandates", "First mandates"),
    ("pause", "Pause everything"),
];

/// The area new access goes to.
const AREA: &str = "default";
const DAY: i64 = 86_400;
const WEEK: i64 = 7 * DAY;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct OnboardingStepDone {
    pub step: String,
    /// `done` or `skipped`.
    pub outcome: String,
    pub at: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LookBackDismissed {
    pub at: i64,
}

#[derive(Clone, Default, Serialize)]
struct View {
    steps: BTreeMap<String, String>,
    started_at: Option<i64>,
    dismissed: bool,
}

pub fn register(d: &Domain) {
    let a = d.aggregate("onboarding", Value::Null);
    a.apply("OnboardingStepDone", |_s, _e: OnboardingStepDone, _evt, _ctx| {});
    a.apply("LookBackDismissed", |_s, _e: LookBackDismissed, _evt, _ctx| {});
    a.command("MarkStep", |_s, e: OnboardingStepDone, _cmd, _ctx| {
        if !STEPS.iter().any(|(s, _)| *s == e.step) {
            return Err(Rejected::new("no such step"));
        }
        if !matches!(e.outcome.as_str(), "done" | "skipped") {
            return Err(Rejected::new("a step is done or skipped"));
        }
        Ok(vec![NewEvent::new("OnboardingStepDone", e)])
    });
    a.command("DismissLookBack", |_s, e: LookBackDismissed, _cmd, _ctx| Ok(vec![NewEvent::new("LookBackDismissed", e)]));

    let view: Arc<Mutex<View>> = Arc::default();
    let rm = d.read_model("onboarding");
    let v = Arc::clone(&view);
    rm.on("OnboardingStepDone", move |e: OnboardingStepDone, _evt, _ctx| {
        let mut g = v.lock().unwrap();
        g.started_at = Some(g.started_at.map_or(e.at, |s| s.min(e.at)));
        // Done stays done; a later skip does not undo it.
        if g.steps.get(&e.step).map(String::as_str) != Some("done") {
            g.steps.insert(e.step, e.outcome);
        }
        async { Ok(()) }
    });
    let v = Arc::clone(&view);
    rm.on("LookBackDismissed", move |_e: LookBackDismissed, _evt, _ctx| {
        v.lock().unwrap().dismissed = true;
        async { Ok(()) }
    });
    let v = Arc::clone(&view);
    rm.query("Onboarding", move |_q: Value, _qry, _ctx| {
        let g = serde_json::to_value(&*v.lock().unwrap());
        async move { Ok(g?) }
    });
}

fn now() -> i64 {
    calendar::unix_now()
}

async fn view(z: &Zetlyn) -> Result<Value, kernable::BoxError> {
    Ok(crate::domain::ask(&z.kernable, Query::new(TOOLS, "Onboarding")).await?)
}

/// Where you are: rungs taken or skipped, week 1, the look back, the pause.
pub async fn state(z: &Zetlyn) -> Result<Value, kernable::BoxError> {
    let v = view(z).await?;
    let started = v["started_at"].as_i64();
    let t = now();
    let o = domain::overview(z).await?;
    let mandates = o["mandates"].as_object().map_or(0, |m| m.len());
    // What "Pause everything" would stop (founder, 2026-12-22: the switch shows only then, with the
    // count): mandates with steps that are not paused, and connections that are on.
    let running_mandates = o["mandates"].as_object().map_or(0, |m| m.values().filter(|x| !x["flow"].is_null() && x["paused"] != json!(true)).count());
    let running_connections = intake::connections(z).await.map(|l| serde_json::to_value(l).unwrap_or_default()).ok().and_then(|v| v.as_array().map(|a| a.iter().filter(|c| c["on"] == json!(true)).count())).unwrap_or(0);
    let steps: Vec<Value> = STEPS.iter().map(|(id, name)| json!({ "id": id, "name": name, "outcome": v["steps"][id] })).collect();
    Ok(json!({
        "steps": steps,
        "started_at": started,
        "week_one": started.is_some_and(|s| t < s + WEEK),
        "look_back_due": started.is_some_and(|s| t >= s + WEEK) && v["dismissed"].as_bool() != Some(true),
        "paused": access::paused(),
        "running": { "mandates": running_mandates, "connections": running_connections },
        "mandates": mandates,
        "calendar_linked": calendar::linked(z).await,
        "mail_connected": intake::mail_on(z).await,
        "text_kinds": mail::text_kinds_now(),
        "kinds": mail::TEXT_KINDS.iter().map(|(k, l)| json!({ "id": k, "label": l })).collect::<Vec<_>>(),
    }))
}

pub async fn mark(z: &Zetlyn, step: &str, outcome: &str) -> Result<(), kernable::BoxError> {
    let e = OnboardingStepDone { step: step.into(), outcome: outcome.into(), at: now() };
    committed(z.submit(Submit::new(TOOLS, "onboarding", "you", "MarkStep").data(&e)).await?)
}

pub async fn dismiss_look_back(z: &Zetlyn) -> Result<(), kernable::BoxError> {
    committed(z.submit(Submit::new(TOOLS, "onboarding", "you", "DismissLookBack").data(&LookBackDismissed { at: now() })).await?)
}

fn committed(o: kernable::Outcome) -> Result<(), kernable::BoxError> {
    match o {
        kernable::Outcome::Committed(_) => Ok(()),
        kernable::Outcome::Rejected(r) => Err(r.message.into()),
    }
}

/// Pauses everything (every access off, no mandate runs) or resumes it.
pub async fn pause(z: &Zetlyn, paused: bool) -> Result<(), kernable::BoxError> {
    access::switch(z, access::EVERYTHING, !paused).await
}

/// `Mon 09:30` in local time.
fn when(t: i64, with_clock: bool) -> String {
    const DAYS: [&str; 7] = ["Thu", "Fri", "Sat", "Sun", "Mon", "Tue", "Wed"];
    let day = DAYS[(t + briefing::utc_offset()).div_euclid(DAY).rem_euclid(7) as usize];
    if with_clock { format!("{day} {}", briefing::clock(t)) } else { day.to_string() }
}

/// What Zetlyn would see in the calendar, the next 14 days: counts and three examples.
pub async fn calendar_look(z: &Zetlyn) -> Result<Value, kernable::BoxError> {
    if !access::allowed(access::CALENDAR) {
        return Ok(json!({ "ok": false, "problem": access::off_note("the Calendar app") }));
    }
    let t = now();
    let read = tokio::task::spawn_blocking(move || -> Result<_, String> {
        let cals = calendar::calendars()?;
        let ids: Vec<String> = cals.iter().map(|c| c.id.clone()).collect();
        Ok((cals.len(), calendar::events(&ids, t, t + 14 * DAY)?))
    })
    .await?;
    let (all, events) = match read {
        Ok(r) => r,
        Err(e) => return Ok(json!({ "ok": false, "problem": e })),
    };
    let appointments: Vec<&calendar::Event> = events.iter().filter(|e| !e.reminder).collect();
    let used: BTreeSet<&str> = appointments.iter().map(|e| e.calendar_title.as_str()).collect();
    let examples: Vec<String> = appointments.iter().filter(|e| !e.all_day).take(3).map(|e| format!("{} · {}", when(e.start, true), e.title)).collect();
    access::record(z, access::CALENDAR, "showed you what it would see (next 14 days)", examples.clone(), "getting started").await;
    Ok(json!({
        "ok": true,
        "appointments": appointments.len(),
        "reminders": events.len() - appointments.len(),
        "calendars": used,
        "calendars_all": all,
        "examples": examples,
        "linked": calendar::linked(z).await,
    }))
}

/// Allows reading the calendars, for your area: a first Calendar connection with every calendar
/// (change which ones in Settings → Connections). One there already stays as you set it.
pub async fn calendar_allow(z: &Zetlyn) -> Result<(), kernable::BoxError> {
    if intake::of_kind(z, "calendar").await?.is_empty() {
        let cals = tokio::task::spawn_blocking(calendar::calendars).await?.map_err(kernable::BoxError::from)?;
        let c = ConnectionSet {
            kind: "calendar".into(),
            type_: MACOS_CALENDAR.into(),
            server: None,
            name: "Calendar".into(),
            area: AREA.into(),
            on: true,
            every_minutes: 0,
            look_back_months: 0,
            mailboxes: String::new(),
            accounts: vec![],
            calendars: cals.into_iter().map(|c| CalendarLink { id: c.id, title: c.title }).collect(),
            connected_at: 0,
        };
        intake::set(z, None, c).await?;
    }
    access::switch(z, access::CALENDAR, true).await?;
    mark(z, "calendar", "done").await
}

async fn never_list(z: &Zetlyn) -> Vec<String> {
    crate::domain::ask(&z.kernable, Query::new(TOOLS, "NeverSenders")).await.ok().and_then(|v| serde_json::from_value(v).ok()).unwrap_or_default()
}

/// What Zetlyn would see of one account's mail: only envelopes (sender, subject, date), counted.
pub async fn mail_look(z: &Zetlyn, account: Option<String>, days: i64) -> Result<Value, kernable::BoxError> {
    if !access::allowed(access::MAIL) {
        return Ok(json!({ "ok": false, "problems": [{ "code": "off", "message": access::off_note("the Mail app") }] }));
    }
    let check = intake::check(z).await?;
    if !check.ok {
        return Ok(json!({ "ok": false, "problems": check.problems, "started_by": check.started_by }));
    }
    let accounts: Vec<Value> = check.accounts.iter().map(|a| json!({ "id": a.id, "name": a.name, "addresses": a.addresses })).collect();
    let Some(acc) = account.filter(|a| check.accounts.iter().any(|x| &x.id == a)).or_else(|| check.accounts.first().map(|a| a.id.clone())) else {
        return Ok(json!({ "ok": true, "accounts": accounts, "account": null }));
    };
    let own: HashSet<String> = check.accounts.iter().flat_map(|a| a.addresses.iter().map(|e| e.to_lowercase())).collect();
    let days = days.clamp(1, 92);
    let since = now() - days * DAY;
    let acc2 = acc.clone();
    let env = tokio::task::spawn_blocking(move || mail::envelopes(since, &acc2, &own)).await?.map_err(|p| p.message)?;
    let mut kinds: HashMap<&str, usize> = HashMap::new();
    let mut senders: HashMap<String, (String, usize)> = HashMap::new();
    for e in &env {
        *kinds.entry(e.kind).or_default() += 1;
        let s = senders.entry(e.sender.to_lowercase()).or_insert_with(|| (e.sender_name.clone(), 0));
        s.1 += 1;
    }
    let mut top: Vec<(String, (String, usize))> = senders.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
    top.sort_by(|a, b| b.1.1.cmp(&a.1.1).then(a.0.cmp(&b.0)));
    let examples: Vec<String> = env
        .iter()
        .take(3)
        .map(|e| format!("{} · {} · {}", if e.sender_name.is_empty() { &e.sender } else { &e.sender_name }, e.subject, when(e.received, false)))
        .collect();
    access::record(z, access::MAIL, "showed you the envelopes it would see", examples.clone(), "getting started").await;
    let connected = intake::of_kind(z, "mail").await?.iter().any(|c| c.set.on && c.set.accounts.iter().any(|a| a.id == acc));
    Ok(json!({
        "ok": true,
        "accounts": accounts,
        "account": acc,
        "days": days,
        "mails": env.len(),
        "senders": senders.len(),
        "invoice": kinds.get("invoice").copied().unwrap_or(0),
        "person": kinds.get("person").copied().unwrap_or(0),
        "automated": kinds.get("automated").copied().unwrap_or(0),
        "examples": examples,
        "top": top.into_iter().take(12).map(|(a, (n, c))| json!({ "address": a, "name": n, "count": c })).collect::<Vec<_>>(),
        "never": never_list(z).await,
        "connected": connected,
    }))
}

/// Allows the envelopes of one account, for your area. `look_back_months`: 0, 3 or 12 (only for
/// a first connection; later the connection keeps its own).
pub async fn mail_allow(z: &Zetlyn, account: &str, look_back_months: u32) -> Result<(), kernable::BoxError> {
    let check = intake::check(z).await?;
    if !check.ok {
        return Err(check.problems.first().map(|p| p.message.clone()).unwrap_or_else(|| "Mail cannot be read".into()).into());
    }
    let Some(a) = check.accounts.into_iter().find(|a| a.id == account) else { return Err("no such account in Mail".into()) };
    let link = AccountLink { id: a.id, name: a.name, addresses: a.addresses };
    // Into the first Mail app connection of your area; none yet: a new one.
    let mine = intake::of_kind(z, "mail").await?.into_iter().find(|c| c.set.type_ == MACOS_MAIL && c.set.area == AREA);
    match mine {
        Some(mut c) => {
            if !c.set.accounts.iter().any(|x| x.id == link.id) {
                c.set.accounts.push(link);
            }
            c.set.on = true;
            intake::set(z, Some(&c.id), c.set).await?;
        }
        None => {
            let c = ConnectionSet {
                kind: "mail".into(),
                type_: MACOS_MAIL.into(),
                server: None,
                name: "Mail".into(),
                area: AREA.into(),
                on: true,
                every_minutes: 5,
                look_back_months: if [0, 3, 12].contains(&look_back_months) { look_back_months } else { 3 },
                mailboxes: "all".into(),
                accounts: vec![link],
                calendars: vec![],
                connected_at: 0,
            };
            intake::set(z, None, c).await?;
        }
    }
    access::switch(z, access::MAIL, true).await?;
    mark(z, "envelopes", "done").await
}

/// Never look at a sender (an address, or `@domain`), or look again.
pub async fn never(z: &Zetlyn, address: &str, on: bool) -> Result<(), kernable::BoxError> {
    let a = address.trim().to_lowercase();
    if !a.contains('@') || a.len() > 200 || a.chars().any(char::is_whitespace) {
        return Err("an address, or @domain".into());
    }
    let rule = SenderRuleSet { space: EVERY_SPACE.into(), address: a.clone(), rule: if on { "never" } else { "look" }.into(), from_mail: String::new() };
    committed(z.submit(Submit::new(TOOLS, "sender", &connections::sender_id(EVERY_SPACE, &a), "SetRule").data(&rule)).await?)
}

/// Which kinds of mail Zetlyn may read the text of.
pub async fn set_kinds(z: &Zetlyn, kinds: Vec<String>) -> Result<(), kernable::BoxError> {
    let e = connections::MailKindsSet { kinds, at: now() };
    committed(z.submit(Submit::new(TOOLS, "mail_texts", "all", "SetMailKinds").data(&e)).await?)?;
    mark(z, "texts", "done").await
}

/// What the first mandates could be, counted from what Zetlyn may see (never guessed by the model):
/// invoices in the last 30 days, mail from people in the last 14, whether the calendar is read.
pub async fn proposals(z: &Zetlyn) -> Result<Value, kernable::BoxError> {
    let o = domain::overview(z).await?;
    let b = briefing::settings_from(&o);
    let calendar_linked = calendar::linked(z).await;
    let mut out = json!({ "briefing_time": b.time, "calendar_linked": calendar_linked, "mail_connected": false, "invoices_30": 0, "people_14": 0 });
    let conns: Vec<_> = intake::of_kind(z, "mail").await?.into_iter().filter(|c| c.set.on).collect();
    let mut accounts: Vec<String> = conns.iter().flat_map(|c| c.set.accounts.iter().map(|a| a.id.clone())).collect();
    accounts.sort();
    accounts.dedup();
    if accounts.is_empty() || !access::allowed(access::MAIL) {
        return Ok(out);
    }
    let own: HashSet<String> = conns.iter().flat_map(|c| c.set.accounts.iter().flat_map(|a| a.addresses.iter().map(|e| e.to_lowercase()))).collect();
    let since = now() - 30 * DAY;
    let recent = now() - 14 * DAY;
    let counted = tokio::task::spawn_blocking(move || -> Result<(usize, usize), mail::Problem> {
        let (mut inv, mut ppl) = (0, 0);
        for a in &accounts {
            for e in mail::envelopes(since, a, &own)? {
                match e.kind {
                    "invoice" => inv += 1,
                    "person" if e.received >= recent => ppl += 1,
                    _ => {}
                }
            }
        }
        Ok((inv, ppl))
    })
    .await?
    .map_err(|p| p.message)?;
    access::record(z, access::MAIL, "counted envelopes to propose first mandates", vec![], "getting started").await;
    out["mail_connected"] = json!(true);
    out["invoices_30"] = json!(counted.0);
    out["people_14"] = json!(counted.1);
    Ok(out)
}

/// The first week: what Zetlyn did, what it read, what it cost you.
pub async fn look_back(z: &Zetlyn) -> Result<Value, kernable::BoxError> {
    let v = view(z).await?;
    let since = v["started_at"].as_i64().unwrap_or(now() - WEEK);
    let o = domain::overview(z).await?;
    let mut runs: BTreeMap<String, usize> = BTreeMap::new();
    for i in crate::flows::items(z, json!({})).await?.into_iter().filter(|i| i.at >= since && i.parent.is_none()) {
        *runs.entry(o["mandates"][&i.mandate]["name"].as_str().unwrap_or(&i.mandate).to_string()).or_default() += 1;
    }
    let names: HashMap<&str, &str> = [(access::MAIL, "Mail"), (access::CALENDAR, "Calendar"), (access::WEB, "the web"), (access::CLAUDE, "Claude Code")].into();
    let mut read: Vec<Value> = vec![];
    for (tool, t) in access::views(z).await? {
        if tool == access::EVERYTHING {
            continue;
        }
        let recent: Vec<&access::ToolAccessed> = t.accesses.iter().filter(|a| a.at >= since).collect();
        if recent.is_empty() {
            continue;
        }
        let name = names.get(tool.as_str()).map(|n| n.to_string()).unwrap_or_else(|| tool.split_once(':').map_or(tool.clone(), |(_, n)| n.to_string()));
        read.push(json!({ "tool": tool, "name": name, "accesses": recent.len(), "things": recent.iter().map(|a| a.count).sum::<usize>() }));
    }
    let attention = crate::attention::summary(z, ((now() - since) / DAY).max(1)).await?;
    Ok(json!({
        "since": since,
        "runs": runs.into_iter().map(|(n, c)| json!({ "name": n, "count": c })).collect::<Vec<_>>(),
        "read": read,
        "attention": attention["total"],
    }))
}
