//! Gmail through a Google account (decided 2026-12-24): the Gmail API with the access signing in
//! gave (`oauth`, scope `gmail.readonly`: reading only, Google refuses anything else). Zetlyn only
//! ever lists messages and fetches one whole (`format=raw`); each new mail is then handled as an
//! IMAP account's mail is (`intake`): kept in the data store, its text and PDFs read from there.
//!
//! Read and write (2026-12-24, founder, when you pick it for the connection): Zetlyn may put a reply
//! draft into your Gmail drafts (`drafts.create`), only when you press the button for it. It never
//! sends, never changes or deletes a mail (no such function here).
//!
//! Only what changed (2026-12-27, founder: one reader per connection): after a complete look,
//! Zetlyn keeps where the mailbox stood (Gmail's history position, in memory) and the next look asks
//! Gmail only what came in since. A full listing again when that cannot work: after a restart, when
//! a mandate wants mail from further back, or when Google no longer knows the position (it keeps it
//! about a week).

use std::{
    collections::{HashMap, HashSet},
    sync::{Mutex, OnceLock},
    time::Duration,
};

use serde_json::Value;

use crate::imap::Found;

/// Google's Gmail interface, or the tests' stand-in.
fn api() -> String {
    match std::env::var("ZETLYN_OAUTH_GOOGLE_BASE") {
        Ok(b) if !b.is_empty() => format!("{}/gmail/v1/users/me", b.trim_end_matches('/')),
        _ => "https://gmail.googleapis.com/gmail/v1/users/me".into(),
    }
}

fn client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder().connect_timeout(Duration::from_secs(10)).timeout(Duration::from_secs(60)).build().map_err(|e| e.to_string())
}

/// The id a Gmail message has in Zetlyn's items: negative like an IMAP message's, the same for the
/// same message of the same connection.
pub fn message_id(connection: &str, gmail_id: &str) -> i64 {
    use sha2::{Digest, Sha256};
    let h = Sha256::digest(format!("{connection}\0gmail\0{gmail_id}"));
    let n = i64::from_be_bytes(h[..8].try_into().unwrap()) & 0x3fff_ffff_ffff_ffff;
    -(n.max(1))
}

/// Where a mail opens in Gmail: its thread, in its account (`authuser` picks the account when you
/// are signed in to several).
pub fn web_link(account: &str, thread: &str) -> String {
    let enc = |x: &str| x.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-._~@".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect::<String>();
    format!("https://mail.google.com/mail/?authuser={}#all/{}", enc(account), enc(thread))
}

/// Google's answer when a mail (deleted since) or a history position (too old) is no longer there.
const NOT_THERE: &str = "no longer there at Google";

/// What Google's refusal means, in words.
fn status_note(status: u16, body: &str) -> String {
    let v: Value = serde_json::from_str(body).unwrap_or_default();
    let reason = v["error"]["errors"][0]["reason"].as_str().or(v["error"]["status"].as_str()).unwrap_or("");
    match status {
        401 => "Google no longer allows access: sign in again".into(),
        429 => "Google asks Zetlyn to wait: it looks again later".into(),
        403 if reason.contains("RateLimit") || reason.contains("rateLimit") || reason == "quotaExceeded" || reason == "RESOURCE_EXHAUSTED" => "Google asks Zetlyn to wait: it looks again later".into(),
        403 if reason.contains("accessNotConfigured") || reason == "SERVICE_DISABLED" => "Gmail is not switched on for Zetlyn's Google app yet".into(),
        403 => "Google does not allow reading this mailbox: sign in again and allow reading your mail".into(),
        404 => NOT_THERE.into(),
        s => format!("Google answered {s}"),
    }
}

/// One request to Gmail, in the connection's turn (`turns`: one at a time, and not while Google asks to wait).
async fn get(connection: &str, token: &str, url: &str) -> Result<Value, String> {
    crate::turns::request(connection, || get_now(connection, token, url)).await
}

async fn get_now(connection: &str, token: &str, url: &str) -> Result<Value, String> {
    crate::activity::requests(connection, 1);
    let r = client()?.get(url).bearer_auth(token).send().await.map_err(|_| "Google cannot be reached".to_string())?;
    let st = r.status().as_u16();
    if (200..300).contains(&st) {
        return r.json().await.map_err(|e| e.to_string());
    }
    Err(status_note(st, &r.text().await.unwrap_or_default()))
}

/// Base64url (Gmail's `raw`), with or without padding.
fn unb64url(s: &str) -> Option<Vec<u8>> {
    let val = |c: u8| -> Option<u32> {
        Some(match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'-' | b'+' => 62,
            b'_' | b'/' => 63,
            _ => return None,
        } as u32)
    };
    let bytes: Vec<u8> = s.bytes().filter(|c| !matches!(c, b'=' | b'\n' | b'\r')).collect();
    let mut out = Vec::with_capacity(bytes.len() * 3 / 4);
    for chunk in bytes.chunks(4) {
        let mut n = 0u32;
        for (i, c) in chunk.iter().enumerate() {
            n |= val(*c)? << (18 - 6 * i);
        }
        out.push((n >> 16) as u8);
        if chunk.len() > 2 {
            out.push((n >> 8) as u8);
        }
        if chunk.len() > 3 {
            out.push(n as u8);
        }
    }
    Some(out)
}

/// The search that lists a connection's incoming mail since a moment: the inbox only, or every
/// mailbox of incoming mail (never sent, drafts, spam, trash or chats).
fn query(since: i64, inbox_only: bool, sent: bool) -> String {
    let base = format!("after:{}", since.max(0));
    match (inbox_only, sent) {
        (true, false) => format!("{base} in:inbox"),
        (true, true) => format!("{base} {{in:inbox in:sent}}"),
        (false, false) => format!("{base} -in:sent -in:drafts -in:spam -in:trash -in:chats"),
        (false, true) => format!("{base} -in:drafts -in:spam -in:trash -in:chats"),
    }
}

/// New messages of a Gmail connection since a moment, newest first, at most `limit` a time;
/// `skip`: ids known already (not fetched again); mail from `own` addresses left out. Each with
/// its Gmail thread (a reply draft goes into it). `readers`: the mandates this look is for; the
/// next look for the same ones asks only what changed (none: always a full listing).
pub async fn find(connection: &str, readers: Option<&str>, since: i64, inbox_only: bool, sent: bool, skip: &HashSet<i64>, own: &HashSet<String>, limit: usize) -> Result<(Vec<(Found, String)>, crate::imap::Counts), String> {
    match find_with(connection, readers, since, inbox_only, sent, skip, own, limit).await {
        // An access Google ended early is renewed once before it counts as withdrawn.
        Err(e) if e.contains("sign in again") && !e.contains("allow reading") => {
            crate::oauth::drop_access(connection);
            find_with(connection, readers, since, inbox_only, sent, skip, own, limit).await
        }
        r => r,
    }
}

/// Where a connection's mailbox stood at its last complete look: Gmail's history position, the
/// mandates it was for (a mandate added since has not had its earlier mail; a look for some of them
/// would move the position on past mail the others have not had), and what that look covered (since
/// when, the inbox only or not) and counted.
#[derive(Clone, Debug)]
struct Mark {
    history: String,
    readers: String,
    since: i64,
    inbox_only: bool,
    /// Whether it covered your sent mail too.
    #[allow(dead_code)]
    sent: bool,
    total: usize,
}

fn marks() -> &'static Mutex<HashMap<String, Mark>> {
    static M: OnceLock<Mutex<HashMap<String, Mark>>> = OnceLock::new();
    M.get_or_init(Default::default)
}

/// Whether a mark can stand for a full look now: for the same mandates, and it covered at least
/// this mail (from as far back, and not only the inbox when all incoming mail is wanted).
fn covers(m: &Mark, readers: &str, since: i64, inbox_only: bool, sent: bool) -> bool {
    m.readers == readers && since >= m.since && (inbox_only || !m.inbox_only) && (m.sent || !sent)
}

/// Whether a mail with these labels is one the look takes: the inbox only, or incoming mail (never
/// sent, drafts, spam, trash or chats), as `query` says to Google. No labels known: taken, and
/// looked at again once fetched.
fn wanted(labels: &[&str], inbox_only: bool, sent: bool) -> bool {
    if labels.is_empty() {
        return true;
    }
    if sent && labels.contains(&"SENT") && !labels.iter().any(|l| matches!(*l, "DRAFT" | "SPAM" | "TRASH")) {
        return true;
    }
    if inbox_only { labels.contains(&"INBOX") } else { !labels.iter().any(|l| matches!(*l, "SENT" | "DRAFT" | "SPAM" | "TRASH" | "CHAT")) }
}

/// A history position as Gmail gives it (a string, or a number).
fn history_of(v: &Value) -> Option<String> {
    v.as_str().map(str::to_string).or_else(|| v.as_u64().map(|n| n.to_string())).filter(|h| !h.is_empty())
}

/// What came into the mailbox since a history position: the ids of new mail the look takes (not
/// known yet), and the position now. None: Google no longer knows that position, or there is too
/// much for one look; a full listing instead.
async fn changes(connection: &str, token: &str, start: &str, inbox_only: bool, sent: bool, skip: &HashSet<i64>) -> Result<Option<(Vec<String>, String)>, String> {
    let (mut ids, mut now, mut page): (Vec<String>, String, String) = (vec![], start.to_string(), String::new());
    for _ in 0..20 {
        let mut url = reqwest::Url::parse(&format!("{}/history", api())).map_err(|e| e.to_string())?;
        url.query_pairs_mut().append_pair("startHistoryId", start).append_pair("historyTypes", "messageAdded").append_pair("maxResults", "500");
        if !page.is_empty() {
            url.query_pairs_mut().append_pair("pageToken", &page);
        }
        let v = match get(connection, token, url.as_str()).await {
            Err(e) if e == NOT_THERE => return Ok(None),
            r => r?,
        };
        for added in v["history"].as_array().into_iter().flatten().flat_map(|h| h["messagesAdded"].as_array().into_iter().flatten()) {
            let m = &added["message"];
            let Some(id) = m["id"].as_str() else { continue };
            let labels: Vec<&str> = m["labelIds"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
            if wanted(&labels, inbox_only, sent) && !skip.contains(&message_id(connection, id)) && !ids.iter().any(|x| x == id) {
                ids.push(id.to_string());
            }
        }
        if let Some(h) = history_of(&v["historyId"]) {
            now = h;
        }
        match v["nextPageToken"].as_str() {
            Some(p) if !p.is_empty() => page = p.into(),
            _ => return Ok(Some((ids, now))),
        }
    }
    Ok(None)
}

async fn find_with(connection: &str, readers: Option<&str>, since: i64, inbox_only: bool, sent: bool, skip: &HashSet<i64>, own: &HashSet<String>, limit: usize) -> Result<(Vec<(Found, String)>, crate::imap::Counts), String> {
    let token = crate::oauth::access_token(connection).await?;
    // Only what changed since the last complete look, when it covered this one.
    let mark = readers.and_then(|r| marks().lock().unwrap().get(connection).cloned().filter(|m| covers(m, r, since, inbox_only, sent)));
    if let Some(m) = mark {
        match changes(connection, &token, &m.history, inbox_only, sent, skip).await? {
            Some((ids, now)) if ids.len() <= limit => {
                let out = fetch(connection, &token, ids, since, inbox_only, sent, own).await?;
                let total = m.total + out.len();
                marks().lock().unwrap().insert(connection.to_string(), Mark { history: now, total, ..m });
                return Ok((out, crate::imap::Counts { total, left: 0 }));
            }
            _ => {
                marks().lock().unwrap().remove(connection);
            }
        }
    }
    // A full listing. Where the mailbox stands is taken first: what comes in while listing is in
    // the next look's changes too (a mail found twice is entered once).
    let history = match readers {
        Some(_) => history_of(&get(connection, &token, &format!("{}/profile", api())).await?["historyId"]),
        None => None,
    };
    let mut ids: Vec<String> = vec![];
    let mut page = String::new();
    // How many there are in the look-back time (Google's estimate, then what was listed).
    let (mut listed, mut estimate, mut more) = (0usize, 0usize, false);
    // The list: ids only, newest first, until enough new ones are found.
    for _ in 0..20 {
        let mut url = reqwest::Url::parse(&format!("{}/messages", api())).map_err(|e| e.to_string())?;
        url.query_pairs_mut().append_pair("q", &query(since, inbox_only, sent)).append_pair("maxResults", "100");
        if !page.is_empty() {
            url.query_pairs_mut().append_pair("pageToken", &page);
        }
        let v = get(connection, &token, url.as_str()).await?;
        if page.is_empty() {
            estimate = v["resultSizeEstimate"].as_u64().unwrap_or(0) as usize;
        }
        for m in v["messages"].as_array().into_iter().flatten() {
            listed += 1;
            if let Some(id) = m["id"].as_str() {
                if !skip.contains(&message_id(connection, id)) {
                    ids.push(id.to_string());
                }
            }
        }
        match v["nextPageToken"].as_str() {
            Some(p) if !p.is_empty() && ids.len() < limit => page = p.into(),
            Some(p) if !p.is_empty() => {
                more = true;
                break;
            }
            _ => break,
        }
    }
    // Not listed (listing stopped with enough new ones): counted as still to read.
    let unlisted = if more { estimate.saturating_sub(listed) } else { 0 };
    let unseen = ids.len();
    let out = fetch(connection, &token, ids.into_iter().take(limit).collect(), since, inbox_only, sent, own).await?;
    let total = listed + unlisted;
    // Everything listed and fetched: the next look asks only what changed since.
    match (history, readers) {
        (Some(history), Some(r)) if !more && unseen <= limit => {
            marks().lock().unwrap().insert(connection.to_string(), Mark { history, readers: r.to_string(), since, inbox_only, sent, total });
        }
        (_, Some(_)) => {
            marks().lock().unwrap().remove(connection);
        }
        // A look for no mandates (the archive) leaves the mark as it is.
        _ => {}
    }
    Ok((out, crate::imap::Counts { total, left: unseen.saturating_sub(limit) + unlisted }))
}

/// Fetches these messages whole; a mail deleted since is left out, as is mail from `own` addresses,
/// from before the look, or not one the look takes.
async fn fetch(connection: &str, token: &str, ids: Vec<String>, since: i64, inbox_only: bool, sent: bool, own: &HashSet<String>) -> Result<Vec<(Found, String)>, String> {
    let mut out = vec![];
    for id in ids {
        let v = match get(connection, token, &format!("{}/messages/{}?format=raw", api(), id)).await {
            Err(e) if e == NOT_THERE => continue,
            r => r?,
        };
        let Some(raw) = v["raw"].as_str().and_then(unb64url) else { continue };
        let Some((sender, sender_name, subject, received, pdf_names, bulk)) = crate::imap::envelope(&raw) else { continue };
        let labels: Vec<&str> = v["labelIds"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
        let is_sent = sent && labels.contains(&"SENT") && !labels.contains(&"INBOX");
        if (own.contains(&sender) && !is_sent) || received < since - 86_400 || !wanted(&labels, inbox_only, sent) {
            continue;
        }
        let mailbox = if is_sent { crate::imap::SENT.to_string() } else if labels.contains(&"INBOX") { "INBOX".to_string() } else { labels.iter().find(|l| !l.starts_with("CATEGORY_") && **l != "UNREAD" && **l != "IMPORTANT").map(|l| l.to_string()).unwrap_or_else(|| "All Mail".into()) };
        let thread = v["threadId"].as_str().unwrap_or("").to_string();
        out.push((Found { message: message_id(connection, id.as_str()), mailbox, sender, sender_name, subject, received, pdf_names, bulk, raw }, thread));
    }
    Ok(out)
}

/// Base64 (standard alphabet, padded).
fn b64(data: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for c in data.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            out.push(if i <= c.len() { A[(n >> (18 - 6 * i) & 63) as usize] as char } else { '=' });
        }
    }
    out
}

/// One header line's text: no line breaks (nothing can be smuggled in as another header); words
/// beyond ASCII encoded (RFC 2047).
fn header_text(s: &str) -> String {
    let one: String = s.chars().map(|c| if c == '\r' || c == '\n' { ' ' } else { c }).collect();
    if one.is_ascii() { one } else { format!("=?UTF-8?B?{}?=", b64(one.as_bytes())) }
}

/// A reply as Gmail takes it (RFC 2822): to the sender, "Re:" before the subject, threaded by the
/// original's Message-ID. The text as base64, lines of 76.
pub fn reply_message(to: &str, subject: &str, in_reply_to: Option<&str>, text: &str) -> Vec<u8> {
    let subject = subject.trim();
    let subject = if subject.to_lowercase().starts_with("re:") { subject.to_string() } else { format!("Re: {subject}") };
    let mut m = format!("To: {}\r\nSubject: {}\r\nMIME-Version: 1.0\r\nContent-Type: text/plain; charset=\"UTF-8\"\r\nContent-Transfer-Encoding: base64\r\n", header_text(to), header_text(&subject));
    if let Some(id) = in_reply_to.map(|i| header_text(i.trim())).filter(|i| !i.is_empty()) {
        let id = if id.starts_with('<') { id } else { format!("<{id}>") };
        m.push_str(&format!("In-Reply-To: {id}\r\nReferences: {id}\r\n"));
    }
    m.push_str("\r\n");
    let body = b64(text.replace("\r\n", "\n").replace('\n', "\r\n").as_bytes());
    for chunk in body.as_bytes().chunks(76) {
        m.push_str(std::str::from_utf8(chunk).unwrap_or(""));
        m.push_str("\r\n");
    }
    m.into_bytes()
}

/// A new mail (not a reply) as Gmail takes it: to one address, plain text.
pub fn new_message(to: &str, subject: &str, text: &str) -> Vec<u8> {
    let mut m = format!("To: {}\r\nSubject: {}\r\nMIME-Version: 1.0\r\nContent-Type: text/plain; charset=\"UTF-8\"\r\nContent-Transfer-Encoding: base64\r\n\r\n", header_text(to), header_text(subject.trim()));
    let body = b64(text.replace("\r\n", "\n").replace('\n', "\r\n").as_bytes());
    for chunk in body.as_bytes().chunks(76) {
        m.push_str(std::str::from_utf8(chunk).unwrap_or(""));
        m.push_str("\r\n");
    }
    m.into_bytes()
}

/// Sends one mail you approved (MILESTONE M4 4.2: each mail its own OK, never alone), through a
/// connection you allowed to write (`gmail.compose` includes sending). Its message id.
pub async fn send(connection: &str, message: &[u8]) -> Result<String, String> {
    let token = crate::oauth::access_token(connection).await?;
    crate::turns::request(connection, || send_now(connection, &token, message)).await
}

async fn send_now(connection: &str, token: &str, message: &[u8]) -> Result<String, String> {
    let raw = b64(message).replace('+', "-").replace('/', "_");
    crate::activity::requests(connection, 1);
    let r = client()?.post(format!("{}/messages/send", api())).bearer_auth(token).json(&serde_json::json!({ "raw": raw })).send().await.map_err(|_| "Google cannot be reached".to_string())?;
    let st = r.status().as_u16();
    if !(200..300).contains(&st) {
        return Err(status_note(st, &r.text().await.unwrap_or_default()));
    }
    let v: Value = r.json().await.map_err(|e| e.to_string())?;
    Ok(v["id"].as_str().unwrap_or("").to_string())
}

/// Puts a reply draft into the connection's Gmail drafts (never sends). Its draft id.
pub async fn create_draft(connection: &str, message: &[u8], thread: &str) -> Result<String, String> {
    let token = crate::oauth::access_token(connection).await?;
    crate::turns::request(connection, || create_draft_now(connection, &token, message, thread)).await
}

async fn create_draft_now(connection: &str, token: &str, message: &[u8], thread: &str) -> Result<String, String> {
    let raw = b64(message).replace('+', "-").replace('/', "_");
    let mut body = serde_json::json!({ "message": { "raw": raw } });
    if !thread.is_empty() {
        body["message"]["threadId"] = thread.into();
    }
    crate::activity::requests(connection, 1);
    let r = client()?.post(format!("{}/drafts", api())).bearer_auth(token).json(&body).send().await.map_err(|_| "Google cannot be reached".to_string())?;
    let st = r.status().as_u16();
    if !(200..300).contains(&st) {
        let note = status_note(st, &r.text().await.unwrap_or_default());
        return Err(if st == 403 && note.contains("allow reading") { "Google does not allow Zetlyn to write drafts: sign in again and allow writing".into() } else { note });
    }
    let v: Value = r.json().await.map_err(|e| e.to_string())?;
    Ok(v["id"].as_str().unwrap_or("").to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reply_is_threaded_and_cannot_smuggle_headers() {
        let m = String::from_utf8(reply_message("anna@example.org\r\nBcc: evil@example.net", "Grüße", Some("<abc@x>"), "Hallo Anna,\ndanke!")).unwrap();
        let head = m.split("\r\n\r\n").next().unwrap();
        assert!(!head.lines().any(|l| l.starts_with("Bcc:")), "{head}");
        assert!(head.contains("Subject: =?UTF-8?B?"));
        assert!(head.contains("In-Reply-To: <abc@x>") && head.contains("References: <abc@x>"));
        let body = m.split("\r\n\r\n").nth(1).unwrap().replace("\r\n", "");
        assert_eq!(unb64url(&body).unwrap(), "Hallo Anna,\r\ndanke!".as_bytes());
        assert!(String::from_utf8(reply_message("a@b.c", "Re: x", None, "y")).unwrap().contains("Subject: Re: x\r\n"));
        assert_eq!(b64(b"foob"), "Zm9vYg==");
    }

    #[test]
    fn a_mail_opens_in_its_account() {
        assert_eq!(web_link("artur@example.com", "18c2f0a1b"), "https://mail.google.com/mail/?authuser=artur@example.com#all/18c2f0a1b");
        assert!(!web_link("a@b.c", "x\"><script>").contains('<'), "nothing but the link");
    }

    #[test]
    fn gmail_raw_is_base64url() {
        assert_eq!(unb64url("Zm9vYmFy").unwrap(), b"foobar");
        assert_eq!(unb64url("Zm9vYg").unwrap(), b"foob");
        assert_eq!(unb64url("Zm9vYg==").unwrap(), b"foob");
        assert_eq!(unb64url("-_-_").unwrap(), vec![0xfb, 0xff, 0xbf]);
        assert!(unb64url("Zm9v*").is_none());
    }

    #[test]
    fn the_search_never_takes_sent_drafts_spam_or_trash() {
        assert_eq!(query(1000, true, false), "after:1000 in:inbox");
        assert!(query(1000, false, true).contains("-in:drafts") && !query(1000, false, true).contains("-in:sent"), "sent mail when a mandate wants it");
        let all = query(1000, false, false);
        for x in ["-in:sent", "-in:drafts", "-in:spam", "-in:trash"] {
            assert!(all.contains(x));
        }
    }

    #[test]
    fn only_what_changed_when_the_last_look_covered_this_one() {
        let m = Mark { history: "7".into(), readers: "a b".into(), since: 1000, inbox_only: false, sent: false, total: 3 };
        assert!(covers(&m, "a b", 1000, false, false) && covers(&m, "a b", 2000, true, false), "later, or narrower");
        assert!(!covers(&m, "a b", 999, false, false), "further back: a full listing");
        assert!(!covers(&m, "a b c", 2000, false, false), "a mandate added: it has not had its earlier mail");
        assert!(!covers(&m, "a", 2000, false, false), "some of them only: the others would miss what it moves past");
        let inbox = Mark { inbox_only: true, ..m.clone() };
        assert!(!covers(&inbox, "a b", 2000, false, false), "all mail after the inbox only: a full listing");
        assert!(wanted(&["INBOX", "UNREAD"], true, false) && !wanted(&["CATEGORY_UPDATES"], true, false));
        assert!(wanted(&["CATEGORY_UPDATES"], false, false) && !wanted(&["SENT"], false, false) && !wanted(&["INBOX", "SPAM"], false, false));
        assert!(wanted(&[], true, false), "no labels: looked at once fetched");
        assert!(wanted(&["SENT"], false, true) && !wanted(&["SENT", "DRAFT"], false, true), "sent mail when wanted, never drafts");
        assert!(!covers(&m, "a b", 2000, false, true), "sent mail wanted after a look without it: a full listing");
        assert_eq!(history_of(&serde_json::json!("123")), Some("123".into()));
        assert_eq!(history_of(&serde_json::json!(123)), Some("123".into()));
        assert_eq!(history_of(&serde_json::json!("")), None);
    }

    #[test]
    fn a_message_keeps_its_id_and_never_meets_the_mail_apps() {
        let a = message_id("g", "18c2f");
        assert!(a < 0);
        assert_eq!(a, message_id("g", "18c2f"));
        assert_ne!(a, message_id("other", "18c2f"), "per connection");
    }

    #[test]
    fn a_refusal_is_said_in_words() {
        assert!(status_note(401, "").contains("sign in again"));
        assert!(status_note(403, r#"{"error":{"errors":[{"reason":"accessNotConfigured"}]}}"#).contains("not switched on"));
        assert!(status_note(429, "").contains("wait"));
    }
}
