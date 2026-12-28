//! Outlook and Microsoft 365 mail through a Microsoft account (MILESTONE M2 2.5, decided 2026-12-28:
//! Microsoft first, read only). Microsoft Graph with the access signing in gave (`oauth`, scope
//! `Mail.Read`: reading only, Microsoft refuses anything else). Zetlyn only ever lists messages and
//! fetches one whole (`/$value`, its MIME); each new mail is then handled as an IMAP account's mail
//! is (`intake`): kept in the data store, its text and PDFs read from there.
//!
//! - **Which mail:** the inbox only, or every folder of incoming mail; never drafts, junk or deleted
//!   items; sent items only when a mandate wants your sent mail (MILESTONE M1 1.1).
//! - It never sends, changes, moves, flags or deletes a mail (no such function here), and never
//!   marks one as read (fetching the MIME does not).

use std::{collections::HashSet, time::Duration};

use serde_json::Value;

use crate::imap::Found;

/// Microsoft Graph for the signed-in account, or the tests' stand-in.
fn api() -> String {
    match std::env::var("ZETLYN_OAUTH_MICROSOFT_BASE") {
        Ok(b) if !b.is_empty() => format!("{}/v1.0/me", b.trim_end_matches('/')),
        _ => "https://graph.microsoft.com/v1.0/me".into(),
    }
}

fn client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder().connect_timeout(Duration::from_secs(10)).timeout(Duration::from_secs(60)).build().map_err(|e| e.to_string())
}

/// The id an Outlook message has in Zetlyn's items: negative like an IMAP message's, the same for
/// the same message of the same connection.
pub fn message_id(connection: &str, graph_id: &str) -> i64 {
    use sha2::{Digest, Sha256};
    let h = Sha256::digest(format!("{connection}\0outlook\0{graph_id}"));
    let n = i64::from_be_bytes(h[..8].try_into().unwrap()) & 0x3fff_ffff_ffff_ffff;
    -(n.max(1))
}

const NOT_THERE: &str = "no longer there at Microsoft";

/// What Microsoft's refusal means, in words.
fn status_note(status: u16, body: &str) -> String {
    let v: Value = serde_json::from_str(body).unwrap_or_default();
    let code = v["error"]["code"].as_str().unwrap_or("");
    match status {
        401 => "Microsoft no longer allows access: sign in again".into(),
        429 | 503 => "Microsoft asks Zetlyn to wait: it looks again later".into(),
        403 if code == "ErrorAccessDenied" || code.contains("Forbidden") => "Microsoft does not allow reading this mailbox: sign in again and allow reading your mail".into(),
        403 => "Microsoft does not allow reading this mailbox".into(),
        404 => NOT_THERE.into(),
        s => format!("Microsoft answered {s}"),
    }
}

async fn get(connection: &str, token: &str, url: &str) -> Result<reqwest::Response, String> {
    let (c, t, u) = (connection.to_string(), token.to_string(), url.to_string());
    crate::turns::request(connection, || async move {
        crate::activity::requests(&c, 1);
        let r = client()?.get(&u).bearer_auth(&t).send().await.map_err(|_| "Microsoft cannot be reached".to_string())?;
        let st = r.status().as_u16();
        if (200..300).contains(&st) { Ok(r) } else { Err(status_note(st, &r.text().await.unwrap_or_default())) }
    })
    .await
}

async fn get_json(connection: &str, token: &str, url: &str) -> Result<Value, String> {
    get(connection, token, url).await?.json().await.map_err(|e| e.to_string())
}

fn rfc3339(t: i64) -> String {
    let d = crate::world::day_string(t.div_euclid(86_400));
    let s = t.rem_euclid(86_400);
    format!("{d}T{:02}:{:02}:{:02}Z", s / 3600, s % 3600 / 60, s % 60)
}

/// A well-known folder's id (inbox, sentitems, drafts, junkemail, deleteditems); empty when the
/// mailbox has none.
async fn folder(connection: &str, token: &str, name: &str) -> Result<String, String> {
    match get_json(connection, token, &format!("{}/mailFolders/{name}?$select=id", api())).await {
        Ok(v) => Ok(v["id"].as_str().unwrap_or("").to_string()),
        Err(e) if e == NOT_THERE => Ok(String::new()),
        Err(e) => Err(e),
    }
}

/// New messages of an Outlook connection since a moment, newest first, at most `limit` a time;
/// `skip`: ids known already; mail from `own` addresses left out (unless it is your sent mail, when
/// wanted). Each with where it opens in Outlook on the web.
pub async fn find(connection: &str, since: i64, inbox_only: bool, sent: bool, skip: &HashSet<i64>, own: &HashSet<String>, limit: usize) -> Result<(Vec<(Found, String)>, crate::imap::Counts), String> {
    let token = crate::oauth::access_token(connection).await?;
    let sent_id = folder(connection, &token, "sentitems").await?;
    let inbox_id = folder(connection, &token, "inbox").await?;
    // Where to list: the inbox (and sent items), or every message with drafts, junk and deleted
    // items (and sent items unless wanted) left out by their folder.
    let mut places: Vec<String> = vec![];
    let mut never: HashSet<String> = HashSet::new();
    if inbox_only {
        places.push(format!("{}/mailFolders/inbox/messages", api()));
        if sent {
            places.push(format!("{}/mailFolders/sentitems/messages", api()));
        }
    } else {
        places.push(format!("{}/messages", api()));
        for name in ["drafts", "junkemail", "deleteditems"] {
            never.insert(folder(connection, &token, name).await?);
        }
        if !sent {
            never.insert(sent_id.clone());
        }
        never.remove("");
    }
    let mut listed: Vec<(String, String, String)> = vec![];
    let mut total = 0usize;
    let mut more = false;
    for place in places {
        let mut url = reqwest::Url::parse(&place).map_err(|e| e.to_string())?;
        url.query_pairs_mut()
            .append_pair("$filter", &format!("receivedDateTime ge {}", rfc3339(since.max(0))))
            .append_pair("$orderby", "receivedDateTime desc")
            .append_pair("$select", "id,parentFolderId,webLink,receivedDateTime")
            .append_pair("$top", "100");
        let mut next = Some(url.to_string());
        for _ in 0..20 {
            let Some(u) = next.take() else { break };
            let v = get_json(connection, &token, &u).await?;
            for m in v["value"].as_array().into_iter().flatten() {
                let folder_id = m["parentFolderId"].as_str().unwrap_or("").to_string();
                if never.contains(&folder_id) {
                    continue;
                }
                total += 1;
                if let Some(id) = m["id"].as_str() {
                    if !skip.contains(&message_id(connection, id)) {
                        listed.push((id.to_string(), folder_id, m["webLink"].as_str().unwrap_or("").to_string()));
                    }
                }
            }
            next = v["@odata.nextLink"].as_str().map(String::from);
            if next.is_some() && listed.len() >= limit {
                more = true;
                break;
            }
        }
    }
    let left = listed.len().saturating_sub(limit);
    let mut out = vec![];
    for (id, folder_id, link) in listed.into_iter().take(limit) {
        let raw = match get(connection, &token, &format!("{}/messages/{id}/$value", api())).await {
            Err(e) if e == NOT_THERE => continue,
            r => r?.bytes().await.map_err(|e| e.to_string())?.to_vec(),
        };
        let Some((sender, sender_name, subject, received, pdf_names, bulk)) = crate::imap::envelope(&raw) else { continue };
        let is_sent = sent && !sent_id.is_empty() && folder_id == sent_id;
        if (own.contains(&sender) && !is_sent) || received < since - 86_400 {
            continue;
        }
        let mailbox = if is_sent { crate::imap::SENT.to_string() } else if folder_id == inbox_id { "INBOX".to_string() } else { "Mail".to_string() };
        out.push((Found { message: message_id(connection, &id), mailbox, sender, sender_name, subject, received, pdf_names, bulk, raw }, link));
    }
    Ok((out, crate::imap::Counts { total, left: left + usize::from(more) }))
}

#[cfg(test)]
mod tests {
    #[test]
    fn an_outlook_message_has_a_stable_id_of_its_own() {
        let a = super::message_id("c1", "AAMk-1");
        assert!(a < 0 && a == super::message_id("c1", "AAMk-1"));
        assert_ne!(a, super::message_id("c2", "AAMk-1"), "per connection");
        assert_ne!(a, crate::gmail::message_id("c1", "AAMk-1"), "not a Gmail id");
        assert_eq!(super::rfc3339(1_798_000_000), "2026-12-23T04:26:40Z");
    }
}
