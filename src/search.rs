//! Search over everything a mandate has: its runs (kept and sorted out), documents (with their
//! text), conversations and knowledge. Before Zetlyn answers, it searches here and gives the model
//! only the hits, instead of everything.
//!
//! - **Full text**: SQLite FTS5 with the trigram tokenizer (BM25 ranking; parts of words match, so
//!   "dameware" finds "DameWare" and typos still hit).
//! - **Meaning**: embeddings by multilingual-e5-small (local, ONNX via fastembed; downloaded once to
//!   `models/` in the working folder), so "remote maintenance tool" can find DameWare without the word.
//! - Both rankings are merged (reciprocal rank fusion).
//!
//! The index is a derived view, rebuilt from kernable's read models, never the truth. It lives in
//! memory and is kept on disk only encrypted (`data/search.sealed`, see `sealed`), written after
//! each change. Vectors are cached by the hash of the text they were made from.

use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    sync::{Mutex, OnceLock},
};

use fastembed::{EmbeddingModel, TextEmbedding, TextInitOptions};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::{
    conversations,
    domain::{self, WORK, Zetlyn},
    flows,
};

struct Index {
    db: Mutex<Connection>,
}

static INDEX: OnceLock<Index> = OnceLock::new();
static SEALED_PATH: OnceLock<PathBuf> = OnceLock::new();

/// Writes the index to disk, encrypted (after it changed).
fn save() -> Result<(), String> {
    let (Ok(idx), Some(path)) = (index(), SEALED_PATH.get()) else { return Ok(()) };
    let mut db = idx.db.lock().unwrap();
    let data = db.serialize(rusqlite::MAIN_DB).map_err(|e| e.to_string())?;
    crate::sealed::write(path, &data)
}
/// The embedding model once it is loaded from `models/`.
static EMBEDDER: Mutex<Option<TextEmbedding>> = Mutex::new(None);
/// `missing`, `downloading`, `loading`, `ready` or `failed: …`.
static EMBED_STATE: Mutex<String> = Mutex::new(String::new());
static MODELS: OnceLock<PathBuf> = OnceLock::new();
/// The embedding model: multilingual (German and English), small, local.
pub const EMBED_MODEL: &str = "multilingual-e5-small";
/// About what the download takes on disk.
pub const EMBED_SIZE: &str = "about 490 MB";

/// A thing that can be found.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Doc {
    /// `run:<item>`, `doc:<sha256>`, `msg:<conversation>:<n>`, `fact:<id>`.
    pub id: String,
    pub mandate: String,
    /// `run`, `document`, `message`, `knowledge`.
    pub kind: String,
    pub title: String,
    pub body: String,
    pub status: String,
    /// Unix seconds.
    pub at: i64,
}

/// A hit, with how each search ranked it.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Hit {
    pub id: String,
    pub kind: String,
    pub title: String,
    pub status: String,
    pub snippet: String,
    pub at: i64,
    /// Rank in the full-text search (1 = best), if it was found there.
    pub text_rank: Option<usize>,
    /// Cosine similarity of meaning, if it was among the closest.
    pub meaning: Option<f32>,
    pub score: f64,
}

pub fn open(internal: &std::path::Path, models: &std::path::Path) -> Result<(), String> {
    // The plain file of before goes: it held words from conversations and documents in clear.
    for f in ["search.db", "search.db-wal", "search.db-shm"] {
        let _ = std::fs::remove_file(internal.join(f));
    }
    let path = internal.join("search.sealed");
    let mut db = Connection::open_in_memory().map_err(|e| e.to_string())?;
    if let Ok(bytes) = std::fs::read(&path) {
        // A file that does not open (another key, damaged) is dropped: the index is rebuilt.
        match crate::sealed::open(&bytes) {
            Ok(plain) => {
                if let Err(e) = db.deserialize_read_exact(rusqlite::MAIN_DB, &plain[..], plain.len(), false) {
                    eprintln!("search: the kept index does not load ({e}); it is rebuilt");
                    db = Connection::open_in_memory().map_err(|e| e.to_string())?;
                }
            }
            Err(e) => eprintln!("search: {e}; the index is rebuilt"),
        }
    }
    let _ = SEALED_PATH.set(path);
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS docs (id TEXT PRIMARY KEY, mandate TEXT, kind TEXT, title TEXT, body TEXT, status TEXT, at INTEGER, hash TEXT);
         CREATE INDEX IF NOT EXISTS docs_mandate ON docs(mandate);
         CREATE VIRTUAL TABLE IF NOT EXISTS docs_fts USING fts5(id UNINDEXED, title, body, tokenize='trigram');
         CREATE TABLE IF NOT EXISTS vectors (hash TEXT PRIMARY KEY, vec BLOB);
         CREATE TABLE IF NOT EXISTS words (mandate TEXT, word TEXT, n INTEGER, PRIMARY KEY (mandate, word));",
    )
    .map_err(|e| format!("search index: {e}"))?;
    let _ = INDEX.set(Index { db: Mutex::new(db) });
    let _ = MODELS.set(models.to_path_buf());
    let _ = crate::ocr::DIR.set(models.to_path_buf());
    Ok(())
}

fn index() -> Result<&'static Index, String> {
    INDEX.get().ok_or_else(|| "the search index is not open".to_string())
}

fn hash(d: &Doc) -> String {
    hex::encode(Sha256::digest(format!("{}\n{}", d.title, d.body).as_bytes()))
}

fn cut(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}

/// Brings the index up to date with kernable's read models: new and changed things are written,
/// things that are gone are removed. Document texts are read from the data store only when new.
pub async fn refresh(z: &Zetlyn) -> Result<usize, kernable::BoxError> {
    let idx = index()?;
    let known: HashMap<String, String> = {
        let db = idx.db.lock().unwrap();
        let mut st = db.prepare("SELECT id, hash FROM docs")?;
        let rows = st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
        rows.filter_map(Result::ok).collect()
    };
    let mut docs: Vec<Doc> = vec![];
    // Results, with how you marked them: they stay when runs are cleaned up.
    for r in crate::results::list(z, None, None).await? {
        let k = &r.kept;
        let mut body = vec![format!("state: {}", r.state)];
        for (label, v) in [("url", &k.url), ("summary", &k.summary), ("why", &k.why), ("note", &r.note)] {
            if !v.is_empty() {
                body.push(format!("{label}: {v}"));
            }
        }
        if let Some(d) = k.data["published"].as_str() {
            body.push(format!("published: {d}"));
        }
        docs.push(Doc { id: format!("result:{}", r.id), mandate: k.mandate.clone(), kind: "result".into(), title: k.title.clone(), body: body.join("\n"), status: r.state.clone(), at: k.at });
    }
    // Runs, kept and sorted out.
    for i in flows::items(z, json!({})).await? {
        let d = &i.data;
        let title = d["title"].as_str().or(d["subject"].as_str()).or(d["name"].as_str()).unwrap_or(if i.kind == "tick" { "Scheduled run" } else { &i.id }).to_string();
        let mut body = vec![];
        for k in ["summary", "why", "url", "date", "sender_name", "sender", "subject", "name"] {
            if let Some(v) = d[k].as_str().filter(|v| !v.is_empty() && *v != title) {
                body.push(format!("{k}: {v}"));
            }
        }
        for k in ["label", "brief"] {
            if let Some(v) = d[k].as_str() {
                body.push(format!("{k}: {v}"));
            }
        }
        if d["fields"].is_object() {
            body.push(format!("fields: {}", d["fields"]));
        }
        for st in i.history.iter().filter(|s| !s.note.is_empty()) {
            body.push(st.note.clone());
        }
        docs.push(Doc { id: format!("run:{}", i.id), mandate: i.mandate.clone(), kind: "run".into(), title, body: body.join("\n"), status: i.status.clone(), at: i.at });
    }
    // Documents, with their text: read from the data store only when the document is new or changed.
    let mut texts: HashMap<String, String> = HashMap::new();
    for row in domain::documents(z, None).await? {
        let read = row.read.as_ref();
        let mut body = vec![format!("from {} <{}> · {}", row.data.source.sender_name, row.data.source.sender, row.data.source.subject)];
        if let Some(r) = read {
            body.push(format!("kind: {}", r.kind));
            if !r.fields.is_empty() {
                body.push(serde_json::to_string(&r.fields).unwrap_or_default());
            }
        }
        let d = Doc {
            id: format!("doc:{}", row.data.sha256),
            mandate: row.data.mandate.clone(),
            kind: "document".into(),
            title: row.data.name.clone(),
            body: body.join("\n"),
            status: read.map(|r| r.kind.clone()).unwrap_or("not read".into()),
            at: row.data.source.received,
        };
        if known.get(&d.id) != Some(&hash(&d)) {
            if let Some(key) = read.and_then(|r| r.text_key.clone()) {
                if let Ok(Some(t)) = z.kernable.data().get(WORK, &key).await {
                    texts.insert(d.id.clone(), cut(&String::from_utf8_lossy(&t.data), 6000));
                }
            }
        }
        docs.push(d);
    }
    // Conversations and knowledge, per mandate.
    let o = domain::overview(z).await?;
    for mandate in o["mandates"].as_object().map(|m| m.keys().cloned().collect::<Vec<_>>()).unwrap_or_default() {
        if let Some(list) = conversations::list(z, &mandate).await?.as_array() {
            for c in list {
                let Some(cid) = c["id"].as_str() else { continue };
                let Some(conv) = conversations::get(z, cid).await? else { continue };
                for (n, m) in conv.messages.iter().enumerate() {
                    docs.push(Doc {
                        id: format!("msg:{cid}:{n}"),
                        mandate: mandate.clone(),
                        kind: "message".into(),
                        title: format!("{} · {}", if m.from == "you" { "You" } else { "Zetlyn" }, conv.title),
                        body: m.text.clone(),
                        status: m.from.clone(),
                        at: m.at,
                    });
                }
            }
        }
        for f in conversations::knowledge(z, &mandate).await? {
            docs.push(Doc { id: format!("fact:{}", f.id), mandate: mandate.clone(), kind: "knowledge".into(), title: "Knowledge".into(), body: f.fact.text.clone(), status: "saved".into(), at: f.fact.at });
        }
    }

    let mut changed = 0;
    let seen: HashSet<String> = docs.iter().map(|d| d.id.clone()).collect();
    {
        let mut db = idx.db.lock().unwrap();
        let tx = db.transaction()?;
        for d in &docs {
            // The hash is of what the read models say; a document's text comes with it when new.
            let stored = hash(d);
            if known.get(&d.id) == Some(&stored) {
                continue;
            }
            let body = match texts.get(&d.id) {
                Some(t) => format!("{}\n{t}", d.body),
                None => d.body.clone(),
            };
            tx.execute(
                "INSERT INTO docs (id, mandate, kind, title, body, status, at, hash) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
                 ON CONFLICT(id) DO UPDATE SET mandate=?2, kind=?3, title=?4, body=?5, status=?6, at=?7, hash=?8",
                params![d.id, d.mandate, d.kind, d.title, body, d.status, d.at, stored],
            )?;
            tx.execute("DELETE FROM docs_fts WHERE id = ?1", [&d.id])?;
            tx.execute("INSERT INTO docs_fts (id, title, body) VALUES (?1, ?2, ?3)", params![d.id, d.title, body])?;
            changed += 1;
        }
        for id in known.keys().filter(|id| !seen.contains(*id)) {
            tx.execute("DELETE FROM docs WHERE id = ?1", [id])?;
            tx.execute("DELETE FROM docs_fts WHERE id = ?1", [id])?;
            changed += 1;
        }
        if changed > 0 {
            // The words that occur, per mandate, for fixing the spelling of search terms.
            tx.execute("DELETE FROM words", [])?;
            let mut counts: HashMap<(String, String), i64> = HashMap::new();
            {
                let mut st = tx.prepare("SELECT mandate, title || ' ' || body FROM docs WHERE kind != 'message'")?;
                let rows = st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
                for (m, text) in rows.filter_map(Result::ok) {
                    for w in words_of(&text) {
                        *counts.entry((m.clone(), w)).or_default() += 1;
                    }
                }
            }
            for ((m, w), n) in counts {
                tx.execute("INSERT INTO words (mandate, word, n) VALUES (?1, ?2, ?3)", params![m, w, n])?;
            }
        }
        tx.commit()?;
    }
    Ok(changed)
}

fn models_dir() -> PathBuf {
    MODELS.get().cloned().unwrap_or_else(|| PathBuf::from("models"))
}

/// Whether the model's files are in `models/` (a finished download).
pub fn downloaded() -> bool {
    let snaps = models_dir().join("models--intfloat--multilingual-e5-small/snapshots");
    std::fs::read_dir(snaps).into_iter().flatten().flatten().any(|d| d.path().join("onnx/model.onnx").is_file() && d.path().join("tokenizer.json").is_file())
}

/// About the bytes of a finished download (model, tokenizer, configs).
pub const EMBED_BYTES: u64 = 487_500_000;

/// The bytes in a folder, all files below it (a download in progress included).
fn dir_bytes(dir: &std::path::Path) -> u64 {
    let Ok(entries) = std::fs::read_dir(dir) else { return 0 };
    entries
        .flatten()
        .map(|e| match e.file_type() {
            Ok(t) if t.is_dir() => dir_bytes(&e.path()),
            Ok(t) if t.is_file() => e.metadata().map(|m| m.len()).unwrap_or(0),
            _ => 0,
        })
        .sum()
}

/// What search by meaning can do now, for setup and Space settings.
pub fn embed_status() -> Value {
    let state = EMBED_STATE.lock().unwrap().clone();
    let state = if state.is_empty() { if downloaded() { "downloaded".to_string() } else { "missing".to_string() } } else { state };
    json!({ "model": EMBED_MODEL, "size": EMBED_SIZE, "bytes_total": EMBED_BYTES, "bytes": dir_bytes(&models_dir()), "state": state, "folder": models_dir() })
}

fn load(download: bool) -> Result<TextEmbedding, String> {
    TextEmbedding::try_new(TextInitOptions::new(EmbeddingModel::MultilingualE5Small).with_cache_dir(models_dir()).with_show_download_progress(false))
        .map_err(|e| format!("{}: {e}", if download { "download failed" } else { "could not load" }))
}

/// Downloads the model into `models/` and loads it. Blocking: call from `spawn_blocking`.
/// Only on your request (Space settings); nothing downloads by itself.
pub fn download() -> Result<(), String> {
    {
        let mut st = EMBED_STATE.lock().unwrap();
        if st.as_str() == "downloading" {
            return Err("the download is already running".into());
        }
        *st = "downloading".into();
    }
    match load(true) {
        Ok(m) => {
            *EMBEDDER.lock().unwrap() = Some(m);
            *EMBED_STATE.lock().unwrap() = "ready".into();
            Ok(())
        }
        Err(e) => {
            *EMBED_STATE.lock().unwrap() = format!("failed: {e}");
            Err(e)
        }
    }
}

/// Runs `f` with the model, loading it from disk the first time; `None` if it is not downloaded.
fn with_model<T>(f: impl FnOnce(&mut TextEmbedding) -> Result<T, String>) -> Result<Option<T>, String> {
    let mut guard = EMBEDDER.lock().unwrap();
    if guard.is_none() {
        let state = EMBED_STATE.lock().unwrap().clone();
        if !downloaded() || state == "downloading" || state.starts_with("failed") {
            return Ok(None);
        }
        *EMBED_STATE.lock().unwrap() = "loading".into();
        match load(false) {
            Ok(m) => {
                *guard = Some(m);
                *EMBED_STATE.lock().unwrap() = "ready".into();
            }
            Err(e) => {
                *EMBED_STATE.lock().unwrap() = format!("failed: {e}");
                return Ok(None);
            }
        }
    }
    f(guard.as_mut().unwrap()).map(Some)
}

fn to_blob(v: &[f32]) -> Vec<u8> {
    v.iter().flat_map(|x| x.to_le_bytes()).collect()
}

fn from_blob(b: &[u8]) -> Vec<f32> {
    b.chunks_exact(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect()
}

/// Makes the missing vectors (in batches). Blocking: call it from `spawn_blocking`.
pub fn embed_missing(limit: usize) -> Result<usize, String> {
    let idx = index()?;
    let todo: Vec<(String, String)> = {
        let db = idx.db.lock().unwrap();
        let mut st = db
            .prepare("SELECT d.hash, d.title || char(10) || d.body FROM docs d LEFT JOIN vectors v ON v.hash = d.hash WHERE v.hash IS NULL GROUP BY d.hash LIMIT ?1")
            .map_err(|e| e.to_string())?;
        let rows = st.query_map([limit as i64], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))).map_err(|e| e.to_string())?;
        rows.filter_map(Result::ok).collect()
    };
    if todo.is_empty() {
        return Ok(0);
    }
    let texts: Vec<String> = todo.iter().map(|(_, t)| format!("passage: {}", cut(t, 1200))).collect();
    let Some(vecs) = with_model(|m| m.embed(texts, Some(32)).map_err(|e| e.to_string()))? else { return Ok(0) };
    let db = idx.db.lock().unwrap();
    for ((h, _), v) in todo.iter().zip(vecs) {
        db.execute("INSERT OR REPLACE INTO vectors (hash, vec) VALUES (?1, ?2)", params![h, to_blob(&v)]).map_err(|e| e.to_string())?;
    }
    Ok(todo.len())
}

/// Keeps the index current while Zetlyn runs (every 30 s), and makes vectors in the background.
pub fn start(z: Zetlyn) {
    tokio::spawn(async move {
        loop {
            let mut changed = match refresh(&z).await {
                Ok(n) => n > 0,
                Err(e) => {
                    eprintln!("search: {e}");
                    false
                }
            };
            loop {
                match tokio::task::spawn_blocking(|| embed_missing(256)).await {
                    Ok(Ok(n)) if n > 0 => {
                        changed = true;
                        continue;
                    }
                    Ok(Err(e)) => eprintln!("search: {e}"),
                    _ => {}
                }
                break;
            }
            if changed {
                if let Err(e) = tokio::task::spawn_blocking(save).await.unwrap_or_else(|e| Err(e.to_string())) {
                    eprintln!("search: could not keep the index: {e}");
                }
            }
            tokio::time::sleep(std::time::Duration::from_secs(30)).await;
        }
    });
}

/// The words of a text, lowercased, 4 to 40 letters.
fn words_of(text: &str) -> impl Iterator<Item = String> + '_ {
    text.split(|c: char| !c.is_alphanumeric()).filter(|w| (4..=40).contains(&w.chars().count()) && !w.chars().all(|c| c.is_ascii_digit())).map(|w| w.to_lowercase())
}

fn levenshtein(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    for i in 1..=a.len() {
        let mut cur = vec![i; b.len() + 1];
        for j in 1..=b.len() {
            cur[j] = (prev[j] + 1).min(cur[j - 1] + 1).min(prev[j - 1] + usize::from(a[i - 1] != b[j - 1]));
        }
        prev = cur;
    }
    prev[b.len()]
}

/// Words in this mandate's things that are spelled like the term (a typo or two away), most
/// frequent first. A term that occurs as it is needs no fixing. Matches parts of compound words
/// too ("damewre" → "dameware" in "DameWare").
pub fn spelled_like(mandate: &str, term: &str, max: usize) -> Result<Vec<String>, String> {
    let t = term.to_lowercase();
    let n = t.chars().count();
    // Short words are too often ordinary words that are simply not in the data.
    if n < 6 || t.contains(' ') {
        return Ok(vec![]);
    }
    let db = index()?.db.lock().unwrap();
    let exists: bool = db
        .query_row("SELECT EXISTS(SELECT 1 FROM docs_fts f JOIN docs d ON d.id = f.id WHERE docs_fts MATCH ?1 AND d.mandate = ?2 AND d.kind != 'message')", params![format!("\"{}\"", t.replace('"', "")), mandate], |r| r.get(0))
        .unwrap_or(false);
    if exists {
        return Ok(vec![]);
    }
    let allowed = if n <= 7 { 1 } else { 2 };
    let mut st = db.prepare("SELECT word, n FROM words WHERE mandate = ?1").map_err(|e| e.to_string())?;
    let rows = st.query_map([mandate], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))).map_err(|e| e.to_string())?;
    let mut close: Vec<(usize, i64, String)> = vec![];
    for (w, c) in rows.filter_map(Result::ok) {
        let wn = w.chars().count();
        // The whole word, or the part of a longer word that starts the same.
        let whole = if wn.abs_diff(n) <= allowed { levenshtein(&t, &w) } else { usize::MAX };
        let head = if wn > n + allowed { levenshtein(&t, &w.chars().take(n + 1).collect::<String>()).min(levenshtein(&t, &w.chars().take(n).collect::<String>())) } else { usize::MAX };
        let d = whole.min(head);
        if d <= allowed && d > 0 {
            let fixed = if whole <= head { w.clone() } else { w.chars().take(n + usize::from(levenshtein(&t, &w.chars().take(n + 1).collect::<String>()) <= levenshtein(&t, &w.chars().take(n).collect::<String>()))).collect() };
            close.push((d, c, fixed));
        }
    }
    close.sort_by(|a, b| a.0.cmp(&b.0).then(b.1.cmp(&a.1)));
    let mut out: Vec<String> = vec![];
    for (_, _, w) in close {
        if !out.contains(&w) {
            out.push(w);
        }
        if out.len() >= max {
            break;
        }
    }
    Ok(out)
}

/// Whether a term occurs anywhere in this mandate's things.
pub fn occurs(mandate: &str, term: &str) -> Result<bool, String> {
    let t = term.trim().replace('"', "");
    if t.chars().count() < 3 {
        return Ok(false);
    }
    let db = index()?.db.lock().unwrap();
    db.query_row(
        "SELECT EXISTS(SELECT 1 FROM docs_fts f JOIN docs d ON d.id = f.id WHERE docs_fts MATCH ?1 AND d.mandate = ?2 AND d.kind != 'message')",
        params![format!("\"{t}\""), mandate],
        |r| r.get(0),
    )
    .map_err(|e| e.to_string())
}

/// Full-text search for any of the terms (each at least 3 characters), BM25 order.
fn text_search(mandate: &str, terms: &[String], skip: &str, limit: usize) -> Result<Vec<String>, String> {
    let quoted: Vec<String> = terms
        .iter()
        .map(|t| t.trim().replace('"', ""))
        .filter(|t| t.chars().count() >= 3)
        .map(|t| format!("\"{t}\""))
        .collect();
    if quoted.is_empty() {
        return Ok(vec![]);
    }
    let db = index()?.db.lock().unwrap();
    let total: i64 = db.query_row("SELECT count(*) FROM docs WHERE mandate = ?1 AND kind != 'message'", [mandate], |r| r.get(0)).unwrap_or(0);
    let telling: Vec<String> = quoted
        .iter()
        .filter(|q| {
            let n: i64 = db
                .query_row("SELECT count(*) FROM docs_fts f JOIN docs d ON d.id = f.id WHERE docs_fts MATCH ?1 AND d.mandate = ?2 AND d.kind != 'message'", params![q, mandate], |r| r.get(0))
                .unwrap_or(0);
            total < 20 || n * 3 < total
        })
        .cloned()
        .collect();
    let quoted = if telling.is_empty() { quoted } else { telling };
    let mut st = db
        .prepare("SELECT f.id FROM docs_fts f JOIN docs d ON d.id = f.id WHERE docs_fts MATCH ?1 AND d.mandate = ?2 AND d.id NOT LIKE ?4 AND d.kind != 'message' ORDER BY bm25(docs_fts) LIMIT ?3")
        .map_err(|e| e.to_string())?;
    let rows = st.query_map(params![quoted.join(" OR "), mandate, limit as i64, skip], |r| r.get::<_, String>(0)).map_err(|e| e.to_string())?;
    Ok(rows.filter_map(Result::ok).collect())
}

/// For the setup's check: how close in meaning each note is to the query (cosine), or None when
/// the model is not here. Blocking.
pub fn meaning_check(query: &str, notes: &[&str]) -> Result<Option<Vec<f32>>, String> {
    let mut texts = vec![format!("query: {query}")];
    texts.extend(notes.iter().map(|n| format!("passage: {n}")));
    let Some(v) = with_model(|m| m.embed(texts, None).map_err(|e| e.to_string()))? else { return Ok(None) };
    let norm = |v: &[f32]| v.iter().map(|x| x * x).sum::<f32>().sqrt().max(1e-9);
    let q = &v[0];
    Ok(Some(v[1..].iter().map(|n| n.iter().zip(q).map(|(a, b)| a * b).sum::<f32>() / (norm(n) * norm(q))).collect()))
}

/// The closest in meaning to the question. Blocking.
fn meaning_search(mandate: &str, question: &str, skip: &str, limit: usize) -> Result<Vec<(String, f32)>, String> {
    let Some(mut q) = with_model(|m| m.embed(vec![format!("query: {question}")], None).map_err(|e| e.to_string()))? else { return Ok(vec![]) };
    let q = q.remove(0);
    let db = index()?.db.lock().unwrap();
    let mut st = db.prepare("SELECT d.id, v.vec FROM docs d JOIN vectors v ON v.hash = d.hash WHERE d.mandate = ?1 AND d.id NOT LIKE ?2 AND d.kind != 'message'").map_err(|e| e.to_string())?;
    let rows = st.query_map([mandate, skip], |r| Ok((r.get::<_, String>(0)?, r.get::<_, Vec<u8>>(1)?))).map_err(|e| e.to_string())?;
    let norm = |v: &[f32]| v.iter().map(|x| x * x).sum::<f32>().sqrt().max(1e-9);
    let qn = norm(&q);
    let mut scored: Vec<(String, f32)> = rows
        .filter_map(Result::ok)
        .map(|(id, b)| {
            let v = from_blob(&b);
            let dot: f32 = v.iter().zip(&q).map(|(a, b)| a * b).sum();
            (id, dot / (norm(&v) * qn))
        })
        .collect();
    scored.sort_by(|a, b| b.1.total_cmp(&a.1));
    scored.truncate(limit);
    Ok(scored)
}

fn snippet(title: &str, body: &str, terms: &[String]) -> String {
    let lower = body.to_lowercase();
    for t in terms {
        let t = t.to_lowercase();
        if t.chars().count() < 3 {
            continue;
        }
        if let Some(pos) = lower.find(&t) {
            let start = lower[..pos].char_indices().rev().nth(80).map(|(i, _)| i).unwrap_or(0);
            let text: String = body[start..].chars().take(220).collect();
            return format!("{}{}", if start > 0 { "…" } else { "" }, text.replace('\n', " · "));
        }
    }
    let _ = title;
    cut(&body.replace('\n', " · "), 200)
}

/// What a search found, with its parts for the debug view.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Found {
    pub hits: Vec<Hit>,
    /// Hits per status, over all text hits (not only the ones shown).
    pub by_status: HashMap<String, usize>,
    pub text_hits: usize,
    pub meaning_used: bool,
    pub note: String,
}

/// Hybrid search: full text and meaning, merged by reciprocal rank fusion. Blocking.
/// `conversation`: the one being answered, left out (its messages are given to the model anyway).
pub fn search(mandate: &str, question: &str, terms: &[String], conversation: &str, limit: usize) -> Result<Found, String> {
    let skip = format!("msg:{conversation}:%");
    let text = text_search(mandate, terms, &skip, 60)?;
    let meaning = meaning_search(mandate, question, &skip, 30).unwrap_or_default();
    let mut score: HashMap<String, f64> = HashMap::new();
    const K: f64 = 60.0;
    for (r, id) in text.iter().enumerate() {
        *score.entry(id.clone()).or_default() += 1.0 / (K + r as f64 + 1.0);
    }
    // Meaning only counts for the closest few, and only near the best (e5 rates almost everything
    // above 0.8, so a fixed bar lets everything in).
    let best = meaning.first().map(|m| m.1).unwrap_or(0.0);
    for (r, (id, s)) in meaning.iter().enumerate().take(8) {
        if *s >= 0.83 && *s >= best - 0.03 {
            *score.entry(id.clone()).or_default() += 1.0 / (K + r as f64 + 1.0);
        }
    }
    let mut ranked: Vec<(String, f64)> = score.into_iter().collect();
    ranked.sort_by(|a, b| b.1.total_cmp(&a.1));
    ranked.truncate(limit);
    let db = index()?.db.lock().unwrap();
    let mut by_status: HashMap<String, usize> = HashMap::new();
    for id in &text {
        if let Ok(s) = db.query_row("SELECT status FROM docs WHERE id = ?1", [id], |r| r.get::<_, String>(0)) {
            *by_status.entry(s).or_default() += 1;
        }
    }
    let mut hits = vec![];
    for (id, s) in ranked {
        let row = db
            .query_row("SELECT kind, title, body, status, at FROM docs WHERE id = ?1", [&id], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?, r.get::<_, i64>(4)?))
            })
            .optional()
            .map_err(|e| e.to_string())?;
        let Some((kind, title, body, status, at)) = row else { continue };
        hits.push(Hit {
            snippet: snippet(&title, &body, terms),
            text_rank: text.iter().position(|x| x == &id).map(|p| p + 1),
            meaning: meaning.iter().find(|(x, _)| x == &id).map(|(_, s)| (s * 1000.0).round() / 1000.0),
            score: (s * 10000.0).round() / 10000.0,
            id,
            kind,
            title,
            status,
            at,
        });
    }
    let state = match EMBED_STATE.lock().unwrap().as_str() {
        "ready" => String::new(),
        "downloading" => "search by meaning: the model is downloading; words only for now".into(),
        _ if !downloaded() => format!("search by meaning is off: the model ({EMBED_MODEL}) is not downloaded (Space settings → Model)"),
        other => format!("search by meaning: {other}"),
    };
    Ok(Found { hits, by_status, text_hits: text.len(), meaning_used: !meaning.is_empty(), note: state })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn full_text_finds_parts_of_words_in_any_case() {
        let dir = std::env::temp_dir().join(format!("zetlyn-search-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let db = Connection::open(dir.join("t.db")).unwrap();
        db.execute_batch("CREATE VIRTUAL TABLE f USING fts5(id UNINDEXED, title, body, tokenize='trigram');").unwrap();
        db.execute("INSERT INTO f VALUES ('a', 'Miete Softwarelizenzen DameWare Mini RC', '')", []).unwrap();
        db.execute("INSERT INTO f VALUES ('b', 'Neubau Versorgungstechnikgebäude', '')", []).unwrap();
        let hit: Vec<String> = db.prepare("SELECT id FROM f WHERE f MATCH '\"dameware\" OR \"fernwartung\"'").unwrap().query_map([], |r| r.get(0)).unwrap().filter_map(Result::ok).collect();
        assert_eq!(hit, vec!["a"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn snippets_show_the_match() {
        let s = snippet("t", "lots of text before. Miete Softwarelizenzen DameWare Mini RC and after", &["dameware".into()]);
        assert!(s.contains("DameWare"));
    }

    #[test]
    fn typos_are_a_short_distance() {
        assert_eq!(levenshtein("damewre", "dameware"), 1);
        assert_eq!(levenshtein("fernwartung", "fernwartung"), 0);
        assert!(levenshtein("damewre", "damenwre") <= 2);
    }

    #[test]
    fn vectors_round_trip() {
        let v = vec![0.5f32, -1.25, 3.0];
        assert_eq!(from_blob(&to_blob(&v)), v);
    }
}
