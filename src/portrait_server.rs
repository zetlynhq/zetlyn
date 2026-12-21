//! The portrait server (`zetlyn portrait-server`): what runs on zetlyn.com, or on this Mac for
//! tests. It holds signed snapshots only (`portrait::Envelope`), answers visitors and agents from a
//! snapshot alone, keeps a directory of public portraits, and keeps messages sealed to their
//! owner's Mac until it fetches them. It has no key of anyone's and no way to any Mac: what it
//! does not have, it cannot leak. Publishing it on zetlyn.com is the founder's.
//!
//! Folder: `portraits/<handle>.json` (the envelope as sent), `drops/<handle>.jsonl` (sealed
//! messages, removed when fetched).

use std::{
    collections::HashMap,
    net::SocketAddr,
    path::PathBuf,
    sync::{Arc, Mutex},
};

use axum::{
    Json, Router,
    extract::{ConnectInfo, Path, Query, State},
    http::{HeaderMap, StatusCode},
    response::{Html, IntoResponse, Response},
    routing::{get, post},
};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::portrait::{self, Envelope};

struct Server {
    dir: PathBuf,
    model: String,
    /// (who, what, handle) → (day, count).
    counts: Mutex<HashMap<(String, &'static str, String), (i64, u32)>>,
    /// Owner requests seen ((what, handle) → time in ms), against replays.
    last_owner: Mutex<HashMap<(String, String), i64>>,
    /// One writer at a time per folder.
    write: Mutex<()>,
}

type S = State<Arc<Server>>;

fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

fn err(code: StatusCode, msg: &str) -> Response {
    (code, Json(json!({ "error": msg }))).into_response()
}

impl Server {
    fn file(&self, handle: &str) -> PathBuf {
        self.dir.join("portraits").join(format!("{handle}.json"))
    }
    fn drop_file(&self, handle: &str) -> PathBuf {
        self.dir.join("drops").join(format!("{handle}.jsonl"))
    }
    fn load(&self, handle: &str) -> Option<Envelope> {
        if !portrait::handle_ok(handle) {
            return None;
        }
        std::fs::read(self.file(handle)).ok().and_then(|b| serde_json::from_slice(&b).ok())
    }
    /// Within today's limit for this caller, this kind of request and this portrait.
    fn allow(&self, who: &str, what: &'static str, handle: &str, per_day: u32) -> bool {
        let day = now() / 86_400;
        let mut c = self.counts.lock().unwrap();
        c.retain(|_, (d, _)| *d == day);
        let e = c.entry((who.to_string(), what, handle.to_string())).or_insert((day, 0));
        e.1 += 1;
        e.1 <= per_day
    }
    /// A signed owner request: fresh (5 minutes; `time` in milliseconds), newer than the last
    /// one of its kind, by the portrait's key.
    fn owner(&self, what: &str, handle: &str, b: &Value) -> Result<Envelope, Response> {
        let env = self.load(handle).ok_or_else(|| err(StatusCode::NOT_FOUND, "no such portrait"))?;
        let t = b["time"].as_i64().unwrap_or(0);
        if (now() * 1000 - t).abs() > 300_000 {
            return Err(err(StatusCode::UNAUTHORIZED, "too old"));
        }
        portrait::verify_sig(&env.snapshot.key, format!("{what}\n{handle}\n{t}").as_bytes(), b["signature"].as_str().unwrap_or("")).map_err(|_| err(StatusCode::UNAUTHORIZED, "not signed by the portrait's owner"))?;
        let mut last = self.last_owner.lock().unwrap();
        let k = (what.to_string(), handle.to_string());
        if last.get(&k).is_some_and(|l| *l >= t) {
            return Err(err(StatusCode::UNAUTHORIZED, "seen before"));
        }
        last.insert(k, t);
        Ok(env)
    }
}

fn base(h: &HeaderMap) -> String {
    let host = h.get("host").and_then(|v| v.to_str().ok()).unwrap_or("127.0.0.1");
    let local = host.starts_with("127.0.0.1") || host.starts_with("localhost");
    format!("{}://{host}", if local { "http" } else { "https" })
}

/// Publish or replace: only by the key that first published this handle, only newer.
async fn publish(State(s): S, h: HeaderMap, Json(env): Json<Envelope>) -> Response {
    if let Err(e) = portrait::verify(&env) {
        return err(StatusCode::BAD_REQUEST, &e);
    }
    let handle = env.snapshot.handle.clone();
    let _g = s.write.lock().unwrap();
    if let Some(old) = s.load(&handle) {
        if old.snapshot.key != env.snapshot.key {
            return err(StatusCode::CONFLICT, "this address is taken");
        }
        if old.snapshot.published_at >= env.snapshot.published_at {
            return err(StatusCode::CONFLICT, "an older or the same copy");
        }
    }
    let _ = std::fs::create_dir_all(s.dir.join("portraits"));
    let tmp = s.file(&handle).with_extension("tmp");
    if std::fs::write(&tmp, serde_json::to_vec(&env).unwrap_or_default()).and_then(|_| std::fs::rename(&tmp, s.file(&handle))).is_err() {
        return err(StatusCode::INTERNAL_SERVER_ERROR, "could not keep it");
    }
    Json(json!({ "ok": true, "url": format!("{}/p/{handle}", base(&h)) })).into_response()
}

async fn withdraw(State(s): S, Path(handle): Path<String>, Json(b): Json<Value>) -> Response {
    if let Err(r) = s.owner("withdraw", &handle, &b) {
        return r;
    }
    let _g = s.write.lock().unwrap();
    let _ = std::fs::remove_file(s.file(&handle));
    let _ = std::fs::remove_file(s.drop_file(&handle));
    Json(json!({ "ok": true })).into_response()
}

/// The owner's Mac takes its messages: they are removed here as they go.
async fn take(State(s): S, Path(handle): Path<String>, Json(b): Json<Value>) -> Response {
    if let Err(r) = s.owner("take", &handle, &b) {
        return r;
    }
    let _g = s.write.lock().unwrap();
    let text = std::fs::read_to_string(s.drop_file(&handle)).unwrap_or_default();
    let _ = std::fs::remove_file(s.drop_file(&handle));
    Json(Value::Array(text.lines().filter_map(|l| serde_json::from_str(l).ok()).collect())).into_response()
}

#[derive(Deserialize)]
struct Q {
    #[serde(default)]
    q: String,
}

/// The public portraits, best fitting first.
fn directory(s: &Server, q: &str, b: &str) -> Vec<Value> {
    let words: Vec<String> = q.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| w.len() > 2).map(String::from).collect();
    let mut out: Vec<(usize, Value)> = std::fs::read_dir(s.dir.join("portraits"))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| serde_json::from_slice::<Envelope>(&std::fs::read(e.path()).ok()?).ok())
        .filter(|e| e.snapshot.audience == "public")
        .filter_map(|e| {
            let p = &e.snapshot;
            let hay = format!("{} {} {}", p.name, p.intro, p.entries.iter().map(|x| format!("{} {}", x.title, x.text.chars().take(400).collect::<String>())).collect::<Vec<_>>().join(" ")).to_lowercase();
            let score = words.iter().filter(|w| hay.contains(w.as_str())).count();
            (words.is_empty() || score > 0).then(|| (score, json!({ "handle": p.handle, "name": p.name, "intro": p.intro.chars().take(300).collect::<String>(), "as_of": p.published_at, "entries": p.entries.len(), "url": format!("{b}/p/{}", p.handle), "card": format!("{b}/p/{}/.well-known/agent-card.json", p.handle) })))
        })
        .collect();
    out.sort_by(|a, b| b.0.cmp(&a.0));
    out.into_iter().take(50).map(|x| x.1).collect()
}

async fn list(State(s): S, h: HeaderMap, Query(q): Query<Q>) -> Response {
    Json(directory(&s, &q.q, &base(&h))).into_response()
}

async fn card(State(s): S, Path(handle): Path<String>) -> Response {
    match s.load(&handle) {
        Some(e) => Json(e.snapshot.card).into_response(),
        None => err(StatusCode::NOT_FOUND, "no such portrait"),
    }
}

async fn answer(s: &Server, who: &str, handle: &str, question: &str) -> Result<Value, Response> {
    let env = s.load(handle).ok_or_else(|| err(StatusCode::NOT_FOUND, "no such portrait"))?;
    let q = question.trim();
    if q.is_empty() || q.len() > 1000 {
        return Err(err(StatusCode::BAD_REQUEST, "a question, up to 1000 characters"));
    }
    if !s.allow(who, "ask", handle, 30) || !s.allow("*", "ask", handle, 1000) {
        return Err(err(StatusCode::TOO_MANY_REQUESTS, "enough questions for today"));
    }
    let p = &env.snapshot;
    let (a, used) = portrait::answer_from(&s.model, &p.name, p.published_at, &p.entries, q).await.map_err(|e| err(StatusCode::BAD_GATEWAY, &e))?;
    Ok(json!({ "answer": a, "used": used, "as_of": p.published_at }))
}

async fn ask(State(s): S, ConnectInfo(a): ConnectInfo<SocketAddr>, Path(handle): Path<String>, Json(b): Json<Value>) -> Response {
    match answer(&s, &a.ip().to_string(), &handle, b["question"].as_str().unwrap_or("")).await {
        Ok(v) => Json(v).into_response(),
        Err(r) => r,
    }
}

fn leave(s: &Server, who: &str, handle: &str, from: &str, text: &str) -> Result<(), Response> {
    let env = s.load(handle).ok_or_else(|| err(StatusCode::NOT_FOUND, "no such portrait"))?;
    let text = text.trim();
    if text.is_empty() || text.chars().count() > 2000 || from.chars().count() > 200 {
        return Err(err(StatusCode::BAD_REQUEST, "a message of up to 2000 characters"));
    }
    if !s.allow(who, "message", handle, 5) {
        return Err(err(StatusCode::TOO_MANY_REQUESTS, "enough messages for today"));
    }
    let _g = s.write.lock().unwrap();
    let pending = std::fs::read_to_string(s.drop_file(handle)).map(|t| t.lines().count()).unwrap_or(0);
    if pending >= 200 {
        return Err(err(StatusCode::TOO_MANY_REQUESTS, "this portrait's messages are full until its person looks"));
    }
    let sealed = portrait::seal_to(&env.snapshot.drop_key, json!({ "from": from.trim(), "text": text }).to_string().as_bytes()).map_err(|e| err(StatusCode::INTERNAL_SERVER_ERROR, &e))?;
    let _ = std::fs::create_dir_all(s.dir.join("drops"));
    use std::io::Write;
    let line = json!({ "at": now(), "sealed": sealed }).to_string();
    std::fs::OpenOptions::new().create(true).append(true).open(s.drop_file(handle)).and_then(|mut f| writeln!(f, "{line}")).map_err(|_| err(StatusCode::INTERNAL_SERVER_ERROR, "could not keep it"))
}

async fn message(State(s): S, ConnectInfo(a): ConnectInfo<SocketAddr>, Path(handle): Path<String>, Json(b): Json<Value>) -> Response {
    match leave(&s, &a.ip().to_string(), &handle, b["from"].as_str().unwrap_or(""), b["text"].as_str().unwrap_or("")) {
        Ok(()) => Json(json!({ "ok": true, "note": "Left for them, sealed: only their own Mac can read it." })).into_response(),
        Err(r) => r,
    }
}

/// A2A: `SendMessage` with a text; skill `message` (in `metadata`) leaves it, else it is asked.
async fn a2a(State(s): S, ConnectInfo(a): ConnectInfo<SocketAddr>, Path(handle): Path<String>, Json(req): Json<Value>) -> Response {
    let id = req["id"].clone();
    let fail = |code: i64, m: &str| Json(json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": m } })).into_response();
    if req["method"] != "SendMessage" {
        return fail(-32601, "a portrait takes SendMessage only");
    }
    let p = &req["params"];
    let text: String = p["message"]["parts"].as_array().into_iter().flatten().filter_map(|x| x["text"].as_str()).collect::<Vec<_>>().join("\n");
    let who = a.ip().to_string();
    let reply = if p["metadata"]["skill"] == "message" {
        match leave(&s, &who, &handle, p["metadata"]["from"].as_str().unwrap_or("an agent"), &text) {
            Ok(()) => "Left for them, sealed: only their own Mac can read it.".to_string(),
            Err(_) => return fail(-32000, "not taken (limits, size or no such portrait)"),
        }
    } else {
        match answer(&s, &who, &handle, &text).await {
            Ok(v) => v["answer"].as_str().unwrap_or("").to_string(),
            Err(_) => return fail(-32000, "not answered (limits, size or no such portrait)"),
        }
    };
    let tid = format!("t-{}", now());
    Json(json!({ "jsonrpc": "2.0", "id": id, "result": { "task": { "id": tid, "status": { "state": "TASK_STATE_COMPLETED", "message": { "role": "ROLE_AGENT", "messageId": format!("{tid}-a"), "parts": [{ "text": reply }] } } } } })).into_response()
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

const STYLE: &str = "body{font:16px/1.5 -apple-system,system-ui,sans-serif;max-width:720px;margin:40px auto;padding:0 20px;color:#16202a;background:#f2efe8}h1{margin:0 0 4px}.k{color:#6b7280;font-size:14px}textarea,input{width:100%;box-sizing:border-box;padding:10px;font:inherit;border:1px solid #c9c4b8;background:#fbfaf7}button{padding:10px 18px;font:inherit;background:#16202a;color:#fff;border:0;margin-top:8px;cursor:pointer}.box{border:1px solid #c9c4b8;background:#fbfaf7;padding:16px;margin:18px 0}a{color:#16202a}";

async fn page(State(s): S, Path(handle): Path<String>) -> Response {
    let Some(env) = s.load(&handle) else { return (StatusCode::NOT_FOUND, Html("<p>No such portrait.</p>".to_string())).into_response() };
    let p = &env.snapshot;
    let day = crate::world::day_string(p.published_at.div_euclid(86_400));
    let topics: Vec<String> = p.entries.iter().map(|e| esc(&e.title)).take(12).collect();
    Html(format!(
        r#"<!DOCTYPE html><html lang="en"><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>{name} · a talking portrait</title><style>{STYLE}</style>
<p class="k"><a href="/">Portraits</a> · a talking portrait on Zetlyn</p>
<h1>{name}</h1><p class="k">A copy of what {name} chose to share, as of {day}. It answers from that copy alone; it cannot act for them.</p>
<p>{intro}</p><p class="k">Knows about: {topics}</p>
<div class="box"><b>Ask</b><textarea id="q" rows="2" placeholder="What would you like to know?"></textarea><button id="ask">Ask</button><p id="a"></p></div>
<div class="box"><b>Leave a message</b> <span class="k">· sealed: only {name}'s own Mac can read it</span><input id="from" placeholder="Your name and how to reach you"><textarea id="m" rows="3" placeholder="Your message"></textarea><button id="send">Leave it</button><p id="r" class="k"></p></div>
<p class="k">For agents: <a href="/p/{h}/.well-known/agent-card.json">Agent Card (A2A)</a></p>
<script>
const post=(u,b)=>fetch(u,{{method:'POST',headers:{{'Content-Type':'application/json'}},body:JSON.stringify(b)}}).then(r=>r.json());
document.getElementById('ask').onclick=async()=>{{const a=document.getElementById('a');a.textContent='…';const r=await post('/p/{h}/ask',{{question:document.getElementById('q').value}});a.textContent=r.answer||r.error;}};
document.getElementById('send').onclick=async()=>{{const r=await post('/p/{h}/message',{{from:document.getElementById('from').value,text:document.getElementById('m').value}});document.getElementById('r').textContent=r.note||r.error;}};
</script>"#,
        name = esc(&p.name),
        intro = esc(&p.intro),
        topics = topics.join(" · "),
        h = esc(&p.handle),
    ))
    .into_response()
}

async fn home(State(s): S, h: HeaderMap, Query(q): Query<Q>) -> Html<String> {
    let rows: String = directory(&s, &q.q, &base(&h))
        .iter()
        .map(|p| format!(r#"<div class="box"><a href="/p/{h}"><b>{n}</b></a><div class="k">{i}</div></div>"#, h = esc(p["handle"].as_str().unwrap_or("")), n = esc(p["name"].as_str().unwrap_or("")), i = esc(p["intro"].as_str().unwrap_or(""))))
        .collect();
    Html(format!(
        r#"<!DOCTYPE html><html lang="en"><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>Talking portraits</title><style>{STYLE}</style>
<h1>Talking portraits</h1><p class="k">Copies of what people chose to share, each answering from its copy alone. Agents find them at /api/portraits?q=…</p>
<form><input name="q" value="{q}" placeholder="Search by topic, name, skill"></form>{rows}"#,
        q = esc(&q.q),
        rows = if rows.is_empty() { "<p class=\"k\">None found.</p>".to_string() } else { rows }
    ))
}

pub fn router(dir: PathBuf, model: String) -> Router {
    let s = Arc::new(Server { dir, model, counts: Default::default(), last_owner: Default::default(), write: Mutex::new(()) });
    Router::new()
        .route("/", get(home))
        .route("/api/portraits", get(list).post(publish))
        .route("/api/portraits/{handle}/withdraw", post(withdraw))
        .route("/api/portraits/{handle}/drop/take", post(take))
        .route("/p/{handle}", get(page))
        .route("/p/{handle}/.well-known/agent-card.json", get(card))
        .route("/p/{handle}/ask", post(ask))
        .route("/p/{handle}/message", post(message))
        .route("/p/{handle}/a2a", post(a2a))
        .layer(axum::extract::DefaultBodyLimit::max(portrait::MAX_BYTES + 64 * 1024))
        .with_state(s)
}

/// `zetlyn portrait-server [PORT] [FOLDER]`: 7600 and `./portraits-server` by default; the model
/// from ZETLYN_PORTRAIT_MODEL, the built-in Qwen3 8B if not set (its file in `<FOLDER>/models/llm/`;
/// an Ollama model's name works too). Listens on this Mac only unless
/// ZETLYN_PORTRAIT_LISTEN says otherwise (e.g. 0.0.0.0 behind a proxy that does TLS).
pub async fn run(port: Option<&str>, dir: Option<&str>) -> Result<(), kernable::BoxError> {
    let port: u16 = port.unwrap_or("7600").parse().map_err(|_| "the port is a number")?;
    let dir = PathBuf::from(dir.unwrap_or("portraits-server"));
    std::fs::create_dir_all(&dir)?;
    crate::llm::init(&dir.join("models"));
    let model = std::env::var("ZETLYN_PORTRAIT_MODEL").unwrap_or_else(|_| "builtin/qwen3-8b".into());
    let host = std::env::var("ZETLYN_PORTRAIT_LISTEN").unwrap_or_else(|_| "127.0.0.1".into());
    let l = tokio::net::TcpListener::bind((host.as_str(), port)).await?;
    println!("portrait server on http://{host}:{port} · folder {} · model {model}", dir.display());
    axum::serve(l, router(dir, model).into_make_service_with_connect_info::<SocketAddr>()).await?;
    Ok(())
}
