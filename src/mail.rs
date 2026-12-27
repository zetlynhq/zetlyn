//! The Mail app on this Mac, read-only. Zetlyn never sends, moves, flags or deletes mail.
//!
//! - Account ids, names and addresses come from Mail's scripting (JXA via osascript); the first
//!   call makes macOS ask once whether Zetlyn may control Mail.
//! - Messages and attachments come from Mail's local store (`~/Library/Mail/V10`): its index
//!   (`MailData/Envelope Index`, opened read-only) and the files Mail keeps for each message.
//!   Reading it needs Full Disk Access for the program that starts Zetlyn (e.g. the terminal).
//!   The format is Mail's own and not documented; if it changes, the check says so.

use std::{
    collections::{BTreeMap, HashMap, HashSet},
    io::ErrorKind,
    path::{Path, PathBuf},
};

use rusqlite::{Connection, OpenFlags};
use serde::{Deserialize, Serialize};
use tokio::process::Command;

#[derive(Clone, Deserialize, Serialize)]
pub struct Account {
    pub id: String,
    pub name: String,
    #[serde(rename = "emailAddresses")]
    pub email_addresses: Vec<String>,
    pub mailboxes: Vec<String>,
}

const LIST_ACCOUNTS: &str = r#"
const mail = Application('Mail');
JSON.stringify(mail.accounts().map(a => ({
  id: a.id(),
  name: a.name(),
  emailAddresses: a.emailAddresses(),
  mailboxes: a.mailboxes().map(m => m.name())
})));
"#;

pub async fn accounts() -> Result<Vec<Account>, String> {
    let out = jxa(LIST_ACCOUNTS).await?;
    serde_json::from_str(&out).map_err(|e| format!("Mail answered in an unexpected form: {e}"))
}

pub async fn print_accounts() -> Result<(), kernable::BoxError> {
    for a in accounts().await? {
        println!("{} ({} mailboxes)", a.name, a.mailboxes.len());
        for m in a.mailboxes {
            println!("  {m}");
        }
    }
    Ok(())
}

async fn jxa(script: &str) -> Result<String, String> {
    let out = Command::new("osascript")
        .args(["-l", "JavaScript", "-e", script])
        .output()
        .await
        .map_err(|e| format!("osascript could not run: {e}"))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    String::from_utf8(out.stdout).map(|s| s.trim().to_string()).map_err(|e| e.to_string())
}

/// What is wrong with reading Mail, in a form the app can explain and offer a fix for.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Problem {
    /// `no-mail-store`, `no-full-disk-access`, `store-format`, `no-automation`.
    pub code: String,
    pub message: String,
}

impl std::fmt::Display for Problem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for Problem {}

impl Problem {
    pub fn new(code: &str, message: impl Into<String>) -> Problem {
        Problem { code: code.into(), message: message.into() }
    }
}

fn home() -> PathBuf {
    PathBuf::from(std::env::var("HOME").unwrap_or_default())
}

fn mail_dir() -> PathBuf {
    home().join("Library/Mail/V10")
}

/// Whether Mail's local store can be read. Blocking.
pub fn check_store() -> Result<(), Problem> {
    match std::fs::read_dir(home().join("Library/Mail")) {
        Err(e) if e.kind() == ErrorKind::PermissionDenied => {
            return Err(Problem::new(
                "no-full-disk-access",
                "Zetlyn may not read Mail's files. Allow Full Disk Access for the program that started Zetlyn.",
            ));
        }
        Err(_) => {
            return Err(Problem::new("no-mail-store", "The Mail app on this Mac has no mail stored yet (no ~/Library/Mail)."));
        }
        Ok(_) => {}
    }
    let index = mail_dir().join("MailData/Envelope Index");
    if !index.exists() {
        return Err(Problem::new(
            "store-format",
            "Mail's store is not where Zetlyn expects it (~/Library/Mail/V10). A macOS update may have changed it.",
        ));
    }
    let db = open_index().map_err(|e| Problem::new("no-full-disk-access", format!("Mail's index cannot be opened: {e}")))?;
    // The query Zetlyn uses, finding nothing: fails if a table or column it needs is gone.
    query_rows(&db, "m.date_received > ?1", i64::MAX)
    .map_err(|e| Problem::new("store-format", format!("Mail's index has a form Zetlyn does not know: {e}")))?;
    Ok(())
}

/// Whether Mail's scripting answers (the macOS permission to control Mail).
pub async fn check_automation() -> Result<Vec<Account>, Problem> {
    accounts().await.map_err(|e| {
        if e.contains("-1743") || e.to_lowercase().contains("not allowed") || e.to_lowercase().contains("not authori") {
            Problem::new("no-automation", "Zetlyn may not ask Mail for its accounts. Allow it under Automation.")
        } else {
            Problem::new("no-automation", format!("Mail did not answer: {e}"))
        }
    })
}

fn open_index() -> rusqlite::Result<Connection> {
    Connection::open_with_flags(
        mail_dir().join("MailData/Envelope Index"),
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
}

/// Mailboxes whose mail is not incoming: sent, drafts, spam, trash.
fn not_incoming(mailbox: &str) -> bool {
    let m = mailbox.to_lowercase();
    const WORDS: [&str; 11] =
        ["sent", "draft", "drafts", "spam", "junk", "trash", "bin", "deleted", "gesendet", "entwürfe", "papierkorb"];
    m.split(['/', ' ', '.', '-']).any(|part| WORDS.contains(&part))
}

/// A received mail with PDF attachments: its details only, no files.
#[derive(Clone, Debug)]
pub struct MailInfo {
    /// Mail's id of the message, the same in every mailbox it appears in.
    pub message: i64,
    pub account_id: String,
    pub mailbox: String,
    pub sender: String,
    pub sender_name: String,
    pub subject: String,
    /// Unix seconds.
    pub received: i64,
    pub pdf_names: Vec<String>,
    /// Sent to a list or with an unsubscribe link (Mail's index says so).
    pub bulk: bool,
}

/// Received mails of the given accounts since `since` (unix seconds) (with PDF attachments, if `pdf_only`), one
/// per message, oldest first; not mail from the user's own addresses (`own`, lowercase), not
/// the messages in `skip`. Blocking.
pub fn find_mails(
    since: i64,
    accounts: &HashSet<String>,
    skip: &HashSet<i64>,
    own: &HashSet<String>,
    pdf_only: bool,
) -> Result<Vec<MailInfo>, Problem> {
    let db = open_index().map_err(|e| Problem::new("no-full-disk-access", e.to_string()))?;
    let rows = query_rows_with(&db, "m.date_received >= ?1", since, pdf_only)
        .map_err(|e| Problem::new("store-format", format!("Mail's index has a form Zetlyn does not know: {e}")))?;
    let mut mails: Vec<MailInfo> = group(rows, accounts, own)
        .into_iter()
        .filter(|(id, _)| !skip.contains(id))
        .map(|(message, rows)| {
            let first = &rows[0];
            let mut pdf_names: Vec<String> = rows.iter().flat_map(|r| r.pdf_names.clone()).collect();
            pdf_names.sort();
            pdf_names.dedup();
            MailInfo {
                message,
                account_id: first.account_id.clone(),
                mailbox: first.mailbox.clone(),
                sender: first.sender.clone(),
                sender_name: first.sender_name.clone(),
                subject: first.subject.clone(),
                received: first.received,
                pdf_names,
                bulk: rows.iter().any(|r| r.bulk),
            }
        })
        .collect();
    mails.sort_by_key(|m| m.received);
    Ok(mails)
}

/// Per account: received mails with PDFs in the last 3 and 12 months, and their senders in the
/// last 12 months. For the connect step, before anything is taken. Blocking.
#[derive(Clone, Debug, Default, Serialize)]
pub struct Preview {
    pub months3: usize,
    pub months12: usize,
    pub senders12: usize,
}

pub fn preview(now: i64, own: &HashSet<String>) -> Result<HashMap<String, Preview>, Problem> {
    let db = open_index().map_err(|e| Problem::new("no-full-disk-access", e.to_string()))?;
    let since12 = now - 365 * 86_400;
    let since3 = now - 91 * 86_400;
    let rows = query_rows(&db, "m.date_received >= ?1", since12)
        .map_err(|e| Problem::new("store-format", format!("Mail's index has a form Zetlyn does not know: {e}")))?;
    let all: HashSet<String> = rows.iter().map(|r| r.account_id.clone()).collect();
    let mut out: HashMap<String, Preview> = HashMap::new();
    let mut senders: HashMap<String, HashSet<String>> = HashMap::new();
    for (_, rows) in group(rows, &all, own) {
        let r = &rows[0];
        let p = out.entry(r.account_id.clone()).or_default();
        p.months12 += 1;
        if r.received >= since3 {
            p.months3 += 1;
        }
        senders.entry(r.account_id.clone()).or_default().insert(r.sender.to_lowercase());
    }
    for (a, s) in senders {
        out.entry(a).or_default().senders12 = s.len();
    }
    Ok(out)
}

/// Senders you said Zetlyn never looks at: an address, or `@domain` for all of a domain. Their
/// mail is left out before anything else sees it (kept in step with the log by `connections`).
fn never() -> &'static std::sync::RwLock<HashSet<String>> {
    static N: std::sync::OnceLock<std::sync::RwLock<HashSet<String>>> = std::sync::OnceLock::new();
    N.get_or_init(Default::default)
}

pub fn set_never(address: &str, on: bool) {
    let a = address.trim().to_lowercase();
    let mut n = never().write().unwrap();
    if on { n.insert(a); } else { n.remove(&a); }
}

pub fn is_never(sender: &str) -> bool {
    let s = sender.trim().to_lowercase();
    let n = never().read().unwrap();
    n.contains(&s) || s.split_once('@').is_some_and(|(_, d)| n.contains(&format!("@{d}")))
}

/// Kinds of mail whose text (and attachments) Zetlyn may read, as you allowed them. Told apart by
/// sender, subject and attachment names only, never by the text.
pub const TEXT_KINDS: [(&str, &str); 3] = [
    ("invoice", "Invoices"),
    ("person", "Mail from people"),
    ("automated", "Newsletters and notifications"),
];

/// `None`: you never decided (Zetlyn reads what its mandates need, as before onboarding).
fn text_kinds() -> &'static std::sync::RwLock<Option<HashSet<String>>> {
    static K: std::sync::OnceLock<std::sync::RwLock<Option<HashSet<String>>>> = std::sync::OnceLock::new();
    K.get_or_init(Default::default)
}

pub fn set_text_kinds(kinds: Option<Vec<String>>) {
    *text_kinds().write().unwrap() = kinds.map(|k| k.into_iter().collect());
}

pub fn text_kinds_now() -> Option<Vec<String>> {
    text_kinds().read().unwrap().as_ref().map(|k| {
        let mut v: Vec<String> = k.iter().cloned().collect();
        v.sort();
        v
    })
}

pub fn text_allowed(kind: &str) -> bool {
    text_kinds().read().unwrap().as_ref().is_none_or(|k| k.contains(kind))
}

/// What kind of mail this looks like, from its envelope: `invoice`, `automated` or `person`.
/// `bulk`: Mail marks it as sent to a list or with an unsubscribe link.
pub fn kind_of(sender: &str, subject: &str, pdf_names: &[String], bulk: bool) -> &'static str {
    let words = |t: &str, list: &[&str]| {
        let t = t.to_lowercase();
        list.iter().any(|w| t.contains(w))
    };
    const INVOICE: [&str; 7] = ["rechnung", "invoice", "faktura", "beleg", "zahlungserinnerung", "receipt", "quittung"];
    if words(subject, &INVOICE) || pdf_names.iter().any(|n| words(n, &INVOICE)) {
        return "invoice";
    }
    let local = sender.split('@').next().unwrap_or("").to_lowercase();
    const AUTO: [&str; 17] = [
        "noreply", "no-reply", "no_reply", "donotreply", "do-not-reply", "newsletter", "news", "mailer", "notification", "updates",
        "marketing", "order", "bestell", "versand", "shipping", "alert", "security",
    ];
    if bulk || AUTO.iter().any(|w| local.contains(w)) || words(subject, &["newsletter", "unsubscribe", "abmelden"]) {
        return "automated";
    }
    "person"
}

/// One received mail's envelope (sender, subject, date), for the look before you connect.
#[derive(Clone, Debug, Serialize)]
pub struct Envelope {
    pub sender: String,
    pub sender_name: String,
    pub subject: String,
    pub received: i64,
    pub kind: &'static str,
}

/// The envelopes of one account's received mail since `since`, newest first. Blocking.
pub fn envelopes(since: i64, account: &str, own: &HashSet<String>) -> Result<Vec<Envelope>, Problem> {
    let db = open_index().map_err(|e| Problem::new("no-full-disk-access", e.to_string()))?;
    let rows = query_rows_with(&db, "m.date_received >= ?1", since, false)
        .map_err(|e| Problem::new("store-format", format!("Mail's index has a form Zetlyn does not know: {e}")))?;
    let mut out: Vec<Envelope> = group(rows, &HashSet::from([account.to_string()]), own)
        .into_values()
        .map(|rows| {
            let r = &rows[0];
            let pdfs: Vec<String> = rows.iter().flat_map(|r| r.pdf_names.clone()).collect();
            Envelope { kind: kind_of(&r.sender, &r.subject, &pdfs, rows.iter().any(|r| r.bulk)), sender: r.sender.clone(), sender_name: r.sender_name.clone(), subject: r.subject.clone(), received: r.received }
        })
        .collect();
    out.sort_by_key(|e| -e.received);
    Ok(out)
}

/// A PDF taken from a mail.
#[derive(Clone, Debug)]
pub struct Pdf {
    pub name: String,
    pub bytes: Vec<u8>,
}

/// The PDFs of the given messages as Mail keeps them on this Mac, and per message how many
/// PDFs Mail lists but has not downloaded. Blocking.
pub fn read_pdfs(messages: &HashSet<i64>) -> Result<HashMap<i64, (Vec<Pdf>, usize)>, Problem> {
    let db = open_index().map_err(|e| Problem::new("no-full-disk-access", e.to_string()))?;
    let rows = query_rows(&db, "m.global_message_id IN (SELECT value FROM json_each(?1))", serde_json::to_string(messages).unwrap_or_default())
        .map_err(|e| Problem::new("store-format", format!("Mail's index has a form Zetlyn does not know: {e}")))?;
    let accounts: HashSet<String> = rows.iter().map(|r| r.account_id.clone()).collect();
    let files = index_files(&mail_dir(), &accounts);
    let mut by_message: BTreeMap<i64, Vec<Row>> = BTreeMap::new();
    for r in rows {
        by_message.entry(r.message).or_default().push(r);
    }
    let mut out = HashMap::new();
    for (message, rows) in by_message {
        let mut wanted: Vec<&String> = rows.iter().flat_map(|r| &r.pdf_names).collect();
        wanted.sort();
        wanted.dedup();
        let mut pdfs = Vec::new();
        for r in &rows {
            if let Some(f) = files.get(&(r.account_id.clone(), r.rowid)) {
                pdfs = read_files(f);
                if !pdfs.is_empty() {
                    break;
                }
            }
        }
        // Names on disk may differ from the index (Unicode forms, characters Mail replaces),
        // so count instead of comparing names.
        let missing = wanted.len().saturating_sub(pdfs.len());
        out.insert(message, (pdfs, missing));
    }
    Ok(out)
}

struct Row {
    rowid: i64,
    message: i64,
    account_id: String,
    mailbox: String,
    sender: String,
    sender_name: String,
    subject: String,
    received: i64,
    pdf_names: Vec<String>,
    bulk: bool,
}

/// One message per id; leaves out other accounts, messages that appear in a mailbox of sent
/// mail, drafts, spam or trash, and mail from the user's own addresses (Gmail's "All Mail"
/// also holds what was sent).
fn group(rows: Vec<Row>, accounts: &HashSet<String>, own: &HashSet<String>) -> BTreeMap<i64, Vec<Row>> {
    let mut by_message: BTreeMap<i64, Vec<Row>> = BTreeMap::new();
    for r in rows {
        by_message.entry(r.message).or_default().push(r);
    }
    by_message.retain(|_, rows| {
        rows.iter().any(|r| accounts.contains(&r.account_id))
            && !rows.iter().any(|r| not_incoming(&r.mailbox) || own.contains(&r.sender.to_lowercase()) || is_never(&r.sender))
    });
    for rows in by_message.values_mut() {
        rows.sort_by_key(|r| !accounts.contains(&r.account_id));
    }
    by_message
}

fn query_rows(db: &Connection, filter: &str, arg: impl rusqlite::ToSql) -> rusqlite::Result<Vec<Row>> {
    query_rows_with(db, filter, arg, true)
}

/// `pdf_only`: only messages with PDF attachments; else every message (its PDFs named, if any).
fn query_rows_with(db: &Connection, filter: &str, arg: impl rusqlite::ToSql, pdf_only: bool) -> rusqlite::Result<Vec<Row>> {
    let join = if pdf_only { "JOIN attachments a ON a.message = m.ROWID" } else { "LEFT JOIN attachments a ON a.message = m.ROWID AND lower(a.name) LIKE '%.pdf'" };
    let pdf = if pdf_only { "AND lower(a.name) LIKE '%.pdf'" } else { "" };
    let mut stmt = db.prepare(&format!(
        "SELECT m.ROWID, m.global_message_id, mb.url, COALESCE(ad.address, ''), COALESCE(ad.comment, ''),
                COALESCE(m.subject_prefix, '') || COALESCE(s.subject, ''), m.date_received,
                group_concat(a.name, char(31)),
                (COALESCE(m.list_id_hash, 0) != 0 OR COALESCE(m.unsubscribe_type, 0) != 0)
         FROM messages m
         {join}
         JOIN mailboxes mb ON mb.ROWID = m.mailbox
         LEFT JOIN subjects s ON s.ROWID = m.subject
         LEFT JOIN addresses ad ON ad.ROWID = m.sender
         WHERE m.deleted = 0 AND {filter} {pdf}
         GROUP BY m.ROWID
         ORDER BY m.date_received"
    ))?;
    let rows = stmt.query_map([arg], |r| {
        let url: String = r.get(2)?;
        let (account_id, mailbox) = split_url(&url);
        let names: String = r.get::<_, Option<String>>(7)?.unwrap_or_default();
        Ok(Row {
            rowid: r.get(0)?,
            message: r.get(1)?,
            account_id,
            mailbox,
            sender: r.get(3)?,
            sender_name: r.get(4)?,
            subject: r.get(5)?,
            received: r.get(6)?,
            pdf_names: names.split('\u{1f}').filter(|n| !n.is_empty()).map(String::from).collect(),
            bulk: r.get::<_, i64>(8)? != 0,
        })
    })?;
    rows.collect()
}

/// `imap://<account id>/<mailbox path>` → (account id, mailbox path decoded).
fn split_url(url: &str) -> (String, String) {
    let rest = url.split_once("://").map(|(_, r)| r).unwrap_or(url);
    let (account, path) = rest.split_once('/').unwrap_or((rest, ""));
    (account.to_string(), percent_decode(path))
}

pub(crate) fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Some(v) = std::str::from_utf8(&b[i + 1..i + 3]).ok().and_then(|h| u8::from_str_radix(h, 16).ok()) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The files Mail keeps for one message (by its row id within an account's folder).
#[derive(Clone, Default)]
struct MessageFiles {
    /// `Messages/<id>.emlx`: the whole message, attachments included.
    full: Option<PathBuf>,
    /// `Attachments/<id>/<part>/<name>`: attachments of a partially stored message.
    attachments: Vec<PathBuf>,
    /// `Messages/<id>.partial.emlx`: such a message without its attachments.
    partial: Option<PathBuf>,
}

/// Walks the folders of the given accounts once and indexes message and attachment files.
fn index_files(dir: &Path, accounts: &HashSet<String>) -> HashMap<(String, i64), MessageFiles> {
    let mut map: HashMap<(String, i64), MessageFiles> = HashMap::new();
    for account in accounts {
        for entry in walkdir::WalkDir::new(dir.join(account)).into_iter().filter_map(Result::ok) {
            if !entry.file_type().is_file() {
                continue;
            }
            let path = entry.path();
            let parts: Vec<&str> = path.iter().filter_map(|p| p.to_str()).collect();
            let n = parts.len();
            let name = parts[n - 1];
            if n >= 2 && parts[n - 2] == "Messages" {
                if let Some(id) = name.strip_suffix(".emlx").and_then(|s| s.parse().ok()) {
                    map.entry((account.clone(), id)).or_default().full = Some(path.to_path_buf());
                } else if let Some(id) = name.strip_suffix(".partial.emlx").and_then(|s| s.parse().ok()) {
                    // The text of a message whose attachments Mail keeps apart.
                    map.entry((account.clone(), id)).or_default().partial = Some(path.to_path_buf());
                }
            } else if n >= 4 && parts[n - 4] == "Attachments" && name.to_lowercase().ends_with(".pdf") {
                if let Ok(id) = parts[n - 3].parse() {
                    map.entry((account.clone(), id)).or_default().attachments.push(path.to_path_buf());
                }
            }
        }
    }
    map
}

fn read_files(files: &MessageFiles) -> Vec<Pdf> {
    let mut pdfs: Vec<Pdf> = files
        .attachments
        .iter()
        .filter_map(|p| {
            let bytes = std::fs::read(p).ok()?;
            let name = p.file_name()?.to_string_lossy().into_owned();
            Some(Pdf { name, bytes })
        })
        .collect();
    if pdfs.is_empty() {
        if let Some(full) = &files.full {
            pdfs = std::fs::read(full).ok().map(|b| pdfs_in_emlx(&b)).unwrap_or_default();
        }
    }
    pdfs.sort_by(|a, b| a.name.cmp(&b.name));
    pdfs
}

/// A message's text, for reading and replying (never anything written back to Mail).
#[derive(Clone, Debug)]
pub struct MailText {
    pub text: String,
    /// Its `Message-ID` header, to open it in Mail on your click.
    pub message_id: String,
}

/// The files of the given messages. Walking Mail's folders takes a while, so the index is kept
/// for ten minutes (or made again when `refresh`).
fn files_for(accounts: &HashSet<String>, keys: &[(String, i64)], refresh: bool) -> HashMap<(String, i64), MessageFiles> {
    type Cache = (std::time::Instant, HashSet<String>, HashMap<(String, i64), MessageFiles>);
    static CACHE: std::sync::OnceLock<std::sync::Mutex<Option<Cache>>> = std::sync::OnceLock::new();
    let mut c = CACHE.get_or_init(Default::default).lock().unwrap();
    let stale = c.as_ref().is_none_or(|(at, acc, _)| refresh || acc != accounts || at.elapsed() > std::time::Duration::from_secs(600));
    if stale {
        *c = Some((std::time::Instant::now(), accounts.clone(), index_files(&mail_dir(), accounts)));
    }
    let map = &c.as_ref().unwrap().2;
    keys.iter().filter_map(|k| map.get(k).map(|f| (k.clone(), f.clone()))).collect()
}

/// The text of a received message (plain text, or the HTML's text), read from Mail's files on
/// this Mac. `None`: Mail has not downloaded it. Blocking.
pub fn read_text(message: i64) -> Result<Option<MailText>, Problem> {
    let db = open_index().map_err(|e| Problem::new("no-full-disk-access", e.to_string()))?;
    let rows = query_rows_with(&db, "m.global_message_id = ?1", message, false)
        .map_err(|e| Problem::new("store-format", format!("Mail's index has a form Zetlyn does not know: {e}")))?;
    let accounts: HashSet<String> = rows.iter().map(|r| r.account_id.clone()).collect();
    let keys: Vec<(String, i64)> = rows.iter().map(|r| (r.account_id.clone(), r.rowid)).collect();
    for refresh in [false, true] {
        let files = files_for(&accounts, &keys, refresh);
        for r in &rows {
            if let Some(f) = files.get(&(r.account_id.clone(), r.rowid)) {
                for p in [&f.full, &f.partial].into_iter().flatten() {
                    if let Some(t) = std::fs::read(p).ok().and_then(|b| text_in_emlx(&b)) {
                        return Ok(Some(t));
                    }
                }
            }
        }
    }
    Ok(None)
}

fn text_in_emlx(bytes: &[u8]) -> Option<MailText> {
    let nl = bytes.iter().position(|&b| b == b'\n')?;
    let len: usize = std::str::from_utf8(&bytes[..nl]).ok().and_then(|s| s.trim().parse().ok()).unwrap_or(0);
    text_of(&bytes[nl + 1..(nl + 1 + len).min(bytes.len())])
}

/// The text of a whole message (RFC 822), as an IMAP server gives it.
pub fn text_of(body: &[u8]) -> Option<MailText> {
    let msg = mail_parser::MessageParser::default().parse(body)?;
    let text = msg.body_text(0).map(|t| t.into_owned()).unwrap_or_default();
    let text: String = text.lines().map(str::trim_end).collect::<Vec<_>>().join("\n");
    let message_id = msg.message_id().unwrap_or("").to_string();
    (!text.trim().is_empty()).then_some(MailText { text: text.chars().take(20_000).collect(), message_id })
}

/// An `.emlx` is the message's length on the first line, the message, then a property list.
fn pdfs_in_emlx(bytes: &[u8]) -> Vec<Pdf> {
    let Some(nl) = bytes.iter().position(|&b| b == b'\n') else { return vec![] };
    let len: usize = std::str::from_utf8(&bytes[..nl]).ok().and_then(|s| s.trim().parse().ok()).unwrap_or(0);
    pdfs_of(&bytes[nl + 1..(nl + 1 + len).min(bytes.len())])
}

/// The PDFs of a whole message (RFC 822).
pub fn pdfs_of(body: &[u8]) -> Vec<Pdf> {
    use mail_parser::MimeHeaders;
    let Some(msg) = mail_parser::MessageParser::default().parse(body) else { return vec![] };
    msg.attachments()
        .filter_map(|part| {
            let name = part.attachment_name().unwrap_or("").to_string();
            let is_pdf = name.to_lowercase().ends_with(".pdf")
                || part.content_type().is_some_and(|c| c.ctype() == "application" && c.subtype() == Some("pdf"));
            let name = if name.is_empty() { "attachment.pdf".to_string() } else { name };
            is_pdf.then(|| Pdf { name, bytes: part.contents().to_vec() })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mail_is_told_apart_by_its_envelope() {
        assert_eq!(kind_of("a.weber@firm.example", "Offer for the office?", &[], false), "person");
        assert_eq!(kind_of("a.weber@firm.example", "Rechnung 12/2026", &[], false), "invoice");
        assert_eq!(kind_of("billing@shop.example", "Your order", &["Invoice-123.pdf".into()], false), "invoice");
        assert_eq!(kind_of("order-update@shop.example", "Shipped", &[], false), "automated");
        assert_eq!(kind_of("hello@shop.example", "Winter sale", &[], true), "automated");
        // Not decided: every kind; decided: only those allowed.
        set_text_kinds(None);
        assert!(text_allowed("person"));
        set_text_kinds(Some(vec!["invoice".into()]));
        assert!(text_allowed("invoice") && !text_allowed("person") && !text_allowed("automated"));
        set_text_kinds(None);
    }

    #[test]
    fn urls_split_into_account_and_mailbox() {
        assert_eq!(
            split_url("imap://6FB6EDA7/%5BGmail%5D/All%20Mail"),
            ("6FB6EDA7".to_string(), "[Gmail]/All Mail".to_string())
        );
        assert_eq!(split_url("imap://X/INBOX"), ("X".to_string(), "INBOX".to_string()));
        assert_eq!(percent_decode("a%2"), "a%2");
    }

    #[test]
    fn sent_spam_and_trash_are_not_incoming() {
        assert!(not_incoming("[Gmail]/Sent Mail"));
        assert!(not_incoming("[Gmail]/Spam"));
        assert!(not_incoming("Trash"));
        assert!(not_incoming("Deleted Messages"));
        assert!(!not_incoming("INBOX"));
        assert!(!not_incoming("[Gmail]/All Mail"));
        assert!(!not_incoming("Rechnungen"));
        assert!(!not_incoming("Binance"));
    }

    fn row(message: i64, account: &str, mailbox: &str, sender: &str) -> Row {
        Row {
            rowid: message,
            message,
            account_id: account.into(),
            mailbox: mailbox.into(),
            sender: sender.into(),
            sender_name: String::new(),
            subject: String::new(),
            received: 0,
            pdf_names: vec!["a.pdf".into()],
            bulk: false,
        }
    }

    #[test]
    fn grouping_keeps_only_incoming_mail_of_chosen_accounts() {
        let accounts: HashSet<String> = ["A".to_string()].into();
        let own: HashSet<String> = ["me@x.de".to_string()].into();
        let g = group(
            vec![
                row(1, "A", "INBOX", "shop@y.de"),
                row(2, "B", "INBOX", "shop@y.de"),
                row(3, "A", "[Gmail]/All Mail", "Me@X.de"),
                row(4, "A", "[Gmail]/All Mail", "shop@y.de"),
                row(4, "A", "[Gmail]/Sent Mail", "shop@y.de"),
            ],
            &accounts,
            &own,
        );
        assert_eq!(g.keys().copied().collect::<Vec<_>>(), vec![1]);
    }

    #[test]
    fn the_text_comes_out_of_a_message() {
        let msg = "Message-ID: <abc@x>\r\nSubject: Hi\r\nContent-Type: text/plain; charset=utf-8\r\n\r\nHallo Alex,\r\nkannst du das bis Freitag?\r\n";
        let emlx = format!("{}\n{}<?xml version=\"1.0\"?><plist/>", msg.len(), msg);
        let t = text_in_emlx(emlx.as_bytes()).unwrap();
        assert!(t.text.contains("bis Freitag"));
        assert_eq!(t.message_id, "abc@x");
    }

    #[test]
    fn pdfs_come_out_of_a_whole_message() {
        let msg = "From: a@b.c\r\nSubject: x\r\nMIME-Version: 1.0\r\nContent-Type: multipart/mixed; boundary=B\r\n\r\n--B\r\nContent-Type: text/plain\r\n\r\nhi\r\n--B\r\nContent-Type: application/pdf; name=\"r.pdf\"\r\nContent-Disposition: attachment; filename=\"r.pdf\"\r\nContent-Transfer-Encoding: base64\r\n\r\nJVBERi0x\r\n--B--\r\n";
        let emlx = format!("{}\n{}<?xml version=\"1.0\"?><plist/>", msg.len(), msg);
        let pdfs = pdfs_in_emlx(emlx.as_bytes());
        assert_eq!(pdfs.len(), 1);
        assert_eq!(pdfs[0].name, "r.pdf");
        assert_eq!(pdfs[0].bytes, b"%PDF-1");
    }
}
