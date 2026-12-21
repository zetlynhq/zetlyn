//! The relay (`zetlyn relay`): what runs on zetlyn.com, or on this Mac for tests (PRODUCT.md §7.4).
//! It keeps public profiles (signed by their owner: `portrait::Envelope`, with the owner's own
//! A2A card), a directory of them, and a mailbox per profile: A2A requests from other agents,
//! sealed to the owner's Mac until it fetches them; the owner's answers, sealed to the asker until
//! they fetch them; and messages left on the profile page. It answers nothing itself: no model,
//! no key of anyone's, no way to any Mac. What it sees: addresses, times, sizes, the caller's IP
//! address; never what was asked or answered. Running it on zetlyn.com is the founder's.
//!
//! Folder: `portraits/<handle>.json` (the profile as sent), `drops/<handle>.jsonl` (sealed
//! messages, removed when fetched), `tasks/<handle>/<task>.json` (requests and answers; a
//! request's sealed content is removed when fetched, a task after 14 days).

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
use sha2::Digest;

use crate::portrait::{self, Envelope};

struct Server {
    dir: PathBuf,
    /// (who, what, handle) → (day, count).
    counts: Mutex<HashMap<(String, &'static str, String), (i64, u32)>>,
    /// Owner requests seen ((what, handle) → time in ms), against replays.
    last_owner: Mutex<HashMap<(String, String), i64>>,
    /// One writer at a time per folder.
    write: Mutex<()>,
}

type S = State<Arc<Server>>;

/// A task is kept this long, answered or not.
const TASK_DAYS: i64 = 14;
/// Requests waiting for one profile, at most.
const TASKS_PENDING: usize = 200;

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
    fn tasks_dir(&self, handle: &str) -> PathBuf {
        self.dir.join("tasks").join(handle)
    }
    fn task_file(&self, handle: &str, task: &str) -> Option<PathBuf> {
        (task.len() <= 40 && task.starts_with("rt-") && task[3..].chars().all(|c| c.is_ascii_alphanumeric())).then(|| self.tasks_dir(handle).join(format!("{task}.json")))
    }
    /// The tasks of a profile; those older than 14 days are removed on the way.
    fn tasks(&self, handle: &str) -> Vec<Value> {
        let mut out = vec![];
        for e in std::fs::read_dir(self.tasks_dir(handle)).into_iter().flatten().flatten() {
            let Some(t) = std::fs::read(e.path()).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok()) else { continue };
            if now() - t["at"].as_i64().unwrap_or(0) > TASK_DAYS * 86_400 {
                let _ = std::fs::remove_file(e.path());
                continue;
            }
            out.push(t);
        }
        out.sort_by_key(|t| t["at"].as_i64().unwrap_or(0));
        out
    }
    fn save_task(&self, handle: &str, t: &Value) -> bool {
        let Some(f) = self.task_file(handle, t["id"].as_str().unwrap_or("")) else { return false };
        let _ = std::fs::create_dir_all(self.tasks_dir(handle));
        let tmp = f.with_extension("tmp");
        std::fs::write(&tmp, t.to_string()).and_then(|_| std::fs::rename(&tmp, &f)).is_ok()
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
        let env = self.load(handle).ok_or_else(|| err(StatusCode::NOT_FOUND, "no such profile"))?;
        let t = b["time"].as_i64().unwrap_or(0);
        if (now() * 1000 - t).abs() > 300_000 {
            return Err(err(StatusCode::UNAUTHORIZED, "too old"));
        }
        portrait::verify_sig(&env.snapshot.key, format!("{what}\n{handle}\n{t}").as_bytes(), b["signature"].as_str().unwrap_or("")).map_err(|_| err(StatusCode::UNAUTHORIZED, "not signed by the profile's owner"))?;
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
    let _ = std::fs::remove_dir_all(s.tasks_dir(&handle));
    Json(json!({ "ok": true })).into_response()
}

/// The owner's Mac takes the requests that wait for it: each sealed to its key, removed here as
/// it goes (the task stays, without its content, for the answer).
async fn take_tasks(State(s): S, Path(handle): Path<String>, Json(b): Json<Value>) -> Response {
    if let Err(r) = s.owner("take-tasks", &handle, &b) {
        return r;
    }
    let _g = s.write.lock().unwrap();
    let mut out = vec![];
    for mut t in s.tasks(&handle) {
        let Some(sealed) = t["sealed"].as_str().map(String::from) else { continue };
        out.push(json!({ "id": t["id"], "at": t["at"], "sealed": sealed }));
        t.as_object_mut().map(|o| o.remove("sealed"));
        t["state"] = json!("TASK_STATE_WORKING");
        s.save_task(&handle, &t);
    }
    Json(Value::Array(out)).into_response()
}

/// The owner's answer to a task: its state, and its content sealed to the asker. Signed by the
/// owner over the task, the state and the sealed content; once per task.
async fn answer_task(State(s): S, Path(handle): Path<String>, Json(b): Json<Value>) -> Response {
    let task = b["id"].as_str().unwrap_or("");
    let state = b["state"].as_str().unwrap_or("");
    let sealed = b["sealed"].as_str().unwrap_or("");
    if !matches!(state, "TASK_STATE_COMPLETED" | "TASK_STATE_REJECTED" | "TASK_STATE_CANCELED") || sealed.len() > 64 * 1024 {
        return err(StatusCode::BAD_REQUEST, "a final state and an answer of up to 64 KB");
    }
    let what = format!("answer {task} {}", hex::encode(sha2::Sha256::digest(format!("{state}\n{sealed}").as_bytes())));
    if let Err(r) = s.owner(&what, &handle, &b) {
        return r;
    }
    let _g = s.write.lock().unwrap();
    let Some(f) = s.task_file(&handle, task) else { return err(StatusCode::NOT_FOUND, "no such task") };
    let Some(mut t) = std::fs::read(&f).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok()) else { return err(StatusCode::NOT_FOUND, "no such task") };
    if t["answered"].as_bool() == Some(true) {
        return err(StatusCode::CONFLICT, "answered already");
    }
    t["state"] = json!(state);
    t["answered"] = json!(true);
    t["answered_at"] = json!(now());
    t["result"] = json!(sealed);
    s.save_task(&handle, &t);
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
        None => err(StatusCode::NOT_FOUND, "no such profile"),
    }
}

fn leave(s: &Server, who: &str, handle: &str, from: &str, text: &str) -> Result<(), Response> {
    let env = s.load(handle).ok_or_else(|| err(StatusCode::NOT_FOUND, "no such profile"))?;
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
        return Err(err(StatusCode::TOO_MANY_REQUESTS, "the messages are full until its person looks"));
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

/// A2A at `/p/<handle>/a2a`: the relay in front of its owner's agent. Requests are signed by the
/// asking agent (Zetlyn's signed-requests extension: key, time, signature over "<time>\n<body>").
/// `SendMessage` is kept as a task, sealed to the owner, answered at once with its id and the
/// state "submitted"; `GetTask` gives the asker (only) the state and, once there, the answer
/// sealed to them; `CancelTask` withdraws a request not answered yet.
async fn a2a(State(s): S, ConnectInfo(a): ConnectInfo<SocketAddr>, Path(handle): Path<String>, h: HeaderMap, body: String) -> Response {
    let req: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
    let id = req["id"].clone();
    let fail = |code: i64, m: &str| Json(json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": m } })).into_response();
    let ok = |result: Value| Json(json!({ "jsonrpc": "2.0", "id": id, "result": result })).into_response();
    let hv = |k: &str| h.get(k).and_then(|v| v.to_str().ok()).unwrap_or("").to_string();
    let (key, time, sig) = (hv("x-zetlyn-agent-key"), hv("x-zetlyn-agent-time"), hv("x-zetlyn-agent-signature"));
    let Some(env) = s.load(&handle) else { return fail(-32001, "no such profile") };
    if key.is_empty() {
        return fail(-32600, "sign your request as an agent (Zetlyn's signed requests), or leave a message on the profile page");
    }
    let t: i64 = time.parse().unwrap_or(0);
    if (now() - t).abs() > 300 || portrait::verify_sig(&key, format!("{time}\n{body}").as_bytes(), &sig).is_err() {
        return fail(-32600, "the request's signature does not hold");
    }
    if body.len() > 16 * 1024 {
        return fail(-32600, "a request of up to 16 KB");
    }
    let who = a.ip().to_string();
    let view = |t: &Value| {
        let mut r = json!({ "id": t["id"], "contextId": t["id"], "status": { "state": t["state"] } });
        if let Some(sealed) = t["result"].as_str().filter(|x| !x.is_empty()) {
            r["metadata"] = json!({ "zetlyn_sealed": sealed });
        }
        r
    };
    match req["method"].as_str().unwrap_or("") {
        "SendMessage" | "message/send" => {
            if !s.allow(&who, "task", &handle, 30) || !s.allow(&key, "task", &handle, 30) {
                return fail(-32600, "enough requests for today");
            }
            let _g = s.write.lock().unwrap();
            if s.tasks(&handle).iter().filter(|t| t["sealed"].is_string()).count() >= TASKS_PENDING {
                return fail(-32600, "the requests are full until its person looks");
            }
            let sealed = match portrait::seal_to(&env.snapshot.drop_key, json!({ "key": key, "time": time, "signature": sig, "body": body }).to_string().as_bytes()) {
                Ok(x) => x,
                Err(_) => return fail(-32603, "could not keep it"),
            };
            let mut r = [0u8; 12];
            let _ = getrandom_fill(&mut r);
            let task = json!({ "id": format!("rt-{}", hex::encode(r)), "at": now(), "asker": key, "state": "TASK_STATE_SUBMITTED", "sealed": sealed });
            if !s.save_task(&handle, &task) {
                return fail(-32603, "could not keep it");
            }
            ok(json!({ "task": view(&task) }))
        }
        "GetTask" | "tasks/get" | "CancelTask" | "tasks/cancel" => {
            let tid = req["params"]["id"].as_str().unwrap_or("");
            let _g = s.write.lock().unwrap();
            let Some(f) = s.task_file(&handle, tid) else { return fail(-32001, "task not found") };
            let Some(mut t) = std::fs::read(&f).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok()).filter(|t| t["asker"] == json!(key)) else { return fail(-32001, "task not found") };
            if req["method"].as_str().is_some_and(|m| m.contains("ancel")) {
                if t["answered"].as_bool() == Some(true) {
                    return fail(-32002, "task cannot be cancelled");
                }
                t["state"] = json!("TASK_STATE_CANCELED");
                t["answered"] = json!(true);
                t.as_object_mut().map(|o| o.remove("sealed"));
                s.save_task(&handle, &t);
            } else if t["answered"].as_bool() == Some(true) && t["result"].is_string() {
                // Fetched: the answer leaves the relay.
                let shown = view(&t);
                t["result"] = json!("");
                s.save_task(&handle, &t);
                return ok(shown);
            }
            ok(view(&t))
        }
        _ => fail(-32601, "SendMessage, GetTask or CancelTask"),
    }
}

/// Random bytes for task ids.
fn getrandom_fill(b: &mut [u8]) -> Result<(), ()> {
    use std::io::Read;
    std::fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(b)).map_err(|_| ())
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

const STYLE: &str = "body{font:16px/1.5 -apple-system,system-ui,sans-serif;max-width:720px;margin:40px auto;padding:0 20px;color:#16202a;background:#f2efe8}h1{margin:0 0 4px}.k{color:#6b7280;font-size:14px}textarea,input{width:100%;box-sizing:border-box;padding:10px;font:inherit;border:1px solid #c9c4b8;background:#fbfaf7}button{padding:10px 18px;font:inherit;background:#16202a;color:#fff;border:0;margin-top:8px;cursor:pointer}.box{border:1px solid #c9c4b8;background:#fbfaf7;padding:16px;margin:18px 0}a{color:#16202a}";

async fn page(State(s): S, Path(handle): Path<String>) -> Response {
    let Some(env) = s.load(&handle) else { return (StatusCode::NOT_FOUND, Html("<p>No such profile.</p>".to_string())).into_response() };
    let p = &env.snapshot;
    let day = crate::world::day_string(p.published_at.div_euclid(86_400));
    // What its person chose to show, as text: no model reads it out.
    let facts: String = p.entries.iter().take(40).map(|e| format!(r#"<div class="box"><b>{}</b><div>{}</div></div>"#, esc(&e.title), esc(&e.text.chars().take(1500).collect::<String>()))).collect();
    Html(format!(
        r#"<!DOCTYPE html><html lang="en"><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>{name} · a public agent</title><style>{STYLE}</style>
<p class="k"><a href="/">Agents</a> · a public agent on Zetlyn</p>
<h1>{name}</h1><p>{intro}</p>{facts}
<div class="box"><b>Leave a message</b> <span class="k">· sealed: only {name}'s own Mac can read it, when it is on</span><input id="from" placeholder="Your name and how to reach you"><textarea id="m" rows="3" placeholder="Your message"></textarea><button id="send">Leave it</button><p id="r" class="k"></p></div>
<p class="k">For agents: <a href="/p/{h}/.well-known/agent-card.json">Agent Card (A2A)</a>. {name}'s agent answers asynchronously, with {name}'s consent, when their Mac is on. This relay keeps requests and answers sealed: it sees who asks whom and when, never what. Profile as of {day}.</p>
<script>
const post=(u,b)=>fetch(u,{{method:'POST',headers:{{'Content-Type':'application/json'}},body:JSON.stringify(b)}}).then(r=>r.json());
document.getElementById('send').onclick=async()=>{{const r=await post('/p/{h}/message',{{from:document.getElementById('from').value,text:document.getElementById('m').value}});document.getElementById('r').textContent=r.note||r.error;}};
</script>"#,
        name = esc(&p.name),
        intro = esc(&p.intro),
        facts = facts,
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
        r#"<!DOCTYPE html><html lang="en"><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>Public agents</title><style>{STYLE}</style>
<h1>Public agents</h1><p class="k">People's own agents, reachable here and answering when their person's Mac is on. Agents find them at /api/portraits?q=…</p>
<form><input name="q" value="{q}" placeholder="Search by topic, name, skill"></form>{rows}"#,
        q = esc(&q.q),
        rows = if rows.is_empty() { "<p class=\"k\">None found.</p>".to_string() } else { rows }
    ))
}

pub fn router(dir: PathBuf) -> Router {
    let s = Arc::new(Server { dir, counts: Default::default(), last_owner: Default::default(), write: Mutex::new(()) });
    Router::new()
        .route("/", get(home))
        .route("/api/portraits", get(list).post(publish))
        .route("/api/portraits/{handle}/withdraw", post(withdraw))
        .route("/api/portraits/{handle}/drop/take", post(take))
        .route("/api/portraits/{handle}/tasks/take", post(take_tasks))
        .route("/api/portraits/{handle}/tasks/answer", post(answer_task))
        .route("/p/{handle}", get(page))
        .route("/p/{handle}/.well-known/agent-card.json", get(card))
        .route("/p/{handle}/message", post(message))
        .route("/p/{handle}/a2a", post(a2a))
        .layer(axum::extract::DefaultBodyLimit::max(portrait::MAX_BYTES + 64 * 1024))
        .with_state(s)
}

/// `zetlyn relay [PORT] [FOLDER]`: 7600 and `./relay` by default. Listens on this Mac only unless
/// ZETLYN_RELAY_LISTEN says otherwise (e.g. 0.0.0.0 behind a proxy that does TLS).
pub async fn run(port: Option<&str>, dir: Option<&str>) -> Result<(), kernable::BoxError> {
    let port: u16 = port.unwrap_or("7600").parse().map_err(|_| "the port is a number")?;
    let dir = PathBuf::from(dir.unwrap_or("relay"));
    std::fs::create_dir_all(&dir)?;
    let host = std::env::var("ZETLYN_RELAY_LISTEN").unwrap_or_else(|_| "127.0.0.1".into());
    let l = tokio::net::TcpListener::bind((host.as_str(), port)).await?;
    println!("relay on http://{host}:{port} · folder {}", dir.display());
    axum::serve(l, router(dir).into_make_service_with_connect_info::<SocketAddr>()).await?;
    Ok(())
}
