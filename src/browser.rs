//! Zetlyn's own browser window (MILESTONE M4 4.1, decided 2026-12-28): a separate profile of the
//! Chrome or Edge already on the computer, in `browser/profile/` of the working folder, driven over
//! the Chrome DevTools Protocol on this computer only. Your everyday browser is never touched.
//!
//! - **You log in yourself** in a visible window of that profile. Zetlyn never sees, types or keeps
//!   a password; it keeps the sessions your sites give out (their cookies), sealed with this
//!   computer's key, only for the sites you added, and gives them back to its window at each start
//!   (a hidden window drops sessions that are kept "for the session" only).
//! - **One at a time:** the profile is used by one window at once; a task waits while you log in.
//! - The profile is not in `data/`, so it is not copied into backups; after a restore you log in again.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tokio::sync::{mpsc, oneshot};
use tokio_tungstenite::tungstenite::Message;

static DIR: OnceLock<PathBuf> = OnceLock::new();
/// Held while a window of the profile is open: a task, or your login window.
static BUSY: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// Which cookie domains may be kept: those of your sites.
pub type Keep = Box<dyn Fn(&str) -> bool + Send + Sync>;

pub fn set_dir(working: &Path) {
    let _ = DIR.set(working.join("browser"));
}

fn dir() -> PathBuf {
    DIR.get().cloned().unwrap_or_else(|| PathBuf::from("browser"))
}

pub fn profile() -> PathBuf {
    dir().join("profile")
}

pub fn downloads() -> PathBuf {
    dir().join("downloads")
}

/// The Chrome or Edge on this computer (`ZETLYN_BROWSER` names another).
pub fn find() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("ZETLYN_BROWSER") {
        return Some(PathBuf::from(p)).filter(|p| p.exists());
    }
    let mut c: Vec<PathBuf> = vec![];
    if cfg!(target_os = "macos") {
        c.extend(["/Applications/Google Chrome.app/Contents/MacOS/Google Chrome", "/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge", "/Applications/Chromium.app/Contents/MacOS/Chromium"].map(PathBuf::from));
    } else if cfg!(windows) {
        for base in [std::env::var("ProgramFiles").unwrap_or_default(), std::env::var("ProgramFiles(x86)").unwrap_or_default(), std::env::var("LOCALAPPDATA").unwrap_or_default()] {
            if base.is_empty() {
                continue;
            }
            c.push(PathBuf::from(&base).join("Google\\Chrome\\Application\\chrome.exe"));
            c.push(PathBuf::from(&base).join("Microsoft\\Edge\\Application\\msedge.exe"));
        }
    } else {
        for n in ["google-chrome", "google-chrome-stable", "chromium", "chromium-browser", "microsoft-edge"] {
            for d in std::env::var("PATH").unwrap_or_default().split(':') {
                c.push(PathBuf::from(d).join(n));
            }
        }
    }
    c.into_iter().find(|p| p.exists())
}

/// Headless unless a window is for you to see (`ZETLYN_BROWSER_HEADLESS=1` keeps every window
/// hidden, for tests).
fn headless(visible: bool) -> bool {
    !visible || std::env::var("ZETLYN_BROWSER_HEADLESS").as_deref() == Ok("1")
}

/// The profile closed normally, so no "restore?" question comes at its next start.
fn clean_exit() {
    let p = profile().join("Default").join("Preferences");
    let _ = std::fs::create_dir_all(profile().join("Default"));
    let mut v: Value = std::fs::read_to_string(&p).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_else(|| json!({}));
    if !v.is_object() {
        v = json!({});
    }
    v["profile"]["exit_type"] = json!("Normal");
    v["profile"]["exited_cleanly"] = json!(true);
    let _ = std::fs::write(&p, v.to_string());
}

fn launch(url: &str, visible: bool) -> Result<std::process::Child, String> {
    let bin = find().ok_or("no Chrome or Edge on this computer: install one, Zetlyn uses its own window of it")?;
    std::fs::create_dir_all(profile()).map_err(|e| e.to_string())?;
    let _ = std::fs::remove_file(profile().join("DevToolsActivePort"));
    clean_exit();
    let mut cmd = std::process::Command::new(bin);
    cmd.arg(format!("--user-data-dir={}", profile().display()))
        .args(["--remote-debugging-port=0", "--remote-allow-origins=http://127.0.0.1", "--no-first-run", "--no-default-browser-check", "--disable-features=Translate,MediaRouter", "--disable-sync", "--window-size=1280,900"]);
    if headless(visible) {
        cmd.arg("--headless=new");
    }
    cmd.arg(url).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
    cmd.spawn().map_err(|e| format!("the browser did not start: {e}"))
}

/* ---------- the DevTools connection ---------- */

/// A DevTools connection to a running window of Zetlyn's profile.
struct Conn {
    tx: mpsc::UnboundedSender<String>,
    pending: Arc<Mutex<HashMap<u64, oneshot::Sender<Value>>>>,
    next: AtomicU64,
}

impl Conn {
    /// Connects once the window has written its address (waits up to ten seconds).
    async fn to(child: &mut std::process::Child) -> Result<Conn, String> {
        let mut port_file = String::new();
        for _ in 0..100 {
            if let Ok(t) = std::fs::read_to_string(profile().join("DevToolsActivePort")) {
                if t.lines().count() >= 2 {
                    port_file = t;
                    break;
                }
            }
            if matches!(child.try_wait(), Ok(Some(_))) {
                return Err("the browser stopped at once: is another window of Zetlyn's profile open?".into());
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        let mut lines = port_file.lines();
        let (Some(port), Some(path)) = (lines.next(), lines.next()) else { return Err("the browser gave no address to drive it".into()) };
        let (ws, _) = tokio_tungstenite::connect_async(format!("ws://127.0.0.1:{port}{path}")).await.map_err(|e| format!("cannot reach the browser: {e}"))?;
        let (mut write, mut read) = ws.split();
        let (tx, mut rx) = mpsc::unbounded_channel::<String>();
        let pending: Arc<Mutex<HashMap<u64, oneshot::Sender<Value>>>> = Arc::default();
        tokio::spawn(async move {
            while let Some(m) = rx.recv().await {
                if write.send(Message::Text(m.into())).await.is_err() {
                    break;
                }
            }
        });
        let p2 = Arc::clone(&pending);
        tokio::spawn(async move {
            while let Some(Ok(m)) = read.next().await {
                let Ok(t) = m.into_text() else { continue };
                let Ok(v) = serde_json::from_str::<Value>(&t) else { continue };
                if let Some(id) = v["id"].as_u64() {
                    if let Some(s) = p2.lock().unwrap().remove(&id) {
                        let _ = s.send(v);
                    }
                }
            }
        });
        Ok(Conn { tx, pending, next: AtomicU64::new(1) })
    }

    async fn call(&self, method: &str, params: Value, session: Option<&str>) -> Result<Value, String> {
        let id = self.next.fetch_add(1, Ordering::SeqCst);
        let (s, r) = oneshot::channel();
        self.pending.lock().unwrap().insert(id, s);
        let mut msg = json!({ "id": id, "method": method, "params": params });
        if let Some(sid) = session {
            msg["sessionId"] = json!(sid);
        }
        self.tx.send(msg.to_string()).map_err(|_| "the browser closed")?;
        let v = tokio::time::timeout(Duration::from_secs(45), r).await.map_err(|_| format!("the browser did not answer {method}"))?.map_err(|_| "the browser closed")?;
        if let Some(e) = v.get("error") {
            return Err(format!("{method}: {}", e["message"].as_str().unwrap_or("failed")));
        }
        Ok(v["result"].clone())
    }
}

/* ---------- sessions: kept by Zetlyn, sealed ---------- */

fn jar_path() -> PathBuf {
    dir().join("sessions.sealed")
}

fn load_jar() -> Vec<Value> {
    std::fs::read(jar_path()).ok().and_then(|b| crate::sealed::open(&b).ok()).and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

/// Keeps the cookies of your sites in place of the ones kept for the same names.
async fn save_jar(conn: &Conn, keep: &Keep) {
    let r = match conn.call("Storage.getCookies", json!({}), None).await {
        Ok(r) => r,
        Err(e) => {
            eprintln!("browser: the sessions could not be read: {e}");
            return;
        }
    };
    let fresh: Vec<Value> = r["cookies"].as_array().cloned().unwrap_or_default().into_iter().filter(|c| keep(c["domain"].as_str().unwrap_or(""))).collect();
    if fresh.is_empty() {
        return;
    }
    let mut jar: Vec<Value> = load_jar().into_iter().filter(|c| keep(c["domain"].as_str().unwrap_or(""))).collect();
    jar.retain(|c| !fresh.iter().any(|f| f["name"] == c["name"] && f["domain"] == c["domain"] && f["path"] == c["path"]));
    jar.extend(fresh);
    if let Ok(sealed) = crate::sealed::seal(&serde_json::to_vec(&jar).unwrap_or_default()) {
        let _ = std::fs::create_dir_all(dir());
        let _ = std::fs::write(jar_path(), sealed);
    }
}

/// The kept cookies of your sites, in the form the browser takes them back.
fn jar_params(keep: &Keep) -> Vec<Value> {
    load_jar()
        .into_iter()
        .filter(|c| keep(c["domain"].as_str().unwrap_or("")))
        .map(|c| {
            let mut p = json!({ "name": c["name"], "value": c["value"], "domain": c["domain"], "path": c["path"], "secure": c["secure"], "httpOnly": c["httpOnly"] });
            if let Some(ss) = c["sameSite"].as_str() {
                p["sameSite"] = json!(ss);
            }
            if c["session"] != json!(true) {
                if let Some(e) = c["expires"].as_f64().filter(|e| *e > 0.0) {
                    p["expires"] = json!(e);
                }
            }
            p
        })
        .collect()
}

/// Forgets the kept sessions of the sites `keep` allows (a site removed from your list).
pub fn forget_sessions(keep: &Keep) {
    let jar: Vec<Value> = load_jar().into_iter().filter(|c| !keep(c["domain"].as_str().unwrap_or(""))).collect();
    if let Ok(sealed) = crate::sealed::seal(&serde_json::to_vec(&jar).unwrap_or_default()) {
        let _ = std::fs::write(jar_path(), sealed);
    }
}

/* ---------- your login window ---------- */

/// A visible window of Zetlyn's profile at `url`, for you to log in; it stays until you close it
/// (at most half an hour), tasks wait meanwhile, and the session you log into is kept.
pub async fn login_window(url: &str, keep: Keep) -> Result<(), String> {
    let guard = BUSY.try_lock().map_err(|_| "Zetlyn's browser window is in use; try again in a moment".to_string())?;
    let mut child = launch(url, true)?;
    let conn = Conn::to(&mut child).await.ok();
    // Hidden in tests: nobody closes it, so it closes after a few seconds.
    let limit = if headless(true) { 8 } else { 1800 };
    tokio::spawn(async move {
        let _g = guard;
        for n in 0..limit {
            if matches!(child.try_wait(), Ok(Some(_))) {
                return;
            }
            if let Some(c) = conn.as_ref().filter(|_| n % 4 == 3) {
                save_jar(c, &keep).await;
            }
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
        if let Some(c) = conn.as_ref() {
            save_jar(c, &keep).await;
            let _ = tokio::time::timeout(Duration::from_secs(5), c.call("Browser.close", json!({}), None)).await;
        }
        for _ in 0..50 {
            if matches!(child.try_wait(), Ok(Some(_))) {
                return;
            }
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
        let _ = child.kill();
    });
    Ok(())
}

/* ---------- a hidden window for a run ---------- */

/// A connection to a page of a hidden window of Zetlyn's profile.
pub struct Page {
    child: std::process::Child,
    conn: Conn,
    session: String,
    keep: Keep,
    _guard: tokio::sync::MutexGuard<'static, ()>,
}

impl Page {
    /// Opens a hidden window (waiting while you log in), with the sessions kept for your sites.
    pub async fn open(keep: Keep) -> Result<Page, String> {
        Page::start(keep, false).await
    }

    /// Opens a window you see (a form to fill, which you then send yourself; hidden in tests).
    pub async fn open_visible(keep: Keep) -> Result<Page, String> {
        Page::start(keep, true).await
    }

    async fn start(keep: Keep, visible: bool) -> Result<Page, String> {
        let guard = tokio::time::timeout(Duration::from_secs(600), BUSY.lock()).await.map_err(|_| "Zetlyn's browser window stayed in use")?;
        let mut child = launch("about:blank", visible)?;
        let conn = match Conn::to(&mut child).await {
            Ok(c) => c,
            Err(e) => {
                let _ = child.kill();
                return Err(e);
            }
        };
        let mut page = Page { child, conn, session: String::new(), keep, _guard: guard };
        let cookies = jar_params(&page.keep);
        if !cookies.is_empty() {
            if let Err(e) = page.call("Storage.setCookies", json!({ "cookies": cookies })).await {
                eprintln!("browser: the kept sessions could not be given back: {e}");
            }
        }
        let t = page.call("Target.createTarget", json!({ "url": "about:blank" })).await?;
        let target = t["targetId"].as_str().ok_or("no page")?.to_string();
        let a = page.call("Target.attachToTarget", json!({ "targetId": target, "flatten": true })).await?;
        page.session = a["sessionId"].as_str().ok_or("cannot attach to the page")?.to_string();
        std::fs::create_dir_all(downloads()).map_err(|e| e.to_string())?;
        Ok(page)
    }

    /// A command to the browser itself.
    pub async fn call(&self, method: &str, params: Value) -> Result<Value, String> {
        self.conn.call(method, params, None).await
    }

    /// A command to the page.
    pub async fn page(&self, method: &str, params: Value) -> Result<Value, String> {
        self.conn.call(method, params, Some(&self.session)).await
    }

    /// Runs JavaScript in the page and returns its value.
    pub async fn eval(&self, js: &str) -> Result<Value, String> {
        let r = self.page("Runtime.evaluate", json!({ "expression": js, "returnByValue": true, "awaitPromise": true })).await?;
        if let Some(e) = r.get("exceptionDetails") {
            return Err(format!("the page refused: {}", e["exception"]["description"].as_str().or(e["text"].as_str()).unwrap_or("error")));
        }
        Ok(r["result"]["value"].clone())
    }

    /// Goes to an address and waits until the page has loaded (at most 20 seconds).
    pub async fn goto(&self, url: &str) -> Result<(), String> {
        self.page("Page.navigate", json!({ "url": url })).await?;
        self.settle().await
    }

    /// Waits until the page has loaded and stopped changing for a moment.
    pub async fn settle(&self) -> Result<(), String> {
        tokio::time::sleep(Duration::from_millis(400)).await;
        for _ in 0..40 {
            if self.eval("document.readyState").await.ok().as_ref().and_then(|v| v.as_str()) == Some("complete") {
                tokio::time::sleep(Duration::from_millis(300)).await;
                return Ok(());
            }
            tokio::time::sleep(Duration::from_millis(500)).await;
        }
        Ok(())
    }

    /// Lets the browser save downloads into `to`.
    pub async fn downloads_to(&self, to: &Path) -> Result<(), String> {
        std::fs::create_dir_all(to).map_err(|e| e.to_string())?;
        self.call("Browser.setDownloadBehavior", json!({ "behavior": "allow", "downloadPath": to.to_string_lossy(), "eventsEnabled": true })).await.map(|_| ())
    }

    /// Leaves the window to you: it stays until you close it (at most half an hour; a few seconds
    /// when hidden in tests), and the session is kept meanwhile.
    pub fn hand_to_you(self) {
        tokio::spawn(async move {
            let limit = if headless(true) { 8 } else { 1800 };
            let mut page = self;
            for n in 0..limit {
                if matches!(page.child.try_wait(), Ok(Some(_))) {
                    return;
                }
                if n % 5 == 4 {
                    save_jar(&page.conn, &page.keep).await;
                }
                tokio::time::sleep(Duration::from_secs(1)).await;
            }
            page.close().await;
        });
    }

    pub async fn close(mut self) {
        // The sessions as the sites left them (they renew them), kept for the next run.
        save_jar(&self.conn, &self.keep).await;
        let _ = tokio::time::timeout(Duration::from_secs(5), self.call("Browser.close", json!({}))).await;
        for _ in 0..30 {
            if matches!(self.child.try_wait(), Ok(Some(_))) {
                return;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        let _ = self.child.kill();
    }
}

impl Drop for Page {
    fn drop(&mut self) {
        if matches!(self.child.try_wait(), Ok(None)) {
            let _ = self.child.kill();
        }
    }
}
