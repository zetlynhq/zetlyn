//! Gmail through a Google account (decided 2026-12-24): the Gmail API with the access signing in
//! gave (`oauth`, scope `gmail.readonly`: reading only, Google refuses anything else). Zetlyn only
//! ever lists messages and fetches one whole (`format=raw`); each new mail is then handled as an
//! IMAP account's mail is (`intake`): kept in the data store, its text and PDFs read from there.

use std::{collections::HashSet, time::Duration};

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
        s => format!("Google answered {s}"),
    }
}

async fn get(connection: &str, token: &str, url: &str) -> Result<Value, String> {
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
fn query(since: i64, inbox_only: bool) -> String {
    let base = format!("after:{}", since.max(0));
    if inbox_only { format!("{base} in:inbox") } else { format!("{base} -in:sent -in:drafts -in:spam -in:trash -in:chats") }
}

/// New messages of a Gmail connection since a moment, newest first, at most `limit` a time;
/// `skip`: ids known already (not fetched again); mail from `own` addresses left out.
pub async fn find(connection: &str, since: i64, inbox_only: bool, skip: &HashSet<i64>, own: &HashSet<String>, limit: usize) -> Result<Vec<Found>, String> {
    match find_with(connection, since, inbox_only, skip, own, limit).await {
        // An access Google ended early is renewed once before it counts as withdrawn.
        Err(e) if e.contains("sign in again") && !e.contains("allow reading") => {
            crate::oauth::drop_access(connection);
            find_with(connection, since, inbox_only, skip, own, limit).await
        }
        r => r,
    }
}

async fn find_with(connection: &str, since: i64, inbox_only: bool, skip: &HashSet<i64>, own: &HashSet<String>, limit: usize) -> Result<Vec<Found>, String> {
    let token = crate::oauth::access_token(connection).await?;
    let mut ids: Vec<String> = vec![];
    let mut page = String::new();
    // The list: ids only, newest first, until enough new ones are found.
    for _ in 0..20 {
        let mut url = reqwest::Url::parse(&format!("{}/messages", api())).map_err(|e| e.to_string())?;
        url.query_pairs_mut().append_pair("q", &query(since, inbox_only)).append_pair("maxResults", "100");
        if !page.is_empty() {
            url.query_pairs_mut().append_pair("pageToken", &page);
        }
        let v = get(connection, &token, url.as_str()).await?;
        for m in v["messages"].as_array().into_iter().flatten() {
            if let Some(id) = m["id"].as_str() {
                if !skip.contains(&message_id(connection, id)) {
                    ids.push(id.to_string());
                }
            }
        }
        match v["nextPageToken"].as_str() {
            Some(p) if !p.is_empty() && ids.len() < limit => page = p.into(),
            _ => break,
        }
    }
    let mut out = vec![];
    for id in ids.into_iter().take(limit) {
        let v = get(connection, &token, &format!("{}/messages/{}?format=raw", api(), id)).await?;
        let Some(raw) = v["raw"].as_str().and_then(unb64url) else { continue };
        let Some((sender, sender_name, subject, received, pdf_names, bulk)) = crate::imap::envelope(&raw) else { continue };
        if own.contains(&sender) || received < since - 86_400 {
            continue;
        }
        let labels: Vec<&str> = v["labelIds"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
        let mailbox = if labels.contains(&"INBOX") { "INBOX".to_string() } else { labels.iter().find(|l| !l.starts_with("CATEGORY_") && **l != "UNREAD" && **l != "IMPORTANT").map(|l| l.to_string()).unwrap_or_else(|| "All Mail".into()) };
        out.push(Found { message: message_id(connection, id.as_str()), mailbox, sender, sender_name, subject, received, pdf_names, bulk, raw });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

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
        assert_eq!(query(1000, true), "after:1000 in:inbox");
        let all = query(1000, false);
        for x in ["-in:sent", "-in:drafts", "-in:spam", "-in:trash"] {
            assert!(all.contains(x));
        }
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
