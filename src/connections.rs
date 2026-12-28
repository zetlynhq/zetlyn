//! Connections of Zetlyn to the outside (Settings → Connections): any number of them, each one
//! a Mail or a Calendar connection of its own (decided 2026-12-18): its accounts or calendars,
//! its area, on or off, how often it looks, its filters. Reading only: there is no kind that
//! sends (SMTP never comes).
//!
//! Also the sender rules your answers set ("always take mail from this sender"), used by the
//! block "Ask me per sender".

use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
};

use kernable::{Domain, NewEvent, Rejected};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::mail::Problem;

/// A type of connection: how it reads. `kind` is what it reads (mail or calendar).
#[derive(Clone, Serialize)]
pub struct Type {
    pub kind: &'static str,
    #[serde(rename = "type")]
    pub id: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    pub available: bool,
}

pub const TYPES: [Type; 9] = [
    Type {
        kind: "mail",
        id: MACOS_MAIL,
        name: "Mail app on this Mac",
        description: "Reads the accounts set up in the Mail app (iCloud, Google, Exchange, IMAP), read-only, from its own files. No passwords; nothing is sent, moved or deleted.",
        available: true,
    },
    Type {
        kind: "mail",
        id: IMAP,
        name: "Mail account (IMAP)",
        description: "Reads straight from the mail server with an app password (Gmail, iCloud, Outlook, GMX, web.de, …), read-only: Zetlyn's IMAP client knows no command that changes a mailbox, and never marks mail as read.",
        available: true,
    },
    Type {
        kind: "mail",
        id: GMAIL,
        name: "Google account (Gmail)",
        description: "Signs in with your Google account in the browser and reads your Gmail, read-only: Google gives Zetlyn only the right to read (gmail.readonly), never to send, change or delete. No password is kept; you can withdraw it at any time.",
        available: true,
    },
    Type {
        kind: "mail",
        id: OUTLOOK,
        name: "Microsoft account (Outlook, Microsoft 365)",
        description: "Signs in with your Microsoft account in the browser (Outlook.com, Hotmail, Microsoft 365 at work) and reads your mail, read-only: Microsoft gives Zetlyn only the right to read (Mail.Read), never to send, change or delete. No password is kept; you can withdraw it at any time.",
        available: true,
    },
    Type {
        kind: "calendar",
        id: MACOS_CALENDAR,
        name: "Calendar app on this Mac",
        description: "Reads the calendars set up in the Calendar app (iCloud, Google, Exchange, CalDAV), read-only.",
        available: true,
    },
    Type {
        kind: "calendar",
        id: ICS,
        name: "Calendar link (iCal)",
        description: "Reads a calendar from its secret iCal address (Google, iCloud, Outlook all give one), read-only by nature: the link can only be read from.",
        available: true,
    },
    Type {
        kind: "calendar",
        id: GOOGLE_CALENDAR,
        name: "Google account",
        description: "Signs in with your Google account in the browser and reads the calendars you pick, read-only. No password is kept: Google gives Zetlyn a read-only access you can withdraw at any time.",
        available: true,
    },
    Type {
        kind: "calendar",
        id: OUTLOOK_CALENDAR,
        name: "Microsoft account (Outlook calendar)",
        description: "Signs in with your Microsoft account in the browser and reads the calendars you pick, read-only (Calendars.Read). No password is kept; you can withdraw it at any time.",
        available: true,
    },
    Type {
        kind: "calendar",
        id: "caldav",
        name: "CalDAV calendar",
        description: "Reads straight from a calendar server, read-only, without the Calendar app.",
        available: false,
    },
];

pub const MACOS_MAIL: &str = "macos-mail";
pub const MACOS_CALENDAR: &str = "macos-calendar";
pub const GOOGLE_CALENDAR: &str = "google-calendar";
pub const IMAP: &str = "imap";
/// Gmail through a Google account (2026-12-24, founder): the Gmail API with `gmail.readonly`.
pub const GMAIL: &str = "gmail";
/// Outlook and Microsoft 365 mail through a Microsoft account (MILESTONE M2 2.5): Graph with `Mail.Read`.
pub const OUTLOOK: &str = "outlook";
/// The Outlook calendar through a Microsoft account (MILESTONE M2 2.5b): Graph with `Calendars.Read`.
pub const OUTLOOK_CALENDAR: &str = "outlook-calendar";
pub const ICS: &str = "ics";

/// Where an IMAP connection reads: the server and the login name. Its password is not here but
/// sealed apart (`secrets`), never in the log.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct ServerLink {
    pub host: String,
    pub port: u16,
    pub user: String,
}
/// How often a mail connection may look for new mail, in minutes.
pub const MAIL_EVERY: [u32; 4] = [1, 5, 15, 60];

/// A mail account of a connection (Mail's account id).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AccountLink {
    pub id: String,
    pub name: String,
    pub addresses: Vec<String>,
}

/// A calendar of a connection (the Calendar app's id).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CalendarLink {
    pub id: String,
    pub title: String,
}

/// One connection as you set it: the whole of it, each time it changes.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ConnectionSet {
    pub kind: String,
    #[serde(rename = "type")]
    pub type_: String,
    pub name: String,
    /// The area its mail or appointments belong to.
    pub area: String,
    pub on: bool,
    /// Mail: how often it looks for new mail, in minutes (`MAIL_EVERY`).
    #[serde(default)]
    pub every_minutes: u32,
    // How far back and which mailboxes are the mandate's (its mail start), not the connection's
    // (2026-12-27, founder: a connection is only the access; it takes no data by itself).
    #[serde(default)]
    pub accounts: Vec<AccountLink>,
    #[serde(default)]
    pub calendars: Vec<CalendarLink>,
    /// IMAP: the server and login name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub server: Option<ServerLink>,
    /// Unix seconds: when it was first set up (Zetlyn sets it).
    #[serde(default)]
    pub connected_at: i64,
    /// Google connections: `write` when you picked "read and write" (drafts in Gmail, appointments
    /// in Google Calendar, each only after your OK); empty or `read`: read only (2026-12-24).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub access: String,
}

impl ConnectionSet {
    /// Whether you allowed this connection to write (the provider must have granted it too).
    pub fn writes(&self) -> bool {
        self.access == "write"
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct ConnectionRemoved {
    pub at: i64,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct ConnectionChecked {
    pub ok: bool,
    pub problems: Vec<Problem>,
    pub at: i64,
}

#[derive(Clone, Default, Serialize, Deserialize)]
struct Connection {
    added: bool,
    removed: bool,
    kind: String,
    /// Read only or read and write, fixed at its first setting (2026-12-24, founder: the separation
    /// is on purpose; another level is another connection).
    #[serde(default)]
    level: String,
    #[serde(default)]
    type_: String,
    connected_at: i64,
    problems: Option<Vec<Problem>>,
}

/// A connection's level as kept: `write`, else `read`.
fn level_of(c: &ConnectionSet) -> &'static str {
    if c.writes() { "write" } else { "read" }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct SenderRuleSet {
    pub space: String,
    pub address: String,
    /// `take` or `ignore`.
    pub rule: String,
    /// The mail whose answer set the rule.
    pub from_mail: String,
}

/// Which kinds of mail Zetlyn may read the text of (`mail::TEXT_KINDS`), for every connection.
#[derive(Clone, Serialize, Deserialize)]
pub struct MailKindsSet {
    pub kinds: Vec<String>,
    pub at: i64,
}

/// Space `*` for senders Zetlyn never looks at, in no area (rule `never`, or `look` to undo).
pub const EVERY_SPACE: &str = "*";

#[derive(Clone, Default, Serialize, Deserialize)]
struct Sender {
    rule: Option<String>,
}

/// What the app shows of connections, mail and sender rules.
#[derive(Clone, Default, Serialize)]
struct View {
    connections: BTreeMap<String, ConnectionView>,
    /// `<space>:<address>` → rule.
    rules: BTreeMap<String, String>,
    /// Senders Zetlyn never looks at.
    never: std::collections::BTreeSet<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ConnectionView {
    pub id: String,
    #[serde(flatten)]
    pub set: ConnectionSet,
    pub ok: Option<bool>,
    pub problems: Vec<Problem>,
    pub checked_at: Option<i64>,
}

/// Checks a connection as you set it; the error says what is wrong, in words.
pub fn validate(c: &ConnectionSet) -> Result<(), String> {
    if c.name.trim().is_empty() || c.name.len() > 80 {
        return Err("a connection needs a name (at most 80 characters)".into());
    }
    if c.area.trim().is_empty() {
        return Err("a connection belongs to an area".into());
    }
    let Some(t) = TYPES.iter().find(|t| t.kind == c.kind && t.id == c.type_) else {
        return Err(format!("no such type of {} connection: {}", c.kind, c.type_));
    };
    if !t.available {
        return Err(format!("{} is not available yet", t.name));
    }
    if c.kind == "mail" {
        if !MAIL_EVERY.contains(&c.every_minutes) {
            return Err("mail is looked at every 1, 5, 15 or 60 minutes".into());
        }
        if !c.calendars.is_empty() {
            return Err("a mail connection has no calendars".into());
        }
        // One account, one connection, one area (2026-12-23, founder): accounts that have nothing
        // to do with each other never share a connection. Switching an older one off stays possible.
        if c.type_ == MACOS_MAIL && c.on && c.accounts.len() != 1 {
            return Err("a Mail app connection reads one account: pick it, and add a connection for each other account".into());
        }
    } else if !c.accounts.is_empty() {
        return Err("a calendar connection has no mail accounts".into());
    }
    match (c.type_.as_str(), &c.server) {
        (IMAP, Some(s)) => {
            if s.host.trim().is_empty() || s.port == 0 || !s.user.contains('@') && s.user.trim().is_empty() {
                return Err("a mail account needs its server, port and login name".into());
            }
            if !c.accounts.is_empty() {
                return Err("a mail account reads its own mailbox, not the Mail app's accounts".into());
            }
        }
        (IMAP, None) => return Err("a mail account needs its server and login name".into()),
        (_, Some(_)) => return Err("only a mail account (IMAP) has a server".into()),
        _ => {}
    }
    if c.type_ == ICS && !c.calendars.is_empty() {
        return Err("a calendar link is one calendar of its own".into());
    }
    if (c.type_ == GOOGLE_CALENDAR || c.type_ == OUTLOOK_CALENDAR) && c.on && c.calendars.is_empty() {
        return Err("pick at least one of the account's calendars".into());
    }
    match c.access.as_str() {
        "" | "read" => {}
        "write" if matches!(c.type_.as_str(), GMAIL | GOOGLE_CALENDAR) => {}
        "write" => return Err("only a Google account can be allowed to write; this connection reads".into()),
        _ => return Err("a connection reads, or reads and writes".into()),
    }
    Ok(())
}

pub fn sender_id(space: &str, address: &str) -> String {
    format!("{space}:{}", address.to_lowercase())
}

pub fn register(d: &Domain) {
    let connection = d.aggregate("connection", Connection::default());
    connection.apply("ConnectionSet", |c, data: ConnectionSet, _evt, _ctx| {
        if !c.added {
            c.connected_at = data.connected_at;
        }
        c.added = true;
        c.level = level_of(&data).into();
        c.type_ = data.type_.clone();
        c.kind = data.kind;
    });
    connection.apply("ConnectionRemoved", |c, _data: ConnectionRemoved, _evt, _ctx| c.removed = true);
    connection.apply("ConnectionChecked", |c, data: ConnectionChecked, _evt, _ctx| c.problems = Some(data.problems));
    connection.command("Set", |c, mut data: ConnectionSet, _cmd, _ctx| {
        if c.removed {
            return Err(Rejected::new("this connection was removed"));
        }
        if c.added && c.kind != data.kind {
            return Err(Rejected::new("a connection keeps its kind: add a new one"));
        }
        if c.added && !c.type_.is_empty() && (c.type_ != data.type_ || c.level != level_of(&data)) {
            return Err(Rejected::new("a connection keeps how it reads and whether it may write: add a new connection for the other"));
        }
        validate(&data).map_err(Rejected::new)?;
        if c.added {
            data.connected_at = c.connected_at;
        }
        Ok(vec![NewEvent::new("ConnectionSet", data)])
    });
    connection.command("Remove", |c, data: ConnectionRemoved, _cmd, _ctx| {
        if !c.added || c.removed {
            return Err(Rejected::new("no such connection"));
        }
        Ok(vec![NewEvent::new("ConnectionRemoved", data)])
    });
    // A check is recorded only when its result changes.
    connection.command("RecordCheck", |c, data: ConnectionChecked, _cmd, _ctx| {
        if !c.added || c.removed {
            return Err(Rejected::new("no such connection"));
        }
        if c.problems.as_ref() == Some(&data.problems) {
            return Ok(vec![]);
        }
        Ok(vec![NewEvent::new("ConnectionChecked", data)])
    });

    let texts = d.aggregate("mail_texts", Value::Null);
    texts.apply("MailKindsSet", |_c, _data: MailKindsSet, _evt, _ctx| {});
    texts.command("SetMailKinds", |_c, data: MailKindsSet, _cmd, _ctx| {
        if let Some(k) = data.kinds.iter().find(|k| !crate::mail::TEXT_KINDS.iter().any(|(t, _)| t == k)) {
            return Err(Rejected::new(format!("no such kind of mail: {k}")));
        }
        Ok(vec![NewEvent::new("MailKindsSet", data)])
    });

    let sender = d.aggregate("sender", Sender::default());
    sender.apply("SenderRuleSet", |s, data: SenderRuleSet, _evt, _ctx| s.rule = Some(data.rule));
    sender.command("SetRule", |s, data: SenderRuleSet, _cmd, _ctx| {
        let every = data.space == EVERY_SPACE;
        if !every && !matches!(data.rule.as_str(), "take" | "ignore") {
            return Err(Rejected::new("a rule is take or ignore"));
        }
        if every && !matches!(data.rule.as_str(), "never" | "look") {
            return Err(Rejected::new("for every area a rule is never or look"));
        }
        if s.rule.as_deref() == Some(data.rule.as_str()) {
            return Ok(vec![]);
        }
        Ok(vec![NewEvent::new("SenderRuleSet", data)])
    });

    let view = Arc::new(Mutex::new(View::default()));
    let rm = d.read_model("connections");
    let v = Arc::clone(&view);
    rm.on("ConnectionSet", move |data: ConnectionSet, evt, _ctx| {
        let mut v = v.lock().unwrap();
        let old = v.connections.remove(&evt.aggregate_id);
        v.connections.insert(
            evt.aggregate_id.clone(),
            ConnectionView {
                id: evt.aggregate_id.clone(),
                set: data,
                ok: old.as_ref().and_then(|o| o.ok),
                problems: old.as_ref().map(|o| o.problems.clone()).unwrap_or_default(),
                checked_at: old.and_then(|o| o.checked_at),
            },
        );
        async { Ok(()) }
    });
    let v = Arc::clone(&view);
    rm.on("ConnectionRemoved", move |_data: ConnectionRemoved, evt, _ctx| {
        v.lock().unwrap().connections.remove(&evt.aggregate_id);
        async { Ok(()) }
    });
    let v = Arc::clone(&view);
    rm.on("ConnectionChecked", move |data: ConnectionChecked, evt, _ctx| {
        if let Some(c) = v.lock().unwrap().connections.get_mut(&evt.aggregate_id) {
            c.ok = Some(data.ok);
            c.problems = data.problems;
            c.checked_at = Some(data.at);
        }
        async { Ok(()) }
    });
    let v = Arc::clone(&view);
    rm.on("SenderRuleSet", move |data: SenderRuleSet, _evt, _ctx| {
        if data.space == EVERY_SPACE {
            crate::mail::set_never(&data.address, data.rule == "never");
            let mut v = v.lock().unwrap();
            if data.rule == "never" { v.never.insert(data.address.to_lowercase()); } else { v.never.remove(&data.address.to_lowercase()); }
        } else {
            v.lock().unwrap().rules.insert(sender_id(&data.space, &data.address), data.rule);
        }
        async { Ok(()) }
    });

    rm.on("MailKindsSet", move |data: MailKindsSet, _evt, _ctx| {
        crate::mail::set_text_kinds(Some(data.kinds));
        async { Ok(()) }
    });
    let v = Arc::clone(&view);
    rm.query("NeverSenders", move |_q: Value, _qry, _ctx| {
        let list: Vec<String> = v.lock().unwrap().never.iter().cloned().collect();
        async move { Ok(json!(list)) }
    });
    let v = Arc::clone(&view);
    rm.query("Connections", move |_q: Value, _qry, _ctx| {
        let list: Vec<ConnectionView> = v.lock().unwrap().connections.values().cloned().collect();
        async move { Ok(crate::domain::pack(serde_json::to_value(list)?)) }
    });
    let v = Arc::clone(&view);
    rm.query("SenderRule", move |q: RuleQuery, _qry, _ctx| {
        let rule = v.lock().unwrap().rules.get(&sender_id(&q.space, &q.address)).cloned();
        async move { Ok(json!(rule)) }
    });
}

#[derive(Deserialize)]
struct RuleQuery {
    space: String,
    address: String,
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_mail_account_needs_its_server_and_nothing_else_has_one() {
        let base = ConnectionSet { kind: "mail".into(), type_: IMAP.into(), name: "Gmail".into(), area: "default".into(), on: true, every_minutes: 5, accounts: vec![], calendars: vec![], server: None, connected_at: 0, access: String::new() };
        assert!(validate(&base).is_err());
        let ok = ConnectionSet { server: Some(ServerLink { host: "imap.gmail.com".into(), port: 993, user: "me@gmail.com".into() }), ..base.clone() };
        assert!(validate(&ok).is_ok());
        assert!(validate(&ConnectionSet { type_: MACOS_MAIL.into(), ..ok.clone() }).is_err());
        let ics = ConnectionSet { kind: "calendar".into(), type_: ICS.into(), every_minutes: 0, ..base };
        assert!(validate(&ics).is_ok());
        // The secret is not part of what is logged.
        assert!(!serde_json::to_string(&ok).unwrap().contains("password"));
    }

    use super::*;

    fn mail() -> ConnectionSet {
        ConnectionSet { kind: "mail".into(), type_: MACOS_MAIL.into(), name: "Mail".into(), area: "default".into(), on: true, every_minutes: 5, accounts: vec![acc("a")], calendars: vec![], server: None, connected_at: 0, access: String::new() }
    }

    fn acc(id: &str) -> AccountLink {
        AccountLink { id: id.into(), name: id.into(), addresses: vec![] }
    }

    #[test]
    fn a_connection_is_checked_as_you_set_it() {
        assert!(validate(&mail()).is_ok());
        assert!(validate(&ConnectionSet { every_minutes: 7, ..mail() }).is_err());
        assert!(validate(&ConnectionSet { name: " ".into(), ..mail() }).is_err());
        // A Mail app connection reads one account; an older one with more can still be switched off.
        assert!(validate(&ConnectionSet { accounts: vec![], ..mail() }).is_err());
        assert!(validate(&ConnectionSet { accounts: vec![acc("a"), acc("b")], ..mail() }).is_err());
        assert!(validate(&ConnectionSet { accounts: vec![acc("a"), acc("b")], on: false, ..mail() }).is_ok());
        // Types not there yet, and no type that sends.
        assert!(validate(&ConnectionSet { type_: "imap".into(), ..mail() }).is_err());
        assert!(validate(&ConnectionSet { type_: "smtp".into(), ..mail() }).is_err());
        let cal = ConnectionSet { kind: "calendar".into(), type_: MACOS_CALENDAR.into(), every_minutes: 0, accounts: vec![], ..mail() };
        assert!(validate(&cal).is_ok());
        assert!(validate(&ConnectionSet { accounts: vec![acc("x")], ..cal.clone() }).is_err());
        // Writing: only a Google account, and only read or write.
        assert!(validate(&ConnectionSet { access: "write".into(), ..cal.clone() }).is_err(), "the Calendar app is never written");
        assert!(validate(&ConnectionSet { access: "write".into(), ..mail() }).is_err(), "the Mail app is never written");
        let gmail = ConnectionSet { type_: GMAIL.into(), accounts: vec![], ..mail() };
        assert!(validate(&ConnectionSet { access: "write".into(), ..gmail.clone() }).is_ok());
        assert!(validate(&ConnectionSet { access: "delete".into(), ..gmail }).is_err());
    }
}
