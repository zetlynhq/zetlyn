//! Building a block with Claude Code, in Rust. Zetlyn does not write code: it writes the job, hands it to
//! Claude Code (`claude -p`, headless, in its own folder), checks the result itself and asks you.
//!
//! 1. The job: what the block should do, the protocol (`zetlyn_block.py`), the manifest's form,
//!    and the rules: only this folder, declare what it reaches, tests with made-up or public data
//!    (never your mail or documents).
//! 2. Claude Code builds it; the app shows its progress.
//! 3. Zetlyn checks the manifest and runs the block's tests itself.
//! 4. The block is proposed like any block app: you see what it reaches and approve it, or not.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    process::Stdio,
    sync::{Mutex, OnceLock},
    time::Duration,
};

use serde::Serialize;
use serde_json::Value;
use tokio::io::{AsyncBufReadExt, BufReader};

use crate::{
    blockapps::{self, HELPER_RS, Manifest},
    domain::Zetlyn,
};

/// Whether Claude Code is on this computer and logged in.
#[derive(Clone, Serialize)]
pub struct Status {
    /// Rust's `cargo` is there: blocks are built in Rust.
    pub cargo: bool,
    pub installed: bool,
    pub version: Option<String>,
    pub logged_in: bool,
    pub how: Option<String>,
}

pub async fn status() -> Status {
    let cargo = blockapps::tool("cargo").arg("--version").output().await.is_ok_and(|o| o.status.success());
    let mut s = Status { cargo, installed: false, version: None, logged_in: false, how: None };
    if let Ok(o) = blockapps::tool("claude").arg("--version").output().await {
        if o.status.success() {
            s.installed = true;
            s.version = Some(String::from_utf8_lossy(&o.stdout).trim().to_string());
        }
    }
    if s.installed {
        if let Ok(o) = blockapps::tool("claude").args(["auth", "status"]).output().await {
            if let Ok(v) = serde_json::from_slice::<Value>(&o.stdout) {
                s.logged_in = v["loggedIn"].as_bool().unwrap_or(false);
                s.how = v["authMethod"].as_str().map(String::from);
            }
        }
    }
    s
}

/// A build, watched by the app.
#[derive(Clone, Serialize)]
pub struct Build {
    pub id: String,
    pub wish: String,
    /// `building`, `testing`, `proposed`, `failed`.
    pub state: String,
    /// What Claude Code is doing, newest last.
    pub steps: Vec<String>,
    pub error: Option<String>,
    pub kind: Option<String>,
    pub manifest: Option<Manifest>,
    pub test: Option<blockapps::TestRun>,
    pub code_sha256: Option<String>,
    pub started: i64,
}

static BUILDS: OnceLock<Mutex<HashMap<String, Build>>> = OnceLock::new();

fn builds() -> &'static Mutex<HashMap<String, Build>> {
    BUILDS.get_or_init(Default::default)
}

pub fn list() -> Vec<Build> {
    let mut v: Vec<Build> = builds().lock().unwrap().values().cloned().collect();
    v.sort_by(|a, b| b.started.cmp(&a.started));
    v
}

fn update(id: &str, f: impl FnOnce(&mut Build)) {
    if let Some(b) = builds().lock().unwrap().get_mut(id) {
        f(b);
    }
}

fn now() -> i64 {
    crate::clock::system_now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

const JOB: &str = r#"# Build a Zetlyn block

Zetlyn is an assistant that runs work as flows of building blocks. You build ONE block: a small
Rust program that Zetlyn runs as its own app. Build it in this folder only.

## What the block should do

{WISH}

## How a block works

`src/zetlyn_block.rs` is given: read it, do not change it. Write `src/main.rs`:

```rust
mod zetlyn_block;

use serde_json::json;
use zetlyn_block::{Out, Request, item};

async fn handle(req: Request) -> Out {
    // req.data: the item so far (serde_json::Value); req.settings: the block's settings
    Out::passed(json!({ "x": 1 }), "one line on what happened")
}

#[tokio::main]
async fn main() {
    zetlyn_block::run(handle).await;
}
```

Outcomes: `Out::passed`, `Out::sorted_out`, `Out::failed(note)`, and
`Out::split(items, data, note)` where each `item(id, data)` goes on alone. A block that finds new
things (e.g. new entries on a website) returns `split` with one item per thing and a stable id
per thing (for example its URL): Zetlyn skips ids it has seen. Put human-readable fields in each
item's data: "title", "url", "summary", "date" where they exist.

## Files to write

- `Cargo.toml`:
  ```toml
  [package]
  name = "<kind-with-dashes>"
  version = "1.0.0"
  edition = "2024"
  publish = false

  [dependencies]
  kernable = { package = "kernable-sdk", version = "=0.7.0" }
  tokio = { version = "1", features = ["rt-multi-thread", "macros"] }
  serde = { version = "1", features = ["derive"] }
  serde_json = "1"
  # add what you need, e.g. reqwest = { version = "0.12", default-features = false, features = ["rustls-tls"] }, quick-xml
  ```
- `src/main.rs` as above. Network failures become `Out::failed` with a note, never a panic.
- `block.json`, the manifest:
  ```json
  {"kind": "<lowercase_with_underscores>", "name": "<short name>", "does": "<one sentence>",
   "version": "1", "language": "rust", "input": "tick", "output": "record", "timeout": "10m",
   "reaches": {"network": ["<every host it talks to>"], "files": false, "paths": []},
   "settings": {<settings with defaults>}}
  ```
  "input" is "tick" for a block that starts on a schedule (it gets an empty item), else the
  item kind it reads ("record", "mail", "file"). Declare every host in "reaches.network". Put
  anything a user may need to change (addresses, keywords) in "settings".
- `tests.json`: a list of cases `{"request": {"data": {...}, "settings": {...}}, "expect":
  {"outcome": "...", "data_has": ["..."]}}`. At least two cases. Use public data or made-up
  data, never anyone's private data. To test without the network, let a setting or the item's
  data carry sample input (e.g. a "feed_xml" field the block reads instead of fetching).
- Build and test: `cargo build --release`, then `cargo run --release -- --test`; make it pass
  (exit code 0) and leave no compiler warnings.

## Rules

- Only create and change files in this folder. Do not change `src/zetlyn_block.rs`.
- No secrets, no logins, no API keys. Public sources only.
- The block never sends mail, posts, buys or changes anything outside; it only reads.
- Keep it small and plain.
- When done, reply with one line: the kind and what the block does.
"#;

/// Starts a build in the background. Its id.
pub fn start(z: Zetlyn, internal: PathBuf, wish: String) -> Result<String, String> {
    let wish = wish.trim().to_string();
    if !crate::access::allowed(crate::access::CLAUDE) {
        return Err(crate::access::off_note("Claude Code"));
    }
    {
        let (z2, w2) = (z.clone(), wish.clone());
        tokio::spawn(async move { crate::access::record(&z2, crate::access::CLAUDE, "was asked to build a block (your description goes to Anthropic)", vec![w2], "you").await });
    }
    if wish.len() < 10 || wish.len() > 2000 {
        return Err("Describe the block in a few sentences".into());
    }
    if list().iter().any(|b| b.state == "building" || b.state == "testing") {
        return Err("A block is being built already; wait for it".into());
    }
    let id = format!("b{}", now());
    let dir = internal.join("builds").join(&id);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(dir.join("src")).map_err(|e| e.to_string())?;
    std::fs::write(dir.join("src/zetlyn_block.rs"), HELPER_RS).map_err(|e| e.to_string())?;
    std::fs::write(dir.join("JOB.md"), JOB.replace("{WISH}", &wish)).map_err(|e| e.to_string())?;
    builds().lock().unwrap().insert(
        id.clone(),
        Build {
            id: id.clone(),
            wish,
            state: "building".into(),
            steps: vec!["Claude Code starts".into()],
            error: None,
            kind: None,
            manifest: None,
            test: None,
            code_sha256: None,
            started: now(),
        },
    );
    let bid = id.clone();
    tokio::spawn(async move {
        if let Err(e) = run(&z, &bid, &dir).await {
            update(&bid, |b| {
                b.state = "failed".into();
                b.error = Some(e);
            });
        }
    });
    Ok(id)
}

/// Runs Claude Code headless in `dir` with `prompt`, at most 20 minutes; each step it takes goes to
/// `step`, its whole output to `log` in the folder. Only that folder, only building and testing.
pub(crate) async fn claude(dir: &Path, prompt: &str, log: &str, step: impl FnMut(String)) -> Result<(), String> {
    claude_in_session(dir, prompt, &[], log, step).await
}

/// The same, as a turn of a session (`--session-id <id>` to begin it, `--resume <id>` to go on):
/// a conversation with Claude Code under your login, one process per turn.
pub(crate) async fn claude_in_session(dir: &Path, prompt: &str, session: &[String], log: &str, mut step: impl FnMut(String)) -> Result<(), String> {
    let mut child = blockapps::tool("claude")
        .args(session)
        .args([
            "-p",
            prompt,
            "--output-format",
            "stream-json",
            "--verbose",
            "--permission-mode",
            "acceptEdits",
            "--allowedTools",
            "Read,Write,Edit,Glob,Grep,WebFetch,Bash(cargo build:*),Bash(cargo run:*),Bash(cargo check:*),Bash(cargo test:*),Bash(ls:*),Bash(cat:*)",
            "--disallowedTools",
            "Bash(rm:*),Bash(curl:*),Bash(git:*)",
        ])
        .current_dir(dir)
        // Builds share Zetlyn's build folder for blocks: after the first, others take seconds.
        .env("CARGO_TARGET_DIR", dir.parent().and_then(|b| b.parent()).map(|blocks| blocks.join("target")).unwrap_or_default())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .map_err(|e| format!("Claude Code could not start: {e}"))?;
    let stdout = child.stdout.take().ok_or("no output")?;
    let mut lines = BufReader::new(stdout).lines();
    let log = dir.join(log);
    let mut log_text = String::new();
    let watch = async {
        while let Ok(Some(line)) = lines.next_line().await {
            log_text.push_str(&line);
            log_text.push('\n');
            if let Some(s) = describe(&line) {
                step(s);
            }
        }
    };
    if tokio::time::timeout(Duration::from_secs(20 * 60), watch).await.is_err() {
        let _ = child.kill().await;
        let _ = std::fs::write(&log, &log_text);
        return Err("Claude Code took longer than 20 minutes".into());
    }
    let status = child.wait().await.map_err(|e| e.to_string())?;
    let _ = std::fs::write(&log, &log_text);
    if !status.success() {
        return Err(format!("Claude Code stopped ({status}); see {}", log.display()));
    }
    Ok(())
}

async fn run(z: &Zetlyn, id: &str, dir: &PathBuf) -> Result<(), String> {
    claude(dir, "Read JOB.md in this folder and do exactly what it says.", "build.log", |step| {
        update(id, |b| {
            b.steps.push(step);
            let n = b.steps.len();
            if n > 40 {
                b.steps.drain(..n - 40);
            }
        })
    })
    .await?;
    // Zetlyn checks the result itself.
    update(id, |b| {
        b.state = "testing".into();
        b.steps.push("Zetlyn checks the manifest and runs the tests".into());
    });
    // Zetlyn builds the package itself (its own helper compiled in): what is installed is the
    // finished program, with the source beside it to read.
    if !dir.join("block.json").exists() {
        return Err("Claude Code wrote no block.json".into());
    }
    for f in ["JOB.md", "build.log"] {
        let _ = std::fs::rename(dir.join(f), dir.with_extension(f));
    }
    update(id, |b| b.steps.push("Zetlyn builds the package (program + source)".into()));
    let package = dir.with_extension("package");
    let _ = std::fs::remove_dir_all(&package);
    let manifest: Manifest = blockapps::pack(dir, &package).await?;
    let proposal = blockapps::install(z, &package, "claude-code").await.map_err(|e| e.to_string())?;
    let test = blockapps::test(&manifest.kind, &proposal.code_sha256, &manifest).await?;
    update(id, |b| {
        b.state = "proposed".into();
        b.kind = Some(manifest.kind.clone());
        b.manifest = Some(manifest.clone());
        b.code_sha256 = Some(proposal.code_sha256.clone());
        b.steps.push(if test.ok { "Tests pass: waits for your approval".into() } else { "Tests do not pass: look before approving".into() });
        b.test = Some(test);
    });
    Ok(())
}

/// What a turn of Claude Code cost, from its last line: turns, tokens and the price Anthropic
/// names for it (on a subscription: what it would have cost, not a bill).
pub(crate) fn cost_in(log: &Path) -> Value {
    let Ok(t) = std::fs::read_to_string(log) else { return Value::Null };
    let Some(r) = t.lines().rev().filter_map(|l| serde_json::from_str::<Value>(l).ok()).find(|v| v["type"] == "result") else { return Value::Null };
    let u = &r["usage"];
    let tokens = ["input_tokens", "output_tokens", "cache_creation_input_tokens", "cache_read_input_tokens"].iter().filter_map(|k| u[*k].as_u64()).sum::<u64>();
    serde_json::json!({ "turns": r["num_turns"].as_u64().unwrap_or(0), "tokens": tokens, "usd": r["total_cost_usd"].as_f64().unwrap_or(0.0) })
}

/// Two costs added.
pub(crate) fn add_cost(a: &Value, b: &Value) -> Value {
    let n = |v: &Value, k: &str| v[k].as_f64().unwrap_or(0.0);
    serde_json::json!({ "turns": (n(a, "turns") + n(b, "turns")) as u64, "tokens": (n(a, "tokens") + n(b, "tokens")) as u64, "usd": ((n(a, "usd") + n(b, "usd")) * 10000.0).round() / 10000.0 })
}

/// A line for the app from Claude Code's stream: the tools it uses and its last words.
fn describe(line: &str) -> Option<String> {
    let v: Value = serde_json::from_str(line).ok()?;
    match v["type"].as_str()? {
        "assistant" => {
            let parts = v["message"]["content"].as_array()?;
            let mut out = vec![];
            for p in parts {
                match p["type"].as_str() {
                    Some("tool_use") => {
                        let name = p["name"].as_str().unwrap_or("tool");
                        let input = &p["input"];
                        let what = input["file_path"]
                            .as_str()
                            .and_then(|f| f.rsplit('/').next())
                            .or(input["command"].as_str())
                            .or(input["url"].as_str())
                            .unwrap_or("");
                        let what: String = what.chars().take(90).collect();
                        out.push(format!("{name} {what}").trim().to_string());
                    }
                    Some("text") => {
                        let t: String = p["text"].as_str().unwrap_or("").chars().take(160).collect();
                        if !t.trim().is_empty() {
                            out.push(t.trim().to_string());
                        }
                    }
                    _ => {}
                }
            }
            (!out.is_empty()).then(|| out.join(" · "))
        }
        "result" => Some(format!("Claude Code finished ({} turns)", v["num_turns"].as_u64().unwrap_or(0))),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stream_lines_become_short_steps() {
        let l = r#"{"type":"assistant","message":{"content":[{"type":"tool_use","name":"Write","input":{"file_path":"/x/y/block.py"}}]}}"#;
        assert_eq!(describe(l).as_deref(), Some("Write block.py"));
        assert_eq!(describe(r#"{"type":"system"}"#), None);
        assert_eq!(describe(r#"{"type":"result","num_turns":12}"#).as_deref(), Some("Claude Code finished (12 turns)"));
    }

    #[test]
    fn the_job_names_the_wish() {
        assert!(JOB.replace("{WISH}", "Tenders").contains("Tenders"));
    }
}
