//! Mail into flows: check the Mail app, and put new mail into the flows of the mandates that work
//! from mail. Each mail connection looks on its own cycle and reads only its own accounts; a
//! mandate's mail start names its connections (none named: those of the mandate's area). What
//! happens next is the flow's.

use std::{
    collections::{HashMap, HashSet},
    sync::{Mutex, OnceLock},
    time::Duration,
};

use kernable::{Outcome, Query, Submit};
use serde::Serialize;
use serde_json::json;

use crate::{
    connections::{self, ConnectionSet, ConnectionView, GMAIL, IMAP, MACOS_MAIL, OUTLOOK, SenderRuleSet},
    domain::{self, WORK, TOOLS, Zetlyn},
    flows::{self, Flow, ItemAnswered, ItemEntered},
    mail::{self, Problem},
};

/// How often Zetlyn wakes to see which mail connection is due.
const TICK: Duration = Duration::from_secs(60);

/// When each mail connection last looked (unix seconds), while Zetlyn runs.
fn last_looks() -> &'static Mutex<HashMap<String, i64>> {
    static L: OnceLock<Mutex<HashMap<String, i64>>> = OnceLock::new();
    L.get_or_init(Mutex::default)
}

/// What a check of the Mail connection found, for the connect screen.
#[derive(Serialize)]
pub struct Check {
    pub ok: bool,
    pub problems: Vec<Problem>,
    /// The program that started Zetlyn: it needs Full Disk Access.
    pub started_by: String,
    pub accounts: Vec<AccountCheck>,
}

#[derive(Serialize)]
pub struct AccountCheck {
    pub id: String,
    pub name: String,
    pub addresses: Vec<String>,
    pub preview: mail::Preview,
}

fn started_by() -> String {
    if crate::install::agent().is_some() {
        return "Zetlyn".into();
    }
    match std::env::var("TERM_PROGRAM").unwrap_or_default().as_str() {
        "Apple_Terminal" => "Terminal".into(),
        "iTerm.app" => "iTerm".into(),
        "vscode" => "Visual Studio Code".into(),
        "" => "the program that started Zetlyn".into(),
        other => other.into(),
    }
}

/// Checks both permissions and, if both are there, what Mail holds per account. Records the
/// result on the connection if there is one (only when it changed).
pub async fn check(z: &Zetlyn) -> Result<Check, kernable::BoxError> {
    let mut problems = vec![];
    if let Err(p) = tokio::task::spawn_blocking(mail::check_store).await? {
        problems.push(p);
    }
    let accounts = match mail::check_automation().await {
        Ok(a) => a,
        Err(p) => {
            problems.push(p);
            vec![]
        }
    };
    let mut out = Check { ok: problems.is_empty(), problems, started_by: started_by(), accounts: vec![] };
    if out.ok {
        let own = own_addresses(&accounts);
        let now = now();
        match tokio::task::spawn_blocking(move || mail::preview(now, &own)).await? {
            Ok(mut preview) => {
                out.accounts = accounts
                    .into_iter()
                    .map(|a| AccountCheck {
                        preview: preview.remove(&a.id).unwrap_or_default(),
                        id: a.id,
                        name: a.name,
                        addresses: a.email_addresses,
                    })
                    .collect();
            }
            Err(p) => {
                out.ok = false;
                out.problems.push(p);
            }
        }
    }
    for c in of_kind(z, "mail").await?.into_iter().filter(|c| c.set.type_ == MACOS_MAIL) {
        let cmd = Submit::new(TOOLS, "connection", &c.id, "RecordCheck")
            .data(json!({ "ok": out.ok, "problems": out.problems, "at": now() }));
        z.submit(cmd).await?;
    }
    Ok(out)
}

fn own_addresses(accounts: &[mail::Account]) -> HashSet<String> {
    accounts.iter().flat_map(|a| a.email_addresses.iter().map(|e| e.to_lowercase())).collect()
}

/// Every connection, mail and calendar.
pub async fn connections(z: &Zetlyn) -> Result<Vec<ConnectionView>, kernable::BoxError> {
    let v = crate::domain::ask(&z.kernable, Query::new(TOOLS, "Connections")).await?;
    Ok(serde_json::from_value(v)?)
}

/// The connections of one kind (`mail`, `calendar`).
pub async fn of_kind(z: &Zetlyn, kind: &str) -> Result<Vec<ConnectionView>, kernable::BoxError> {
    Ok(connections(z).await?.into_iter().filter(|c| c.set.kind == kind).collect())
}

/// Why a Google connection must sign in again, if it must: it holds no access any more, or Google
/// refuses the one it holds (withdrawn, expired, from an older Zetlyn app). `None`: not Google, or fine.
pub fn signed_out(c: &ConnectionView) -> Option<String> {
    if !matches!(c.set.type_.as_str(), connections::GMAIL | connections::GOOGLE_CALENDAR | connections::OUTLOOK | connections::OUTLOOK_CALENDAR) {
        return None;
    }
    if crate::oauth::account(&c.id).is_none() {
        return Some("Zetlyn holds no access to this Google account any more".into());
    }
    c.problems.iter().map(|p| p.message.clone()).find(|m| m.contains("sign in again") || m.contains("does not know Zetlyn's app"))
}

/// Whether any mail connection is on.
pub async fn mail_on(z: &Zetlyn) -> bool {
    of_kind(z, "mail").await.map(|l| l.iter().any(|c| c.set.on)).unwrap_or(false)
}

/// A new connection's id: its kind, its name (letters and digits) and, if it may write, `readwrite`
/// (2026-12-25, founder: the address says what it is: `calendar-artur-example-com`,
/// `mail-artur-example-com`, `calendar-artur-example-com-readwrite`); unique.
fn new_id(kind: &str, name: &str, writes: bool, taken: &HashSet<String>) -> String {
    let slug: String = name.to_lowercase().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
    let slug = slug.split('-').filter(|p| !p.is_empty()).collect::<Vec<_>>().join("-");
    let slug: String = if slug.is_empty() { "connection".to_string() } else { slug.chars().take(40).collect::<String>().trim_end_matches('-').to_string() };
    let base = format!("{kind}-{slug}{}", if writes { "-readwrite" } else { "" });
    let mut id = base.clone();
    let mut n = 2;
    while taken.contains(&id) {
        id = format!("{base}-{n}");
        n += 1;
    }
    id
}

/// Sets up a connection (`id` none: a new one) or changes it. Its id.
pub async fn set(z: &Zetlyn, id: Option<&str>, mut c: ConnectionSet) -> Result<String, kernable::BoxError> {
    let all = connections(z).await?;
    // An account sits in one connection only, so its mail belongs to one area.
    let login = |s: &connections::ServerLink| format!("{}@{}", s.user.trim().to_lowercase(), s.host.trim().to_lowercase());
    for o in all.iter().filter(|o| Some(o.id.as_str()) != id && o.set.kind == c.kind) {
        if let Some(a) = c.accounts.iter().find(|a| o.set.accounts.iter().any(|x| x.id == a.id)) {
            return Err(format!("{} is already read by the connection “{}”", a.name, o.set.name).into());
        }
        // A calendar, too, sits in one connection only (2026-12-23, founder): by calendar, not by account,
        // as a family calendar in a private account can belong to the Family area.
        if let Some(x) = c.calendars.iter().find(|x| o.set.calendars.iter().any(|y| y.id == x.id)) {
            return Err(format!("{} is already read by the connection “{}”", x.title, o.set.name).into());
        }
        if let (Some(a), Some(b)) = (&c.server, &o.set.server) {
            if login(a) == login(b) {
                return Err(format!("{} is already read by the connection “{}”", a.user.trim(), o.set.name).into());
            }
        }
    }
    let id = match id {
        Some(i) => {
            let old = all.iter().find(|x| x.id == i).ok_or("no such connection")?;
            c.connected_at = old.set.connected_at;
            i.to_string()
        }
        None => {
            c.connected_at = now();
            // Ids of removed connections stay taken.
            let mut taken: HashSet<String> = all.iter().map(|x| x.id.clone()).collect();
            // Names in the addresses of the API.
            taken.extend(["new".to_string(), MACOS_MAIL.to_string()]);
            loop {
                let id = new_id(&c.kind, &c.name, c.writes(), &taken);
                let probe = Submit::new(TOOLS, "connection", &id, "Set").data(&c);
                match z.submit(probe).await? {
                    kernable::Outcome::Committed(_) => {
                        last_looks().lock().unwrap().remove(&id);
                        return Ok(id);
                    }
                    kernable::Outcome::Rejected(r) if r.message.contains("removed") => {
                        taken.insert(id);
                    }
                    kernable::Outcome::Rejected(r) => return Err(r.message.into()),
                }
            }
        }
    };
    committed(z.submit(Submit::new(TOOLS, "connection", &id, "Set").data(&c)).await?)?;
    last_looks().lock().unwrap().remove(&id);
    Ok(id)
}

pub async fn remove(z: &Zetlyn, id: &str) -> Result<(), kernable::BoxError> {
    committed(z.submit(Submit::new(TOOLS, "connection", id, "Remove").data(json!({ "at": now() }))).await?)
}

/// Looks every minute which mail connection is due, as long as Zetlyn runs.
pub fn start(z: Zetlyn) {
    tokio::spawn(async move {
        loop {
            match scan(&z, None).await {
                Ok(n) if n > 0 => println!("mail: {n} new mail(s) entered into flows"),
                Ok(_) => {}
                Err(e) => eprintln!("mail: {e}"),
            }
            tokio::time::sleep(TICK).await;
        }
    });
}

/// The mail connections a mandate's mail start reads: the ones it names, else every one of its area.
pub fn reads(seg: &flows::Segment, area: &str, conns: &[ConnectionView]) -> Vec<String> {
    if seg.connections.is_empty() {
        conns.iter().filter(|c| c.set.area == area).map(|c| c.id.clone()).collect()
    } else {
        seg.connections.clone()
    }
}

/// Puts new mail into the flows of the mandates that work from mail. `only`: look now with these
/// mandates' connections (the button "Look now"); none: the connections that are due. The number
/// of items entered.
pub async fn scan(z: &Zetlyn, only: Option<&str>) -> Result<usize, kernable::BoxError> {
    let conns: Vec<ConnectionView> = of_kind(z, "mail").await?.into_iter().filter(|c| c.set.on).collect();
    if conns.is_empty() {
        return Ok(0);
    }
    let t = now();
    let next = conns.iter().map(|c| last_looks().lock().unwrap().get(&c.id).copied().unwrap_or(0) + i64::from(c.set.every_minutes) * 60).min().map(|n| n.max(t + 60));
    if !crate::access::allowed(crate::access::MAIL) {
        crate::access::looked(crate::access::MAIL, "not looked: access is off", next);
        for c in &conns {
            crate::activity::idle(&c.id, crate::access::MAIL, &crate::access::off_note("mail"), None);
        }
        return Ok(0);
    }
    // Per connection, the mandates that read it, each with its own start: all mail or only mail with
    // PDFs, only the inbox or not, since when, and how far back before that.
    let overview = domain::overview(z).await?;
    let mut users: HashMap<String, Vec<Reader>> = HashMap::new();
    for (id, m) in overview["mandates"].as_object().into_iter().flatten() {
        if m["paused"].as_bool() == Some(true) || only.is_some_and(|o| o != id) {
            continue;
        }
        let Ok(Some(flow)) = serde_json::from_value::<Option<Flow>>(m["flow"].clone()) else { continue };
        if !flows::missing(&flow).is_empty() {
            continue;
        }
        for (part, seg) in flows::starts(&flow).into_iter().filter(|(_, s)| s.input == "mail") {
            for c in reads(seg, m["space"].as_str().unwrap_or("default"), &conns) {
                users.entry(c).or_default().push(Reader { mandate: id.clone(), segment: seg.id.clone(), part, all_mail: seg.all_mail, inbox_only: seg.inbox_only, sent: seg.sent, set_up: seg.since, months: seg.look_back_months });
            }
        }
    }
    let mut due: Vec<&ConnectionView> = conns
        .iter()
        .filter(|c| users.contains_key(&c.id))
        .filter(|c| only.is_some() || t >= last_looks().lock().unwrap().get(&c.id).copied().unwrap_or(0) + i64::from(c.set.every_minutes) * 60)
        .collect();
    // A connection no task works from is not read at all.
    for c in conns.iter().filter(|c| !users.contains_key(&c.id)) {
        crate::activity::idle(&c.id, crate::access::MAIL, "not read: no task works from this connection", None);
    }
    if users.is_empty() {
        crate::access::looked(crate::access::MAIL, "not looked: no task works from mail", next);
        return Ok(0);
    }
    if due.is_empty() {
        return Ok(0);
    }
    // The Mail app is checked only when a connection reads from it; IMAP accounts need it not.
    let mut own: HashSet<String> = HashSet::new();
    if due.iter().any(|c| c.set.type_ == MACOS_MAIL) {
        let checked = check(z).await?;
        if checked.ok {
            own = checked.accounts.iter().flat_map(|a| a.addresses.iter().map(|e| e.to_lowercase())).collect();
        } else {
            let why = checked.problems.iter().map(|p| p.message.clone()).collect::<Vec<_>>().join("; ");
            for c in due.iter().filter(|c| c.set.type_ == MACOS_MAIL) {
                last_looks().lock().unwrap().insert(c.id.clone(), t);
                crate::activity::read(z, crate::access::MAIL, &c.id, Err(why.clone()), "", Some(t + i64::from(c.set.every_minutes) * 60)).await;
            }
            due.retain(|c| c.set.type_ != MACOS_MAIL);
        }
    }
    own.extend(conns.iter().filter_map(|c| c.set.server.as_ref()).map(|s| s.user.to_lowercase()));
    own.extend(conns.iter().filter(|c| c.set.type_ == GMAIL || c.set.type_ == OUTLOOK).filter_map(|c| crate::oauth::account(&c.id)).map(|a| a.to_lowercase()));
    if due.is_empty() {
        return Ok(0);
    }
    let entered = flows::items(z, json!({ "kind": "mail" })).await?;
    let mut n = 0;
    for c in due {
        last_looks().lock().unwrap().insert(c.id.clone(), t);
        let next_read = Some(t + i64::from(c.set.every_minutes) * 60);
        let mut found_here: HashSet<i64> = HashSet::new();
        let mut names: HashMap<String, String> = c.set.accounts.iter().map(|a| (a.id.clone(), a.name.clone())).collect();
        let accounts: HashSet<String> = names.keys().cloned().collect();
        // Read straight from the provider: an IMAP account or a Google account (Gmail).
        let imap = matches!(c.set.type_.as_str(), IMAP | GMAIL | OUTLOOK);
        if accounts.is_empty() && !imap {
            continue;
        }
        let mandates = &users[&c.id];
        // Since when each mandate takes mail: from its set-up (or, set up before that was kept, the
        // connection's), as far back as it says; all incoming mail at most 3 days back.
        let from_of = |r: &Reader| from_for(r, c.set.connected_at, t);
        // An IMAP account: read once for all its mandates, each message whole, kept in the data
        // store (the steps read its text and PDFs from there).
        let mut from_imap: Option<Vec<mail::MailInfo>> = None;
        // Gmail: where each mail opens in Gmail (its thread, in its account).
        let mut gmail_links: HashMap<i64, String> = HashMap::new();
        if imap {
            let ids: HashSet<&str> = mandates.iter().map(|r| r.mandate.as_str()).collect();
            let mut seen: HashMap<i64, usize> = HashMap::new();
            for i in entered.iter().filter(|i| ids.contains(i.mandate.as_str())) {
                if let Some(m) = i.data["message"].as_i64().filter(|m| *m < 0) {
                    *seen.entry(m).or_default() += 1;
                }
            }
            let known: HashSet<i64> = seen.into_iter().filter(|(_, k)| *k >= ids.len()).map(|(m, _)| m).collect();
            let all_wanted = mandates.iter().any(|r| r.all_mail);
            let from = mandates.iter().map(from_of).min().unwrap_or(t);
            let inbox_only = mandates.iter().all(|r| r.inbox_only);
            // Sent mail only when a mandate wants it (MILESTONE M1 1.1); the others never see it.
            let sent = mandates.iter().any(|r| r.sent);
            let read = if c.set.type_ == GMAIL {
                let mut readers: Vec<&str> = mandates.iter().map(|r| r.mandate.as_str()).collect();
                readers.sort();
                gmail_read(z, c, &readers.join(" "), from, inbox_only, sent, &known, &own).await.map(|(found, links)| {
                    gmail_links = links;
                    found
                })
            } else if c.set.type_ == OUTLOOK {
                outlook_read(z, c, from, inbox_only, sent, &known, &own).await.map(|(found, links)| {
                    gmail_links = links;
                    found
                })
            } else {
                crate::activity::requests(&c.id, 1);
                imap_read(z, c, from, inbox_only, sent, &known, &own, all_wanted).await
            };
            match read {
                Ok(f) => {
                    let who = if c.set.type_ == GMAIL || c.set.type_ == OUTLOOK { crate::oauth::account(&c.id) } else { c.set.server.as_ref().map(|s| s.user.clone()) };
                    names.insert(c.id.clone(), who.unwrap_or_default());
                    from_imap = Some(f);
                }
                Err(e) => {
                    crate::activity::read(z, crate::access::MAIL, &c.id, Err(e.clone()), "", next_read).await;
                    let p = Problem::new(match c.set.type_.as_str() { GMAIL => "gmail", OUTLOOK => "outlook", _ => "imap" }, e);
                    let _ = z.submit(Submit::new(TOOLS, "connection", &c.id, "RecordCheck").data(json!({ "ok": false, "problems": [p], "at": t }))).await;
                    continue;
                }
            }
            let _ = z.submit(Submit::new(TOOLS, "connection", &c.id, "RecordCheck").data(json!({ "ok": true, "problems": [], "at": t }))).await;
        }
        let mut found_mails: Vec<mail::MailInfo> = vec![];
        for r in mandates {
            // Mail already entered into this mandate is not looked at again.
            let known: HashSet<i64> = entered.iter().filter(|i| i.mandate == r.mandate).filter_map(|i| i.data["message"].as_i64()).collect();
            let (acc, own2, from) = (accounts.clone(), own.clone(), from_of(r));
            let mut found: Vec<mail::MailInfo> = match &from_imap {
                Some(f) => f.iter().filter(|m| m.received >= from && !known.contains(&m.message) && (r.all_mail || !m.pdf_names.is_empty())).cloned().collect(),
                None => {
                    let pdf_only = !r.all_mail;
                    tokio::task::spawn_blocking(move || mail::find_mails(from, &acc, &known, &own2, pdf_only)).await??
                }
            };
            if r.inbox_only {
                found.retain(|m| in_inbox(&m.mailbox) || (r.sent && m.mailbox == crate::imap::SENT));
            }
            if !r.sent {
                found.retain(|m| m.mailbox != crate::imap::SENT);
            }
            for m in found {
                found_here.insert(m.message);
                let e = ItemEntered {
                    mandate: r.mandate.clone(),
                    segment: r.segment.clone(),
                    part: r.part,
                    kind: "mail".into(),
                    data: json!({
                        "connection": c.id,
                        "space": c.set.area,
                        "account": names.get(&m.account_id).cloned().unwrap_or(m.account_id.clone()),
                        "mailbox": m.mailbox,
                        "message": m.message,
                        "sender": m.sender,
                        "sender_name": m.sender_name,
                        "subject": m.subject,
                        "received": m.received,
                        "pdfs": m.pdf_names,
                        "bulk": m.bulk,
                        "gmail_link": gmail_links.get(&m.message),
                        "direction": if m.mailbox == crate::imap::SENT { "sent" } else { "in" },
                    }),
                    parent: None,
                    at: m.received,
                    from: 0,
                    retry_of: None,
                    approved: vec![],
                };
                // One item per mandate and message: a mail two connections find counts once.
                if flows::enter(z, &format!("mail-{}-{}", r.mandate, m.message), &e).await? {
                    n += 1;
                    if !found_mails.iter().any(|x| x.message == m.message) {
                        found_mails.push(m);
                    }
                }
            }
        }
        if !found_mails.is_empty() {
            let items = found_mails.iter().map(|m| format!("{} · {} · {}", names.get(&m.account_id).cloned().unwrap_or_default(), m.sender, m.subject)).collect();
            crate::access::record_for(z, crate::access::MAIL, &c.id, &format!("{}: found new mail", c.set.name), None, items, "mail check").await;
        }
        if !imap {
            crate::activity::progress(&c.id, 1, 1, "read from the Mail app on this Mac".into());
        }
        let k = found_here.len();
        let note = if k == 0 { "nothing new".to_string() } else { format!("{k} new mail{}", if k == 1 { "" } else { "s" }) };
        crate::activity::read(z, crate::access::MAIL, &c.id, Ok(k > 0), &note, next_read).await;
    }
    crate::access::looked(crate::access::MAIL, &if n == 0 { "looked for new mail: nothing new".to_string() } else { format!("looked for new mail: {n} new") }, next);
    Ok(n)
}

/// A mandate that reads a mail connection, with its start.
#[derive(Clone, Debug)]
struct Reader {
    mandate: String,
    segment: String,
    /// The part its process starts at.
    part: usize,
    all_mail: bool,
    inbox_only: bool,
    /// Your sent mail too.
    sent: bool,
    /// When its mail start was set up (none: set up before that was kept).
    set_up: Option<i64>,
    months: u32,
}

/// Since when a mandate takes mail: from 3 days before its set-up (else the connection's), or as far
/// back as it says (mail with PDFs only); all incoming mail at most 3 days back, so no reply is
/// drafted to old mail.
fn from_for(r: &Reader, connected_at: i64, now: i64) -> i64 {
    let days = match r.months {
        0 => 0,
        3 => 91,
        _ => 365,
    };
    let base = r.set_up.unwrap_or(connected_at);
    // Every mail task also gets the last 3 days at first (often the mail it was set up for).
    if r.all_mail { (base - 3 * 86_400).max(now - 3 * 86_400) } else { base - days.max(3) * 86_400 }
}

/// New mail of an IMAP connection, each message kept whole in the data store under
/// `imapmail/<id>`. At most 200 a look; the rest come next time.
async fn imap_read(z: &Zetlyn, c: &ConnectionView, since: i64, inbox_only: bool, sent: bool, known: &HashSet<i64>, own: &HashSet<String>, _all: bool) -> Result<Vec<mail::MailInfo>, String> {
    let login = imap_login(c)?;
    let (id, known, own) = (c.id.clone(), known.clone(), own.clone());
    let turn = c.id.clone();
    let (found, counts) = crate::turns::request(&turn, || async move { tokio::task::spawn_blocking(move || crate::imap::find(&id, &login, since, inbox_only, sent, &known, &own, 200)).await.map_err(|e| e.to_string())? }).await?;
    synced(&c.id, counts, since);
    let mut out = vec![];
    for f in found {
        z.kernable.data().put(WORK, &format!("imapmail/{}", f.message), f.raw, "message/rfc822").await.map_err(|e| e.to_string())?;
        out.push(mail::MailInfo { message: f.message, account_id: c.id.clone(), mailbox: f.mailbox, sender: f.sender, sender_name: f.sender_name, subject: f.subject, received: f.received, pdf_names: f.pdf_names, bulk: f.bulk });
    }
    out.sort_by_key(|m| m.received);
    Ok(out)
}

/// New mail of a Gmail connection, each message kept whole in the data store under
/// `imapmail/<id>`, as an IMAP account's. At most 200 a look; the rest come next time.
async fn gmail_read(z: &Zetlyn, c: &ConnectionView, readers: &str, since: i64, inbox_only: bool, sent: bool, known: &HashSet<i64>, own: &HashSet<String>) -> Result<(Vec<mail::MailInfo>, HashMap<i64, String>), String> {
    let (found, counts) = crate::gmail::find(&c.id, Some(readers), since, inbox_only, sent, known, own, 200).await?;
    synced(&c.id, counts, since);
    let account = crate::oauth::account(&c.id).unwrap_or_default();
    let mut out = vec![];
    let mut links = HashMap::new();
    for (f, thread) in found {
        if !thread.is_empty() {
            links.insert(f.message, crate::gmail::web_link(&account, &thread));
        }
        z.kernable.data().put(WORK, &format!("imapmail/{}", f.message), f.raw, "message/rfc822").await.map_err(|e| e.to_string())?;
        // Its Gmail thread: a reply draft, if you ask for one, goes into it.
        z.kernable.data().put(WORK, &format!("gmailthread/{}", f.message), thread.into_bytes(), "text/plain").await.map_err(|e| e.to_string())?;
        out.push(mail::MailInfo { message: f.message, account_id: c.id.clone(), mailbox: f.mailbox, sender: f.sender, sender_name: f.sender_name, subject: f.subject, received: f.received, pdf_names: f.pdf_names, bulk: f.bulk });
    }
    out.sort_by_key(|m| m.received);
    Ok((out, links))
}

/// Outlook (MILESTONE M2 2.5): new mail from Microsoft Graph, kept in the data store as an IMAP
/// account's is; where each opens in Outlook on the web.
async fn outlook_read(z: &Zetlyn, c: &ConnectionView, since: i64, inbox_only: bool, sent: bool, known: &HashSet<i64>, own: &HashSet<String>) -> Result<(Vec<mail::MailInfo>, HashMap<i64, String>), String> {
    let (found, counts) = crate::outlook::find(&c.id, since, inbox_only, sent, known, own, 200).await?;
    synced(&c.id, counts, since);
    let mut out = vec![];
    let mut links = HashMap::new();
    for (f, link) in found {
        if !link.is_empty() {
            links.insert(f.message, link);
        }
        z.kernable.data().put(WORK, &format!("imapmail/{}", f.message), f.raw, "message/rfc822").await.map_err(|e| e.to_string())?;
        out.push(mail::MailInfo { message: f.message, account_id: c.id.clone(), mailbox: f.mailbox, sender: f.sender, sender_name: f.sender_name, subject: f.subject, received: f.received, pdf_names: f.pdf_names, bulk: f.bulk });
    }
    out.sort_by_key(|m| m.received);
    Ok((out, links))
}

/// "Synchronised" for a mail account: the mails of the look-back time, and how many it has.
fn synced(connection: &str, c: crate::imap::Counts, since: i64) {
    let done = c.total.saturating_sub(c.left);
    let day = crate::conversations::day(since + crate::briefing::utc_offset());
    let what = if c.left > 0 { format!("{done} of {} mails since {day}; the rest in the next looks", c.total) } else { format!("{} mail{} since {day}", c.total, if c.total == 1 { "" } else { "s" }) };
    crate::activity::progress(connection, done as u64, c.total.max(1) as u64, what);
    if c.total == 0 {
        crate::activity::progress(connection, 1, 1, format!("no mail since {day}"));
    }
}

/// How an IMAP connection logs in: its server and its sealed app password.
pub fn imap_login(c: &ConnectionView) -> Result<crate::imap::Login, String> {
    let s = c.set.server.as_ref().ok_or("this connection has no server")?;
    let password = crate::secrets::get(&c.id).ok_or("the app password is missing: give it again in Settings → Connections")?;
    let local = matches!(s.host.as_str(), "127.0.0.1" | "localhost" | "::1");
    Ok(crate::imap::Login { host: s.host.clone(), port: s.port, user: s.user.clone(), password, tls: !(local && s.port != 993) })
}

/// The inbox, or a folder inside it (Mail names it INBOX for most accounts).
fn in_inbox(mailbox: &str) -> bool {
    let m = mailbox.to_lowercase();
    m == "inbox" || m.starts_with("inbox/") || m == "posteingang"
}

/// Your answer on an item that waits for you: take it or not, and optionally the same for all
/// mail from its sender from now on (a rule, also applied to the other waiting mail).
pub async fn answer(z: &Zetlyn, id: &str, take: bool, always: bool) -> Result<(), kernable::BoxError> {
    let item = flows::items(z, json!({ "id": id })).await?.into_iter().next().ok_or("no such item")?;
    if item.status != "waiting" {
        return Err(format!("this item is {}", item.status).into());
    }
    flows::answer(z, id, &ItemAnswered { take, by: "you".into(), always }).await?;
    let sender = item.data["sender"].as_str().unwrap_or("").to_lowercase();
    if always && !sender.is_empty() {
        let space = item.data["space"].as_str().unwrap_or("default").to_string();
        let rule = SenderRuleSet { space: space.clone(), address: sender.clone(), rule: if take { "take" } else { "ignore" }.into(), from_mail: id.into() };
        let cmd = Submit::new(TOOLS, "sender", &connections::sender_id(&space, &sender), "SetRule").data(&rule);
        committed(z.submit(cmd).await?)?;
        for other in flows::items(z, json!({ "status": "waiting", "mandate": item.mandate })).await? {
            if other.id != id && other.data["sender"].as_str().unwrap_or("").to_lowercase() == sender {
                flows::answer(z, &other.id, &ItemAnswered { take, by: "rule".into(), always: false }).await?;
            }
        }
    }
    Ok(())
}

fn committed(o: Outcome) -> Result<(), kernable::BoxError> {
    match o {
        Outcome::Committed(_) => Ok(()),
        Outcome::Rejected(r) => Err(r.message.into()),
    }
}

/// Opens the page of System Settings where the permission is given.
pub async fn open_settings(pane: &str) -> Result<(), kernable::BoxError> {
    let anchor = match pane {
        "full-disk-access" => "Privacy_AllFiles",
        "automation" => "Privacy_Automation",
        _ => return Err("unknown settings page".into()),
    };
    let url = format!("x-apple.systempreferences:com.apple.settings.PrivacySecurity.extension?{anchor}");
    tokio::process::Command::new("open").arg(url).status().await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_id_comes_from_the_name_and_is_unique() {
        let taken: HashSet<String> = ["mail-company-mail".to_string()].into();
        assert_eq!(new_id("mail", "Private Invoices!", false, &taken), "mail-private-invoices");
        assert_eq!(new_id("mail", "Company mail", false, &taken), "mail-company-mail-2");
        assert_eq!(new_id("calendar", "—", false, &taken), "calendar-connection");
        // The same account as mail, as a calendar, and as a calendar that may write: never mixed up.
        let none = HashSet::new();
        assert_eq!(new_id("mail", "artur@example.com", false, &none), "mail-artur-example-com");
        assert_eq!(new_id("calendar", "artur@example.com", false, &none), "calendar-artur-example-com");
        assert_eq!(new_id("calendar", "artur@example.com", true, &none), "calendar-artur-example-com-readwrite");
    }

    #[test]
    fn only_the_inbox_is_the_inbox() {
        assert!(in_inbox("INBOX"));
        assert!(in_inbox("INBOX/Rechnungen"));
        assert!(!in_inbox("Archive"));
        assert!(!in_inbox("[Gmail]/All Mail"));
    }

    #[test]
    fn a_mandate_reads_the_connections_it_names_else_those_of_its_area() {
        let c = |id: &str, area: &str| ConnectionView {
            id: id.into(),
            set: ConnectionSet { kind: "mail".into(), type_: MACOS_MAIL.into(), server: None, name: id.into(), area: area.into(), on: true, every_minutes: 5, accounts: vec![], calendars: vec![], connected_at: 0, access: String::new() },
            ok: None,
            problems: vec![],
            checked_at: None,
        };
        let conns = vec![c("a", "default"), c("b", "default"), c("c", "work")];
        let mut seg = flows::Segment { name: None, days: None, id: "mail".into(), input: "mail".into(), blocks: vec![], every_minutes: None, all_mail: false, at: None, weekdays_only: false, folder: None, existing: false, since: None, connections: vec![], look_back_months: 0, inbox_only: false, sent: false };
        assert_eq!(reads(&seg, "default", &conns), vec!["a", "b"]);
        seg.connections = vec!["c".into()];
        assert_eq!(reads(&seg, "default", &conns), vec!["c"]);
    }

    #[test]
    fn each_mandate_takes_mail_from_its_own_start_as_far_back_as_it_says() {
        let now = 1_800_000_000;
        let r = |all_mail, months, set_up| Reader { mandate: "m".into(), segment: "mail".into(), part: 0, all_mail, inbox_only: false, sent: false, set_up, months };
        let set_up = now - 10 * 86_400;
        assert_eq!(from_for(&r(false, 0, Some(set_up)), 0, now), set_up - 3 * 86_400, "none from before: the last 3 days before its set-up");
        assert_eq!(from_for(&r(false, 12, Some(set_up)), 0, now), set_up - 365 * 86_400, "12 months before its set-up");
        assert_eq!(from_for(&r(false, 3, None), now - 100 * 86_400, now), now - 191 * 86_400, "set up before that was kept: from the connection");
        assert_eq!(from_for(&r(true, 12, Some(set_up)), 0, now), now - 3 * 86_400, "all incoming mail: 3 days at most, whatever it says");
        assert_eq!(from_for(&r(true, 0, Some(now - 3600)), 0, now), now - 3 * 86_400, "all incoming mail set up an hour ago: the last 3 days");
    }
}

fn now() -> i64 {
    crate::clock::system_now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}
