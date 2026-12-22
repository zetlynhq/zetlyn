//! The built-in model: a GGUF file run by llama.cpp inside Zetlyn (llama-cpp-2), so Zetlyn needs no
//! separate program for its model (decided 2026-12-21; Ollama stays a choice).
//!
//! - **Models:** a short catalogue (`CHOICES`) of official files on Hugging Face, each checked by
//!   its SHA-256 after downloading into `models/llm/`. If Ollama already has the same model, Zetlyn
//!   links Ollama's file instead of downloading (reading it only; the file's name is its SHA-256,
//!   which Zetlyn checks once).
//! - **Requests** look like Ollama's `/api/chat` (messages, `format` as a JSON schema, options,
//!   `think`), so `model::chat` sends them here or to Ollama alike, and answers the same way.
//! - **One engine thread per model** holds it and one context with room for `SLOTS` requests side by
//!   side: their tokens are computed together, one step for all. The model loads on the first
//!   request and is unloaded after `idle()` without one (its memory, about 5–6 GB, is given back).
//! - **The JSON schema** becomes a llama.cpp grammar, checked lazily as llama.cpp's own server
//!   does: the best token first, the whole vocabulary only when that token does not fit. The
//!   grammar allows compact JSON only (fewer tokens to write).

use std::{
    collections::VecDeque,
    io::{Read, Write},
    num::NonZeroU32,
    path::{Path, PathBuf},
    sync::{Arc, OnceLock, mpsc},
    time::{Duration, Instant},
};

use llama_cpp_2::{
    context::{LlamaContext, params::LlamaContextParams},
    llama_backend::LlamaBackend,
    llama_batch::LlamaBatch,
    model::{LlamaChatMessage, LlamaModel, params::LlamaModelParams},
    sampling::LlamaSampler,
    token::{LlamaToken, data::LlamaTokenData, data_array::LlamaTokenDataArray},
};
use serde::Serialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tokio::sync::oneshot;

use crate::model::{Pull, Pulls};

/// Names of built-in models start with this, so `model::chat` knows where a request goes.
pub const PREFIX: &str = "builtin/";
/// Requests computed side by side.
const SLOTS: usize = 4;
/// Room for all requests running at once, in tokens (their prompts and answers).
const POOL: u32 = 16384;
/// The model is unloaded after this long without a request (`ZETLYN_MODEL_IDLE` seconds, default
/// 600).
fn idle() -> Duration {
    Duration::from_secs(std::env::var("ZETLYN_MODEL_IDLE").ok().and_then(|s| s.parse().ok()).unwrap_or(600))
}

/// A model Zetlyn can run itself.
pub struct Choice {
    pub id: &'static str,
    pub name: &'static str,
    file: &'static str,
    url: &'static str,
    sha256: &'static str,
    pub size: u64,
    /// The computer's memory it needs, in GB.
    pub min_memory_gb: u64,
    /// The same model in Ollama's library (`<name>/<tag>`), whose file can be used instead.
    ollama: &'static str,
    pub license: &'static str,
    /// A main model (reads, sorts, writes); else a helper (text correction).
    pub main: bool,
}

/// The main models largest first (the first that fits the computer's memory is recommended), then the
/// helper for text correction.
pub const CHOICES: [Choice; 3] = [
    Choice {
        id: "builtin/qwen3-8b",
        name: "Qwen3 8B",
        file: "Qwen3-8B-Q4_K_M.gguf",
        url: "https://huggingface.co/Qwen/Qwen3-8B-GGUF/resolve/main/Qwen3-8B-Q4_K_M.gguf",
        sha256: "d98cdcbd03e17ce47681435b5150e34c1417f50b5c0019dd560e4882c5745785",
        size: 5_027_783_488,
        min_memory_gb: 16,
        ollama: "qwen3/8b",
        license: "Apache 2.0",
        main: true,
    },
    Choice {
        id: "builtin/gemma3-4b",
        name: "Gemma 3 4B",
        file: "gemma-3-4b-it-Q4_K_M.gguf",
        url: "https://huggingface.co/ggml-org/gemma-3-4b-it-GGUF/resolve/main/gemma-3-4b-it-Q4_K_M.gguf",
        sha256: "882e8d2db44dc554fb0ea5077cb7e4bc49e7342a1f0da57901c0802ea21a0863",
        size: 2_489_757_856,
        min_memory_gb: 8,
        ollama: "gemma3/4b",
        license: "Gemma",
        main: true,
    },
    Choice {
        id: "builtin/qwen3-0.6b",
        name: "Qwen3 0.6B",
        file: "Qwen3-0.6B-Q8_0.gguf",
        url: "https://huggingface.co/Qwen/Qwen3-0.6B-GGUF/resolve/main/Qwen3-0.6B-Q8_0.gguf",
        sha256: "9465e63a22add5354d9bb4b99e90117043c7124007664907259bd16d043bb031",
        size: 639_446_688,
        min_memory_gb: 0,
        ollama: "qwen3/0.6b",
        license: "Apache 2.0",
        main: false,
    },
];

pub fn choice(id: &str) -> Option<&'static Choice> {
    CHOICES.iter().find(|c| c.id == id)
}

static DIR: OnceLock<PathBuf> = OnceLock::new();

/// Where the model files are: `models/llm/` of the working folder.
pub fn init(models_dir: &Path) {
    let _ = DIR.set(models_dir.join("llm"));
}

fn dir() -> PathBuf {
    DIR.get().cloned().unwrap_or_else(|| PathBuf::from("models/llm"))
}

/// The model's file, if it is there (downloaded, or a link to Ollama's that still exists).
fn path(c: &Choice) -> Option<PathBuf> {
    let p = dir().join(c.file);
    // A link to an Ollama file with an image model in it (linked before 2026-12-22) does not count.
    let linked_mixed = p.is_symlink() && multimodal(&p);
    (p.exists() && !linked_mixed).then_some(p)
}

/// Whether the built-in model `id` can be used: its file is there.
pub fn present(id: &str) -> bool {
    choice(id).and_then(path).is_some()
}

/// Ollama's file of the same model, from Ollama's manifest (read only), with its SHA-256.
fn ollama_file(c: &Choice) -> Option<(PathBuf, String)> {
    let home = std::env::var("OLLAMA_MODELS")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from(std::env::var("HOME").unwrap_or_default()).join(".ollama/models"));
    let (name, tag) = c.ollama.split_once('/')?;
    let m: Value = serde_json::from_slice(&std::fs::read(home.join("manifests/registry.ollama.ai/library").join(name).join(tag)).ok()?).ok()?;
    let digest = m["layers"].as_array()?.iter().find(|l| l["mediaType"].as_str().is_some_and(|t| t.ends_with(".model")))?["digest"].as_str()?.to_string();
    let hex = digest.strip_prefix("sha256:")?.to_string();
    let file = home.join("blobs").join(format!("sha256-{hex}"));
    // Ollama keeps some models with their image part in the same file (gemma3); llama.cpp loads
    // only the text model's file, so such a copy is not the same model (found 2026-12-22).
    (file.exists() && !multimodal(&file)).then_some((file, hex))
}

/// Whether a GGUF file also holds an image model (keys `*.vision.*` or `*.mm.*`): read only its
/// header's keys, skipping their values.
fn multimodal(file: &Path) -> bool {
    // Read once per file: the setup asks every second.
    static SEEN: std::sync::OnceLock<std::sync::Mutex<std::collections::HashMap<PathBuf, bool>>> = std::sync::OnceLock::new();
    let seen = SEEN.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()));
    let key = std::fs::canonicalize(file).unwrap_or_else(|_| file.to_path_buf());
    if let Some(&v) = seen.lock().unwrap().get(&key) {
        return v;
    }
    let v = multimodal_read(&key);
    seen.lock().unwrap().insert(key, v);
    v
}

fn multimodal_read(file: &Path) -> bool {
    use std::io::{BufReader, Read};
    fn u32_(r: &mut impl Read) -> Option<u32> { let mut b = [0u8; 4]; r.read_exact(&mut b).ok()?; Some(u32::from_le_bytes(b)) }
    fn u64_(r: &mut impl Read) -> Option<u64> { let mut b = [0u8; 8]; r.read_exact(&mut b).ok()?; Some(u64::from_le_bytes(b)) }
    fn skip(r: &mut impl Read, n: u64) -> Option<()> { std::io::copy(&mut r.take(n), &mut std::io::sink()).ok().filter(|&k| k == n).map(|_| ()) }
    fn string(r: &mut impl Read) -> Option<String> { let n = u64_(r)?; let mut b = vec![0u8; n.min(1 << 16) as usize]; r.read_exact(&mut b).ok()?; Some(String::from_utf8_lossy(&b).into_owned()) }
    fn value(r: &mut impl Read, t: u32) -> Option<()> {
        match t {
            0 | 1 | 7 => skip(r, 1),
            2 | 3 => skip(r, 2),
            4 | 5 | 6 => skip(r, 4),
            10 | 11 | 12 => skip(r, 8),
            8 => { let n = u64_(r)?; skip(r, n) }
            9 => { let at = u32_(r)?; let n = u64_(r)?; (0..n).try_for_each(|_| value(r, at)) }
            _ => None,
        }
    }
    let Ok(f) = std::fs::File::open(file) else { return false };
    let mut r = BufReader::new(f);
    let mut magic = [0u8; 4];
    if r.read_exact(&mut magic).is_err() || &magic != b"GGUF" { return false; }
    let (Some(_version), Some(_tensors), Some(keys)) = (u32_(&mut r), u64_(&mut r), u64_(&mut r)) else { return false };
    for _ in 0..keys {
        let Some(k) = string(&mut r) else { return false };
        if k.contains(".vision.") || k.contains(".mm.") { return true; }
        let Some(t) = u32_(&mut r) else { return false };
        if value(&mut r, t).is_none() { return false; }
    }
    false
}

#[derive(Clone, Serialize)]
pub struct State {
    pub id: String,
    pub name: String,
    pub size: u64,
    pub min_memory_gb: u64,
    pub license: String,
    /// The file is there and can be used.
    pub present: bool,
    /// `downloaded` or `ollama` (Ollama's file, linked).
    pub source: Option<String>,
    /// Ollama has the same model: it can be used without a download.
    pub from_ollama: bool,
}

/// The built-in models and which of them are on this computer.
pub fn status(memory_gb: u64) -> Value {
    let state = |c: &Choice| {
        let p = path(c);
        let linked = p.as_ref().and_then(|p| std::fs::symlink_metadata(p).ok()).is_some_and(|m| m.file_type().is_symlink());
        State {
            id: c.id.into(),
            name: c.name.into(),
            size: c.size,
            min_memory_gb: c.min_memory_gb,
            license: c.license.into(),
            present: p.is_some(),
            source: p.map(|_| if linked { "ollama".into() } else { "downloaded".into() }),
            from_ollama: ollama_file(c).is_some(),
        }
    };
    let list: Vec<State> = CHOICES.iter().filter(|c| c.main).map(state).collect();
    let helpers: Vec<State> = CHOICES.iter().filter(|c| !c.main).map(state).collect();
    let mains: Vec<&Choice> = CHOICES.iter().filter(|c| c.main).collect();
    let rec = mains.iter().find(|c| memory_gb >= c.min_memory_gb).copied().unwrap_or(mains[mains.len() - 1]);
    let why = if rec.id == CHOICES[0].id {
        format!("This computer has {memory_gb} GB of memory: enough for {}, the model Zetlyn is tested with.", rec.name)
    } else {
        format!("This computer has {memory_gb} GB of memory; {} needs {} GB, so {} fits better.", CHOICES[0].name, CHOICES[0].min_memory_gb, rec.name)
    };
    json!({ "models": list, "helpers": helpers, "recommended": rec.id, "why": why, "folder": dir().display().to_string() })
}

/// Gets the model's file in the background: links Ollama's if it has the same model (after
/// checking its SHA-256), else downloads the official file and checks it.
pub fn get(state: &Pulls, id: &str) -> Result<(), String> {
    let c = choice(id).ok_or("no such built-in model")?;
    {
        let mut p = state.lock().unwrap();
        if p.running {
            return Err(format!("{} is being downloaded", p.model));
        }
        *p = Pull { model: id.into(), running: true, status: "starting".into(), total: c.size, ..Pull::default() };
    }
    let state = Arc::clone(state);
    tokio::spawn(async move {
        let result = match ollama_file(c) {
            Some((file, hex)) => {
                let st = Arc::clone(&state);
                tokio::task::spawn_blocking(move || link(&st, c, &file, &hex)).await.unwrap_or_else(|e| Err(e.to_string()))
            }
            None => download(&state, c).await,
        };
        let mut p = state.lock().unwrap();
        p.running = false;
        match result {
            Ok(()) => p.done = true,
            Err(e) => p.error = Some(e),
        }
    });
    Ok(())
}

/// Checks Ollama's file against the SHA-256 its name carries, then links it into `models/llm/`.
fn link(state: &Pulls, c: &Choice, file: &Path, hex: &str) -> Result<(), String> {
    let total = std::fs::metadata(file).map_err(|e| e.to_string())?.len();
    {
        let mut p = state.lock().unwrap();
        p.status = "checking Ollama's file".into();
        p.total = total;
    }
    let mut f = std::fs::File::open(file).map_err(|e| e.to_string())?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    let mut done = 0u64;
    loop {
        let n = f.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        if state.lock().unwrap().stop {
            return Err(crate::model::STOPPED.into());
        }
        h.update(&buf[..n]);
        done += n as u64;
        state.lock().unwrap().completed = done;
    }
    if hex::encode(h.finalize()) != hex {
        return Err("Ollama's file does not match its checksum".into());
    }
    std::fs::create_dir_all(dir()).map_err(|e| e.to_string())?;
    let target = dir().join(c.file);
    let _ = std::fs::remove_file(&target);
    std::os::unix::fs::symlink(file, &target).map_err(|e| e.to_string())
}

/// Downloads the official file into `models/llm/<file>.part`, checks it, then gives it its name.
async fn download(state: &Pulls, c: &Choice) -> Result<(), String> {
    std::fs::create_dir_all(dir()).map_err(|e| e.to_string())?;
    let part = dir().join(format!("{}.part", c.file));
    let client = reqwest::Client::builder().connect_timeout(Duration::from_secs(10)).build().map_err(|e| e.to_string())?;
    let mut r = client.get(c.url).send().await.map_err(|e| format!("the download did not start: {e}"))?;
    if !r.status().is_success() {
        return Err(format!("the download was refused ({})", r.status()));
    }
    state.lock().unwrap().status = "downloading".into();
    let mut f = std::fs::File::create(&part).map_err(|e| e.to_string())?;
    let mut h = Sha256::new();
    let mut done = 0u64;
    while let Some(chunk) = r.chunk().await.map_err(|e| format!("the download stopped: {e}"))? {
        if state.lock().unwrap().stop {
            drop(f);
            let _ = std::fs::remove_file(&part);
            return Err(crate::model::STOPPED.into());
        }
        h.update(&chunk);
        f.write_all(&chunk).map_err(|e| e.to_string())?;
        done += chunk.len() as u64;
        state.lock().unwrap().completed = done;
    }
    f.flush().map_err(|e| e.to_string())?;
    if hex::encode(h.finalize()) != c.sha256 {
        let _ = std::fs::remove_file(&part);
        return Err("the downloaded file does not match its checksum".into());
    }
    std::fs::rename(&part, dir().join(c.file)).map_err(|e| e.to_string())
}

// ---------- the engine ----------

struct Job {
    model: String,
    body: Value,
    reply: oneshot::Sender<Result<Value, String>>,
}

enum Msg {
    Chat(Job),
    /// Unload the model and end the thread, then say so: llama.cpp must free its GPU buffers
    /// before the program ends, or it aborts while exiting.
    Stop(mpsc::Sender<()>),
}

/// One engine thread per model (the main model and the text-correction helper stay loaded side
/// by side), all on one llama.cpp backend.
static ENGINES: OnceLock<std::sync::Mutex<std::collections::HashMap<String, mpsc::Sender<Msg>>>> = OnceLock::new();
static BACKEND: OnceLock<Result<LlamaBackend, String>> = OnceLock::new();

fn backend() -> Result<&'static LlamaBackend, String> {
    BACKEND
        .get_or_init(|| {
            llama_cpp_2::send_logs_to_tracing(llama_cpp_2::LogOptions::default().with_logs_enabled(false));
            LlamaBackend::init().map_err(|e| format!("the built-in model cannot start: {e}"))
        })
        .as_ref()
        .map_err(Clone::clone)
}

/// Unloads every model before Zetlyn ends (waits up to 10 s each). Does nothing if none ran.
pub fn shutdown() {
    let Some(engines) = ENGINES.get() else { return };
    let senders: Vec<mpsc::Sender<Msg>> = engines.lock().unwrap().drain().map(|(_, tx)| tx).collect();
    for tx in senders {
        let (done, wait) = mpsc::channel();
        if tx.send(Msg::Stop(done)).is_ok() {
            let _ = wait.recv_timeout(Duration::from_secs(10));
        }
    }
}

/// Answers an Ollama-like chat request with a built-in model, the answer shaped like Ollama's.
pub async fn chat(body: Value) -> Result<Value, String> {
    let model = body["model"].as_str().unwrap_or("").to_string();
    choice(&model).ok_or_else(|| format!("{model} is not a built-in model"))?;
    let tx = {
        let mut engines = ENGINES.get_or_init(Default::default).lock().unwrap();
        engines
            .entry(model.clone())
            .or_insert_with(|| {
                let (tx, rx) = mpsc::channel();
                std::thread::Builder::new().name(format!("zetlyn-llm {model}")).spawn(move || engine(rx)).expect("the model's thread");
                tx
            })
            .clone()
    };
    let (reply, answer) = oneshot::channel();
    tx.send(Msg::Chat(Job { model, body, reply })).map_err(|_| "the built-in model stopped".to_string())?;
    answer.await.map_err(|_| "the built-in model stopped".to_string())?
}

fn engine(rx: mpsc::Receiver<Msg>) {
    let backend = match backend() {
        Ok(b) => b,
        Err(e) => {
            while let Ok(m) = rx.recv() {
                match m {
                    Msg::Chat(j) => {
                        let _ = j.reply.send(Err(e.clone()));
                    }
                    Msg::Stop(done) => {
                        let _ = done.send(());
                        return;
                    }
                }
            }
            return;
        }
    };
    let mut pending: VecDeque<Job> = VecDeque::new();
    loop {
        let first = match pending.pop_front() {
            Some(j) => j,
            None => match rx.recv() {
                Ok(Msg::Chat(j)) => j,
                Ok(Msg::Stop(done)) => {
                    let _ = done.send(());
                    return;
                }
                Err(_) => return,
            },
        };
        let id = first.model.clone();
        let Some(file) = choice(&id).and_then(path) else {
            let _ = first.reply.send(Err(format!("{id} is not on this computer yet")));
            continue;
        };
        let started = Instant::now();
        let model = match LlamaModel::load_from_file(backend, &file, &LlamaModelParams::default().with_n_gpu_layers(1000)) {
            Ok(m) => m,
            Err(e) => {
                let _ = first.reply.send(Err(format!("{id} could not be loaded: {e}")));
                continue;
            }
        };
        eprintln!("model: {id} loaded in {:.1}s", started.elapsed().as_secs_f64());
        pending.push_front(first);
        let stop = serve(backend, &model, &id, &rx, &mut pending);
        drop(model);
        eprintln!("model: {id} unloaded");
        if let Some(done) = stop {
            for j in pending.drain(..) {
                let _ = j.reply.send(Err("Zetlyn is stopping".into()));
            }
            let _ = done.send(());
            return;
        }
    }
}

/// One request being answered.
struct Seq<'a> {
    reply: Option<oneshot::Sender<Result<Value, String>>>,
    grammar: Option<LlamaSampler>,
    temp: f32,
    sampler: LlamaSampler,
    out: Vec<u8>,
    prompt: usize,
    max: usize,
    generated: usize,
    pos: i32,
    next: LlamaToken,
    started: Instant,
    _model: std::marker::PhantomData<&'a ()>,
}

/// Serves requests for one loaded model until it has been idle for `idle()`, or a request for
/// another model waits and nothing runs, or Zetlyn stops (then the stop's answer).
fn serve(backend: &LlamaBackend, model: &LlamaModel, id: &str, rx: &mpsc::Receiver<Msg>, pending: &mut VecDeque<Job>) -> Option<mpsc::Sender<()>> {
    let params = LlamaContextParams::default()
        .with_n_ctx(NonZeroU32::new(POOL))
        .with_n_batch(2048)
        .with_n_seq_max(SLOTS as u32)
        .with_kv_unified(true);
    let mut ctx = match model.new_context(backend, params) {
        Ok(c) => c,
        Err(e) => {
            for j in pending.drain(..) {
                let _ = j.reply.send(Err(format!("the built-in model has no room: {e}")));
            }
            return None;
        }
    };
    let mut seqs: Vec<Option<Seq>> = (0..SLOTS).map(|_| None).collect();
    let mut switching = false;
    loop {
        // Take new requests while there is a free slot.
        while !switching {
            let Some(slot) = seqs.iter().position(Option::is_none) else { break };
            let busy = seqs.iter().any(Option::is_some);
            let msg = match pending.pop_front() {
                Some(j) => Msg::Chat(j),
                None if busy => match rx.try_recv() {
                    Ok(m) => m,
                    Err(_) => break,
                },
                None => match rx.recv_timeout(idle()) {
                    Ok(m) => m,
                    Err(_) => return None,
                },
            };
            let job = match msg {
                Msg::Chat(j) => j,
                Msg::Stop(done) => {
                    for s in seqs.iter_mut().flatten() {
                        if let Some(r) = s.reply.take() {
                            let _ = r.send(Err("Zetlyn is stopping".into()));
                        }
                    }
                    return Some(done);
                }
            };
            if job.model != id {
                pending.push_front(job);
                switching = true;
                break;
            }
            let used: usize = seqs.iter().flatten().map(|s| s.prompt + s.max).sum();
            match start(model, &mut ctx, slot, &job.body, used) {
                Ok(Some(seq)) => {
                    let mut seq = Seq { reply: Some(job.reply), ..seq };
                    if finished(model, &seq) {
                        reply(&mut ctx, slot, &mut seq);
                    } else {
                        seqs[slot] = Some(seq);
                    }
                }
                // No room while others run: it waits for them.
                Ok(None) => {
                    pending.push_front(job);
                    break;
                }
                Err(e) => {
                    let _ = job.reply.send(Err(e));
                }
            }
        }
        if seqs.iter().all(Option::is_none) {
            if switching {
                return None;
            }
            continue;
        }
        // One step for every running request.
        let running: Vec<usize> = (0..SLOTS).filter(|&i| seqs[i].is_some()).collect();
        let mut batch = LlamaBatch::new(running.len(), 1);
        for &i in &running {
            let s = seqs[i].as_ref().unwrap();
            let _ = batch.add(s.next, s.pos, &[i as i32], true);
        }
        if let Err(e) = ctx.decode(&mut batch) {
            for &i in &running {
                let mut s = seqs[i].take().unwrap();
                if let Some(r) = s.reply.take() {
                    let _ = r.send(Err(format!("the model stopped: {e}")));
                }
                let _ = ctx.clear_kv_cache_seq(Some(i as u32), None, None);
            }
            continue;
        }
        for (k, &i) in running.iter().enumerate() {
            let s = seqs[i].as_mut().unwrap();
            s.pos += 1;
            match pick(model, &ctx, k as i32, s) {
                Ok(t) => {
                    s.next = t;
                    if finished(model, s) {
                        let mut s = seqs[i].take().unwrap();
                        reply(&mut ctx, i, &mut s);
                    }
                }
                Err(e) => {
                    let mut s = seqs[i].take().unwrap();
                    if let Some(r) = s.reply.take() {
                        let _ = r.send(Err(e));
                    }
                    let _ = ctx.clear_kv_cache_seq(Some(i as u32), None, None);
                }
            }
        }
    }
}

/// Reads a request's prompt into its slot and picks its first token. `None`: no room now.
fn start<'a>(model: &LlamaModel, ctx: &mut LlamaContext<'a>, slot: usize, b: &Value, used: usize) -> Result<Option<Seq<'a>>, String> {
    let o = &b["options"];
    let max = o["num_predict"].as_u64().unwrap_or(800) as usize;
    let temp = o["temperature"].as_f64().unwrap_or(0.0) as f32;
    let msgs: Vec<LlamaChatMessage> = b["messages"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .iter()
        .map(|m| LlamaChatMessage::new(m["role"].as_str().unwrap_or("user").into(), m["content"].as_str().unwrap_or("").into()).map_err(|e| e.to_string()))
        .collect::<Result<_, _>>()?;
    let tmpl = model.chat_template(None).map_err(|e| format!("the model has no chat template: {e}"))?;
    let mut prompt = model.apply_chat_template(&tmpl, &msgs, true).map_err(|e| e.to_string())?;
    // Qwen3 without thinking: an empty think block, as its template writes for enable_thinking=false.
    if b["think"] == json!(false) && model.meta_val_str("tokenizer.chat_template").is_ok_and(|t| t.contains("<think>")) {
        prompt.push_str("<think>\n\n</think>\n\n");
    }
    // The template holds the special tokens already: parse them, add none.
    let tokens = model.vocab().tokenize(prompt.as_bytes(), false, true);
    if tokens.is_empty() {
        return Err("an empty request".into());
    }
    let need = tokens.len() + max;
    if need > POOL as usize {
        return Err(format!("the request is too long for the built-in model ({} tokens, at most {POOL})", need));
    }
    if used + need > POOL as usize {
        return Ok(None);
    }
    let grammar = match b["format"].is_object() {
        true => {
            let g = llama_cpp_2::json_schema_to_grammar(&b["format"].to_string()).map_err(|e| format!("the answer's schema: {e}"))?;
            // Compact JSON, as Ollama writes it: at most one space between parts, no line breaks.
            let g = g.lines().map(|l| if l.starts_with("space ::=") { r#"space ::= | " ""#.to_string() } else { l.to_string() }).collect::<Vec<_>>().join("\n");
            Some(LlamaSampler::grammar(model, &g, "root").map_err(|e| format!("the answer's schema: {e}"))?)
        }
        false => None,
    };
    let seq_id = slot as i32;
    // The prompt in chunks of the batch size; only its last token's logits are needed.
    const CHUNK: usize = 2048;
    let last = tokens.len() - 1;
    let mut batch = LlamaBatch::new(CHUNK, 1);
    let mut last_index = 0;
    for (c, chunk) in tokens.chunks(CHUNK).enumerate() {
        batch.clear();
        for (j, tok) in chunk.iter().enumerate() {
            let i = c * CHUNK + j;
            batch.add(*tok, i as i32, &[seq_id], i == last).map_err(|e| e.to_string())?;
            last_index = j as i32;
        }
        if let Err(e) = ctx.decode(&mut batch) {
            let _ = ctx.clear_kv_cache_seq(Some(slot as u32), None, None);
            return Err(format!("the model could not read the request: {e}"));
        }
    }
    let mut seq = Seq {
        reply: None,
        grammar,
        temp,
        sampler: LlamaSampler::chain_simple([LlamaSampler::temp(temp.max(0.01)), LlamaSampler::dist(42)]),
        out: Vec::new(),
        prompt: tokens.len(),
        max,
        generated: 0,
        pos: tokens.len() as i32,
        next: LlamaToken(0),
        started: Instant::now(),
        _model: std::marker::PhantomData,
    };
    seq.next = pick(model, ctx, last_index, &mut seq)?;
    Ok(Some(seq))
}

/// Picks the next token from the logits at `idx` of the last step, and writes it down.
fn pick(model: &LlamaModel, ctx: &LlamaContext, idx: i32, s: &mut Seq) -> Result<LlamaToken, String> {
    let tok = if s.temp > 0.0 {
        let mut arr = ctx.token_data_array_ith(idx);
        if let Some(g) = s.grammar.as_mut() {
            arr.apply_sampler(g);
        }
        arr.apply_sampler(&mut s.sampler);
        arr.selected_token().ok_or("no token was picked")?
    } else {
        let logits = ctx.get_logits_ith(idx);
        let best = LlamaToken(logits.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1)).map(|(i, _)| i as i32).ok_or("no token")?);
        match s.grammar.as_mut() {
            None => best,
            Some(g) => {
                let mut one = LlamaTokenDataArray::new(vec![LlamaTokenData::new(best, 1.0, 0.0)], false);
                one.apply_sampler(g);
                if one.data[0].logit().is_finite() {
                    best
                } else {
                    let mut arr = ctx.token_data_array_ith(idx);
                    arr.apply_sampler(g);
                    arr.data.iter().filter(|d| d.logit().is_finite()).max_by(|a, b| a.logit().total_cmp(&b.logit())).ok_or("no token fits the answer's schema")?.id()
                }
            }
        }
    };
    if let Some(g) = s.grammar.as_mut() {
        g.accept(tok);
    }
    if !model.vocab().is_eog(tok) {
        s.out.extend(model.vocab().token_to_piece(tok, false, None));
        s.generated += 1;
    }
    Ok(tok)
}

fn finished(model: &LlamaModel, s: &Seq) -> bool {
    model.vocab().is_eog(s.next) || s.generated >= s.max
}

/// Sends the answer, shaped like Ollama's, and frees the slot.
fn reply(ctx: &mut LlamaContext, slot: usize, s: &mut Seq) {
    let secs = s.started.elapsed().as_secs_f64();
    let answer = json!({
        "message": { "role": "assistant", "content": String::from_utf8_lossy(&s.out) },
        "done": true,
        "prompt_eval_count": s.prompt,
        "eval_count": s.generated,
        "eval_duration": (secs * 1e9) as u64,
    });
    if let Some(r) = s.reply.take() {
        let _ = r.send(Ok(answer));
    }
    let _ = ctx.clear_kv_cache_seq(Some(slot as u32), None, None);
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_choice_has_a_checksum_and_a_name_of_its_kind() {
        for c in super::CHOICES {
            assert!(c.id.starts_with(super::PREFIX));
            assert_eq!(c.sha256.len(), 64);
            assert!(c.url.starts_with("https://huggingface.co/") && c.url.ends_with(c.file));
        }
    }

    #[test]
    fn a_compact_grammar_comes_from_a_schema() {
        let g = llama_cpp_2::json_schema_to_grammar(r#"{"type":"object","properties":{"a":{"type":"number"}},"required":["a"]}"#).unwrap();
        assert!(g.lines().any(|l| l.starts_with("space ::=")), "the grammar has its space rule: {g}");
    }
}

#[cfg(test)]
mod multimodal_tests {
    /// A tiny GGUF header with the given keys (all u32 values).
    fn gguf(keys: &[&str]) -> std::path::PathBuf {
        let mut b = b"GGUF".to_vec();
        b.extend(3u32.to_le_bytes());
        b.extend(0u64.to_le_bytes());
        b.extend((keys.len() as u64).to_le_bytes());
        for k in keys {
            b.extend((k.len() as u64).to_le_bytes());
            b.extend(k.as_bytes());
            b.extend(4u32.to_le_bytes());
            b.extend(7u32.to_le_bytes());
        }
        let p = std::env::temp_dir().join(format!("zetlyn-gguf-{}-{}.gguf", std::process::id(), keys.len()));
        std::fs::write(&p, b).unwrap();
        p
    }

    #[test]
    fn a_file_with_an_image_model_is_not_the_text_model() {
        let text = gguf(&["general.architecture", "gemma3.block_count"]);
        let both = gguf(&["general.architecture", "gemma3.block_count", "gemma3.vision.block_count"]);
        assert!(!super::multimodal_read(&text));
        assert!(super::multimodal_read(&both));
        let _ = (std::fs::remove_file(text), std::fs::remove_file(both));
    }
}
