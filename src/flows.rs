//! Flows: a mandate's chain of building blocks, run as kernable processes.
//!
//! - A flow has **parts** (segments). A part is a list of blocks that one item runs through; where
//!   a block turns one item into several (a mail into its PDFs), the next part follows, one item
//!   each. The whole flow is one kernable process `work.flow-<mandate>`, registered at runtime:
//!   every item is a case of it and starts at its part. A changed flow registers a new version,
//!   running items finish on theirs.
//! - An **item** is an aggregate. `EnterItem` writes `ItemEntered` (for the read models) and
//!   `ItemEntered_<segment>`, the event that starts the segment's process.
//! - For each block, the process sends `RequestBlock`; the item writes `BlockRequested` and
//!   `BlockRequested_<block type>`. Whoever runs that block type (a built-in block in Zetlyn, or
//!   a block app with its own key) does the work and sends `CompleteBlock` with an outcome; the
//!   process waits for `BlockCompleted` and goes on by the outcome. "Ask me" is a wait for
//!   `ItemAnswered`, the event your answer writes.

use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
};

use kernable::{
    Domain, NewEvent, Outcome, Query, Rejected, Submit, domain,
    process::{Decide, Send, Start, Wait, value},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::domain::{WORK, Zetlyn};

/// How a block ended for an item; numbers, because process conditions compare numbers.
pub mod outcome {
    pub const NEXT: i64 = 0;
    pub const DROP: i64 = 1;
    pub const SPLIT: i64 = 2;
    pub const FAILED: i64 = 3;
    pub const ASK: i64 = 4;

    pub fn name(code: i64) -> &'static str {
        match code {
            NEXT => "passed",
            DROP => "sorted out",
            SPLIT => "split",
            FAILED => "failed",
            ASK => "asks you",
            _ => "unknown",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Flow {
    pub segments: Vec<Segment>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Segment {
    /// Letters and digits; part of the process name.
    pub id: String,
    /// A process of its own (PRODUCT.md §7.6: a mandate can have several): a later part with a
    /// name starts a process with its own start (schedule, mail, folder); the parts after it, up
    /// to the next named one, belong to it. The first part always starts a process; its name is
    /// optional. Without names a flow is one process, as before.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// The item type that enters: `mail`, `file`, …
    pub input: String,
    pub blocks: Vec<BlockSpec>,
    /// For a flow that starts on a schedule (input `tick`): how often, in minutes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub every_minutes: Option<u32>,
    /// For a flow that starts from mail: all incoming mail, not only mail with PDFs.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub all_mail: bool,
    /// For a schedule: once a day at this local time ("07:30") instead of every N minutes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<String>,
    /// For a daily schedule: Monday to Friday only.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub weekdays_only: bool,
    /// For a schedule at a time: only on these days ("fri", "mon,wed,fri"; 2027-01-01, a weekly
    /// report on Fridays). Before weekdays_only when set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub days: Option<String>,
    /// For a flow that starts from a folder (input `folder`): its full path on this computer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder: Option<String>,
    /// For a folder: also the files that were there before the flow was set up.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub existing: bool,
    /// For a folder: since when files are new (set by Zetlyn when the flow is set up).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub since: Option<i64>,
    /// For a flow that starts from mail: the mail connections it reads; none: those of its area.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub connections: Vec<String>,
    /// For a flow that starts from mail: how far back before it was set up, 3 or 12 months (0: the
    /// last 3 days, as every mail start) (2026-12-27, founder: the mandate decides how far back, not
    /// the connection). Mail with PDFs only; all incoming mail goes back 3 days at most.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub look_back_months: u32,
    /// For a flow that starts from mail: only what is in the inbox, not every mailbox of incoming mail.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub inbox_only: bool,
    /// For a flow that starts from mail: your sent mail too (MILESTONE M1 1.1, 2026-12-28: to know a
    /// request was answered and to find what you promised).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub sent: bool,
}

fn is_zero(n: &u32) -> bool {
    *n == 0
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct BlockSpec {
    /// Unique in the flow.
    pub id: String,
    /// The block type from the catalogue (`ask_you`, `model_sort`, …).
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default)]
    pub settings: Value,
}

/// A block type of the catalogue.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct BlockType {
    pub kind: String,
    pub name: String,
    pub does: String,
    /// The item type it takes (`-` for a source).
    pub input: String,
    /// The item type it gives (`-` at the end of a flow).
    pub output: String,
    /// It may wait for your answer.
    #[serde(default)]
    pub asks: bool,
    /// How long the flow waits for it before reporting it as late.
    pub timeout: String,
    /// `built-in`, `app` (a block app with its own key) or `mcp` (through the MCP adapter).
    #[serde(default = "built_in")]
    pub origin: String,
    /// Settings it understands, with their defaults.
    #[serde(default)]
    pub settings: Value,
    /// Where it shows in the block list: `Start`, `Get`, `Model`, `Rules`, `You`, `Keep`, `Tools`.
    #[serde(default)]
    pub group: String,
    /// What it does to the world (`effects::ALL`); `None` while not named, or where it depends on
    /// the program or MCP server a step names.
    #[serde(default)]
    pub effects: Option<Vec<String>>,
}

fn built_in() -> String {
    "built-in".into()
}

fn bt(kind: &str, name: &str, does: &str, input: &str, output: &str, asks: bool, timeout: &str, settings: Value) -> BlockType {
    BlockType {
        kind: kind.into(),
        name: name.into(),
        does: does.into(),
        input: input.into(),
        output: output.into(),
        asks,
        timeout: timeout.into(),
        origin: built_in(),
        settings,
        group: String::new(),
        effects: crate::effects::built_in(kind).map(|e| e.iter().map(|x| x.to_string()).collect()),
    }
}

fn group(mut t: BlockType, g: &str) -> BlockType {
    t.group = g.into();
    t
}

/// The built-in block types: general steps, set by their settings. Item types: `tick` (a
/// schedule run), `mail`, `file`, `record`, `each`; `any` takes every type, `same` gives what it
/// took. A mail's or a PDF's text is read when a step first needs it, not by a step of its own.
pub fn built_ins() -> Vec<BlockType> {
    vec![
        group(bt("mail_source", "New mail", "New received mail (with PDFs, or all), from the mail connections it names, else those of its area", "-", "mail", false, "-", json!({})), "Start"),
        group(bt("schedule", "Schedule", "Starts the flow on a rhythm, e.g. every 6 hours", "-", "tick", false, "-", json!({ "every_minutes": 360 })), "Start"),
        group(
            bt("folder_source", "Folder", "Each new file in a folder on this computer (PDFs, scans, text; subfolders too) goes on alone; never changed, moved or deleted", "-", "file", false, "-", json!({ "folder": "", "existing": false })),
            "Start",
        ),
        group(
            bt(
                "for_each",
                "For each",
                "A setting of the schedule: each run goes on once for each value of a list you write (e.g. each person), with the value as a parameter",
                "tick",
                "each",
                false,
                "1m",
                json!({ "name": "person", "values": "" }),
            ),
            "Start",
        ),
        group(
            bt(
                "fetch_feed",
                "Fetch from the web",
                "Reads an RSS or Atom feed (each new entry goes on alone) or a web page (goes on with its readable text when that changed); optionally only with one of the words. No login, no cookies",
                "tick",
                "record",
                false,
                "10m",
                json!({ "url": "", "words": "", "max_items": 500 }),
            ),
            "Get",
        ),
        group(bt("attachments", "Attachments", "Keeps the mail's PDFs; each goes on alone", "mail", "file", false, "10m", json!({})), "Get"),
        group(
            bt(
                "run_program",
                "Run a program",
                "Runs a program you approved (Settings → Tools), in its folder; its parameters (e.g. {person}) come from the item; the files you name in keep, written by the run, go with the result. It sends nothing",
                "any",
                "same",
                false,
                "2h",
                json!({ "program": "", "minutes": 10, "keep": "" }),
            ),
            "Get",
        ),
        group(
            bt(
                "check_recent",
                "Check files are recent",
                "Checks that the files you name in a folder are not older than their days; an old one shows under Needs you, the item goes on",
                "any",
                "same",
                false,
                "1m",
                json!({ "folder": "", "files": "", "missing": "flag" }),
            ),
            "Check",
        ),
        group(
            bt(
                "model_sort",
                "Model sorts",
                "The model puts each item under one of your labels (labels in drop are sorted out); or, with a question and no labels, judges whether it fits (what does not fit is sorted out)",
                "any",
                "same",
                false,
                "30m",
                json!({ "labels": "", "question": "", "drop": "", "hints": "", "only_labels": "", "instructions": "" }),
            ),
            "Model",
        ),
        group(
            bt(
                "web_task",
                "Website",
                "Does what you say in words on a website you added, in Zetlyn's own browser window: documents it downloads go on alone into the next part, values it reads are kept as written on the page. Never logs in, pays, signs, deletes, cancels or sends a form; only your sites; at most 15 steps",
                "tick",
                "file",
                false,
                "10m",
                json!({ "site": "", "goal": "" }),
            ),
            "Read",
        ),
        group(
            bt(
                "bank_statement",
                "Bank statement",
                "Reads a bank statement, a CSV export by rule or a PDF by the model with each booking checked against its text, and keeps its bookings on this computer for Month by month and for checking what was paid. Read only: no bank login, nothing is paid or moved",
                "file",
                "same",
                false,
                "30m",
                json!({}),
            ),
            "Model",
        ),
        group(
            bt(
                "contracts",
                "My contracts",
                "Reads each mail (with its first PDF) or document for a contract, insurance, subscription, membership, lease or loan: its counterpart, end or renewal, notice period, term and fee. A new one is proposed to Your world; a known one gets what it lacked; another end than yours waits for you to decide. Reminders come four weeks and one week before the last day to give notice; nothing is sent or signed",
                "any",
                "same",
                false,
                "30m",
                json!({}),
            ),
            "Model",
        ),
        group(
            bt(
                "matters",
                "Open matters",
                "Keeps your open matters from mail: your reply closes the request it answers; the model says which open matters a mail settles (the refund came, the delivery arrived) and which new ones it brings (a request to you, something you wait for, a promise you made in sent mail). Closed only with the mail as evidence; nothing is sent",
                "mail",
                "same",
                false,
                "30m",
                json!({}),
            ),
            "Model",
        ),
        group(
            bt(
                "model_read",
                "Model reads out",
                "The model copies the fields you name out of the text (name:type; types text, note, money, number, date, iban, yesno); every value is checked against the text, what is not in it is dropped or doubted",
                "any",
                "same",
                false,
                "30m",
                json!({ "fields": "title, date:date", "hints": "", "required": "", "only_labels": "", "instructions": "" }),
            ),
            "Model",
        ),
        group(
            bt(
                "bookings",
                "Bookings from a bank export",
                "Reads a bank's CSV export (from a folder you name; it stays on this computer): each booking goes on alone with its date, amount, debit or credit, payee and purpose; a booking seen in an earlier export is not entered again",
                "file",
                "record",
                false,
                "10m",
                json!({}),
            ),
            "Get",
        ),
        group(
            bt(
                "compare",
                "Compare with the last version",
                "Finds the last version of the same document in this mandate (same name, without dates and version numbers) and says what changed: the changed lines found by code, put in plain words by the model only from them",
                "file",
                "same",
                false,
                "30m",
                json!({ "instructions": "" }),
            ),
            "Model",
        ),
        group(
            bt(
                "model_write",
                "Model writes",
                "The model writes a summary (write: summary) or a reply draft (write: reply), here in Zetlyn only: a draft is never sent and never put into Mail",
                "any",
                "same",
                false,
                "30m",
                json!({ "write": "summary", "length": "one or two sentences", "instructions": "", "only_labels": "" }),
            ),
            "Model",
        ),
        group(
            bt(
                "filter",
                "Filter",
                "Lets only items through whose field fits: contains, is, is one of, is set, is not set, more than, less than, is new (not seen before), changed (since the last item with the same value field, e.g. url)",
                "any",
                "same",
                false,
                "1m",
                json!({ "field": "label", "test": "is one of", "value": "" }),
            ),
            "Rules",
        ),
        group(bt("briefing", "Morning briefing", "Writes your briefing for the day from the calendars, what waits for you and your goals, shows it on Today and, if set, tells you with a notification on this computer; nothing of it is kept", "tick", "-", false, "10m", json!({ "notify": true })), "You"),
        group(bt("ask_you", "Ask you", "Waits for your answer: take it or not; for mail, your answer can become a rule per sender", "any", "same", true, "10m", json!({ "question": "Take this?", "remember": "sender" })), "You"),
        group(
            bt(
                "keep",
                "Keep",
                "Keeps a file as a document, anything else as a result, under a title if you give one ({date}, {time}, {person}, …); with open_thing (waiting, commitment, agreement) it also proposes it to Your world for you to confirm",
                "any",
                "-",
                false,
                "10m",
                json!({ "title": "", "open_thing": "", "thing_name": "", "due": "", "only_labels": "" }),
            ),
            "Keep",
        ),
        group(bt("mcp_tool", "MCP tool", "Calls a tool of a connected MCP server with the item's data", "any", "same", false, "10m", json!({ "server": "", "tool": "", "arguments": {}, "as": "" })), "Tools"),
    ]
}

/// Block types of installed, approved block apps (kept by `blockapps`).
pub static INSTALLED: std::sync::RwLock<Vec<BlockType>> = std::sync::RwLock::new(Vec::new());

/// The whole catalogue: built-in blocks and approved block apps.
pub fn catalogue() -> Vec<BlockType> {
    let mut c = built_ins();
    c.extend(INSTALLED.read().unwrap().iter().cloned());
    c
}

pub fn block_type(kind: &str) -> Option<BlockType> {
    catalogue().into_iter().find(|b| b.kind == kind)
}

/// A flow as the model proposes it: block types and settings, no ids yet.
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct FlowDraft {
    pub segments: Vec<SegmentDraft>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct SegmentDraft {
    pub input: String,
    #[serde(default)]
    pub every_minutes: Option<u32>,
    #[serde(default)]
    pub all_mail: bool,
    #[serde(default)]
    pub at: Option<String>,
    #[serde(default)]
    pub weekdays_only: bool,
    #[serde(default)]
    pub folder: Option<String>,
    #[serde(default)]
    pub existing: bool,
    #[serde(default)]
    pub connections: Vec<String>,
    #[serde(default)]
    pub look_back_months: u32,
    #[serde(default)]
    pub inbox_only: bool,
    #[serde(default)]
    pub sent: bool,
    pub blocks: Vec<BlockDraft>,
}

/// "07:30" as minutes after midnight, if it is a time of day.
pub fn minutes_of_day(at: &str) -> Option<i64> {
    let (h, m) = at.trim().split_once(':')?;
    let (h, m): (i64, i64) = (h.parse().ok()?, m.parse().ok()?);
    ((0..24).contains(&h) && (0..60).contains(&m) && m.to_string().len() <= 2).then_some(h * 60 + m)
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct BlockDraft {
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default)]
    pub settings: Value,
}

/// Checks a proposed flow against the catalogue and gives it ids: the first part starts from mail
/// or a schedule, later parts take what a block split off, every block type exists, a splitting
/// block ends its part. What does not fit is refused with a reason, never guessed.
pub fn validate(d: &FlowDraft) -> Result<Flow, String> {
    if d.segments.is_empty() {
        return Err("the flow has no part".into());
    }
    let cat = catalogue();
    let mut segments = vec![];
    let mut n = 0;
    for (si, sd) in d.segments.iter().enumerate() {
        let ok_input = if si == 0 { matches!(sd.input.as_str(), "mail" | "tick" | "folder") } else { matches!(sd.input.as_str(), "record" | "file" | "each" | "all") };
        if si == 0 && sd.input == "folder" && !sd.folder.as_deref().is_some_and(|f| std::path::Path::new(f).is_absolute() && std::path::Path::new(f).is_dir()) {
            return Err(format!("\"{}\" is not a folder on this computer (a full path is needed)", sd.folder.as_deref().unwrap_or("")));
        }
        if !ok_input {
            return Err(if si == 0 {
                "the flow must start from incoming mail, a schedule or a folder".into()
            } else {
                format!("part {} must take records, files, each value, or all when done", si + 1)
            });
        }
        // "When all are done" follows the part that runs for each value.
        if sd.input == "all" && !d.segments[..si].iter().any(|s| s.input == "each") {
            return Err("'When all are done' needs a part that runs for each value before it".into());
        }
        if sd.blocks.is_empty() {
            return Err(format!("part {} has no block", si + 1));
        }
        let mut blocks = vec![];
        for (bi, bd) in sd.blocks.iter().enumerate() {
            // A step that uses a skill (the ready-made flows are made of them, 2027-01-01).
            if bd.kind == "skill" {
                let sk = bd.settings["skill"].as_str().unwrap_or("");
                let s = crate::skills::get(sk).ok_or_else(|| format!("there is no skill '{sk}'"))?;
                if s.zetlyn.runs.is_empty() {
                    return Err(format!("the skill '{sk}' is not built yet"));
                }
                n += 1;
                blocks.push(BlockSpec { id: format!("{}_{n}", sk.replace('-', "_")), kind: "skill".into(), settings: bd.settings.clone() });
                continue;
            }
            let t = cat.iter().find(|t| t.kind == bd.kind).ok_or_else(|| format!("there is no block '{}'", bd.kind))?;
            if t.input == "-" {
                return Err(format!("'{}' is a source, not a block in a part", t.name));
            }
            if bd.kind == "for_each" && (si != 0 || sd.input != "tick" || sd.blocks.len() != 1) {
                return Err("'For each' is a setting of the schedule: the only step of a flow's start on a schedule".into());
            }
            if bd.kind == "attachments" && (bi + 1 != sd.blocks.len() || d.segments.get(si + 1).map(|s| s.input.as_str()) != Some("file")) {
                return Err("'Attachments' ends its part and needs a next part for files".into());
            }
            if bd.kind == "fetch_feed" && (bi + 1 != sd.blocks.len() || d.segments.get(si + 1).map(|s| s.input.as_str()) != Some("record")) {
                return Err("'Fetch feed' ends its part and needs a next part for records".into());
            }
            if bd.kind == "for_each" && (bi + 1 != sd.blocks.len() || d.segments.get(si + 1).map(|s| s.input.as_str()) != Some("each")) {
                return Err("'For each' ends its part and needs a next part that runs for each value".into());
            }
            n += 1;
            let mut settings = t.settings.clone();
            if let (Some(base), Some(given)) = (settings.as_object_mut(), bd.settings.as_object()) {
                for (k, v) in given {
                    base.insert(k.clone(), v.clone());
                }
            }
            blocks.push(BlockSpec { id: format!("{}_{n}", bd.kind), kind: bd.kind.clone(), settings });
        }
        let id = match (si, sd.input.as_str()) {
            (0, "mail") => "mail".to_string(),
            (0, "folder") => "folder".to_string(),
            (0, _) => "tick".to_string(),
            (i, input) => format!("{input}{}", if i > 1 { (i).to_string() } else { String::new() }),
        };
        segments.push(Segment { name: None, days: None,
            id,
            input: sd.input.clone(),
            blocks,
            every_minutes: if sd.input == "tick" { Some(sd.every_minutes.unwrap_or(360).clamp(5, 7 * 24 * 60)) } else { None },
            all_mail: sd.input == "mail" && sd.all_mail,
            at: if sd.input == "tick" {
                match sd.at.as_deref().map(str::trim).filter(|a| !a.is_empty()) {
                    Some(a) => Some(minutes_of_day(a).map(|m| format!("{:02}:{:02}", m / 60, m % 60)).ok_or_else(|| format!("\"{a}\" is not a time of day like 07:30"))?),
                    None => None,
                }
            } else {
                None
            },
            weekdays_only: sd.input == "tick" && sd.weekdays_only && sd.at.as_deref().is_some_and(|a| !a.trim().is_empty()),
            folder: if si == 0 && sd.input == "folder" { sd.folder.clone() } else { None },
            existing: si == 0 && sd.input == "folder" && sd.existing,
            since: None,
            connections: if si == 0 && sd.input == "mail" { sd.connections.clone() } else { vec![] },
            look_back_months: if si == 0 && sd.input == "mail" && [3, 12].contains(&sd.look_back_months) { sd.look_back_months } else { 0 },
            inbox_only: si == 0 && sd.input == "mail" && sd.inbox_only,
            sent: si == 0 && sd.input == "mail" && sd.sent,
        });
    }
    Ok(Flow { segments })
}

/// A flow as a draft again (for the model to change it).
pub fn draft(f: &Flow) -> FlowDraft {
    // A draft is talked over block by block: skill steps as the blocks they run (2027-01-01).
    let resolved = crate::skills::resolved(f);
    let f = &resolved;
    FlowDraft {
        segments: f
            .segments
            .iter()
            .map(|s| SegmentDraft {
                input: s.input.clone(),
                every_minutes: s.every_minutes,
                all_mail: s.all_mail,
                at: s.at.clone(),
                weekdays_only: s.weekdays_only,
                folder: s.folder.clone(),
                existing: s.existing,
                connections: s.connections.clone(),
                look_back_months: s.look_back_months,
                inbox_only: s.inbox_only,
                sent: s.sent,
                blocks: s.blocks.iter().map(|b| BlockDraft { kind: b.kind.clone(), settings: b.settings.clone() }).collect(),
            })
            .collect(),
    }
}

/// The block types a flow names that are not in the catalogue yet (a block app waiting for your
/// approval): while there are any, nothing enters the flow.
pub fn missing(f: &Flow) -> Vec<String> {
    let f = &crate::skills::resolved(f);
    let cat = catalogue();
    let mut m: Vec<String> = f.segments.iter().flat_map(|s| s.blocks.iter()).filter(|b| !cat.iter().any(|t| t.kind == b.kind)).map(|b| b.kind.clone()).collect();
    m.dedup();
    m
}

/// Labels for documents from mail, with what each means (for "Model sorts").
pub const DOCUMENT_LABELS: &str = "invoice, reminder, receipt, credit-note, other";
pub const DOCUMENT_HINTS: &str = "invoice: asks to pay for goods or services. reminder: asks again to pay an earlier invoice \
(Mahnung, Zahlungserinnerung). receipt: confirms a payment already made or collected (Quittung, Zahlungsbestätigung, paid \
by card or direct debit). credit-note: money back (Gutschrift). other: anything else (terms, newsletters, contracts, letters).";
/// The fields of an invoice, and what the model must know to copy them right.
pub const INVOICE_FIELDS: &str = "sender, number, amount:money, currency, date:date, due:date, iban:iban, direct_debit:yesno, what:note";
pub const INVOICE_HINTS: &str = "sender: the company that issued it and is paid; never the customer or recipient, who is \
named after 'Rechnung an', 'Rechnungsempfänger', 'Kunde', 'Bill to' or 'Billed to'. number: the invoice number. amount: the \
total to pay, gross. currency: ISO code, e.g. EUR. date: issue date. due: due date; null if only a term like '14 days' is \
given. iban: the issuer's account to pay to by transfer; null if it is paid by direct debit (Lastschrift, SEPA mandate, \
wird eingezogen). direct_debit: true if it is collected by direct debit or card. what: a few words, what it is for.";

/// "Brief me" (2026-12-22, founder: the briefing is a mandate like any other, nothing runs unless
/// handed over): every morning at 07:30, the briefing, with a notification.
pub fn briefing_flow() -> Flow {
    Flow {
        segments: vec![Segment { name: None, days: None, folder: None, existing: false, connections: vec![], since: None, look_back_months: 0, inbox_only: false, sent: false,
            id: "morning".into(),
            input: "tick".into(),
            blocks: vec![BlockSpec { id: "brief".into(), kind: "skill".into(), settings: json!({ "skill": "daily-brief" }) }],
            every_minutes: None,
            all_mail: false,
            at: Some("07:30".into()),
            weekdays_only: false,
        }],
    }
}

/// "Watch for me": public tenders from service.bund.de's feed, judged against the goal.
/// The bund.de tender feed, when you name none.
pub const TENDER_FEED: &str = "https://www.service.bund.de/Content/Globals/Functions/RSSFeed/RSSGenerator_Ausschreibungen.xml";

/// A tender watch: the feed you named (else bund.de's), each new tender judged against your goal
/// by the model (no fixed keyword: "Software" dropped every tender that was not about software).
pub fn tender_flow(question: &str, feed: Option<&str>) -> Flow {
    Flow {
        segments: vec![
            Segment { name: None, days: None, folder: None, existing: false, connections: vec![], since: None, look_back_months: 0, inbox_only: false, sent: false,
                id: "tick".into(),
                input: "tick".into(),
                blocks: vec![BlockSpec {
                    id: "feed".into(),
                    kind: "fetch_feed".into(),
                    settings: json!({
                        "url": feed.filter(|f| f.starts_with("http")).unwrap_or(TENDER_FEED),
                        "words": "",
                        "max_items": 500
                    }),
                }],
                every_minutes: Some(360),
            all_mail: false,
            at: None,
            weekdays_only: false,
            },
            Segment { name: None, days: None, folder: None, existing: false, connections: vec![], since: None, look_back_months: 0, inbox_only: false, sent: false,
                id: "record".into(),
                input: "record".into(),
                blocks: vec![
                    BlockSpec { id: "judge".into(), kind: "model_sort".into(), settings: json!({ "question": question }) },
                    BlockSpec { id: "keep".into(), kind: "keep".into(), settings: json!({}) },
                ],
                every_minutes: None,
            all_mail: false,
            at: None,
            weekdays_only: false,
            },
        ],
    }
}

/// Labels for an inbox, with what each means.
pub const MAIL_LABELS: &str = "needs a reply, waits for me, information, newsletter or ads, spam";
pub const MAIL_HINTS: &str = "needs a reply: someone asks the owner something or expects an answer. waits for me: the owner \
has to do something that is not a reply (sign, pay, check, decide). information: worth knowing, nothing to do. \
newsletter or ads: mass mail. spam: unwanted or suspicious.";

/// "Company mail": all incoming mail of the area, sorted, summed up, a reply drafted where one is
/// needed; kept as results. Read-only: nothing is sent, nothing changes in Mail.
pub fn inbox_flow() -> Flow {
    let b = |id: &str, kind: &str, settings: Value| BlockSpec { id: id.into(), kind: kind.into(), settings };
    Flow {
        segments: vec![Segment { name: None, days: None, folder: None, existing: false, connections: vec![], since: None, look_back_months: 0, inbox_only: false, sent: false,
            id: "mail".into(),
            input: "mail".into(),
            blocks: vec![
                // Built-in skills (phase 4, 2027-01-01): the same steps, as skills.
                b("sort", "skill", json!({ "skill": "sort-mail" })),
                b("brief", "skill", json!({ "skill": "summarize-mail" })),
                b("draft", "skill", json!({ "skill": "draft-reply" })),
                b("keep", "keep", json!({})),
            ],
            every_minutes: None,
            all_mail: true,
            at: None,
            weekdays_only: false,
        }],
    }
}

/// "Keep track of what is open" (MILESTONE M1 1.1b): incoming and sent mail, read for open matters:
/// requests to you, what you wait for, your promises; closed with a mail as evidence.
pub fn open_flow() -> Flow {
    let b = |id: &str, kind: &str, settings: Value| BlockSpec { id: id.into(), kind: kind.into(), settings };
    Flow {
        segments: vec![Segment { name: None, days: None, folder: None, existing: false, connections: vec![], since: None, look_back_months: 0, inbox_only: false, sent: true,
            id: "mail".into(),
            input: "mail".into(),
            blocks: vec![b("matters", "skill", json!({ "skill": "find-open-matters" }))],
            every_minutes: None,
            all_mail: true,
            at: None,
            weekdays_only: false,
        }],
    }
}

/// "My contracts" (MILESTONE M2 2.6): new mail, and the documents in a folder you chose, read for
/// contracts that go into Your world. All mail is looked at: renewals and price changes come without
/// a PDF.
pub fn contracts_flow(folder: Option<&str>) -> Flow {
    let b = |id: &str, kind: &str, settings: Value| BlockSpec { id: id.into(), kind: kind.into(), settings };
    let seg = |id: &str, input: &str, folder: Option<&str>| Segment { name: None, days: None,
        folder: folder.map(String::from),
        existing: folder.is_some(),
        connections: vec![],
        since: None,
        look_back_months: 0,
        inbox_only: false,
        sent: false,
        id: id.into(),
        input: input.into(),
        blocks: vec![b("contracts", "contracts", json!({}))],
        every_minutes: None,
        all_mail: input == "mail",
        at: None,
        weekdays_only: false,
    };
    let mut segments = vec![seg("mail", "mail", None)];
    if let Some(f) = folder {
        segments.push(seg("folder", "folder", Some(f)));
    }
    Flow { segments }
}

/// A website task (MILESTONE M4 4.1): every `days` days, what you said done on your site; the
/// documents it brings are sorted, invoices read, everything kept (as for bills).
pub fn web_flow(site: &str, goal: &str, days: u32) -> Flow {
    let b = |id: &str, kind: &str, settings: Value| BlockSpec { id: id.into(), kind: kind.into(), settings };
    let seg = |id: &str, input: &str, blocks: Vec<BlockSpec>, every: Option<u32>| Segment { name: None, days: None,
        folder: None, existing: false, connections: vec![], since: None, look_back_months: 0, inbox_only: false, sent: false,
        id: id.into(), input: input.into(), blocks, every_minutes: every, all_mail: false, at: None, weekdays_only: false,
    };
    Flow {
        segments: vec![
            seg("tick", "tick", vec![b("web", "web_task", json!({ "site": site, "goal": goal }))], Some(days.clamp(1, 90) * 24 * 60)),
            seg("file", "file", vec![
                b("sort", "model_sort", json!({ "labels": DOCUMENT_LABELS, "hints": DOCUMENT_HINTS })),
                b("read", "model_read", json!({ "fields": INVOICE_FIELDS, "hints": INVOICE_HINTS, "required": "amount", "only_labels": "invoice, reminder, receipt, credit-note" })),
                b("keep", "keep", json!({})),
            ], None),
        ],
    }
}

/// "My bank statements" (MILESTONE M2 2.7): the statements in a folder you chose, and those you drop
/// on the guide's page, read and kept.
pub fn bank_flow(folder: Option<&str>) -> Flow {
    Flow {
        segments: vec![Segment { name: None, days: None,
            folder: folder.map(String::from),
            existing: folder.is_some(),
            connections: vec![],
            since: None,
            look_back_months: 0,
            inbox_only: false,
            sent: false,
            id: "statements".into(),
            input: if folder.is_some() { "folder" } else { "file" }.into(),
            blocks: vec![BlockSpec { id: "read".into(), kind: "bank_statement".into(), settings: json!({}) }],
            every_minutes: None,
            all_mail: false,
            at: None,
            weekdays_only: false,
        }],
    }
}

/// "Do it for me": documents from mail; invoices are read and checked, every document is kept.
pub fn invoice_flow() -> Flow {
    let b = |id: &str, kind: &str, settings: Value| BlockSpec { id: id.into(), kind: kind.into(), settings };
    let only = "invoice, reminder, receipt, credit-note";
    Flow {
        segments: vec![
            Segment { name: None, days: None, folder: None, existing: false, connections: vec![], since: None, look_back_months: 0, inbox_only: false, sent: false,
                id: "mail".into(),
                input: "mail".into(),
                blocks: vec![b("ask", "ask_you", json!({ "question": "Take the PDFs of this mail?", "remember": "sender" })), b("attachments", "attachments", json!({}))],
                every_minutes: None,
            all_mail: false,
            at: None,
            weekdays_only: false,
            },
            Segment { name: None, days: None, folder: None, existing: false, connections: vec![], since: None, look_back_months: 0, inbox_only: false, sent: false,
                id: "file".into(),
                input: "file".into(),
                blocks: vec![
                    b("sort", "skill", json!({ "skill": "sort-documents" })),
                    b("read", "skill", json!({ "skill": "read-invoice", "only_labels": only })),
                    b("keep", "keep", json!({})),
                ],
                every_minutes: None,
            all_mail: false,
            at: None,
            weekdays_only: false,
            },
        ],
    }
}

fn ascii(s: &str) -> String {
    s.chars().map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '_' }).collect()
}

/// The process of a mandate's flow: `flow-<mandate>`, one for the whole flow.
/// A process of a mandate's flow: the parts from `start` to before `end`.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct ProcessSpan {
    pub start: usize,
    pub end: usize,
    pub name: String,
}

/// The processes of a flow, in order (at least one for a flow with parts).
pub fn processes(f: &Flow) -> Vec<ProcessSpan> {
    let mut out: Vec<ProcessSpan> = vec![];
    for (i, s) in f.segments.iter().enumerate() {
        let named = s.name.as_deref().is_some_and(|n| !n.trim().is_empty());
        if i == 0 || named {
            if let Some(last) = out.last_mut() {
                last.end = i;
            }
            out.push(ProcessSpan { start: i, end: f.segments.len(), name: s.name.clone().filter(|n| !n.trim().is_empty()).unwrap_or_else(|| "Main".into()) });
        }
    }
    out
}

/// The part that things split off at part `i` go to: the next one of the same process.
pub fn next_part(f: &Flow, i: usize) -> Option<usize> {
    processes(f).into_iter().find(|p| p.start <= i && i < p.end).and_then(|p| (i + 1 < p.end).then_some(i + 1))
}

/// The parts that start a process (index, part).
pub fn starts(f: &Flow) -> Vec<(usize, &Segment)> {
    processes(f).into_iter().filter_map(|p| f.segments.get(p.start).map(|s| (p.start, s))).collect()
}

const DAYS: [&str; 7] = ["mon", "tue", "wed", "thu", "fri", "sat", "sun"];

/// The days a schedule names (0 Monday … 6 Sunday), none when it names none; an unknown word is an error.
pub fn days_of(s: &str) -> Result<Vec<usize>, String> {
    let mut out = vec![];
    for w in s.split([',', ' ']).map(|w| w.trim().to_lowercase()).filter(|w| !w.is_empty()) {
        // English (mon, tue … or monday …) or German (Mo, Di … or Montag, Dienstag …): a word
        // that only begins like one ("someday") is none.
        let en = ["monday", "tuesday", "wednesday", "thursday", "friday", "saturday", "sunday"];
        let de = ["montag", "dienstag", "mittwoch", "donnerstag", "freitag", "samstag", "sonntag"];
        let short = ["mo", "di", "mi", "do", "fr", "sa", "so"];
        let i = (0..7)
            .find(|&i| w == DAYS[i] || w == en[i] || w == de[i] || w == short[i] || (w.len() > 3 && (en[i].starts_with(w.as_str()) || de[i].starts_with(w.as_str()))))
            .ok_or(format!("\"{w}\" is not a day of the week"))?;
        if !out.contains(&i) {
            out.push(i);
        }
    }
    out.sort();
    Ok(out)
}

/// Whether a schedule runs on a day (days since 1970-01-01, local): its days, else Monday to
/// Friday if so set, else every day.
pub fn runs_on(seg: &Segment, day: i64) -> bool {
    let wd = (day + 3).rem_euclid(7) as usize;
    match seg.days.as_deref().and_then(|d| days_of(d).ok()).filter(|d| !d.is_empty()) {
        Some(d) => d.contains(&wd),
        None => !seg.weekdays_only || wd < 5,
    }
}

/// A schedule's days in words: "Fridays", "Mon, Wed and Fri", "Monday to Friday", "Every day".
pub fn days_words(seg: &Segment) -> String {
    const LONG: [&str; 7] = ["Mondays", "Tuesdays", "Wednesdays", "Thursdays", "Fridays", "Saturdays", "Sundays"];
    const SHORT: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
    match seg.days.as_deref().and_then(|d| days_of(d).ok()).filter(|d| !d.is_empty()) {
        Some(d) if d.len() == 1 => LONG[d[0]].into(),
        Some(d) => {
            let names: Vec<&str> = d.iter().map(|i| SHORT[*i]).collect();
            format!("{} and {}", names[..names.len() - 1].join(", "), names[names.len() - 1])
        }
        None if seg.weekdays_only => "Monday to Friday".into(),
        None => "Every day".into(),
    }
}

pub fn process_name(mandate: &str) -> String {
    format!("flow-{}", ascii(mandate).replace('_', "-"))
}

/// The event that starts a case of a mandate's flow (its data says at which part).
pub fn entered_event(mandate: &str) -> String {
    format!("ItemEntered_{}", ascii(mandate))
}

pub fn requested_event(kind: &str) -> String {
    format!("BlockRequested_{}", ascii(kind))
}

/// Builds the one kernable process of a mandate's flow. Every item is a case; it starts at its
/// part: a mail or a schedule run at the first, each thing a block split off at the part after
/// it. So one run of the tender block and each tender it found are cases of the same process.
pub fn compile(mandate: &str, flow: &Flow) -> Result<kernable::process::Process, String> {
    let d = domain(WORK);
    let mut p = d
        .process(&process_name(mandate))
        .start_named(&entered_event(mandate), Start::key("aggregate_id").data([("item", "aggregate_id"), ("part", "data.part"), ("step", "data.step")]));
    if flow.segments.is_empty() {
        return Err("the flow has no part".into());
    }
    // The guard (2027-01-01): before a step of a scheduled process that acts (keeps, writes,
    // sends, pays, signs, deletes), a built-in step compares the run with the one before and stops
    // it when it looks wrong. A retry starts at the step itself: "go on anyway".
    let acts = |b: &BlockSpec| -> bool {
        let (kind, settings) = crate::skills::resolve(b).unwrap_or((b.kind.clone(), b.settings.clone()));
        crate::effects::of_step(&kind, &settings).unwrap_or_default().iter().any(|e| e != "reads")
    };
    let guarded = |si: usize, i: usize| -> bool {
        let seg = &flow.segments[si];
        let start = processes(flow).into_iter().find(|p| p.start <= si && si < p.end).map(|p| p.start).unwrap_or(0);
        flow.segments[start].input == "tick" && seg.blocks.get(i).is_some_and(|b| acts(b))
    };
    let entry = |si: usize, i: usize| if guarded(si, i) { format!("p{si}b{i}g") } else { format!("p{si}b{i}") };
    // Where a case starts: a part's first block (each thing split off, through its guard), or any
    // block (an attempt tried again where the one before stopped, past the guard).
    let starts: Vec<(usize, usize)> = flow.segments.iter().enumerate().flat_map(|(k, s)| (0..s.blocks.len()).map(move |i| (k, i))).filter(|&(k, i)| (k, i) != (0, 0)).collect();
    let first = |k: usize, i: usize| if i == 0 { entry(k, 0) } else { format!("p{k}b{i}") };
    if let Some(((k0, i0), rest)) = starts.split_first() {
        let mut d = Decide::when(&format!("case.step == {}", k0 * 100 + i0), &first(*k0, *i0));
        for (k, i) in rest {
            d = d.or_when(&format!("case.step == {}", k * 100 + i), &first(*k, *i));
        }
        p = p.decide("entry", d.otherwise(&entry(0, 0)));
    }
    let mut asks = false;
    for (si, seg) in flow.segments.iter().enumerate() {
        let n = seg.blocks.len();
        for (i, b) in seg.blocks.iter().enumerate() {
            if guarded(si, i) {
                let g = format!("p{si}b{i}g");
                p = p
                    .command_named(
                        &g,
                        "item.RequestBlock",
                        Send::aggregate("case.item").data([
                            ("block", value(&format!("{}__guard", b.id))),
                            ("block_type", value(&"guard")),
                            ("settings", value(&json!({ "before": b.id }))),
                        ]),
                    )
                    .wait_named(&format!("{g}_done"), "BlockCompleted", Wait::key("aggregate_id").data([("outcome", "data.outcome")]).timeout("2m", &format!("{g}_late")))
                    .decide(&format!("{g}_route"), Decide::when(&format!("case.outcome == {}", outcome::FAILED), "failed").otherwise(&format!("p{si}b{i}")))
                    .command_named(&format!("{g}_late"), "item.MarkLate", Send::aggregate("case.item").data([("block", value(&format!("{}__guard", b.id)))]).next("late"));
            }
            // A skill step runs its skill's block with the skill's settings and its own on top.
            let (kind, settings) = crate::skills::resolve(b)?;
            // A block app's type may not be known yet while Zetlyn starts: its defaults then.
            let t = block_type(&kind).unwrap_or_else(|| BlockType {
                kind: kind.clone(),
                name: kind.clone(),
                does: String::new(),
                input: "-".into(),
                output: "-".into(),
                asks: false,
                timeout: "10m".into(),
                origin: "app".into(),
                settings: json!({}),
                group: String::new(),
                effects: None,
            });
            let timeout = if t.timeout == "-" { "10m".to_string() } else { t.timeout.clone() };
            let name = format!("p{si}b{i}");
            let next = if i + 1 < n { entry(si, i + 1) } else { "finish".into() };
            p = p
                .command_named(
                    &name,
                    "item.RequestBlock",
                    Send::aggregate("case.item").data([
                        ("block", value(&b.id)),
                        ("block_type", value(&kind)),
                        ("settings", value(&settings)),
                    ]),
                )
                .wait_named(
                    &format!("{name}_done"),
                    "BlockCompleted",
                    Wait::key("aggregate_id").data([("outcome", "data.outcome")]).timeout(&timeout, &format!("{name}_late")),
                );
            let mut route = Decide::when(&format!("case.outcome == {}", outcome::DROP), "dropped")
                .or_when(&format!("case.outcome == {}", outcome::SPLIT), "split")
                .or_when(&format!("case.outcome == {}", outcome::FAILED), "failed");
            if t.asks {
                asks = true;
                route = route.or_when(&format!("case.outcome == {}", outcome::ASK), &format!("{name}_ask"));
            }
            p = p.decide(&format!("{name}_route"), route.otherwise(&next));
            if t.asks {
                p = p
                    .wait_named(
                        &format!("{name}_ask"),
                        "ItemAnswered",
                        Wait::key("aggregate_id").data([("take", "data.take")]).timeout("30d", "unanswered"),
                    )
                    .decide(&format!("{name}_answer"), Decide::when("case.take == false", "declined").otherwise(&next));
            }
            p = p.command_named(
                &format!("{name}_late"),
                "item.MarkLate",
                Send::aggregate("case.item").data([("block", value(&b.id))]).next("late"),
            );
        }
    }
    p = p
        .command_named("finish", "item.FinishItem", Send::aggregate("case.item").next("done"))
        .end("done").end("dropped").end("split").end("failed").end("late").end("stopped")
        // You stop a run: the case ends at once, whatever step it is at.
        .cancel_on_named("ItemStopped", "aggregate_id", "stopped");
    if asks {
        p = p.end("declined").end("unanswered");
    }
    Ok(p)
}

/// Registers the process of a mandate's flow (a changed flow becomes a new version).
pub async fn register(z: &Zetlyn, mandate: &str, flow: &Flow) -> Result<(), kernable::BoxError> {
    let p = compile(mandate, flow)?;
    let r = z.kernable.register_process(&p).await?;
    if r.new {
        println!("flow: {} version {}", r.name, r.version);
    }
    Ok(())
}

// ---------- the item aggregate ----------

#[derive(Clone, Serialize, Deserialize)]
pub struct ItemEntered {
    pub mandate: String,
    pub segment: String,
    /// The part of the flow it enters at (0: the first).
    #[serde(default)]
    pub part: usize,
    /// `mail`, `file`, …
    pub kind: String,
    /// What the item is: the mail's details, a file's key and name, …
    pub data: Value,
    /// The item it came from.
    #[serde(default)]
    pub parent: Option<String>,
    /// Unix seconds.
    pub at: i64,
    /// The block in its part it starts at (0: the part's first): a new attempt starts where the
    /// one before stopped.
    #[serde(default)]
    pub from: usize,
    /// The attempt before this one ("Try again").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retry_of: Option<String>,
    /// Your approvals of held steps this attempt carries ("Allow this once"): only you give them,
    /// never a block (they are not part of the item's data).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub approved: Vec<crate::effects::StepApproval>,
}

/// An item tried again: the new attempt's id.
#[derive(Clone, Serialize, Deserialize)]
pub struct ItemRetried {
    pub attempt: String,
    pub at: i64,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct BlockRequested {
    pub block: String,
    pub block_type: String,
    #[serde(default)]
    pub settings: Value,
    pub mandate: String,
    pub kind: String,
    /// The item's data so far, so a block needs nothing else.
    pub data: Value,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct BlockCompleted {
    pub block: String,
    pub outcome: i64,
    /// Merged into the item's data.
    #[serde(default)]
    pub data: Value,
    /// A line for you: what the block did or why it failed.
    #[serde(default)]
    pub note: String,
    /// For debugging, not merged into the item: e.g. the model calls behind this step.
    #[serde(default, skip_serializing_if = "Value::is_null")]
    pub debug: Value,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct ItemAnswered {
    pub take: bool,
    /// `you` or `rule`.
    pub by: String,
    #[serde(default)]
    pub always: bool,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct BlockLate {
    pub block: String,
}

#[derive(Clone, Default, Serialize, Deserialize)]
struct Item {
    stopped: bool,
    deleted: bool,
    entered: bool,
    mandate: String,
    kind: String,
    data: Value,
    /// The block requested and not completed yet.
    running: Option<String>,
    asking: bool,
    answered: bool,
    approved: Vec<crate::effects::StepApproval>,
    /// The step the gate holds back, until the run ends with it.
    held: Option<BlockHeld>,
}

/// A step the never-alone gate held back (see `effects`): the run ends as "held back".
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct BlockHeld {
    pub block: String,
    pub block_type: String,
    pub why: String,
    #[serde(default)]
    pub effects: Vec<String>,
    /// "Allow this once" can let it through (pay, sign, delete); not for sending or unnamed effects.
    pub can_allow: bool,
    pub fingerprint: String,
}

/// Sent by the flow's process, whose data has the wire names (`blockType`).
#[derive(Deserialize)]
struct RequestBlock {
    block: String,
    #[serde(alias = "blockType")]
    block_type: String,
    #[serde(default)]
    settings: Value,
}

fn merge(into: &mut Value, from: &Value) {
    if let (Some(a), Some(b)) = (into.as_object_mut(), from.as_object()) {
        for (k, v) in b {
            // What a block split off goes on as items of their own (see the step's output), not
            // into the data of the item that split.
            if k == "items" {
                continue;
            }
            a.insert(k.clone(), v.clone());
        }
    }
}

pub fn register_domain(d: &Domain) {
    let item = d.aggregate("item", Item::default());
    item.apply("ItemEntered", |s, e: ItemEntered, _evt, _ctx| {
        s.entered = true;
        s.mandate = e.mandate;
        s.kind = e.kind;
        s.data = e.data;
        s.approved = e.approved;
    });
    item.apply("BlockRequested", |s, e: BlockRequested, _evt, _ctx| s.running = Some(e.block));
    item.apply("BlockCompleted", |s, e: BlockCompleted, _evt, _ctx| {
        s.running = None;
        s.held = None;
        merge(&mut s.data, &e.data);
        s.asking = e.outcome == outcome::ASK;
    });
    item.apply("ItemAnswered", |s, _e: ItemAnswered, _evt, _ctx| {
        s.asking = false;
        s.answered = true;
    });
    item.apply("BlockLate", |s, _e: BlockLate, _evt, _ctx| s.running = None);
    item.apply("BlockHeld", |s, e: BlockHeld, _evt, _ctx| s.held = Some(e));

    item.command("EnterItem", |s, e: ItemEntered, _cmd, _ctx| {
        if s.entered {
            return Err(Rejected::new("item exists").code("exists"));
        }
        let start = entered_event(&e.mandate);
        // `step` says where the case starts: part · 100 + the block in the part.
        Ok(vec![NewEvent::new("ItemEntered", e.clone()), NewEvent::new(&start, json!({ "part": e.part, "step": e.part * 100 + e.from }))])
    });
    item.command("RequestBlock", |s, r: RequestBlock, _cmd, _ctx| {
        if !s.entered {
            return Err(Rejected::new("no such item"));
        }
        // The never-alone gate: before the block's own request is written, so no block ever sees
        // a step it holds back.
        let gate = crate::effects::check(&r.block, &r.block_type, &r.settings, &s.data, &s.approved);
        let e = BlockRequested {
            block: r.block.clone(),
            block_type: r.block_type.clone(),
            settings: r.settings,
            mandate: s.mandate.clone(),
            kind: s.kind.clone(),
            data: s.data.clone(),
        };
        match gate {
            crate::effects::Gate::Go => Ok(vec![NewEvent::new("BlockRequested", e.clone()), NewEvent::new(&requested_event(&r.block_type), e)]),
            crate::effects::Gate::Held { why, effects, can_allow, fingerprint } => {
                let h = BlockHeld { block: r.block, block_type: r.block_type, why, effects, can_allow, fingerprint };
                Ok(vec![NewEvent::new("BlockRequested", e), NewEvent::new("BlockHeld", h)])
            }
        }
    });
    item.command("CompleteBlock", |s, e: BlockCompleted, _cmd, _ctx| {
        if s.running.as_deref() != Some(e.block.as_str()) {
            return Err(Rejected::new("this block is not running for the item").code("not_running"));
        }
        if !(outcome::NEXT..=outcome::ASK).contains(&e.outcome) {
            return Err(Rejected::new("unknown outcome"));
        }
        // Only the gate says a step was held back (a block cannot fake it).
        if s.held.is_some() || !e.data["held"].is_null() {
            return Err(Rejected::new("only the gate holds a step back"));
        }
        Ok(vec![NewEvent::new("BlockCompleted", e)])
    });
    // The held step ends the run, with what the gate said (from the item, not from the caller).
    item.command("HoldBlock", |s, _e: Value, _cmd, _ctx| {
        let Some(h) = s.held.clone() else { return Err(Rejected::new("nothing is held").code("not_running")) };
        if s.running.as_deref() != Some(h.block.as_str()) {
            return Err(Rejected::new("this block is not running for the item").code("not_running"));
        }
        let note = format!("held back: {}", h.why);
        let block = h.block.clone();
        Ok(vec![NewEvent::new("BlockCompleted", BlockCompleted { block, outcome: outcome::FAILED, data: json!({ "held": h }), note, debug: Value::Null })])
    });
    d.reactor("gate").on("BlockHeld", |h: BlockHeld, evt, ctx| {
        let item = evt.aggregate_id.clone();
        async move {
            let cmd = Submit::new(WORK, "item", &item, "HoldBlock").id(format!("held-{item}-{}", h.block)).data(json!({}));
            match ctx.submit(cmd).await {
                Ok(_) | Err(kernable::Error::NotSettled(_)) => Ok(()),
                Err(kernable::Error::Rejected(r)) if r.code == "not_running" => Ok(()),
                Err(e) => Err(e.into()),
            }
        }
    });
    item.command("AnswerItem", |s, e: ItemAnswered, _cmd, _ctx| {
        if !s.asking {
            return Err(Rejected::new(if s.answered { "already answered" } else { "this item does not wait for you" }).code("not_asking"));
        }
        if !matches!(e.by.as_str(), "you" | "rule" | "closed") {
            return Err(Rejected::new("answered by you, a rule, or because the task was deleted"));
        }
        Ok(vec![NewEvent::new("ItemAnswered", e)])
    });
    item.apply("ItemFinished", |_s, _e: Value, _evt, _ctx| {});
    item.command("FinishItem", |_s, _e: Value, _cmd, _ctx| Ok(vec![NewEvent::new("ItemFinished", json!({}))]));
    item.apply("ItemStopped", |s, _e: Value, _evt, _ctx| {
        s.stopped = true;
        s.running = None;
        s.asking = false;
    });
    item.apply("ItemDeleted", |s, _e: Value, _evt, _ctx| s.deleted = true);
    item.command("StopItem", |s, e: Value, _cmd, _ctx| {
        if !s.entered || s.deleted {
            return Err(Rejected::new("no such run"));
        }
        if s.stopped {
            return Ok(vec![]);
        }
        Ok(vec![NewEvent::new("ItemStopped", e)])
    });
    item.command("DeleteItem", |s, e: Value, _cmd, _ctx| {
        if !s.entered || s.deleted {
            return Err(Rejected::new("no such run"));
        }
        if s.running.is_some() || s.asking {
            return Err(Rejected::new("this run is still going: stop it first").code("running"));
        }
        Ok(vec![NewEvent::new("ItemDeleted", e)])
    });
    item.command("MarkLate", |_s, e: BlockLate, _cmd, _ctx| Ok(vec![NewEvent::new("BlockLate", e)]));
    item.apply("ItemRetried", |_s, _e: ItemRetried, _evt, _ctx| {});
    item.command("MarkRetried", |s, e: ItemRetried, _cmd, _ctx| {
        if !s.entered || s.deleted {
            return Err(Rejected::new("no such run"));
        }
        if s.running.is_some() || s.asking {
            return Err(Rejected::new("this run is still going").code("running"));
        }
        Ok(vec![NewEvent::new("ItemRetried", e)])
    });

    // ---------- the read model: items and counts per block ----------
    let view: Arc<Mutex<Items>> = Arc::default();
    let rm = d.read_model("items");
    let v = Arc::clone(&view);
    rm.on("ItemEntered", move |e: ItemEntered, evt, _ctx| {
        let mut g = v.lock().unwrap();
        g.seq += 1;
        let seq = g.seq;
        g.items.insert(
            evt.aggregate_id.clone(),
            ItemView {
                id: evt.aggregate_id.clone(),
                mandate: e.mandate,
                segment: e.segment,
                kind: e.kind,
                data: e.data,
                parent: e.parent,
                at: e.at,
                seq,
                status: "running".into(),
                block: None,
                history: vec![],
                pending: None,
            },
        );
        async { Ok(()) }
    });
    let v = Arc::clone(&view);
    rm.on("BlockRequested", move |e: BlockRequested, evt, _ctx| {
        if let Some(i) = v.lock().unwrap().items.get_mut(&evt.aggregate_id) {
            i.block = Some(e.block);
            i.status = "running".into();
            i.pending = Some(json!({ "settings": e.settings, "data": e.data }));
        }
        async { Ok(()) }
    });
    let v = Arc::clone(&view);
    rm.on("BlockCompleted", move |e: BlockCompleted, evt, _ctx| {
        let mut g = v.lock().unwrap();
        if let Some(i) = g.items.get_mut(&evt.aggregate_id) {
            merge(&mut i.data, &e.data);
            i.status = match e.outcome {
                outcome::FAILED if e.data["held"].is_object() => "held back",
                outcome::ASK => "waiting",
                outcome::DROP => "sorted out",
                outcome::SPLIT => "split",
                outcome::FAILED => "failed",
                _ => "running",
            }
            .into();
            let input = i.pending.take().unwrap_or(Value::Null);
            i.history.push(Step {
                block: e.block.clone(),
                outcome: e.outcome,
                note: e.note.clone(),
                input,
                output: e.data.clone(),
                debug: e.debug.clone(),
                at: evt.created_at.0,
            });
            let key = (i.mandate.clone(), e.block.clone());
            *g.counts.entry(key).or_default().entry(outcome::name(e.outcome).to_string()).or_default() += 1;
        }
        async { Ok(()) }
    });
    let v = Arc::clone(&view);
    rm.on("ItemAnswered", move |e: ItemAnswered, evt, _ctx| {
        if let Some(i) = v.lock().unwrap().items.get_mut(&evt.aggregate_id) {
            i.status = if e.take { "running" } else { "declined" }.into();
            i.history.push(Step {
                input: Value::Null,
                output: Value::Null,
                debug: Value::Null,
                at: evt.created_at.0,
                block: i.block.clone().unwrap_or_default(),
                outcome: -1,
                note: format!(
                    "{} by {}",
                    if e.take { "taken" } else { "not needed" },
                    match e.by.as_str() {
                        "rule" => "sender rule",
                        "closed" => "deleting the mandate",
                        _ => "you",
                    }
                ),
            });
        }
        async { Ok(()) }
    });
    let v = Arc::clone(&view);
    rm.on("ItemFinished", move |_e: Value, evt, _ctx| {
        if let Some(i) = v.lock().unwrap().items.get_mut(&evt.aggregate_id) {
            i.status = "done".into();
            i.block = None;
        }
        async { Ok(()) }
    });
    let v = Arc::clone(&view);
    rm.on("ItemStopped", move |_e: Value, evt, _ctx| {
        if let Some(i) = v.lock().unwrap().items.get_mut(&evt.aggregate_id) {
            i.status = "stopped".into();
            i.block = None;
            i.pending = None;
            i.history.push(Step { block: String::new(), outcome: -1, note: "stopped by you".into(), input: Value::Null, output: Value::Null, debug: Value::Null, at: evt.created_at.0 });
        }
        async { Ok(()) }
    });
    let v = Arc::clone(&view);
    rm.on("ItemRetried", move |e: ItemRetried, evt, _ctx| {
        if let Some(i) = v.lock().unwrap().items.get_mut(&evt.aggregate_id) {
            i.status = "retried".into();
            if let Some(o) = i.data.as_object_mut() {
                o.insert("retried_as".into(), json!(e.attempt));
            }
            i.history.push(Step { block: String::new(), outcome: -1, note: "tried again".into(), input: Value::Null, output: Value::Null, debug: Value::Null, at: evt.created_at.0 });
        }
        async { Ok(()) }
    });
    let v = Arc::clone(&view);
    rm.on("ItemDeleted", move |_e: Value, evt, _ctx| {
        v.lock().unwrap().items.remove(&evt.aggregate_id);
        async { Ok(()) }
    });
    let v = Arc::clone(&view);
    rm.on("BlockLate", move |e: BlockLate, evt, _ctx| {
        if let Some(i) = v.lock().unwrap().items.get_mut(&evt.aggregate_id) {
            i.status = "late".into();
            i.history.push(Step { block: e.block, outcome: -1, note: "did not answer in time".into(), input: Value::Null, output: Value::Null, debug: Value::Null, at: evt.created_at.0 });
        }
        async { Ok(()) }
    });
    let v = Arc::clone(&view);
    rm.on("MandateDeleted", move |_e: Value, evt, _ctx| {
        let mut g = v.lock().unwrap();
        g.items.retain(|_, i| i.mandate != evt.aggregate_id);
        g.counts.retain(|(m, _), _| m != &evt.aggregate_id);
        async { Ok(()) }
    });
    let v = Arc::clone(&view);
    rm.query("Items", move |q: ItemsQuery, _qry, _ctx| {
        let g = v.lock().unwrap();
        let mut list: Vec<ItemView> = g
            .items
            .values()
            .filter(|i| q.mandate.as_ref().is_none_or(|m| &i.mandate == m))
            .filter(|i| q.status.as_ref().is_none_or(|s| &i.status == s))
            .filter(|i| q.id.as_ref().is_none_or(|s| &i.id == s))
            .filter(|i| q.kind.as_ref().is_none_or(|s| &i.kind == s))
            .cloned()
            .collect();
        list.sort_by(|a, b| (b.at, b.seq).cmp(&(a.at, a.seq)));
        async move { Ok(crate::domain::pack(serde_json::to_value(list)?)) }
    });
    let v = Arc::clone(&view);
    rm.query("BlockRuns", move |q: Value, _qry, _ctx| {
        let g = v.lock().unwrap();
        let mandate = q["mandate"].as_str().unwrap_or("").to_string();
        let block = q["block"].as_str().unwrap_or("").to_string();
        let mut runs: Vec<Value> = g
            .items
            .values()
            .filter(|i| i.mandate == mandate)
            .flat_map(|i| {
                let title = i.data["title"].as_str().or(i.data["subject"].as_str()).or(i.data["name"].as_str()).unwrap_or(&i.id).to_string();
                let id = i.id.clone();
                i.history.iter().filter(|s| s.block == block && s.outcome >= 0).map(move |s| json!({ "item": id, "title": title, "step": s })).collect::<Vec<_>>()
            })
            .collect();
        runs.sort_by(|a, b| b["step"]["at"].as_i64().cmp(&a["step"]["at"].as_i64()));
        runs.truncate(20);
        async move { Ok(crate::domain::pack(json!(runs))) }
    });
    let v = Arc::clone(&view);
    rm.query("BlockCounts", move |q: ItemsQuery, _qry, _ctx| {
        let g = v.lock().unwrap();
        let mut out: BTreeMap<String, BTreeMap<String, usize>> = BTreeMap::new();
        for ((m, b), c) in &g.counts {
            if q.mandate.as_ref().is_none_or(|x| x == m) {
                out.insert(b.clone(), c.clone());
            }
        }
        let waiting = g.items.values().filter(|i| i.status == "waiting" && q.mandate.as_ref().is_none_or(|x| x == &i.mandate)).count();
        async move { Ok(json!({ "blocks": out, "waiting": waiting })) }
    });
}

#[derive(Default)]
struct Items {
    items: BTreeMap<String, ItemView>,
    /// The order items came in: newest first among those of the same second.
    seq: u64,
    /// (mandate, block) → outcome → count.
    counts: BTreeMap<(String, String), BTreeMap<String, usize>>,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct ItemView {
    pub id: String,
    pub mandate: String,
    pub segment: String,
    pub kind: String,
    pub data: Value,
    pub parent: Option<String>,
    pub at: i64,
    /// The order it came in (not shown): breaks ties between items of the same second.
    #[serde(skip)]
    pub seq: u64,
    /// `running`, `waiting`, `sorted out`, `split`, `failed`, `declined`, `late`, `done`.
    pub status: String,
    pub block: Option<String>,
    pub history: Vec<Step>,
    /// What the running block was given (until it answers).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pending: Option<Value>,
}

/// One step of an item: the block, what it was given, what it gave back, and for debugging what
/// it did (e.g. the model calls).
#[derive(Clone, Serialize, Deserialize)]
pub struct Step {
    pub block: String,
    pub outcome: i64,
    pub note: String,
    #[serde(default)]
    pub input: Value,
    #[serde(default)]
    pub output: Value,
    #[serde(default)]
    pub debug: Value,
    /// Milliseconds.
    #[serde(default)]
    pub at: i64,
}

#[derive(Deserialize, Default)]
struct ItemsQuery {
    #[serde(default)]
    mandate: Option<String>,
    #[serde(default)]
    status: Option<String>,
    #[serde(default)]
    id: Option<String>,
    #[serde(default)]
    kind: Option<String>,
}

pub async fn items(z: &Zetlyn, q: Value) -> Result<Vec<ItemView>, kernable::BoxError> {
    Ok(serde_json::from_value(crate::domain::ask(&z.kernable, Query::new(WORK, "Items").data(q)).await?)?)
}

pub async fn counts(z: &Zetlyn, mandate: &str) -> Result<Value, kernable::BoxError> {
    Ok(crate::domain::ask(&z.kernable, Query::new(WORK, "BlockCounts").data(json!({ "mandate": mandate }))).await?)
}

/// Enters an item into the first segment of a mandate's flow. `Ok(false)` if it was there.
pub async fn enter(z: &Zetlyn, id: &str, e: &ItemEntered) -> Result<bool, kernable::BoxError> {
    match z.submit(Submit::new(WORK, "item", id, "EnterItem").data(e)).await? {
        Outcome::Committed(_) => Ok(true),
        Outcome::Rejected(r) if r.code == "exists" => Ok(false),
        Outcome::Rejected(r) => Err(r.message.into()),
    }
}

/// Tries an item again that failed, was late or was stopped: a new attempt (`<id>~2`, `~3`, …)
/// with its data, starting at the block where it stopped, in the flow as it is now. The new
/// attempt's id.
pub async fn retry(z: &Zetlyn, id: &str) -> Result<String, kernable::BoxError> {
    retry_with(z, id, vec![]).await
}

/// "Allow this once": a held-back run is tried again with your approval of exactly the step and
/// content that was held (its fingerprint). If the content changed meanwhile, it is held again.
pub async fn allow_once(z: &Zetlyn, id: &str) -> Result<String, kernable::BoxError> {
    let i = items(z, json!({ "id": id })).await?.into_iter().next().ok_or("no such run")?;
    let held = &i.data["held"];
    if i.status != "held back" || !held.is_object() {
        return Err("this run was not held back".into());
    }
    if held["can_allow"].as_bool() != Some(true) {
        return Err(held["why"].as_str().unwrap_or("this cannot be allowed").to_string().into());
    }
    let now = crate::clock::system_now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    let a = crate::effects::StepApproval { block: held["block"].as_str().unwrap_or("").into(), fingerprint: held["fingerprint"].as_str().unwrap_or("").into(), at: now };
    retry_with(z, id, vec![a]).await
}

async fn retry_with(z: &Zetlyn, id: &str, approved: Vec<crate::effects::StepApproval>) -> Result<String, kernable::BoxError> {
    let all = items(z, json!({})).await?;
    let i = all.iter().find(|x| x.id == id).ok_or("no such run")?;
    if !matches!(i.status.as_str(), "failed" | "late" | "stopped" | "held back") {
        return Err(format!("only failed, late, stopped or held-back runs are tried again (this one is {})", i.status).into());
    }
    let flow = crate::domain::flow(z, &i.mandate).await?.ok_or("this mandate has no flow")?;
    if !missing(&flow).is_empty() {
        return Err("the flow waits for a block to be approved".into());
    }
    let part = flow.segments.iter().position(|s| s.id == i.segment).ok_or("its part of the flow is gone: start a new run")?;
    let seg = &flow.segments[part];
    // The block it stopped at: the one that failed or was late, else the one after the last that passed.
    let stuck = i.history.iter().rev().find(|s| s.outcome == outcome::FAILED || (s.outcome == -1 && s.note.contains("in time"))).map(|s| s.block.clone()).or(i.block.clone());
    let from = match stuck.and_then(|b| seg.blocks.iter().position(|x| x.id == b)) {
        Some(p) => p,
        None => i.history.iter().rev().filter(|s| s.outcome >= 0).find_map(|s| seg.blocks.iter().position(|x| x.id == s.block)).map(|p| p + 1).unwrap_or(0).min(seg.blocks.len().saturating_sub(1)),
    };
    let base = id.split('~').next().unwrap_or(id);
    let n = (2..).find(|n| !all.iter().any(|x| x.id == format!("{base}~{n}"))).unwrap_or(2);
    let attempt = format!("{base}~{n}");
    let mut data = i.data.clone();
    if let Some(o) = data.as_object_mut() {
        for k in ["model_error", "error", "retried_as", "held"] {
            o.remove(k);
        }
        o.insert("attempt".into(), json!(n));
    }
    let now = crate::clock::system_now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    let e = ItemEntered { mandate: i.mandate.clone(), segment: seg.id.clone(), part, kind: i.kind.clone(), data, parent: i.parent.clone(), at: now, from, retry_of: Some(id.into()), approved };
    enter(z, &attempt, &e).await?;
    let mark = ItemRetried { attempt: attempt.clone(), at: now };
    match z.submit(Submit::new(WORK, "item", id, "MarkRetried").data(&mark)).await? {
        Outcome::Committed(_) => Ok(attempt),
        Outcome::Rejected(r) => Err(r.message.into()),
    }
}

/// Your answer to an item that waits for you (or a rule's).
pub async fn answer(z: &Zetlyn, id: &str, a: &ItemAnswered) -> Result<(), kernable::BoxError> {
    match z.submit(Submit::new(WORK, "item", id, "AnswerItem").data(a)).await? {
        Outcome::Committed(_) => Ok(()),
        Outcome::Rejected(r) => Err(r.message.into()),
    }
}

#[cfg(test)]
mod process_tests {
    use super::*;

    fn seg(id: &str, input: &str, name: Option<&str>) -> Segment {
        let mut s: Segment = serde_json::from_value(json!({ "id": id, "input": input, "blocks": [] })).unwrap();
        s.name = name.map(String::from);
        s
    }

    #[test]
    fn named_parts_start_processes_and_things_split_off_stay_in_theirs() {
        let one = Flow { segments: vec![seg("a", "tick", None), seg("b", "record", None)] };
        assert_eq!(processes(&one), vec![ProcessSpan { start: 0, end: 2, name: "Main".into() }]);
        assert_eq!(next_part(&one, 0), Some(1));
        let two = Flow { segments: vec![seg("daily", "tick", Some("Daily report")), seg("each", "record", None), seg("earn", "tick", Some("Earnings")), seg("e2", "record", None)] };
        let p = processes(&two);
        assert_eq!(p.iter().map(|x| (x.start, x.end, x.name.as_str())).collect::<Vec<_>>(), vec![(0, 2, "Daily report"), (2, 4, "Earnings")]);
        assert_eq!(next_part(&two, 1), None, "the last part of a process does not hand on to the next process");
        assert_eq!(next_part(&two, 2), Some(3));
        assert_eq!(starts(&two).iter().map(|(i, s)| (*i, s.id.as_str())).collect::<Vec<_>>(), vec![(0, "daily"), (2, "earn")]);
        let mut fri = seg("w", "tick", Some("Weekly"));
        fri.days = Some("fri".into());
        // 2027-01-01 is a Friday: day 20819 since 1970-01-01.
        assert!(runs_on(&fri, 20819) && !runs_on(&fri, 20820));
        assert_eq!(days_words(&fri), "Fridays");
        assert_eq!(days_of("Mo, Mi, Freitag").unwrap(), vec![0, 2, 4]);
        assert!(days_of("someday").is_err());
        fri.days = Some("mon,wed,fri".into());
        assert_eq!(days_words(&fri), "Mon, Wed and Fri");
        let beside = Flow { segments: vec![seg("m", "mail", None), seg("f", "folder", None)] };
        assert_eq!(processes(&beside).len(), 1, "a folder beside the mail, without a name, is not a process of its own");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(id: &str, parent: Option<&str>, status: &str, at: i64) -> ItemView {
        ItemView {
            id: id.into(),
            mandate: "m".into(),
            segment: "s".into(),
            kind: "record".into(),
            data: json!({}),
            parent: parent.map(String::from),
            at,
            seq: 0,
            status: status.into(),
            block: None,
            history: vec![],
            pending: None,
        }
    }

    #[test]
    fn only_old_finished_runs_are_cleaned_up() {
        let all = vec![
            item("old", None, "split", 100),
            item("old-a", Some("old"), "done", 110),
            item("busy", None, "split", 100),
            item("busy-a", Some("busy"), "waiting", 110),
            item("late-child", None, "split", 100),
            item("late-child-a", Some("late-child"), "done", 900),
            item("new", None, "done", 900),
        ];
        assert_eq!(finished_runs(&all, "m", Some(500)), vec!["old"]);
        assert_eq!(finished_runs(&all, "m", None), vec!["old", "late-child", "new"]);
        assert!(finished_runs(&all, "other", None).is_empty());
    }

    #[test]
    fn the_invoice_flow_compiles_to_valid_models() {
        let p = compile("incoming-invoices", &invoice_flow()).unwrap();
        let m = p.model().unwrap();
        assert_eq!(m["name"], "work.flow-incoming-invoices");
        let t = compile("tender-watch", &tender_flow("Fits?", None)).unwrap();
        assert_eq!(t.model().unwrap()["name"], "work.flow-tender-watch");
    }

    #[test]
    fn proposed_flows_are_checked() {
        let ok: FlowDraft = serde_json::from_value(json!({ "segments": [
            { "input": "tick", "every_minutes": 60, "blocks": [ { "type": "model_sort", "settings": { "question": "Fits?" } } ] }
        ] })).unwrap();
        let f = validate(&ok).unwrap();
        assert_eq!(f.segments[0].every_minutes, Some(60));
        assert_eq!(f.segments[0].blocks[0].settings["question"], "Fits?");
        let bad: FlowDraft = serde_json::from_value(json!({ "segments": [ { "input": "record", "blocks": [ { "type": "keep" } ] } ] })).unwrap();
        assert!(validate(&bad).is_err(), "must start from mail or a schedule");
        let each_late: FlowDraft = serde_json::from_value(json!({ "segments": [ { "input": "tick", "blocks": [ { "type": "model_sort", "settings": { "question": "Fits?" } }, { "type": "for_each", "settings": { "values": "a, b" } } ] }, { "input": "each", "blocks": [ { "type": "keep" } ] } ] })).unwrap();
        assert!(validate(&each_late).unwrap_err().contains("setting of the schedule"));
        let unknown: FlowDraft = serde_json::from_value(json!({ "segments": [ { "input": "tick", "blocks": [ { "type": "teleport" } ] } ] })).unwrap();
        assert!(validate(&unknown).unwrap_err().contains("teleport"));
        let invoices = validate(&draft(&invoice_flow())).unwrap();
        assert_eq!(invoices.segments.len(), 2);
    }

    #[test]
    fn names_are_plain() {
        assert_eq!(entered_event("Rechnungsübersicht-2"), "ItemEntered_rechnungs_bersicht_2");
        assert_eq!(process_name("incoming-invoices"), "flow-incoming-invoices");
    }
}

pub async fn block_runs(z: &Zetlyn, mandate: &str, block: &str) -> Result<Value, kernable::BoxError> {
    Ok(crate::domain::ask(&z.kernable, Query::new(WORK, "BlockRuns").data(json!({ "mandate": mandate, "block": block }))).await?)
}

/// The statuses of a run that is still going.
fn going(status: &str) -> bool {
    matches!(status, "running" | "waiting")
}

/// You stop a run, and what it split off that is still going.
pub async fn stop(z: &Zetlyn, id: &str) -> Result<usize, kernable::BoxError> {
    let all = items(z, json!({})).await?;
    let mut ids = vec![id.to_string()];
    let mut i = 0;
    while i < ids.len() {
        let parent = ids[i].clone();
        ids.extend(all.iter().filter(|x| x.parent.as_deref() == Some(parent.as_str())).map(|x| x.id.clone()));
        i += 1;
    }
    let mut n = 0;
    for x in all.iter().filter(|x| ids.contains(&x.id) && going(&x.status)) {
        match z.submit(Submit::new(WORK, "item", &x.id, "StopItem").data(json!({ "by": "you" }))).await? {
            Outcome::Committed(_) => n += 1,
            Outcome::Rejected(r) => return Err(r.message.into()),
        }
    }
    Ok(n)
}

/// You delete finished runs from the list (a run and what it split off); the log keeps them.
/// The mandate's runs that are finished, together with everything they split off: the roots of
/// trees where nothing is running or waiting. With `before`, only trees where nothing happened
/// since then (unix seconds).
pub fn finished_runs(all: &[ItemView], mandate: &str, before: Option<i64>) -> Vec<String> {
    let mut out = vec![];
    for root in all.iter().filter(|i| i.mandate == mandate && i.parent.is_none()) {
        let mut tree = vec![root];
        let mut k = 0;
        while k < tree.len() {
            let p = tree[k].id.as_str();
            tree.extend(all.iter().filter(|x| x.parent.as_deref() == Some(p)));
            k += 1;
        }
        if tree.iter().any(|x| going(&x.status)) {
            continue;
        }
        // The last thing that happened in the tree: its newest step, else its start.
        let last = tree.iter().map(|x| x.history.iter().map(|s| s.at / 1000).max().unwrap_or(x.at).max(x.at)).max().unwrap_or(root.at);
        if before.is_none_or(|b| last < b) {
            out.push(root.id.clone());
        }
    }
    out
}

/// Deletes finished runs older than each mandate keeps them (Settings; 30 days unless set).
pub async fn clean_up(z: &Zetlyn, day_seconds: i64) -> Result<usize, kernable::BoxError> {
    let o = crate::domain::overview(z).await?;
    let all = items(z, json!({})).await?;
    let now = crate::clock::system_now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    let mut n = 0;
    for (id, m) in o["mandates"].as_object().into_iter().flatten() {
        let days = m["keep_runs_days"].as_i64().unwrap_or(i64::from(crate::domain::KEEP_RUNS_DAYS));
        if days == 0 {
            continue;
        }
        let old = finished_runs(&all, id, Some(now - days * day_seconds));
        if !old.is_empty() {
            n += delete_by(z, &old, "clean-up").await?;
        }
    }
    Ok(n)
}

/// Cleans up every hour (the first time a minute after the start).
/// `ZETLYN_DAY_SECONDS` shortens a day, for trying it out.
pub fn start_clean_up(z: Zetlyn) {
    let day: i64 = std::env::var("ZETLYN_DAY_SECONDS").ok().and_then(|s| s.parse().ok()).unwrap_or(86_400);
    let every = if day < 86_400 { (day / 2).clamp(5, 3600) as u64 } else { 3600 };
    tokio::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_secs(every.min(60))).await;
        loop {
            match clean_up(&z, day).await {
                Ok(n) if n > 0 => eprintln!("clean-up: {n} finished run item(s) deleted"),
                Err(e) => eprintln!("clean-up: {e}"),
                _ => {}
            }
            tokio::time::sleep(std::time::Duration::from_secs(every)).await;
        }
    });
}

pub async fn delete(z: &Zetlyn, ids: &[String]) -> Result<usize, kernable::BoxError> {
    delete_by(z, ids, "you").await
}

async fn delete_by(z: &Zetlyn, ids: &[String], by: &str) -> Result<usize, kernable::BoxError> {
    let all = items(z, json!({})).await?;
    let mut todo: Vec<String> = ids.to_vec();
    let mut i = 0;
    while i < todo.len() {
        let parent = todo[i].clone();
        todo.extend(all.iter().filter(|x| x.parent.as_deref() == Some(parent.as_str())).map(|x| x.id.clone()));
        i += 1;
    }
    if let Some(x) = all.iter().find(|x| todo.contains(&x.id) && going(&x.status)) {
        return Err(format!("“{}” is still going: stop it first", x.id).into());
    }
    let mut n = 0;
    for x in all.iter().filter(|x| todo.contains(&x.id)) {
        if let Outcome::Committed(_) = z.submit(Submit::new(WORK, "item", &x.id, "DeleteItem").data(json!({ "by": by }))).await? {
            n += 1;
        }
    }
    Ok(n)
}

/// One line of a task's description: the start of a part or one step, in plain words.
#[derive(Clone, Debug, Serialize)]
pub struct Line {
    /// `when:<part>` or `step:<block id>`.
    pub id: String,
    pub text: String,
    /// For a model step: your instructions for it (Markdown), if any.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub instructions: Option<String>,
    /// Whether the step takes instructions (a model step).
    pub guided: bool,
    /// A model step you marked: it may go to the verified outside model first (sovereign inference).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub outside: bool,
}

/// The model steps that take instructions.
pub const GUIDED: [&str; 3] = ["model_sort", "model_read", "model_write"];

/// A task's flow as text, made by code from the flow (so it is always what runs): a line for the
/// start of each part and one per step. `titles`: program names → their titles and parameters.
pub fn description(f: &Flow, titles: &std::collections::HashMap<String, (String, Vec<String>)>) -> Vec<Line> {
    let mut out = vec![];
    let s = |v: &Value, k: &str| v[k].as_str().map(str::trim).filter(|x| !x.is_empty()).map(String::from);
    for (i, seg) in f.segments.iter().enumerate() {
        let when = match seg.input.as_str() {
            "folder" => format!("With each new file in {}{}:", seg.folder.as_deref().unwrap_or("(no folder yet)"), if seg.existing { " (and those there before)" } else { "" }),
            "mail" => if seg.all_mail { "With each new mail of the area's accounts:".to_string() } else { "With each new mail with PDFs of the area's accounts:".to_string() },
            "tick" => match &seg.at {
                Some(at) => format!("{} at {at}:", days_words(seg)),
                None => {
                    let e = seg.every_minutes.unwrap_or(360);
                    if e % 1440 == 0 { format!("Every {} day(s):", e / 1440) } else if e % 60 == 0 { format!("Every {} hour(s):", e / 60) } else { format!("Every {e} minutes:") }
                }
            },
            "file" => "Then for each PDF it took:".to_string(),
            "each" => {
                let name = f.segments[..i].iter().rev().flat_map(|s| s.blocks.iter()).find(|b| b.kind == "for_each").and_then(|b| s(&b.settings, "name")).unwrap_or_else(|| "value".into());
                format!("Then for each {name}:")
            }
            "all" => "When all are done:".to_string(),
            _ if i > 0 => "Then for each thing it found:".to_string(),
            other => format!("For each {other}:"),
        };
        out.push(Line { id: format!("when:{}", seg.id), text: when, instructions: None, guided: false, outside: false });
        for b in &seg.blocks {
            let v = &b.settings;
            let only = s(v, "only_labels").map(|l| format!(" (only for: {l})")).unwrap_or_default();
            let text = match b.kind.as_str() {
                "attachments" => "Takes the mail's PDFs.".to_string(),
                "briefing" => format!("Writes your morning briefing{}.", if v["notify"].as_bool().unwrap_or(true) { " and tells you with a notification" } else { "; it waits on Today" }),
                "ask_you" => format!("Asks you: \"{}\"", s(v, "question").unwrap_or_else(|| "Take it?".into())),
                "fetch_feed" => format!(
                    "Reads {}{}.",
                    s(v, "url").unwrap_or_else(|| "(no address yet)".into()),
                    s(v, "words").map(|w| format!(", only entries that mention {w}")).unwrap_or_default()
                ),
                "run_program" => {
                    let p = s(v, "program").unwrap_or_default();
                    let (title, takes) = titles.get(&p).cloned().unwrap_or((p, vec![]));
                    let keep = s(v, "keep").map(|k| format!(" and keeps the files {k}")).unwrap_or_default();
                    if takes.is_empty() { format!("Runs \"{title}\"{keep}.") } else { format!("Runs \"{title}\" for {}{keep}.", takes.iter().map(|t| format!("{{{t}}}")).collect::<Vec<_>>().join(", ")) }
                }
                "for_each" => format!("For each {}: {}.", s(v, "name").unwrap_or_else(|| "value".into()), s(v, "values").unwrap_or_else(|| "(no values yet)".into())),
                "check_recent" => {
                    let files: Vec<String> = s(v, "files")
                        .unwrap_or_default()
                        .lines()
                        .filter_map(|l| {
                            let parts: Vec<&str> = l.split('|').map(str::trim).collect();
                            (parts.len() == 3).then(|| format!("{} ({} days)", parts[2], parts[1]))
                        })
                        .collect();
                    format!(
                        "Checks that these are recent: {}{}.",
                        if files.is_empty() { "(nothing named yet)".to_string() } else { files.join(", ") },
                        if s(v, "missing").as_deref() == Some("skip") { " (where there is none at all, it is skipped)" } else { "" }
                    )
                }
                "model_sort" => match (s(v, "labels"), s(v, "question")) {
                    (Some(l), _) if l.contains(',') => format!(
                        "The model sorts it under: {l}{}{only}.",
                        s(v, "drop").map(|d| format!("; sorted out: {d}")).unwrap_or_default()
                    ),
                    (_, q) => format!("The model judges: \"{}\"; what does not fit is sorted out{only}.", q.unwrap_or_else(|| "Is this relevant for me?".into())),
                },
                "model_read" => format!(
                    "The model reads out: {}{only}; each value is checked against the text{}.",
                    s(v, "fields").unwrap_or_default(),
                    s(v, "required").map(|r| format!(" ({r} must be there)")).unwrap_or_default()
                ),
                "model_write" => match s(v, "write").as_deref() {
                    Some("reply") => format!("The model drafts a reply{only}; nothing is sent."),
                    _ => format!("The model sums it up in {}{only}.", s(v, "length").unwrap_or_else(|| "one or two sentences".into())),
                },
                "filter" => format!(
                    "Goes on only if {} {}{}.",
                    s(v, "field").unwrap_or_default(),
                    s(v, "test").unwrap_or_default(),
                    match (s(v, "test").as_deref(), s(v, "value")) {
                        (Some("changed"), Some(k)) => format!(" (per {k})"),
                        (Some("changed" | "is new"), None) => String::new(),
                        (_, Some(x)) => format!(" {x}"),
                        (_, None) => String::new(),
                    }
                ),
                "keep" => {
                    let what = match s(v, "title") {
                        Some(t) => format!("Keeps it as \"{t}\" (a file as a document)"),
                        None => "Keeps it (a file as a document, anything else as a result)".to_string(),
                    };
                    match s(v, "open_thing") {
                        Some(k) => format!("{what} and proposes it to Your world as a {k}{only}."),
                        None => format!("{what}."),
                    }
                }
                "mcp_tool" => format!("Calls {}.{}.", s(v, "server").unwrap_or_default(), s(v, "tool").unwrap_or_default()),
                "skill" => match s(v, "skill").and_then(|id| crate::skills::get(&id)) {
                    Some(sk) => format!("Skill {}: {}.", sk.name, sk.description.trim_end_matches('.')),
                    None => format!("Skill {} (not there).", s(v, "skill").unwrap_or_default()),
                },
                other => block_type(other).map(|t| format!("{}: {}.", t.name, t.does)).unwrap_or_else(|| format!("{other} (a block that is not installed).")),
            };
            // A skill step is guided when what it runs is (a model step); its instructions are the skill's.
            let (runs, rv) = crate::skills::resolve(b).unwrap_or((b.kind.clone(), b.settings.clone()));
            let guided = GUIDED.contains(&runs.as_str());
            let instructions = if guided { s(&rv, "instructions") } else { None };
            out.push(Line { id: format!("step:{}", b.id), text, instructions, guided, outside: guided && v["outside"].as_bool() == Some(true) });
        }
    }
    out
}

/// The description as Markdown: each part's start as a heading line, the steps numbered, a
/// step's instructions indented below it.
pub fn markdown(name: &str, goal: &str, lines: &[Line]) -> String {
    let mut md = format!("# {name}\n\n{goal}\n");
    let mut n = 0;
    for l in lines {
        if l.id.starts_with("when:") {
            md.push_str(&format!("\n**{}**\n\n", l.text));
            n = 0;
        } else {
            n += 1;
            md.push_str(&format!("{n}. {}\n", l.text));
            if let Some(i) = &l.instructions {
                for line in i.lines() {
                    md.push_str(&format!("   > {line}\n"));
                }
            }
        }
    }
    md
}

#[cfg(test)]
mod description_tests {
    use super::*;

    #[test]
    fn the_description_says_what_runs() {
        let mut titles = std::collections::HashMap::new();
        titles.insert("swing-depots".to_string(), ("Swing Depots".to_string(), vec![]));
        let f: Flow = serde_json::from_value(json!({ "segments": [ { "id": "tick", "input": "tick", "at": "07:30", "weekdays_only": true, "blocks": [
            { "id": "c", "type": "check_recent", "settings": { "files": "alex/*T.csv | 7 | Alex's export" } },
            { "id": "j", "type": "model_sort", "settings": { "question": "Fits?", "instructions": "Prefer federal tenders." } },
            { "id": "k", "type": "keep", "settings": {} } ] } ] }))
        .unwrap();
        let l = description(&f, &titles);
        assert_eq!(l[0].text, "Monday to Friday at 07:30:");
        assert_eq!(l[1].text, "Checks that these are recent: Alex's export (7 days).");
        assert!(l[2].guided && l[2].instructions.as_deref() == Some("Prefer federal tenders."));
        let md = markdown("Swing", "Reports.", &l);
        assert!(md.contains("1. Checks") && md.contains("   > Prefer federal tenders.") && md.contains("3. Keeps it (a file as a document, anything else as a result)."));
    }
}

/// A description line read back by code: when you change a step's line and keep its shape ("The
/// model sorts it under: a, b, c."), the new settings, exactly. `None`: not that shape (then the
/// model translates it).
pub fn read_line(kind: &str, text: &str) -> Option<serde_json::Map<String, Value>> {
    let t = text.trim().trim_end_matches('.').trim();
    let mut m = serde_json::Map::new();
    let quoted = |s: &str| -> Option<String> {
        let s = s.trim();
        let a = s.find(['"', '“', '„'])?;
        let b = s.rfind(['"', '”', '“'])?;
        let start = a + s[a..].chars().next()?.len_utf8();
        (b > start).then(|| s[start..b].trim().to_string()).filter(|q| !q.is_empty())
    };
    let only = |rest: &str| -> (String, Option<String>) {
        match rest.split_once("(only for:") {
            Some((a, b)) => (a.trim().to_string(), Some(b.split(')').next().unwrap_or("").trim().to_string())),
            None => (rest.trim().to_string(), None),
        }
    };
    match kind {
        "model_sort" => {
            if let Some(rest) = t.strip_prefix("The model judges:") {
                m.insert("question".into(), json!(quoted(rest)?));
                m.insert("labels".into(), json!(""));
                m.insert("only_labels".into(), json!(only(rest).1.unwrap_or_default()));
            } else {
                let (rest, o) = only(t.strip_prefix("The model sorts it under:")?);
                let (labels, drop) = match rest.split_once("; sorted out:") {
                    Some((l, d)) => (l.to_string(), d.trim().to_string()),
                    None => (rest.clone(), String::new()),
                };
                let labels: Vec<&str> = labels.split(',').map(str::trim).filter(|l| !l.is_empty()).collect();
                (labels.len() >= 2).then(|| m.insert("labels".into(), json!(labels.join(", "))))?;
                m.insert("question".into(), json!(""));
                m.insert("drop".into(), json!(drop));
                m.insert("only_labels".into(), json!(o.unwrap_or_default()));
            }
        }
        "ask_you" => {
            m.insert("question".into(), json!(quoted(t.strip_prefix("Asks you:")?)?));
        }
        "model_write" => {
            if let Some(rest) = t.strip_prefix("The model drafts a reply") {
                m.insert("write".into(), json!("reply"));
                m.insert("only_labels".into(), json!(only(rest).1.unwrap_or_default()));
            } else {
                let (l, o) = only(t.strip_prefix("The model sums it up in")?);
                (!l.is_empty()).then(|| m.insert("length".into(), json!(l)))?;
                m.insert("write".into(), json!("summary"));
                m.insert("only_labels".into(), json!(o.unwrap_or_default()));
            }
        }
        "model_read" => {
            let rest = t.strip_prefix("The model reads out:")?;
            let (rest, required) = match rest.split_once("; each value is checked against the text") {
                Some((a, b)) => (a.to_string(), b.trim().strip_prefix('(').and_then(|x| x.strip_suffix(" must be there)")).unwrap_or("").to_string()),
                None => (rest.to_string(), String::new()),
            };
            let (fields, o) = only(&rest);
            (!fields.is_empty()).then(|| m.insert("fields".into(), json!(fields)))?;
            m.insert("only_labels".into(), json!(o.unwrap_or_default()));
            m.insert("required".into(), json!(required));
        }
        "for_each" => {
            let rest = t.strip_prefix("For each")?.trim();
            let (name, values) = rest.split_once(':')?;
            let values: Vec<&str> = values.split(',').map(str::trim).filter(|x| !x.is_empty()).collect();
            (!values.is_empty()).then(|| m.insert("values".into(), json!(values.join(", "))))?;
            m.insert("name".into(), json!(name.trim()));
        }
        "keep" => {
            let rest = t.strip_prefix("Keeps it as")?;
            m.insert("title".into(), json!(quoted(rest.split(" (a file").next().unwrap_or(""))?));
        }
        "fetch_feed" => {
            let rest = t.strip_prefix("Reads the feed").or_else(|| t.strip_prefix("Reads"))?.trim();
            let (url, words) = match rest.split_once(", only entries that mention") {
                Some((u, w)) => (u.trim(), w.trim()),
                None => (rest, ""),
            };
            url.starts_with("http").then(|| m.insert("url".into(), json!(url)))?;
            m.insert("words".into(), json!(words));
        }
        _ => return None,
    }
    Some(m)
}

#[cfg(test)]
mod read_line_tests {
    use super::*;

    #[test]
    fn a_line_in_its_shape_is_read_by_code() {
        let m = read_line("model_sort", "The model sorts it under: needs a reply, invoice, spam; sorted out: spam.").unwrap();
        assert_eq!(m["drop"], json!("spam"));
        assert_eq!(m["labels"], json!("needs a reply, invoice, spam"));
        let m = read_line("model_sort", "The model judges: \"Is this about IT?\"; what does not fit is sorted out.").unwrap();
        assert_eq!(m["question"], json!("Is this about IT?"));
        let m = read_line("fetch_feed", "Reads https://x.de/rss, only entries that mention Software, IT.").unwrap();
        assert_eq!((m["url"].clone(), m["words"].clone()), (json!("https://x.de/rss"), json!("Software, IT")));
        assert!(read_line("model_sort", "Please also sort invoices").is_none());
        let m = read_line("model_read", "The model reads out: sender, amount:money (only for: invoice); each value is checked against the text (amount must be there).").unwrap();
        assert_eq!((m["fields"].clone(), m["only_labels"].clone(), m["required"].clone()), (json!("sender, amount:money"), json!("invoice"), json!("amount")));
        assert_eq!(read_line("model_write", "The model drafts a reply (only for: needs a reply); nothing is sent.").unwrap()["only_labels"], json!("needs a reply"));
        assert_eq!(read_line("keep", "Keeps it as \"Report {date}\" (a file as a document).").unwrap()["title"], json!("Report {date}"));
    }
}
