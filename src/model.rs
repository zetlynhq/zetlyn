//! The local model: built into Zetlyn (`crate::llm`, the default since 2026-12-21) or through
//! Ollama (http://127.0.0.1:11434, or `OLLAMA_HOST`). A model's name says which: built-in models
//! are named `builtin/…`. Zetlyn recommends a model for this computer, gets it with progress (its own
//! download, or Ollama's), and tests it with one real request before a space uses it.

use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// Models Zetlyn knows how to recommend, largest first: (name, minimum memory GB, download GB).
const CHOICES: [(&str, u64, f64); 3] = [("qwen3:8b", 16, 5.2), ("qwen3:4b", 8, 2.5), ("qwen3:1.7b", 0, 1.4)];

pub fn host() -> String {
    let h = std::env::var("OLLAMA_HOST").unwrap_or_else(|_| "127.0.0.1:11434".into());
    if h.starts_with("http") { h } else { format!("http://{h}") }
}

fn client(timeout: Duration) -> reqwest::Client {
    reqwest::Client::builder().timeout(timeout).build().expect("http client")
}

#[derive(Clone, Serialize)]
pub struct Status {
    /// The `ollama` program or Ollama.app exists on this computer.
    pub installed: bool,
    /// Ollama answers at `host`.
    pub running: bool,
    pub host: String,
    pub version: Option<String>,
    /// Models Ollama has downloaded.
    pub models: Vec<Installed>,
    pub memory_gb: u64,
    pub free_disk_gb: u64,
    /// The chip, as the first setup names it: "Apple M2".
    pub chip: String,
    /// The model Zetlyn recommends for this computer (through Ollama).
    pub recommended: Recommended,
    /// The built-in models (`crate::llm::status`): the default.
    pub builtin: Value,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Installed {
    pub name: String,
    pub size: u64,
    #[serde(default)]
    pub details: Value,
    /// At least as strong as Qwen3 8B, so the setup offers it (see `strong`).
    #[serde(default)]
    pub strong: bool,
}

/// Whether an Ollama model is at least as strong as Qwen3 8B, the standard (founder, 2026-12-22:
/// nothing weaker is offered): Qwen3 from 8B parameters, any other model from 12B. A model named
/// for its effective size ("e4b") counts by that.
pub fn strong(name: &str, details: &Value) -> bool {
    let billions = |s: &str| -> Option<f64> {
        let s = s.trim().to_ascii_lowercase();
        if let Some(m) = s.strip_suffix('b') { m.parse().ok() } else if let Some(m) = s.strip_suffix('m') { m.parse::<f64>().ok().map(|x| x / 1000.0) } else { None }
    };
    let tag = name.rsplit(':').next().unwrap_or("").to_ascii_lowercase();
    let effective = tag.strip_prefix('e').and_then(|t| billions(t.split('-').next().unwrap_or("")));
    let size = effective.or_else(|| details["parameter_size"].as_str().and_then(billions)).unwrap_or(0.0);
    let family = details["family"].as_str().unwrap_or("");
    let embedding = details["families"].as_array().is_some_and(|f| f.iter().any(|x| x.as_str().is_some_and(|x| x.contains("bert"))));
    !embedding && (if family == "qwen3" || name.starts_with("qwen3") { size >= 7.9 } else { size >= 11.9 })
}

#[derive(Clone, Serialize)]
pub struct Recommended {
    pub name: String,
    pub download_gb: f64,
    pub why: String,
}

pub async fn status() -> Status {
    let memory_gb = memory_gb();
    let (name, _, download_gb) = CHOICES.iter().find(|(_, min, _)| memory_gb >= *min).copied().unwrap_or(CHOICES[2]);
    let why = match name {
        "qwen3:8b" => format!("This computer has {memory_gb} GB of memory: enough for qwen3:8b, the model Zetlyn is tested with."),
        _ => format!("This computer has {memory_gb} GB of memory; qwen3:8b needs 16 GB, so a smaller model fits better."),
    };
    let mut s = Status {
        installed: installed(),
        running: false,
        host: host(),
        version: None,
        models: vec![],
        memory_gb,
        free_disk_gb: free_disk_gb(),
        chip: chip(),
        recommended: Recommended { name: name.into(), download_gb, why },
        builtin: crate::llm::status(memory_gb),
    };
    let c = client(Duration::from_secs(3));
    if let Ok(r) = c.get(format!("{}/api/version", s.host)).send().await {
        if let Ok(v) = r.json::<Value>().await {
            s.running = true;
            s.installed = true;
            s.version = v["version"].as_str().map(String::from);
        }
    }
    if s.running {
        if let Ok(r) = c.get(format!("{}/api/tags", s.host)).send().await {
            if let Ok(v) = r.json::<Value>().await {
                s.models = serde_json::from_value(v["models"].clone()).unwrap_or_default();
                for m in &mut s.models {
                    m.strong = strong(&m.name, &m.details);
                }
            }
        }
    }
    s
}

fn installed() -> bool {
    let exe = format!("ollama{}", std::env::consts::EXE_SUFFIX);
    std::path::Path::new("/Applications/Ollama.app").exists()
        || windows_ollama().is_some()
        || std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default())
            .chain(["/opt/homebrew/bin", "/usr/local/bin"].map(std::path::PathBuf::from))
            .any(|d| d.join(&exe).exists())
}

/// Windows: Ollama's own folder (its installer puts it in %LOCALAPPDATA%\Programs\Ollama).
fn windows_ollama() -> Option<std::path::PathBuf> {
    let dir = std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("Programs").join("Ollama");
    (cfg!(windows) && dir.join("ollama.exe").exists()).then_some(dir)
}

#[cfg(windows)]
fn memory_gb() -> u64 {
    crate::win::memory_gb()
}

#[cfg(windows)]
fn chip() -> String {
    crate::win::chip()
}

#[cfg(windows)]
fn free_disk_gb() -> u64 {
    crate::win::home().map_or(0, |h| crate::win::free_disk_gb(&h))
}

#[cfg(target_os = "linux")]
fn memory_gb() -> u64 {
    // "MemTotal:       65859128 kB"
    std::fs::read_to_string("/proc/meminfo").ok().and_then(|m| m.lines().find(|l| l.starts_with("MemTotal:")).and_then(|l| l.split_whitespace().nth(1)?.parse::<u64>().ok())).map_or(0, |kb| (kb + (1 << 19)) >> 20)
}

#[cfg(target_os = "linux")]
fn chip() -> String {
    std::fs::read_to_string("/proc/cpuinfo").ok().and_then(|c| c.lines().find(|l| l.starts_with("model name") || l.starts_with("Model")).and_then(|l| l.split_once(':')).map(|(_, v)| v.trim().to_string())).unwrap_or_default()
}

#[cfg(target_os = "macos")]
fn memory_gb() -> u64 {
    let mut size: u64 = 0;
    let mut len = std::mem::size_of::<u64>();
    let name = c"hw.memsize";
    // SAFETY: sysctlbyname writes at most `len` bytes into `size`.
    let rc = unsafe { libc::sysctlbyname(name.as_ptr(), (&mut size as *mut u64).cast(), &mut len, std::ptr::null_mut(), 0) };
    if rc == 0 { size >> 30 } else { 0 }
}

#[cfg(target_os = "macos")]
fn chip() -> String {
    let mut buf = [0u8; 128];
    let mut len = buf.len();
    let name = c"machdep.cpu.brand_string";
    // SAFETY: sysctlbyname writes at most `len` bytes into `buf`.
    let rc = unsafe { libc::sysctlbyname(name.as_ptr(), buf.as_mut_ptr().cast(), &mut len, std::ptr::null_mut(), 0) };
    if rc != 0 {
        return String::new();
    }
    String::from_utf8_lossy(&buf[..len]).trim_end_matches('\0').trim().to_string()
}

#[cfg(unix)]
fn free_disk_gb() -> u64 {
    let home = std::ffi::CString::new(std::env::var("HOME").unwrap_or_else(|_| "/".into())).unwrap_or_default();
    let mut st: libc::statvfs = unsafe { std::mem::zeroed() };
    // SAFETY: statvfs fills `st` for an existing path.
    if unsafe { libc::statvfs(home.as_ptr(), &mut st) } == 0 {
        (st.f_bavail as u64 * st.f_frsize as u64) >> 30
    } else {
        0
    }
}

/// Starts Ollama: the app if there is one, else `ollama serve` in the background (it keeps
/// running after Zetlyn stops, like the app would).
pub async fn start() -> Result<(), String> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // The tray app if it is there (it starts the server), else `ollama serve` without a window.
        let dir = windows_ollama();
        let app = dir.as_ref().map(|d| d.join("ollama app.exe")).filter(|a| a.exists());
        let r = match app {
            Some(app) => std::process::Command::new(app).spawn(),
            None => {
                let bin = dir.map(|d| d.join("ollama.exe")).unwrap_or_else(|| "ollama".into());
                let log = crate::win::home().map(|h| h.join(".ollama").join("zetlyn-started.log"));
                let out = log.and_then(|l| std::fs::OpenOptions::new().create(true).append(true).open(l).ok());
                let mut c = std::process::Command::new(bin);
                c.arg("serve").stdin(std::process::Stdio::null()).creation_flags(crate::win::CREATE_NO_WINDOW);
                if let Some(f) = out {
                    c.stdout(f.try_clone().map(std::process::Stdio::from).unwrap_or(std::process::Stdio::null())).stderr(f);
                }
                c.spawn()
            }
        };
        return r.map(|_| ()).map_err(|e| format!("Ollama could not be started: {e}"));
    }
    #[allow(unreachable_code)]
    if std::path::Path::new("/Applications/Ollama.app").exists() {
        let ok = tokio::process::Command::new("open").args(["-a", "Ollama"]).status().await.map_err(|e| e.to_string())?;
        return if ok.success() { Ok(()) } else { Err("Ollama.app did not start".into()) };
    }
    let bin = ["/opt/homebrew/bin/ollama", "/usr/local/bin/ollama"]
        .into_iter()
        .find(|p| std::path::Path::new(p).exists())
        .map(String::from)
        .unwrap_or_else(|| "ollama".into());
    let log = std::env::var("HOME").map(|h| format!("{h}/.ollama/zetlyn-started.log")).unwrap_or_else(|_| "/dev/null".into());
    std::process::Command::new("/bin/sh")
        .args(["-c", "nohup \"$0\" serve >>\"$1\" 2>&1 &", &bin, &log])
        .status()
        .map_err(|e| format!("ollama could not be started: {e}"))?;
    Ok(())
}

/// A download of a model through Ollama, watched by the setup screen.
#[derive(Clone, Default, Serialize)]
pub struct Pull {
    pub model: String,
    /// Asked to stop (`POST /api/model/pull/stop`): the download ends with the error STOPPED.
    #[serde(skip)]
    pub stop: bool,
    pub running: bool,
    pub status: String,
    pub completed: u64,
    pub total: u64,
    pub error: Option<String>,
    pub done: bool,
}

pub type Pulls = Arc<Mutex<Pull>>;

/// The error a download ends with when it was asked to stop.
pub const STOPPED: &str = "stopped";

/// Asks a running download to stop; it ends within a moment (`running` turns false).
pub fn stop(state: &Pulls) {
    let mut p = state.lock().unwrap();
    if p.running {
        p.stop = true;
    }
}

/// Starts downloading `model` in the background unless a download is running.
pub fn pull(state: &Pulls, model: &str) -> Result<(), String> {
    if model.starts_with(crate::llm::PREFIX) {
        return crate::llm::get(state, model);
    }
    {
        let mut p = state.lock().unwrap();
        if p.running {
            return Err(format!("{} is being downloaded", p.model));
        }
        *p = Pull { model: model.into(), running: true, status: "starting".into(), ..Pull::default() };
    }
    let state = Arc::clone(state);
    let model = model.to_string();
    tokio::spawn(async move {
        let result = run_pull(&state, &model).await;
        let mut p = state.lock().unwrap();
        p.running = false;
        match result {
            Ok(()) => p.done = true,
            Err(e) => p.error = Some(e),
        }
    });
    Ok(())
}

async fn run_pull(state: &Pulls, model: &str) -> Result<(), String> {
    let c = reqwest::Client::builder().connect_timeout(Duration::from_secs(5)).build().map_err(|e| e.to_string())?;
    let mut r = c
        .post(format!("{}/api/pull", host()))
        .json(&json!({ "model": model, "stream": true }))
        .send()
        .await
        .map_err(|e| format!("Ollama does not answer: {e}"))?;
    if !r.status().is_success() {
        return Err(format!("Ollama refused the download: {}", r.text().await.unwrap_or_default()));
    }
    let mut buf = Vec::new();
    while let Some(chunk) = r.chunk().await.map_err(|e| format!("the download stopped: {e}"))? {
        if state.lock().unwrap().stop {
            return Err(STOPPED.into());
        }
        buf.extend_from_slice(&chunk);
        while let Some(nl) = buf.iter().position(|&b| b == b'\n') {
            let line: Vec<u8> = buf.drain(..=nl).collect();
            let Ok(v) = serde_json::from_slice::<Value>(&line) else { continue };
            if let Some(e) = v["error"].as_str() {
                return Err(e.to_string());
            }
            let mut p = state.lock().unwrap();
            if let Some(s) = v["status"].as_str() {
                p.status = s.to_string();
            }
            if let (Some(c), Some(t)) = (v["completed"].as_u64(), v["total"].as_u64()) {
                p.completed = c;
                p.total = t;
            }
        }
    }
    Ok(())
}

#[derive(Clone, Serialize)]
pub struct Test {
    pub ok: bool,
    pub model: String,
    pub answer: String,
    pub tokens_per_second: f64,
    pub seconds: f64,
    pub error: Option<String>,
}

/// The bill the model test reads, the same the first setup shows (2026-12-22, founder: English,
/// a made-up company; the IBAN is Ireland's standard example).
pub const TEST_BILL: &str = "Example Energy Ltd\n1 Main Street, Exampletown\n\nInvoice 2026-1187, electricity, December\nConsumption 212 kWh: €71.06\nVAT: €13.14\nTotal: €84.20\n\nPlease pay by 15 January 2027 to IBAN IE29 AIBK 9311 5212 3456 78.";

/// Whether an answer read the test bill right: sender, amount, currency, due date and IBAN.
fn read_right(a: &Value) -> bool {
    let compact = |s: &str| s.chars().filter(|c| !c.is_whitespace()).collect::<String>().to_uppercase();
    a["sender"].as_str().is_some_and(|s| s.contains("Example Energy"))
        && (a["amount"].as_f64().unwrap_or(0.0) - 84.2).abs() < 0.01
        && a["currency"].as_str().is_some_and(|c| c.eq_ignore_ascii_case("EUR") || c == "€")
        && a["due"].as_str() == Some("2027-01-15")
        && a["iban"].as_str().is_some_and(|i| compact(i) == "IE29AIBK93115212345678")
}

/// The setup's technical test (2026-12-22): does the model load and answer at all, with JSON? One
/// tiny request with nothing of the person in it; the sample bill comes later, in the check.
pub async fn ping(model: &str) -> Test {
    let started = Instant::now();
    let mut t = Test { ok: false, model: model.into(), answer: String::new(), tokens_per_second: 0.0, seconds: 0.0, error: None };
    let body = json!({
        "model": model,
        "stream": false,
        "think": false,
        "options": { "temperature": 0, "num_ctx": 1024, "num_predict": 30 },
        "format": { "type": "object", "properties": { "ok": { "type": "boolean" } }, "required": ["ok"] },
        "messages": [{ "role": "user", "content": "Answer with this JSON and nothing else: {\"ok\": true}" }]
    });
    let r = send(body, 180).await;
    t.seconds = started.elapsed().as_secs_f64();
    match r {
        Err(e) => t.error = Some(e),
        Ok(v) => {
            t.answer = v["message"]["content"].as_str().unwrap_or("").to_string();
            match serde_json::from_str::<Value>(t.answer.trim()) {
                Ok(a) if a["ok"] == json!(true) => t.ok = true,
                _ => t.error = Some("the model answered, but not as asked".into()),
            }
        }
    }
    t
}

/// One real request in fast mode with a JSON answer: the way Zetlyn will use the model.
pub async fn test(model: &str) -> Test {
    let started = Instant::now();
    let mut t = Test { ok: false, model: model.into(), answer: String::new(), tokens_per_second: 0.0, seconds: 0.0, error: None };
    let body = json!({
        "model": model,
        "stream": false,
        "think": false,
        "options": { "temperature": 0, "num_ctx": 4096, "num_predict": 200 },
        "format": { "type": "object", "properties": { "sender": { "type": "string" }, "amount": { "type": "number" }, "currency": { "type": "string" }, "due": { "type": "string" }, "iban": { "type": "string" } }, "required": ["sender", "amount", "currency", "due", "iban"] },
        "messages": [
            { "role": "system", "content": "Read the bill. Answer only with JSON: sender (the company), amount (the total, a number), currency (its ISO 4217 code, such as EUR or USD), due (YYYY-MM-DD), iban." },
            { "role": "user", "content": TEST_BILL }
        ]
    });
    let r = send(body, 180).await;
    t.seconds = started.elapsed().as_secs_f64();
    let v = match r {
        Ok(v) => v,
        Err(e) => {
            t.error = Some(e);
            return t;
        }
    };
    t.answer = v["message"]["content"].as_str().unwrap_or("").to_string();
    let eval = v["eval_count"].as_f64().unwrap_or(0.0);
    let dur = v["eval_duration"].as_f64().unwrap_or(0.0) / 1e9;
    if dur > 0.0 {
        t.tokens_per_second = (eval / dur * 10.0).round() / 10.0;
    }
    match serde_json::from_str::<Value>(&t.answer) {
        Ok(a) if read_right(&a) => t.ok = true,
        Ok(_) => t.error = Some("the model answered, but read the test invoice wrong".into()),
        Err(_) => t.error = Some("the model did not answer with JSON".into()),
    }
    t
}

/// One call to the model, recorded for debugging: exactly what it got and what it gave back.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Call {
    /// The request as sent to Ollama: model, options, JSON schema, every message.
    pub request: Value,
    /// The model's answer as it came, before any parsing.
    pub response: String,
    pub seconds: f64,
    pub tokens_in: u64,
    pub tokens_out: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// Requests to a model on this computer that are being answered right now.
static ON_THIS_COMPUTER: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// How many requests the model on this computer is answering: work that waits for nobody (reading
/// your archive) lets these go first.
pub fn answering() -> usize {
    ON_THIS_COMPUTER.load(std::sync::atomic::Ordering::Relaxed)
}

/// Counts a request while it is answered, also when it is dropped half way.
struct Answering;
impl Answering {
    fn start() -> Self {
        ON_THIS_COMPUTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        Answering
    }
}
impl Drop for Answering {
    fn drop(&mut self) {
        ON_THIS_COMPUTER.fetch_sub(1, std::sync::atomic::Ordering::Relaxed);
    }
}

/// Sends an Ollama-shaped chat request to the model its name names: built in, or Ollama.
async fn send(body: Value, timeout: u64) -> Result<Value, String> {
    if body["model"].as_str().is_some_and(crate::cloud::is_cloud) {
        return crate::cloud::chat(body, timeout).await;
    }
    let _answering = Answering::start();
    if body["model"].as_str().is_some_and(|m| m.starts_with(crate::llm::PREFIX)) {
        return match tokio::time::timeout(Duration::from_secs(timeout), crate::llm::chat(body)).await {
            Ok(r) => r,
            Err(_) => Err("the model did not answer in time".into()),
        };
    }
    let r = client(Duration::from_secs(timeout)).post(format!("{}/api/chat", host())).json(&body).send().await;
    match r {
        Err(e) => Err(format!("the model did not answer: {e}")),
        Ok(r) if !r.status().is_success() => Err(format!("the model answered {}: {}", r.status(), r.text().await.unwrap_or_default())),
        Ok(r) => r.json::<Value>().await.map_err(|e| format!("the model's answer could not be read: {e}")),
    }
}

/// Sends a chat request and records it as a `Call`.
async fn chat(body: Value, timeout: u64) -> (Result<String, String>, Call) {
    let started = Instant::now();
    let mut call = Call { request: body.clone(), ..Call::default() };
    let result = send(body, timeout).await.map(|v| {
        call.tokens_in = v["prompt_eval_count"].as_u64().unwrap_or(0);
        call.tokens_out = v["eval_count"].as_u64().unwrap_or(0);
        v["message"]["content"].as_str().unwrap_or("").to_string()
    });
    call.seconds = (started.elapsed().as_secs_f64() * 100.0).round() / 100.0;
    match &result {
        Ok(text) => call.response = text.clone(),
        Err(e) => call.error = Some(e.clone()),
    }
    (result, call)
}

/// Asks the model in fast mode for a JSON answer that follows `schema`; with the recorded call.
pub async fn ask_json_call(model: &str, system: &str, user: &str, schema: Value) -> (Result<Value, String>, Call) {
    let body = json!({
        "model": model,
        "stream": false,
        "think": false,
        "options": { "temperature": 0, "num_ctx": 8192, "num_predict": 800 },
        "format": schema,
        "messages": [ { "role": "system", "content": system }, { "role": "user", "content": user } ]
    });
    let (r, call) = chat(body, 120).await;
    (r.and_then(|t| serde_json::from_str(&t).map_err(|_| "the model did not answer with JSON".to_string())), call)
}

/// Asks the model in fast mode for a JSON answer that follows `schema`.
pub async fn ask_json(model: &str, system: &str, user: &str, schema: Value) -> Result<Value, String> {
    ask_json_call(model, system, user, schema).await.0
}

/// A conversation turn for the model: `user` (you) or `assistant` (Zetlyn).
#[derive(Clone)]
pub struct Turn {
    pub role: &'static str,
    pub text: String,
}

/// Asks the model in fast mode for a JSON answer to a conversation; with the recorded call.
/// A short exact task (a correction): temperature 0, a small context, examples as turns.
pub async fn ask_json_exact(model: &str, system: &str, turns: &[Turn], schema: Value) -> (Result<Value, String>, Call) {
    let mut messages = vec![json!({ "role": "system", "content": system })];
    messages.extend(turns.iter().map(|t| json!({ "role": t.role, "content": t.text })));
    let body = json!({
        "model": model,
        "stream": false,
        "think": false,
        "options": { "temperature": 0, "num_ctx": 4096, "num_predict": 1200 },
        "format": schema,
        "messages": messages
    });
    let (r, call) = chat(body, 60).await;
    (r.and_then(|t| serde_json::from_str(&t).map_err(|_| "the model did not answer with JSON".to_string())), call)
}

pub async fn ask_json_turns(model: &str, system: &str, turns: &[Turn], schema: Value) -> (Result<Value, String>, Call) {
    let mut messages = vec![json!({ "role": "system", "content": system })];
    messages.extend(turns.iter().map(|t| json!({ "role": t.role, "content": t.text })));
    let body = json!({
        "model": model,
        "stream": false,
        "think": false,
        "options": { "temperature": 0.2, "num_ctx": 16384, "num_predict": 1500 },
        "format": schema,
        "messages": messages
    });
    let (r, call) = chat(body, 180).await;
    (r.and_then(|t| serde_json::from_str(&t).map_err(|_| "the model did not answer with JSON".to_string())), call)
}

/// A mandate drafted from what you wrote, for you to check before handing it over.
#[derive(Clone, Serialize, Deserialize)]
pub struct Draft {
    pub name: String,
    /// `one-off` or `ongoing`.
    pub kind: String,
    pub goal: String,
    /// What the mandate needs from outside: `mail` or nothing yet.
    pub needs: Vec<String>,
    /// The first steps the mandate would take.
    pub first_steps: Vec<String>,
    /// What the mandate needs to know from you before it starts, if anything.
    pub questions: Vec<String>,
}

const DRAFT_SYSTEM: &str = "You help someone hand work to an assistant. From their words, draft one task.\n\
- name: 2-5 words, in the language they wrote in.\n\
- kind: \"ongoing\" if the work repeats or keeps running (every day, every month, whenever something arrives, \
keep an area in view, like mail, bills or deadlines; reminders of things that come back, like car inspections, \
tyre changes, vaccinations, maintenance, renewals, birthdays); \"one-off\" if it ends once a result is reached, also when \
it means keeping track of who has the ball until then (papers to an embassy, a move, a claim).\n\
- goal: one or two sentences, in their language, saying what done or well kept looks like, from their view.\n\
- needs: [\"mail\"] only if the work starts from incoming mail, else [].\n\
- first_steps: up to 4 short steps the assistant takes.\n\
- questions: only what the assistant cannot start without (e.g. which embassy, which deadline); usually none. \
Never ask about formats, tools or preferences.\n\
Never invent facts, amounts, names or dates they did not give, and never add actions they did not ask for. \
The assistant reads mail and keeps what it finds, summaries and reply drafts in the app; steps never move or \
change mail; the person decides everything that leaves. When they ask to be reminded to do something, the \
steps remind them: doing it (booking, calling, buying) stays theirs. Never judge or rate people or relationships, never \
change medication or doses, never diagnose: leave such parts out.";

/// The language to draft in: the one the text is written in, when that is clear; a short sentence
/// is often not (whatlang took "Remind me before my contracts run out." for French), and then the
/// model is told to keep to the language of the text instead of a wrong guess.
fn draft_language(text: &str) -> &'static str {
    whatlang::detect(text).filter(|i| i.is_reliable()).map(|i| i.lang().eng_name()).unwrap_or("the language they wrote in")
}

pub async fn draft_mandate(model: &str, text: &str) -> Result<Draft, String> {
    let schema = json!({
        "type": "object",
        "properties": {
            "name": { "type": "string" },
            "kind": { "type": "string", "enum": ["one-off", "ongoing"] },
            "goal": { "type": "string" },
            "needs": { "type": "array", "items": { "type": "string", "enum": ["mail"] } },
            "first_steps": { "type": "array", "items": { "type": "string" } },
            "questions": { "type": "array", "items": { "type": "string" } }
        },
        "required": ["name", "kind", "goal", "needs", "first_steps", "questions"]
    });
    // Small models drift into other languages: name the one they wrote in.
    let system = format!("{DRAFT_SYSTEM}\nWrite name, goal, steps and questions in {}.", draft_language(text));
    let v = ask_json(model, &system, text, schema).await?;
    let mut d: Draft = serde_json::from_value(v).map_err(|e| format!("the model's draft is incomplete: {e}"))?;
    // Zetlyn sends nothing (no sending connection yet): steps or questions about sending mail go.
    let sends = |t: &String| {
        let t = t.to_lowercase();
        t.contains("mail") && ["send", "sende", "schick", "verschick"].iter().any(|w| t.contains(w))
    };
    d.first_steps.retain(|t| !sends(t));
    d.questions.retain(|t| !sends(t));
    d.first_steps.truncate(4);
    d.questions.truncate(3);
    // Mail only if they spoke of mail: the model sets it too eagerly.
    let lower = text.to_lowercase();
    let mail_said = ["mail", "inbox", "postfach", "posteingang"].iter().any(|w| lower.contains(w));
    d.needs.retain(|n| n == "mail" && mail_said);
    // One-off or ongoing, read by code where your words say it (the small model wavered: "Sag mir,
    // wenn eine Abbuchung ungewöhnlich hoch ist" as one-off, the embassy papers as ongoing).
    if let Some(k) = kind_said(&lower) {
        d.kind = k.into();
    }
    // Your mailbox named as where it starts: from mail, whatever the model set (use cases 2026-12-25:
    // "Lösche alle Newsletter in meinem Postfach" came without it). Mail you would send is not.
    let mailbox = ["postfach", "posteingang", "inbox", "meine mails", "meinen mails", "my mail", "per mail kommen", "per mail kommt", "by mail"].iter().any(|w| lower.contains(w));
    if mailbox && d.needs.is_empty() {
        d.needs.push("mail".into());
    }
    // The draft's own steps read your mail ("Schau jeden Montag in die E-Mail") and your words name
    // no other source: it works from mail (use case B1.1: "was die Schule von mir will" went looking
    // for a web address instead). Mail it would write is not reading.
    let reads_mail = d.first_steps.iter().map(|s| s.to_lowercase()).any(|s| {
        ["mail", "postfach", "posteingang", "inbox"].iter().any(|w| s.contains(w)) && !["schreib", "send", "schick", "antwort", "write", "reply", "draft", "entwurf"].iter().any(|w| s.contains(w))
    });
    // Only where your words speak of what others want from you or send you: the small model adds
    // "look in the inbox" to TÜV, ID card or domains too.
    let from_others = ["von mir will", "von mir wollen", "von mir möchte", "mir schreibt", "mir schreiben", "mir schickt", "mir schicken", "wants from me", "want from me", "writes to me", "sends me"].iter().any(|w| lower.contains(w));
    if reads_mail && from_others && d.needs.is_empty() && !lower.contains("http") {
        d.needs.push("mail".into());
    }
    Ok(d)
}

/// "ongoing" where your words name a repetition, else "one-off" where they name one task to get done;
/// `None`: the words do not say (the model decides).
pub fn kind_said(lower: &str) -> Option<&'static str> {
    let t = format!(" {lower} ");
    let again = [" jeden ", " jede ", " jedes ", "jährlich", "monatlich", "wöchentlich", "täglich", " immer ", " wenn ", "sobald", "regelmäßig", "laufend",
        " every ", " each ", "whenever", " when ", " always ", "daily", "weekly", "monthly", "yearly", "annually"];
    if again.iter().any(|w| t.contains(w)) {
        return Some("ongoing");
    }
    let once = [" muss ", " einmal ", "bringen", "beantrag", "verlänger", "umzug", "umziehen", " plane ", " planen ", "organisier", " must ", " once ", "apply for", "renew my", " plan "];
    once.iter().any(|w| t.contains(w)).then_some("one-off")
}

#[cfg(test)]
mod tests {
    #[test]
    fn what_you_say_decides_one_off_or_ongoing() {
        let k = |s: &str| super::kind_said(&s.to_lowercase());
        assert_eq!(k("Sag mir, wenn eine Abbuchung auf meinen Kontoauszügen ungewöhnlich hoch ist."), Some("ongoing"));
        assert_eq!(k("Ich muss meine Unterlagen beglaubigen lassen und zur Botschaft bringen. Behalte im Blick, wer am Zug ist."), Some("one-off"));
        assert_eq!(k("Erinnere mich jedes Jahr im Oktober an die Wartung der Heizung."), Some("ongoing"));
        assert_eq!(k("Plane unsere Sommerreise nach Italien."), Some("one-off"));
        assert_eq!(k("Erinnere mich an TÜV und Reifenwechsel."), None);
    }

    #[test]
    fn a_short_sentence_gets_no_wrong_language() {
        assert_ne!(super::draft_language("Remind me before my contracts run out."), "French");
        assert_eq!(super::draft_language("Bitte sammle jeden Monat meine Rechnungen aus dem Postfach und sag mir, was fällig ist."), "German");
    }

    #[test]
    fn the_test_bill_is_read_right_only_when_every_field_is() {
        let good = serde_json::json!({ "sender": "Example Energy Ltd", "amount": 84.2, "currency": "EUR", "due": "2027-01-15", "iban": "IE29 AIBK 9311 5212 3456 78" });
        assert!(super::read_right(&good));
        assert!(super::read_right(&serde_json::json!({ "sender": "Example Energy Ltd", "amount": 84.20, "currency": "€", "due": "2027-01-15", "iban": "ie29aibk93115212345678" })));
        for (k, v) in [("amount", serde_json::json!(71.06)), ("due", serde_json::json!("2027-15-01")), ("iban", serde_json::json!("IE29 AIBK 9311 5212 3456 79")), ("sender", serde_json::json!("Exampletown"))] {
            let mut bad = good.clone();
            bad[k] = v;
            assert!(!super::read_right(&bad), "{k} wrong must fail");
        }
    }

    #[test]
    fn ollama_offers_nothing_weaker_than_qwen3_8b() {
        let d = |size: &str, family: &str| serde_json::json!({ "parameter_size": size, "family": family, "families": [family] });
        assert!(super::strong("qwen3:8b", &d("8.2B", "qwen3")));
        assert!(super::strong("qwen3:14b", &d("14.8B", "qwen3")));
        assert!(!super::strong("qwen3:0.6b", &d("751.63M", "qwen3")));
        assert!(!super::strong("gemma3:4b", &d("4.3B", "gemma3")));
        assert!(!super::strong("gemma4:e4b", &d("8.0B", "gemma4")), "an effective 4B model");
        assert!(!super::strong("llama3.1:8b", &d("8.0B", "llama")));
        assert!(super::strong("gemma3:27b", &d("27.4B", "gemma3")));
        assert!(!super::strong("nomic-embed-text:latest", &serde_json::json!({ "parameter_size": "137M", "family": "nomic-bert", "families": ["nomic-bert"] })));
    }
}

/// What someone meant by a sentence in the box on Today (founder, 2026-12-29: "Erstelle mir einen
/// neuen Bereich: suspero UG" became a mandate draft): hand something over, make an area, connect a
/// mailbox or calendar, or something else. Clear words decide in code; the model only where they do not.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Meant {
    /// `handover`, `area`, `connect` or `other`.
    pub intent: String,
    /// For an area: its name as said, and its kind (`company`, `family`, `goal`, `personal`, `other`).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub name: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub kind: String,
}

const AREA_WORDS: [&str; 5] = ["bereich", "area", "arbeitsbereich", "lebensbereich", "space"];
const MAKE_WORDS: [&str; 12] = ["erstell", "anleg", "lege ", "leg ", "einricht", "hinzufüg", "create", "add ", "make ", "set up", "open a", "start a"];
/// "a new area" said as such ("neuen Bereich", "new area"); "neu" alone is not enough ("was neu ist im Bereich Steuern").
const NEW_AREA: [&str; 14] = ["neuen bereich", "neuer bereich", "neues bereich", "neue bereich", "new area", "another area", "weiteren bereich", "zusätzlichen bereich", "eigenen bereich", "separaten bereich", "separate area", "own area", "separate space", "own space"];
const CONNECT_WORDS: [&str; 8] = ["verbind", "connect", "anbind", "einbind", "link", "hinzufüg", "add", "anschließ"];
const SOURCE_WORDS: [&str; 9] = ["postfach", "mailbox", "e-mail-konto", "mailkonto", "mail account", "gmail", "outlook", "kalender", "calendar"];

fn has(t: &str, words: &[&str]) -> bool {
    words.iter().any(|w| t.contains(w))
}

/// An area's kind from its name or the words around it.
pub fn area_kind(text: &str) -> &'static str {
    let t = format!(" {} ", text.to_lowercase().replace([',', '.', ':', '(', ')'], " "));
    if [" ug ", " gmbh ", " ag ", " gbr ", " kg ", " ohg ", " e.k ", " ltd ", " inc ", " llc ", "firma", "unternehmen", "company", "business", "geschäft", "kanzlei", "praxis", "verein"].iter().any(|w| t.contains(w)) {
        "company"
    } else if ["familie", "family", "kinder", "children"].iter().any(|w| t.contains(w)) {
        "family"
    } else if ["ziel", "goal", "umzug", "move to", "projekt", "project", "hochzeit", "wedding"].iter().any(|w| t.contains(w)) {
        "goal"
    } else {
        "other"
    }
}

/// An area's name from the sentence: after a colon, in quotes, or after "area"/"Bereich" (and
/// "called", "namens", "für", "for").
pub fn area_name(text: &str) -> String {
    let t = text.trim().trim_end_matches(['.', '!', '?']);
    for (open, close) in [('"', '"'), ('“', '”'), ('„', '“'), ('\'', '\''), ('»', '«')] {
        if let Some(a) = t.find(open) {
            let rest = &t[a + open.len_utf8()..];
            if let Some(b) = rest.find(close) {
                if b > 0 {
                    return rest[..b].trim().to_string();
                }
            }
        }
    }
    if let Some((_, after)) = t.split_once(':') {
        if !after.trim().is_empty() {
            return after.trim().to_string();
        }
    }
    let lower = t.to_lowercase();
    for w in AREA_WORDS {
        if let Some(i) = lower.find(w) {
            let mut rest = t[i + w.len()..].trim();
            for lead in ["namens", "mit dem namen", "called", "named", "für meine firma", "für mein unternehmen", "für meine", "für mein", "für die", "für den", "für das", "für", "for my company", "for my business", "for my", "for the", "for"] {
                if rest.to_lowercase().starts_with(lead) {
                    rest = rest[lead.len()..].trim();
                }
            }
            // German verbs that split: "Lege einen Bereich für die Familie an".
            for tail in [" an", " ein", " hinzu", " auf"] {
                if rest.to_lowercase().ends_with(tail) {
                    rest = rest[..rest.len() - tail.len()].trim();
                }
            }
            if !rest.is_empty() {
                return rest.to_string();
            }
        }
    }
    String::new()
}

/// Clear words, read by code: `None` where the model has to judge.
pub fn meant_by_words(text: &str) -> Option<Meant> {
    let t = text.to_lowercase();
    if has(&t, &NEW_AREA) || (has(&t, &AREA_WORDS) && has(&t, &MAKE_WORDS)) {
        return Some(Meant { intent: "area".into(), name: area_name(text), kind: area_kind(text).into() });
    }
    if has(&t, &CONNECT_WORDS) && has(&t, &SOURCE_WORDS) {
        return Some(Meant { intent: "connect".into(), name: String::new(), kind: String::new() });
    }
    None
}

const MEANT_SYSTEM: &str = "Someone typed one sentence to their personal assistant Zetlyn. Say what they want.\n\
- handover: something to be taken care of, watched, kept track of, reminded of, done regularly or once (\"tell me when a contract ends\", \"keep my invoices\", \"sort my mail\").\n\
- area: make a new area to keep things apart, such as a company, the family or a goal (\"new area for my company\", \"Bereich für die Familie\"). name: the area's name exactly as they wrote it.\n\
- connect: connect a mailbox or a calendar.\n\
- other: a question or anything else.";

pub async fn what_is_meant(model: &str, text: &str) -> Meant {
    if let Some(m) = meant_by_words(text) {
        return m;
    }
    let schema = json!({
        "type": "object",
        "properties": { "intent": { "type": "string", "enum": ["handover", "area", "connect", "other"] }, "name": { "type": "string" } },
        "required": ["intent", "name"]
    });
    let v = ask_json(model, MEANT_SYSTEM, text, schema).await.unwrap_or(json!({ "intent": "handover" }));
    let intent = v["intent"].as_str().filter(|i| ["handover", "area", "connect", "other"].contains(i)).unwrap_or("handover").to_string();
    if intent == "area" {
        let name = Some(area_name(text)).filter(|n| !n.is_empty()).unwrap_or_else(|| v["name"].as_str().unwrap_or("").trim().to_string());
        return Meant { intent, kind: area_kind(&format!("{text} {name}")).into(), name };
    }
    Meant { intent, name: String::new(), kind: String::new() }
}

/// A reply in the thread of an area being made ("nenn ihn suspero GmbH", "eher Familie"): its name
/// and kind as they are now. Clear words in code; a short reply without a verb is the new name;
/// otherwise the model.
pub async fn refine_area(model: Option<&str>, name: &str, kind: &str, reply: &str) -> Meant {
    let r = reply.trim().trim_end_matches(['.', '!']);
    let area = |n: String, k: String| Meant { intent: "area".into(), name: n, kind: k };
    if let Some(m) = refine_area_words(name, kind, r) {
        return m;
    }
    if r.split_whitespace().count() <= 4 && !r.contains('?') {
        return area(r.to_string(), area_kind(r).replace("other", kind));
    }
    let Some(model) = model else { return area(name.to_string(), kind.to_string()) };
    let schema = json!({ "type": "object", "properties": { "name": { "type": "string" }, "kind": { "type": "string", "enum": ["personal", "family", "company", "goal", "other"] } }, "required": ["name", "kind"] });
    let user = format!("The area so far: name \"{name}\", kind {kind}.\nThe person's reply: {r}");
    match ask_json(model, "Someone is making a new area in their assistant Zetlyn and replied to refine it. Give the area's name and kind as they want them now; keep what they did not change.", &user, schema).await {
        Ok(v) => area(v["name"].as_str().filter(|n| !n.trim().is_empty()).unwrap_or(name).trim().to_string(), v["kind"].as_str().unwrap_or(kind).to_string()),
        Err(_) => area(name.to_string(), kind.to_string()),
    }
}

/// Only clear words change an area being made ("Nenn ihn …", "eher Familie", "neuer Bereich: …"):
/// in a conversation, "ja bitte" is not a name.
pub fn refine_area_words(name: &str, kind: &str, reply: &str) -> Option<Meant> {
    let r = reply.trim().trim_end_matches(['.', '!']);
    let lower = r.to_lowercase();
    let area = |n: String, k: String| Meant { intent: "area".into(), name: n, kind: k };
    // "Nenn ihn X", "Name: X", "call it X", "heißen soll er X".
    for lead in ["nenne ihn ", "nenn ihn ", "nenne es ", "nenn es ", "nenne sie ", "nenn sie ", "name: ", "name ", "call it ", "name it ", "rename it to ", "er soll ", "heißen soll er ", "lieber ", "besser "] {
        if lower.starts_with(lead) {
            let n = r[lead.len()..].trim().trim_start_matches("heißen").trim();
            if !n.is_empty() {
                return Some(area(n.to_string(), area_kind(&format!("{n} {kind}")).replace("other", kind)));
            }
        }
    }
    let kinds = [("company", ["firma", "company", "unternehmen", "geschäft"]), ("family", ["familie", "family", "privat", "zuhause"]), ("goal", ["ziel", "goal", "projekt", "project"]), ("other", ["sonstig", "other", "anderes", "andere"])];
    for (k, words) in kinds {
        if words.iter().any(|w| lower.contains(w)) && r.split_whitespace().count() <= 4 {
            return Some(area(name.to_string(), k.to_string()));
        }
    }
    meant_by_words(r).filter(|m| m.intent == "area" && !m.name.is_empty())
}

#[cfg(test)]
mod meant_tests {
    use super::*;

    #[test]
    fn making_an_area_is_read_from_the_words() {
        let m = meant_by_words("Erstelle mir einen neuen Bereich: suspero UG").unwrap();
        assert_eq!((m.intent.as_str(), m.name.as_str(), m.kind.as_str()), ("area", "suspero UG", "company"));
        let m = meant_by_words("Create a new area called \"Move to Munich\"").unwrap();
        assert_eq!((m.intent.as_str(), m.name.as_str(), m.kind.as_str()), ("area", "Move to Munich", "goal"));
        let m = meant_by_words("Lege einen Bereich für die Familie an").unwrap();
        assert_eq!((m.intent.as_str(), m.name.as_str(), m.kind.as_str()), ("area", "Familie", "family"));
        assert_eq!(meant_by_words("Verbinde mein Outlook-Postfach").unwrap().intent, "connect");
        assert!(meant_by_words("Sag mir rechtzeitig, bevor eine Kündigungsfrist abläuft").is_none());
        assert!(meant_by_words("Behalte im Blick, was offen ist").is_none());
        assert!(meant_by_words("Sag mir, was neu ist im Bereich Steuern").is_none());
        assert_eq!(meant_by_words("Neuer Bereich: Umzug nach München").unwrap().kind, "goal");
        let m = meant_by_words("I want a separate space for my company suspero UG").unwrap();
        assert_eq!((m.intent.as_str(), m.name.as_str(), m.kind.as_str()), ("area", "suspero UG", "company"));
        let m = meant_by_words("Ich brauche einen eigenen Bereich für meine Firma suspero UG").unwrap();
        assert_eq!((m.name.as_str(), m.kind.as_str()), ("suspero UG", "company"));
    }

    #[tokio::test]
    async fn a_reply_refines_the_area_being_made() {
        let m = refine_area(None, "suspero UG", "company", "Nenn ihn suspero GmbH").await;
        assert_eq!((m.name.as_str(), m.kind.as_str()), ("suspero GmbH", "company"));
        let m = refine_area(None, "Made-up Haus", "other", "eher Familie").await;
        assert_eq!((m.name.as_str(), m.kind.as_str()), ("Made-up Haus", "family"));
        let m = refine_area(None, "suspero UG", "company", "suspero UG (haftungsbeschränkt)").await;
        assert_eq!((m.name.as_str(), m.kind.as_str()), ("suspero UG (haftungsbeschränkt)", "company"));
        assert!(refine_area_words("suspero UG", "company", "ja bitte").is_none(), "in a conversation, a yes is not a name");
    }
}
