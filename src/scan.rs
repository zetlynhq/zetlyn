//! Reading the Mail app's whole archive with the local model, once (2026-12-27, founder: every mail,
//! old ones only read and learned from, never acted on). For now an experiment on a sample:
//! `zetlyn scan-mail FOLDER [COUNT]` picks COUNT random mails (not from trash, junk or drafts) and
//! asks the built-in model, per mail, for fixed fields only: an obligation, a bill or a request, its
//! counterpart, amount, period and dates, and what could be handed over. No free text but the
//! counterpart's name, so that a script can pseudonymise the results completely.
//!
//! Reads `~/Library/Mail` only (never writes there) and the model file of the working folder at
//! `~/zetlyn` (or ZETLYN_MODELS). Writes `results.jsonl` into FOLDER, one line per mail, as plain
//! text like the Mail app's own files: nothing leaves this computer. Stopped and started again, it
//! goes on where it was (the pick is the same each time).

use std::collections::HashSet;
use std::io::Write;
use std::path::{Path, PathBuf};

use serde_json::{json, Value};
use sha2::{Digest, Sha256};

const MODEL: &str = "builtin/qwen3-8b";
const BODY_CHARS: usize = 2_000;
const PDF_CHARS: usize = 1_500;

use crate::archive::{schema, SYSTEM};

/// The mailbox kind by its folder name, as the inventory counts them.
fn kind_of_box(name: &str) -> &'static str {
    let n = name.trim_end_matches(".mbox").to_lowercase();
    let has = |xs: &[&str]| xs.iter().any(|x| n.contains(x));
    if n == "inbox" || n == "posteingang" {
        "inbox"
    } else if has(&["sent", "gesendet"]) {
        "sent"
    } else if has(&["trash", "deleted", "papierkorb", "gelöscht"]) {
        "trash"
    } else if has(&["junk", "spam", "werbung"]) {
        "junk"
    } else if has(&["archiv", "all mail", "alle nachrichten"]) {
        "archive"
    } else if has(&["draft", "entw"]) {
        "drafts"
    } else {
        "other"
    }
}

/// The Mail app's newest store, `~/Library/Mail/V…`.
fn store() -> Result<PathBuf, String> {
    let root = PathBuf::from(std::env::var("HOME").map_err(|_| "no HOME")?).join("Library/Mail");
    let mut v: Vec<(u32, PathBuf)> = std::fs::read_dir(&root)
        .map_err(|e| format!("cannot read the Mail app's folder (Full Disk Access?): {e}"))?
        .filter_map(Result::ok)
        .filter_map(|e| e.file_name().to_str().and_then(|n| n.strip_prefix('V')).and_then(|n| n.parse().ok()).map(|n| (n, e.path())))
        .collect();
    v.sort();
    v.pop().map(|(_, p)| p).ok_or_else(|| "no Mail app store".into())
}

/// One mail file found: where, its account's number, its mailbox kind.
struct Found {
    path: PathBuf,
    account: usize,
    mailbox: &'static str,
}

fn find(base: &Path) -> Vec<Found> {
    let mut accounts: Vec<String> = std::fs::read_dir(base)
        .map(|r| r.filter_map(Result::ok).filter(|e| e.path().is_dir()).filter_map(|e| e.file_name().into_string().ok()).filter(|n| n != "MailData").collect())
        .unwrap_or_default();
    accounts.sort();
    let mut out = vec![];
    for e in walkdir::WalkDir::new(base).into_iter().filter_map(Result::ok) {
        let p = e.path();
        if !p.extension().is_some_and(|x| x == "emlx") || p.components().any(|c| c.as_os_str() == "Attachments") {
            continue;
        }
        let rel = p.strip_prefix(base).unwrap_or(p);
        let acc = rel.components().next().and_then(|c| c.as_os_str().to_str()).unwrap_or("");
        let account = accounts.iter().position(|a| a == acc).map_or(0, |i| i + 1);
        let mailbox = rel.components().filter_map(|c| c.as_os_str().to_str()).filter(|c| c.ends_with(".mbox")).last().map_or("other", kind_of_box);
        out.push(Found { path: p.to_path_buf(), account, mailbox });
    }
    out.sort_by(|a, b| a.path.cmp(&b.path));
    out
}

/// The same pick each time: a fixed seed, so a stopped scan goes on with the same mails.
fn pick(mut all: Vec<Found>, n: usize) -> Vec<Found> {
    all.retain(|f| !matches!(f.mailbox, "trash" | "junk" | "drafts"));
    let mut s: u64 = 0x5eed_2026_1227;
    for i in (1..all.len()).rev() {
        s ^= s << 13;
        s ^= s >> 7;
        s ^= s << 17;
        all.swap(i, (s % (i as u64 + 1)) as usize);
    }
    all.truncate(n);
    all
}

pub(crate) fn short_hash(s: &str) -> String {
    hash(s)
}

fn hash(s: &str) -> String {
    let d = Sha256::digest(s.as_bytes());
    d.iter().take(8).map(|b| format!("{b:02x}")).collect()
}

/// The message inside an `.emlx`: its length on the first line, then the message.
fn message_of(bytes: &[u8]) -> &[u8] {
    let Some(nl) = bytes.iter().position(|&b| b == b'\n') else { return bytes };
    let len: usize = std::str::from_utf8(&bytes[..nl]).ok().and_then(|s| s.trim().parse().ok()).unwrap_or(bytes.len());
    &bytes[nl + 1..(nl + 1 + len).min(bytes.len())]
}

/// The attachments the Mail app keeps beside a partly downloaded message: `../Attachments/<id>/…`.
fn attachment_files(p: &Path) -> Vec<PathBuf> {
    let id = p.file_name().and_then(|n| n.to_str()).and_then(|n| n.split('.').next()).unwrap_or("");
    let Some(dir) = p.parent().and_then(Path::parent).map(|d| d.join("Attachments").join(id)) else { return vec![] };
    walkdir::WalkDir::new(dir).into_iter().filter_map(Result::ok).filter(|e| e.path().is_file()).map(|e| e.path().to_path_buf()).collect()
}

fn addresses(list: Option<&mail_parser::Address>) -> Vec<String> {
    list.map(|a| a.iter().filter_map(|x| x.address().map(|s| s.to_lowercase())).collect()).unwrap_or_default()
}

/// What the model is shown and what is kept of one mail.
fn read(f: &Found) -> Result<(String, Value), String> {
    use mail_parser::MimeHeaders;
    let bytes = std::fs::read(&f.path).map_err(|e| e.to_string())?;
    let raw = message_of(&bytes);
    let msg = mail_parser::MessageParser::default().parse(raw).ok_or("not a message")?;
    let subject = msg.subject().unwrap_or("").to_string();
    let from = msg.from().and_then(|a| a.first());
    let from_name = from.and_then(|a| a.name()).unwrap_or("").to_string();
    let from_addr = from.and_then(|a| a.address()).unwrap_or("").to_lowercase();
    let to = addresses(msg.to());
    let cc = addresses(msg.cc());
    let date = msg.date().map(|d| d.to_rfc3339()).unwrap_or_default();
    let body: String = crate::mail::text_of(raw).map(|t| t.text).unwrap_or_default().chars().take(BODY_CHARS).collect();
    let header = |n: &str| msg.header_raw(n).is_some();
    let bulk = header("List-Unsubscribe") || header("List-Id");
    let reply = header("In-Reply-To") || header("References");
    // Attachments: in the message, or beside it (partly downloaded).
    let mut names: Vec<String> = msg.attachments().filter_map(|a| a.attachment_name().map(String::from)).collect();
    let mut pdfs: Vec<Vec<u8>> = crate::mail::pdfs_of(raw).into_iter().map(|p| p.bytes).collect();
    let beside = attachment_files(&f.path);
    for b in &beside {
        let n = b.file_name().and_then(|n| n.to_str()).unwrap_or("").to_string();
        if n.to_lowercase().ends_with(".pdf") {
            if let Ok(x) = std::fs::read(b) {
                pdfs.push(x);
            }
        }
        if !names.contains(&n) {
            names.push(n);
        }
    }
    let partial = f.path.to_string_lossy().ends_with(".partial.emlx");
    // A partly downloaded message keeps an empty stand-in where its PDF was (the file lies beside
    // it): only real PDFs count, and the first that has text is read.
    let pdf_text: String = pdfs
        .into_iter()
        .filter(|b| b.starts_with(b"%PDF"))
        .take(3)
        .find_map(|b| match crate::pdftext::extract(b) {
            Ok(crate::pdftext::Text::Some(t)) => Some(t),
            _ => None,
        })
        .unwrap_or_default()
        .chars()
        .take(PDF_CHARS)
        .collect();
    let prompt = format!(
        "From: {from_name} <{from_addr}>\nTo: {} address(es){}\nDate: {date}\nSubject: {subject}\nAttachments: {}\n\n{body}{}",
        to.len(),
        if cc.is_empty() { String::new() } else { format!(", Cc: {}", cc.len()) },
        if names.is_empty() { "none".into() } else { names.join(", ") },
        if pdf_text.is_empty() { String::new() } else { format!("\n\n--- first PDF ---\n{pdf_text}") }
    );
    let keep = json!({
        "id": hash(&f.path.to_string_lossy()),
        "path": f.path,
        "account": f.account,
        "mailbox": f.mailbox,
        "date": date,
        "message_id": hash(msg.message_id().unwrap_or("")),
        "from": from_addr,
        "from_name": from_name,
        "to": to,
        "cc": cc,
        "subject": subject,
        "bulk": bulk,
        "reply": reply,
        "attachments": names.len(),
        "pdf": !pdf_text.is_empty(),
        // Partly downloaded and its attachments not beside it: what Google has would be more.
        "missing_attachments": partial && beside.is_empty(),
        "body_chars": body.chars().count(),
    });
    Ok((prompt, keep))
}

/// The model file of the working folder at `~/zetlyn` (or ZETLYN_MODELS), loaded for this scan.
fn model_ready() -> Result<(), kernable::BoxError> {
    let models = std::env::var("ZETLYN_MODELS").map(PathBuf::from).unwrap_or_else(|_| PathBuf::from(std::env::var("HOME").unwrap_or_default()).join("zetlyn/models"));
    crate::llm::init(&models);
    let _ = crate::ocr::DIR.set(models.clone());
    if !crate::llm::present(MODEL) {
        return Err(format!("the model qwen3-8b is not in {}", models.join("llm").display()).into());
    }
    Ok(())
}

/// Asks the model for each item and appends a line per item to `out/results.jsonl`; items done
/// before (by id) are skipped, so a stopped scan goes on where it was. Only counts on the screen.
async fn scan<T>(out: &Path, items: &[T], read: impl Fn(&T) -> Result<(String, Value), String>, what: &str) -> Result<(), kernable::BoxError> {
    std::fs::create_dir_all(out)?;
    let results = out.join("results.jsonl");
    let done: HashSet<String> = std::fs::read_to_string(&results)
        .unwrap_or_default()
        .lines()
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
        .filter_map(|v| v["id"].as_str().map(String::from))
        .collect();
    println!("{} {what}s picked; {} done before", items.len(), done.len());
    let mut file = std::fs::OpenOptions::new().create(true).append(true).open(&results)?;
    let (mut n, mut failed, t0) = (0usize, 0usize, std::time::Instant::now());
    for item in items {
        let (prompt, mut keep) = match read(item) {
            Ok(x) => x,
            Err(_) => {
                failed += 1;
                continue;
            }
        };
        if done.contains(keep["id"].as_str().unwrap_or("")) {
            continue;
        }
        let t = std::time::Instant::now();
        match crate::model::ask_json(MODEL, SYSTEM, &prompt, schema()).await {
            Ok(v) => keep["model"] = v,
            Err(e) => {
                keep["model_error"] = json!(e);
                failed += 1;
            }
        }
        keep["seconds"] = json!((t.elapsed().as_secs_f64() * 10.0).round() / 10.0);
        writeln!(file, "{keep}")?;
        n += 1;
        if n % 10 == 0 {
            println!("{n} read · {failed} failed · {:.1} s a {what}", t0.elapsed().as_secs_f64() / n as f64);
        }
    }
    println!("done: {n} read, {failed} failed, {:.0} s in all", t0.elapsed().as_secs_f64());
    // The model unloaded before the program ends, as `serve` does: else llama.cpp crashes on exit.
    let _ = tokio::task::spawn_blocking(crate::llm::shutdown).await;
    Ok(())
}

/// `zetlyn scan-mail FOLDER [COUNT]`: COUNT random mails of the Mail app.
pub async fn run(folder: &str, count: usize) -> Result<(), kernable::BoxError> {
    model_ready()?;
    let all = find(&store()?);
    println!("{} mail files", all.len());
    scan(Path::new(folder), &pick(all, count), read, "mail").await
}

const DOC_CHARS: usize = 3_000;
const DOC_KINDS: [&str; 5] = ["pdf", "png", "jpg", "jpeg", "tif"];

/// The documents in a folder (subfolders too) that Zetlyn can read: PDFs and pictures.
fn documents(dir: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = walkdir::WalkDir::new(dir)
        .into_iter()
        .filter_map(Result::ok)
        .map(|e| e.path().to_path_buf())
        .filter(|p| p.is_file() && p.extension().and_then(|x| x.to_str()).is_some_and(|x| DOC_KINDS.contains(&x.to_lowercase().as_str())))
        .collect();
    v.sort();
    v
}

/// One document: its text (a PDF's text layer, else text recognition if its models are there).
fn read_document(p: &PathBuf) -> Result<(String, Value), String> {
    let bytes = std::fs::read(p).map_err(|e| e.to_string())?;
    let pdf = p.extension().is_some_and(|x| x.eq_ignore_ascii_case("pdf"));
    let mut ocr = false;
    let mut text = if pdf {
        match crate::pdftext::extract(bytes.clone()) {
            Ok(crate::pdftext::Text::Some(t)) => t,
            _ => String::new(),
        }
    } else {
        String::new()
    };
    if text.trim().is_empty() && crate::ocr::downloaded() {
        text = if pdf { crate::ocr::pdf_text(&bytes) } else { crate::ocr::image_text(&bytes) }.unwrap_or_default();
        ocr = !text.trim().is_empty();
    }
    if text.trim().is_empty() {
        return Err("no text".into());
    }
    let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("").to_string();
    let modified = std::fs::metadata(p).and_then(|m| m.modified()).ok().map(chrono_like).unwrap_or_default();
    let body: String = text.chars().take(DOC_CHARS).collect();
    let prompt = format!("Document: {name}\nFile date: {modified}\n\n{body}");
    let keep = json!({ "id": hash(&p.to_string_lossy()), "source": "document", "path": p, "name": name, "date": modified, "ocr": ocr, "chars": text.chars().count() });
    Ok((prompt, keep))
}

/// A file time as YYYY-MM-DD (UTC).
fn chrono_like(t: std::time::SystemTime) -> String {
    let secs = t.duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    crate::conversations::day(secs)
}

/// `zetlyn scan-docs FOLDER OUT [COUNT]`: the documents of FOLDER, read like mails.
pub async fn run_docs(folder: &str, out: &str, count: usize) -> Result<(), kernable::BoxError> {
    model_ready()?;
    let mut all = documents(Path::new(folder));
    println!("{} documents (PDFs and pictures)", all.len());
    all.truncate(count);
    scan(Path::new(out), &all, read_document, "document").await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mailbox_kinds_and_the_pick_leave_out_trash_junk_and_drafts() {
        assert_eq!(kind_of_box("INBOX.mbox"), "inbox");
        assert_eq!(kind_of_box("[Gmail]/All Mail.mbox"), "archive");
        assert_eq!(kind_of_box("Papierkorb.mbox"), "trash");
        let f = |m: &'static str, i: usize| Found { path: PathBuf::from(format!("/x/{i}.emlx")), account: 1, mailbox: m };
        let all: Vec<Found> = (0..50).map(|i| f(["inbox", "trash", "junk", "drafts", "archive"][i % 5], i)).collect();
        let p = pick(all, 100);
        assert_eq!(p.len(), 20);
        assert!(p.iter().all(|x| matches!(x.mailbox, "inbox" | "archive")));
        let again = pick((0..50).map(|i| f(["inbox", "trash", "junk", "drafts", "archive"][i % 5], i)).collect(), 5);
        assert_eq!(again.iter().map(|x| x.path.clone()).collect::<Vec<_>>(), p[..5].iter().map(|x| x.path.clone()).collect::<Vec<_>>());
    }

    #[test]
    fn an_emlx_gives_its_message() {
        assert_eq!(message_of(b"5\nHello<plist/>"), b"Hello");
    }

    #[test]
    fn the_schema_holds_no_free_text_but_the_counterpart() {
        let s = schema();
        let free: Vec<&String> = s["properties"].as_object().unwrap().iter().filter(|(_, v)| v["type"] == json!(["string", "null"]) && v.get("pattern").is_none()).map(|(k, _)| k).collect();
        assert_eq!(free, vec!["counterpart"]);
    }
}
