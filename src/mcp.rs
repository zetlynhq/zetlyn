//! The MCP adapter: existing MCP servers as building blocks.
//!
//! - An MCP server is added like a connection: its start command (e.g. `uvx mcp-server-fetch`).
//!   Zetlyn starts it once, lists its tools and shows them to you; after your approval the block
//!   "MCP tool" may call them. A changed command is a new approval.
//! - The block "MCP tool" calls one tool per item. Its settings name the server, the tool and the
//!   arguments; an argument can take a value from the item (`"{{data.url}}"`). The tool's text
//!   answer goes on in `data.mcp_text`, or under the name in the setting `as` (`holdings`).
//! - The client speaks MCP over stdio (JSON-RPC, one message per line) and starts the server for
//!   each call, so nothing keeps running in between.
//! - **A server on the internet** (2026-12-29, founder: Scalable's MCP): its address
//!   (`https://…/mcp`) in place of the command. Zetlyn speaks MCP's HTTP transport to it (a POST per
//!   message, answers as JSON or as an event stream, its session id), one session per call.
//! - **Signing in to it** follows MCP's authorization: the server's 401 names its sign-in service
//!   (protected resource metadata, RFC 9728), whose metadata (RFC 8414) gives the addresses; Zetlyn
//!   registers itself there (RFC 7591), and you sign in in your browser at the service, with PKCE
//!   (S256), a one-time `state` and the server named as `resource`; the browser comes back to
//!   `http://127.0.0.1:<port>/` as for Google. The lasting token is sealed with the connections'
//!   secrets (`mcp:<name>`), the short one kept in memory and renewed when needed; never shown,
//!   logged or sent anywhere but to that service. When it can no longer be renewed, the block says
//!   to sign in again (Settings → Tools). Removing the server withdraws it where the service allows.

use std::{
    collections::BTreeMap,
    process::Stdio,
    sync::{Arc, Mutex},
    time::Duration,
};

use kernable::{Domain, NewEvent, Outcome, Query, Rejected, Submit};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

use crate::{
    domain::{TOOLS, Zetlyn},
    flows::{BlockCompleted, BlockRequested, outcome},
};

const PROTOCOL: &str = "2025-06-18";

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Tool {
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default, rename = "inputSchema")]
    pub input_schema: Value,
    /// What the server says about it (MCP's tool annotations: `readOnlyHint`, `destructiveHint`, …).
    #[serde(default, skip_serializing_if = "Value::is_null")]
    pub annotations: Value,
}

impl Tool {
    /// Whether it changes something at its server: as the server marks it (readOnlyHint,
    /// destructiveHint), else by its name (get_, list_, search_ … read). Unknown counts as changing.
    /// Mandates call only tools that read (founder, 2026-12-29: approving is yes or no).
    pub fn changes(&self) -> bool {
        if self.annotations["readOnlyHint"] == json!(true) {
            return false;
        }
        if self.annotations["readOnlyHint"] == json!(false) || self.annotations["destructiveHint"] == json!(true) {
            return true;
        }
        let n = self.name.to_lowercase();
        let first = n.split(['_', '-']).next().unwrap_or("");
        !matches!(first, "get" | "list" | "search" | "find" | "read" | "fetch" | "lookup" | "query" | "describe" | "explain" | "check" | "ping" | "show" | "view")
    }
}

/// A running MCP session over the server's stdin and stdout.
struct Session {
    child: tokio::process::Child,
    stdin: tokio::process::ChildStdin,
    lines: tokio::io::Lines<BufReader<tokio::process::ChildStdout>>,
    next: u64,
}

impl Session {
    async fn start(command: &[String]) -> Result<Session, String> {
        let (bin, args) = command.split_first().ok_or("no command")?;
        let mut child = tokio::process::Command::new(bin)
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .spawn()
            .map_err(|e| format!("{bin} could not start: {e}"))?;
        let stdin = child.stdin.take().ok_or("no stdin")?;
        let stdout = child.stdout.take().ok_or("no stdout")?;
        let mut s = Session { child, stdin, lines: BufReader::new(stdout).lines(), next: 1 };
        s.request("initialize", json!({ "protocolVersion": PROTOCOL, "capabilities": {}, "clientInfo": { "name": "zetlyn", "version": crate::VERSION } }))
            .await?;
        s.notify("notifications/initialized").await?;
        Ok(s)
    }

    async fn send(&mut self, msg: Value) -> Result<(), String> {
        let mut line = serde_json::to_vec(&msg).map_err(|e| e.to_string())?;
        line.push(b'\n');
        self.stdin.write_all(&line).await.map_err(|e| format!("the server closed its input: {e}"))
    }

    async fn notify(&mut self, method: &str) -> Result<(), String> {
        self.send(json!({ "jsonrpc": "2.0", "method": method })).await
    }

    async fn request(&mut self, method: &str, params: Value) -> Result<Value, String> {
        let id = self.next;
        self.next += 1;
        self.send(json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params })).await?;
        loop {
            let line = tokio::time::timeout(Duration::from_secs(120), self.lines.next_line())
                .await
                .map_err(|_| format!("the server did not answer {method} within 120 s"))?
                .map_err(|e| e.to_string())?
                .ok_or("the server stopped")?;
            let Ok(v) = serde_json::from_str::<Value>(&line) else { continue };
            if v["id"] != json!(id) {
                continue; // a notification or a request of the server: not answered
            }
            if let Some(e) = v.get("error") {
                return Err(format!("{method}: {}", e["message"].as_str().unwrap_or("error")));
            }
            return Ok(v["result"].clone());
        }
    }

    async fn close(mut self) {
        let _ = self.child.kill().await;
    }
}

/// A server's address, when it is one on the internet rather than a command (plain http only on
/// this computer, for the tests' stand-ins).
pub fn remote(command: &[String]) -> Option<&str> {
    match command {
        [u] if u.starts_with("https://") || u.starts_with("http://127.0.0.1:") || u.starts_with("http://localhost:") => Some(u.as_str()),
        _ => None,
    }
}

/// A session with a server: started on this computer, or over the internet.
enum Link {
    Local(Session),
    Remote(Remote),
}

impl Link {
    async fn open(name: &str, command: &[String]) -> Result<Link, String> {
        match remote(command) {
            Some(url) => Ok(Link::Remote(Remote::open(name, url).await?)),
            None => Ok(Link::Local(Session::start(command).await?)),
        }
    }

    async fn request(&mut self, method: &str, params: Value) -> Result<Value, String> {
        match self {
            Link::Local(s) => s.request(method, params).await,
            Link::Remote(r) => r.request(method, params).await,
        }
    }

    async fn close(self) {
        match self {
            Link::Local(s) => s.close().await,
            Link::Remote(r) => r.close().await,
        }
    }
}

pub async fn list_tools(name: &str, command: &[String]) -> Result<Vec<Tool>, String> {
    let mut s = Link::open(name, command).await?;
    let mut tools: Vec<Tool> = vec![];
    let mut cursor: Option<String> = None;
    let r = loop {
        let params = match &cursor {
            Some(c) => json!({ "cursor": c }),
            None => json!({}),
        };
        match s.request("tools/list", params).await {
            Err(e) => break Err(e),
            Ok(page) => {
                match serde_json::from_value::<Vec<Tool>>(page["tools"].clone()) {
                    Ok(t) => tools.extend(t),
                    Err(e) => break Err(format!("tools/list: {e}")),
                }
                cursor = page["nextCursor"].as_str().filter(|c| !c.is_empty()).map(String::from);
                if cursor.is_none() || tools.len() > 1000 {
                    break Ok(());
                }
            }
        }
    };
    s.close().await;
    r.map(|_| tools)
}

pub async fn call_tool(name: &str, command: &[String], tool: &str, arguments: Value) -> Result<(String, bool), String> {
    let mut s = Link::open(name, command).await?;
    let r = s.request("tools/call", json!({ "name": tool, "arguments": arguments })).await;
    s.close().await;
    let r = r?;
    let text: Vec<String> = r["content"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|c| c["text"].as_str().map(String::from))
        .collect();
    Ok((text.join("\n"), r["isError"].as_bool().unwrap_or(false)))
}

// ---------- Servers on the internet: MCP's HTTP transport ----------

/// What a block or the settings page says when the server wants you to sign in (again).
pub const SIGN_IN: &str = "sign in to this MCP server (Settings → Tools)";

fn http() -> Result<reqwest::Client, String> {
    reqwest::Client::builder().connect_timeout(Duration::from_secs(10)).build().map_err(|e| e.to_string())
}

/// A session with a server on the internet: its session id once it gave one.
struct Remote {
    url: String,
    http: reqwest::Client,
    token: Option<String>,
    session: Option<String>,
    next: u64,
}

/// One answer of the server: 401 (sign in) apart from other failures, with what it said in
/// `WWW-Authenticate`.
enum Sent {
    Ok(reqwest::Response),
    SignIn(Option<String>),
}

impl Remote {
    async fn open(name: &str, url: &str) -> Result<Remote, String> {
        let mut r = Remote { url: url.into(), http: http()?, token: access(name, false).await?, session: None, next: 1 };
        match r.initialize().await {
            Err(e) if e == SIGN_IN && r.token.is_some() => {
                // The service ended the short token early: renewed once, then asked again.
                r.token = access(name, true).await?;
                r.session = None;
                r.initialize().await?;
            }
            other => other?,
        }
        Ok(r)
    }

    async fn initialize(&mut self) -> Result<(), String> {
        self.request("initialize", json!({ "protocolVersion": PROTOCOL, "capabilities": {}, "clientInfo": { "name": "zetlyn", "version": crate::VERSION } })).await?;
        self.notify("notifications/initialized").await
    }

    async fn send(&mut self, msg: &Value) -> Result<Sent, String> {
        let mut rq = self
            .http
            .post(&self.url)
            .header("Content-Type", "application/json")
            .header("Accept", "application/json, text/event-stream")
            .header("MCP-Protocol-Version", PROTOCOL)
            .body(serde_json::to_vec(msg).map_err(|e| e.to_string())?);
        if let Some(t) = &self.token {
            rq = rq.bearer_auth(t);
        }
        if let Some(s) = &self.session {
            rq = rq.header("Mcp-Session-Id", s);
        }
        let r = tokio::time::timeout(Duration::from_secs(60), rq.send())
            .await
            .map_err(|_| "the server did not answer within 60 s".to_string())?
            .map_err(|e| format!("the server could not be reached: {e}"))?;
        if r.status() == reqwest::StatusCode::UNAUTHORIZED {
            return Ok(Sent::SignIn(r.headers().get("www-authenticate").and_then(|v| v.to_str().ok()).map(String::from)));
        }
        if !r.status().is_success() {
            let status = r.status();
            let body: String = r.text().await.unwrap_or_default().chars().take(200).collect();
            return Err(format!("the server answered {status}{}", if body.trim().is_empty() { String::new() } else { format!(": {}", body.trim()) }));
        }
        if let Some(s) = r.headers().get("mcp-session-id").and_then(|v| v.to_str().ok()) {
            self.session = Some(s.to_string());
        }
        Ok(Sent::Ok(r))
    }

    async fn notify(&mut self, method: &str) -> Result<(), String> {
        match self.send(&json!({ "jsonrpc": "2.0", "method": method })).await? {
            Sent::Ok(_) => Ok(()),
            Sent::SignIn(_) => Err(SIGN_IN.into()),
        }
    }

    async fn request(&mut self, method: &str, params: Value) -> Result<Value, String> {
        let id = self.next;
        self.next += 1;
        let r = match self.send(&json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params })).await? {
            Sent::Ok(r) => r,
            Sent::SignIn(_) => return Err(SIGN_IN.into()),
        };
        let stream = r.headers().get("content-type").and_then(|v| v.to_str().ok()).is_some_and(|c| c.starts_with("text/event-stream"));
        let v = tokio::time::timeout(Duration::from_secs(120), answer(r, stream, id))
            .await
            .map_err(|_| format!("the server did not answer {method} within 120 s"))??;
        if let Some(e) = v.get("error") {
            return Err(format!("{method}: {}", e["message"].as_str().unwrap_or("error")));
        }
        Ok(v["result"].clone())
    }

    /// Ends the session at the server (it may not keep sessions: then nothing happens).
    async fn close(self) {
        if let Some(s) = &self.session {
            let mut rq = self.http.delete(&self.url).header("Mcp-Session-Id", s).header("MCP-Protocol-Version", PROTOCOL);
            if let Some(t) = &self.token {
                rq = rq.bearer_auth(t);
            }
            let _ = tokio::time::timeout(Duration::from_secs(5), rq.send()).await;
        }
    }
}

/// The answer with this id: the body as JSON (one message or a batch), or the first event of the
/// stream that carries it (read as it comes: a server may keep the stream open).
async fn answer(mut r: reqwest::Response, stream: bool, id: u64) -> Result<Value, String> {
    let mine = |v: &Value| v["id"] == json!(id) && (v.get("result").is_some() || v.get("error").is_some());
    if !stream {
        let v: Value = serde_json::from_str(&r.text().await.map_err(|e| e.to_string())?).map_err(|_| "the server's answer is not JSON".to_string())?;
        let found = match v {
            Value::Array(a) => a.into_iter().find(|m| mine(m)),
            m if mine(&m) => Some(m),
            _ => None,
        };
        return found.ok_or_else(|| "the server's answer is not the one asked for".into());
    }
    // The raw bytes, decoded one whole event at a time: a character split between two chunks
    // (an ü of a German name) stays whole (review 2027-01-01).
    let mut buf: Vec<u8> = vec![];
    while let Some(chunk) = r.chunk().await.map_err(|e| e.to_string())? {
        buf.extend_from_slice(&chunk);
        while let Some((end, len)) = event_end(&buf) {
            let event = String::from_utf8_lossy(&buf[..end]).replace("\r\n", "\n");
            buf.drain(..end + len);
            if let Some(v) = sse_data(&event).and_then(|d| serde_json::from_str::<Value>(&d).ok()).filter(|v| mine(v)) {
                return Ok(v);
            }
        }
    }
    let rest = String::from_utf8_lossy(&buf).replace("\r\n", "\n");
    sse_data(&rest).and_then(|d| serde_json::from_str::<Value>(&d).ok()).filter(|v| mine(v)).ok_or_else(|| "the server ended its answer without the one asked for".into())
}

/// Where the first event of a stream ends: the blank line after it (LF or CRLF), and its length.
fn event_end(b: &[u8]) -> Option<(usize, usize)> {
    let lf = b.windows(2).position(|w| w == b"\n\n").map(|p| (p, 2));
    let crlf = b.windows(4).position(|w| w == b"\r\n\r\n").map(|p| (p, 4));
    match (lf, crlf) {
        (Some(a), Some(c)) => Some(if a.0 <= c.0 { a } else { c }),
        (a, c) => a.or(c),
    }
}

/// The data of one server-sent event (its `data:` lines joined), if it has any.
fn sse_data(event: &str) -> Option<String> {
    let lines: Vec<&str> = event.lines().filter_map(|l| l.strip_prefix("data:")).map(|d| d.strip_prefix(' ').unwrap_or(d)).collect();
    (!lines.is_empty()).then(|| lines.join("\n"))
}

// ---------- Signing in to a server on the internet ----------

/// Kept sealed per server (`mcp:<name>`): how to renew its access, never the access itself.
#[derive(Clone, Serialize, Deserialize)]
struct Kept {
    url: String,
    client_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    client_secret: Option<String>,
    /// The service wants the client's secret as HTTP Basic (else in the form).
    #[serde(default)]
    basic: bool,
    token_endpoint: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    revocation_endpoint: Option<String>,
    resource: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    refresh: Option<String>,
}

fn secret_id(name: &str) -> String {
    format!("mcp:{name}")
}

fn kept(name: &str) -> Option<Kept> {
    crate::secrets::get(&secret_id(name)).and_then(|s| serde_json::from_str(&s).ok())
}

fn keep(name: &str, k: &Kept) -> Result<(), String> {
    crate::secrets::set(&secret_id(name), &serde_json::to_string(k).map_err(|e| e.to_string())?)
}

/// Short-lived access per server, in memory only: (token, until).
fn accesses() -> &'static Mutex<std::collections::HashMap<String, (String, i64)>> {
    static M: std::sync::OnceLock<Mutex<std::collections::HashMap<String, (String, i64)>>> = std::sync::OnceLock::new();
    M.get_or_init(Default::default)
}

/// Whether Zetlyn is signed in to this server (it keeps a way to renew, or a valid access).
pub fn signed_in(name: &str) -> bool {
    kept(name).is_some()
}

/// The access for a server: `None` when it needs no sign-in (nothing kept for it); renewed with the
/// lasting token when it ran out, or when `renew` says the service ended it early.
async fn access(name: &str, renew: bool) -> Result<Option<String>, String> {
    if kept(name).is_none() {
        return Ok(None);
    }
    let had = accesses().lock().unwrap().get(name).cloned();
    if !renew {
        if let Some((t, until)) = had.clone() {
            if until > now() + 60 {
                return Ok(Some(t));
            }
        }
    }
    // One renewal per server at a time: services that hand out a new lasting token with each
    // renewal spend the old one, so a second renewal at once would sign Zetlyn out (review
    // 2027-01-01). Who waited uses the access the first one got.
    let lock = renewals().lock().unwrap().entry(name.to_string()).or_default().clone();
    let _held = lock.lock().await;
    if let Some((t, until)) = accesses().lock().unwrap().get(name).cloned() {
        let fresh = had.as_ref().is_none_or(|(old, _)| *old != t);
        if until > now() + 60 && (!renew || fresh) {
            return Ok(Some(t));
        }
    }
    let Some(mut k) = kept(name) else { return Ok(None) };
    let Some(refresh) = k.refresh.clone() else { return Err(SIGN_IN.into()) };
    let mut form = vec![("grant_type", "refresh_token"), ("refresh_token", refresh.as_str()), ("resource", k.resource.as_str())];
    let t = token_request(&k, &mut form).await.map_err(|e| if e.contains("invalid_grant") { SIGN_IN.to_string() } else { e })?;
    if let Some(r) = t.refresh_token.clone() {
        // The service hands out a new lasting token with each renewal: the old one is spent.
        k.refresh = Some(r);
        keep(name, &k)?;
    }
    accesses().lock().unwrap().insert(name.into(), (t.access_token.clone(), now() + t.expires_in.unwrap_or(3600)));
    Ok(Some(t.access_token))
}

fn renewals() -> &'static std::sync::Mutex<std::collections::HashMap<String, std::sync::Arc<tokio::sync::Mutex<()>>>> {
    static R: std::sync::OnceLock<std::sync::Mutex<std::collections::HashMap<String, std::sync::Arc<tokio::sync::Mutex<()>>>>> = std::sync::OnceLock::new();
    R.get_or_init(Default::default)
}

#[derive(Deserialize)]
struct Tokens {
    access_token: String,
    #[serde(default)]
    expires_in: Option<i64>,
    #[serde(default)]
    refresh_token: Option<String>,
}

async fn token_request<'a>(k: &'a Kept, form: &mut Vec<(&'a str, &'a str)>) -> Result<Tokens, String> {
    form.push(("client_id", k.client_id.as_str()));
    let mut rq = http()?.post(&k.token_endpoint).header("Content-Type", "application/x-www-form-urlencoded").header("Accept", "application/json");
    match (&k.client_secret, k.basic) {
        (Some(s), true) => rq = rq.basic_auth(&k.client_id, Some(s)),
        (Some(s), false) => form.push(("client_secret", s.as_str())),
        _ => {}
    }
    let r = tokio::time::timeout(Duration::from_secs(30), rq.body(crate::oauth::form_body(form)).send())
        .await
        .map_err(|_| "the sign-in service did not answer in time".to_string())?
        .map_err(|e| format!("the sign-in service could not be reached: {e}"))?;
    let status = r.status();
    let body = r.text().await.unwrap_or_default();
    if !status.is_success() {
        let e: Value = serde_json::from_str(&body).unwrap_or_default();
        return Err(match e["error"].as_str() {
            Some(code) => format!("the sign-in service refused: {code}"),
            None => format!("the sign-in service answered {status}"),
        });
    }
    serde_json::from_str(&body).map_err(|_| "the sign-in service's answer could not be read".into())
}

/// Where a server's sign-in happens, as its metadata says.
#[derive(Clone, Debug, Default, PartialEq)]
struct Service {
    resource: String,
    scope: Option<String>,
    authorization_endpoint: String,
    token_endpoint: String,
    registration_endpoint: Option<String>,
    revocation_endpoint: Option<String>,
}

async fn get_json(c: &reqwest::Client, url: &str) -> Option<Value> {
    let r = tokio::time::timeout(Duration::from_secs(15), c.get(url).header("Accept", "application/json").header("MCP-Protocol-Version", PROTOCOL).send()).await.ok()?.ok()?;
    if !r.status().is_success() {
        return None;
    }
    r.json().await.ok()
}

/// `resource_metadata="…"` in a `WWW-Authenticate` header.
fn metadata_hint(www: &str) -> Option<String> {
    let at = www.find("resource_metadata=")? + "resource_metadata=".len();
    let rest = &www[at..];
    let v = if let Some(r) = rest.strip_prefix('"') { r.split('"').next()? } else { rest.split([',', ' ']).next()? };
    (!v.is_empty()).then(|| v.to_string())
}

/// A well-known address for `url` (RFC 8414 / 9728: the well-known part goes between the host
/// and the path).
fn well_known(url: &reqwest::Url, suffix: &str) -> String {
    let path = url.path().trim_end_matches('/');
    format!("{}/.well-known/{suffix}{path}", url.origin().ascii_serialization())
}

fn same_origin(a: &str, b: &str) -> bool {
    match (reqwest::Url::parse(a), reqwest::Url::parse(b)) {
        (Ok(a), Ok(b)) => a.origin() == b.origin(),
        _ => false,
    }
}

/// Finds a server's sign-in service from its 401.
async fn discover(c: &reqwest::Client, url: &str, www: Option<&str>) -> Result<Service, String> {
    let u = reqwest::Url::parse(url).map_err(|e| e.to_string())?;
    let origin = u.origin().ascii_serialization();
    let mut tries: Vec<String> = www.and_then(metadata_hint).filter(|h| h.starts_with("https://") || same_origin(h, url)).into_iter().collect();
    tries.push(well_known(&u, "oauth-protected-resource"));
    tries.push(format!("{origin}/.well-known/oauth-protected-resource"));
    let mut prm = None;
    for t in &tries {
        if let Some(v) = get_json(c, t).await {
            prm = Some(v);
            break;
        }
    }
    let (issuer, resource, scope) = match &prm {
        Some(p) => {
            let resource = p["resource"].as_str().unwrap_or(url).to_string();
            if !same_origin(&resource, url) {
                return Err("the server's sign-in details name another address: Zetlyn does not sign in there".into());
            }
            let issuer = p["authorization_servers"][0].as_str().ok_or("the server names no sign-in service")?.to_string();
            let scope = p["scopes_supported"].as_array().map(|a| a.iter().filter_map(|x| x.as_str()).collect::<Vec<_>>().join(" ")).filter(|s| !s.is_empty());
            (issuer, resource, scope)
        }
        // Servers of the 2025-03-26 version: the service lives at the server's own origin.
        None => (origin.clone(), url.to_string(), None),
    };
    let iu = reqwest::Url::parse(&issuer).map_err(|_| "the sign-in service's address is not valid".to_string())?;
    if iu.scheme() != "https" && !matches!(iu.host_str(), Some("127.0.0.1" | "localhost")) {
        return Err("the sign-in service is not reached over https: Zetlyn does not sign in there".into());
    }
    let mut meta = None;
    for t in [well_known(&iu, "oauth-authorization-server"), well_known(&iu, "openid-configuration"), format!("{}/.well-known/openid-configuration", issuer.trim_end_matches('/'))] {
        if let Some(v) = get_json(c, &t).await {
            meta = Some(v);
            break;
        }
    }
    let m = meta.ok_or("the server's sign-in service could not be found")?;
    let s = |k: &str| m[k].as_str().filter(|x| !x.is_empty()).map(String::from);
    if m["code_challenge_methods_supported"].as_array().is_some_and(|a| !a.iter().any(|x| x == "S256")) {
        return Err("the sign-in service does not support PKCE (S256): Zetlyn does not sign in there".into());
    }
    // The server names no scopes: those of its sign-in service (Scalable: openid, profile,
    // offline_access; without offline_access no lasting token comes back).
    let scope = scope.or_else(|| m["scopes_supported"].as_array().map(|a| a.iter().filter_map(|x| x.as_str()).collect::<Vec<_>>().join(" ")).filter(|s| !s.is_empty()));
    Ok(Service {
        resource,
        scope,
        authorization_endpoint: s("authorization_endpoint").ok_or("the sign-in service names no sign-in page")?,
        token_endpoint: s("token_endpoint").ok_or("the sign-in service names no token address")?,
        registration_endpoint: s("registration_endpoint"),
        revocation_endpoint: s("revocation_endpoint"),
    })
}

/// Registers Zetlyn at the service (RFC 7591): its client id, and a secret if it gives one.
async fn register_client(c: &reqwest::Client, s: &Service) -> Result<(String, Option<String>, bool), String> {
    let at = s.registration_endpoint.as_deref().ok_or("the sign-in service does not let apps register themselves: Zetlyn cannot sign in there yet")?;
    let mut body = json!({
        "client_name": "Zetlyn",
        "redirect_uris": [crate::oauth::redirect_uri()],
        "grant_types": ["authorization_code", "refresh_token"],
        "response_types": ["code"],
        "token_endpoint_auth_method": "none",
    });
    // Only a scope there is: Scalable refused `"scope": null` as invalid metadata (2026-12-29).
    if let Some(sc) = &s.scope {
        body["scope"] = json!(sc);
    }
    let r = tokio::time::timeout(Duration::from_secs(30), c.post(at).json(&body).send())
        .await
        .map_err(|_| "the sign-in service did not answer in time".to_string())?
        .map_err(|e| format!("the sign-in service could not be reached: {e}"))?;
    let status = r.status();
    let v: Value = r.json().await.unwrap_or_default();
    if !status.is_success() {
        return Err(format!("the sign-in service did not register Zetlyn ({}{})", status, v["error"].as_str().map(|e| format!(": {e}")).unwrap_or_default()));
    }
    let id = v["client_id"].as_str().ok_or("the sign-in service gave no client id")?.to_string();
    let secret = v["client_secret"].as_str().filter(|x| !x.is_empty()).map(String::from);
    let basic = v["token_endpoint_auth_method"].as_str() == Some("client_secret_basic");
    Ok((id, secret, basic))
}

/// What a sign-in is at, for the page that waits for it.
#[derive(Clone, Debug, Serialize)]
#[serde(tag = "state", rename_all = "lowercase")]
pub enum SignInStatus {
    Waiting,
    Done,
    Failed { note: String },
}

struct SignIn {
    name: String,
    state: String,
    verifier: String,
    redirect: String,
    kept: Kept,
    started: i64,
    used: bool,
    status: SignInStatus,
}

fn sign_ins() -> &'static Mutex<std::collections::HashMap<String, SignIn>> {
    static M: std::sync::OnceLock<Mutex<std::collections::HashMap<String, SignIn>>> = std::sync::OnceLock::new();
    M.get_or_init(Default::default)
}

fn prune(m: &mut std::collections::HashMap<String, SignIn>) {
    let t = now();
    m.retain(|_, s| t - s.started < 30 * 60);
}

/// What starting a sign-in gives: nothing to do (the server needs none), or the page to open.
#[derive(Serialize)]
pub struct Start {
    pub needed: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
}

/// Starts signing in to a server on the internet: asks it, finds its service, registers Zetlyn and
/// gives the page for your browser. A server that answers without a sign-in needs none.
pub async fn start_sign_in(name: &str, url: &str) -> Result<Start, String> {
    if !name_ok(name) {
        return Err("name: lowercase letters, digits and -".into());
    }
    if remote(&[url.to_string()]).is_none() {
        return Err("give the server's address, starting with https://".into());
    }
    let c = http()?;
    let mut probe = Remote { url: url.into(), http: c.clone(), token: None, session: None, next: 1 };
    let www = match probe.send(&json!({ "jsonrpc": "2.0", "id": 0, "method": "initialize", "params": { "protocolVersion": PROTOCOL, "capabilities": {}, "clientInfo": { "name": "zetlyn", "version": crate::VERSION } } })).await? {
        Sent::Ok(_) => {
            probe.close().await;
            return Ok(Start { needed: false, id: None, url: None });
        }
        Sent::SignIn(w) => w,
    };
    let service = discover(&c, url, www.as_deref()).await?;
    let (client_id, client_secret, basic) = register_client(&c, &service).await?;
    let (id, state, verifier) = (crate::oauth::random(12), crate::oauth::random(24), crate::oauth::random(32));
    let redirect = crate::oauth::redirect_uri();
    let mut auth = reqwest::Url::parse(&service.authorization_endpoint).map_err(|_| "the sign-in page's address is not valid".to_string())?;
    {
        let mut q = auth.query_pairs_mut();
        q.append_pair("response_type", "code")
            .append_pair("client_id", &client_id)
            .append_pair("redirect_uri", &redirect)
            .append_pair("state", &state)
            .append_pair("code_challenge", &crate::oauth::challenge(&verifier))
            .append_pair("code_challenge_method", "S256")
            .append_pair("resource", &service.resource);
        if let Some(s) = &service.scope {
            q.append_pair("scope", s);
        }
    }
    let k = Kept { url: url.into(), client_id, client_secret, basic, token_endpoint: service.token_endpoint, revocation_endpoint: service.revocation_endpoint, resource: service.resource, refresh: None };
    let mut m = sign_ins().lock().unwrap();
    prune(&mut m);
    m.insert(id.clone(), SignIn { name: name.into(), state, verifier, redirect, kept: k, started: now(), used: false, status: SignInStatus::Waiting });
    Ok(Start { needed: true, id: Some(id), url: Some(auth.into()) })
}

pub fn sign_in_status(id: &str) -> Option<SignInStatus> {
    let mut m = sign_ins().lock().unwrap();
    prune(&mut m);
    m.get(id).map(|s| s.status.clone())
}

/// Whether the browser came back with a `state` of an MCP sign-in (else it is an account's, `oauth`).
pub fn owns(state: &str) -> bool {
    !state.is_empty() && sign_ins().lock().unwrap().values().any(|s| !s.used && s.state == state)
}

/// The browser is back from the service: the one-time code for tokens. Returns the tab's page.
pub async fn callback(q: &std::collections::HashMap<String, String>) -> String {
    let state = q.get("state").map(String::as_str).unwrap_or("");
    let found = {
        let mut m = sign_ins().lock().unwrap();
        m.iter_mut().find(|(_, s)| !s.used && !state.is_empty() && s.state == state).map(|(id, s)| {
            s.used = true;
            (id.clone(), s.name.clone(), s.verifier.clone(), s.redirect.clone(), s.kept.clone())
        })
    };
    let Some((id, name, verifier, redirect, mut k)) = found else {
        return crate::oauth::page_with("Not connected", "This sign-in is unknown or has expired. Start it again in Zetlyn. You can close this tab.");
    };
    let result = async {
        if let Some(e) = q.get("error") {
            return Err(if e == "access_denied" { "You did not allow it at the service.".to_string() } else { format!("The service refused: {e}.") });
        }
        let code = q.get("code").filter(|c| !c.is_empty()).ok_or("The service sent no code back.")?;
        let mut form = vec![("grant_type", "authorization_code"), ("code", code.as_str()), ("redirect_uri", redirect.as_str()), ("code_verifier", verifier.as_str()), ("resource", k.resource.as_str())];
        let t = token_request(&k, &mut form).await?;
        k.refresh = t.refresh_token.clone();
        keep(&name, &k)?;
        accesses().lock().unwrap().insert(name.clone(), (t.access_token, now() + t.expires_in.unwrap_or(3600)));
        Ok(())
    }
    .await;
    let mut m = sign_ins().lock().unwrap();
    if let Some(s) = m.get_mut(&id) {
        s.status = match &result {
            Ok(()) => SignInStatus::Done,
            Err(note) => SignInStatus::Failed { note: note.clone() },
        };
    }
    match result {
        Ok(()) => crate::oauth::page_with("Signed in", &format!("Zetlyn is signed in to the MCP server <b>{}</b>. You can close this tab and go back to Zetlyn.", crate::oauth::esc(&name))),
        Err(note) => crate::oauth::page_with("Not signed in", &format!("{} You can close this tab.", crate::oauth::esc(&note))),
    }
}

/// Forgets a server's sign-in, and withdraws it at the service where it allows that.
async fn forget(name: &str) {
    accesses().lock().unwrap().remove(name);
    if let Some(k) = kept(name) {
        if let (Some(at), Some(refresh)) = (&k.revocation_endpoint, &k.refresh) {
            if let Ok(c) = http() {
                let body = crate::oauth::form_body(&[("token", refresh), ("token_type_hint", "refresh_token"), ("client_id", &k.client_id)]);
                let _ = tokio::time::timeout(Duration::from_secs(15), c.post(at).header("Content-Type", "application/x-www-form-urlencoded").body(body).send()).await;
            }
        }
    }
    let _ = crate::secrets::remove(&secret_id(name));
}

fn name_ok(name: &str) -> bool {
    !name.is_empty() && name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

// ---------- MCP servers as approved connections ----------

#[derive(Clone, Serialize, Deserialize)]
pub struct McpServerAdded {
    pub name: String,
    pub command: Vec<String>,
    pub tools: Vec<Tool>,
    /// `false` until you approve it.
    pub approved: bool,
    pub at: i64,
    /// What its tools do, as you named it when you approved it (`effects::ALL`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effects: Option<Vec<String>>,
}

#[derive(Clone, Default, Serialize, Deserialize)]
struct Server {
    command: Vec<String>,
    approved: bool,
}

pub fn register(d: &Domain) {
    let server = d.aggregate("mcpserver", Server::default());
    server.apply("McpServerAdded", |s, e: McpServerAdded, _evt, _ctx| {
        s.command = e.command;
        s.approved = false;
    });
    server.apply("McpServerApproved", |s, _e: Value, _evt, _ctx| s.approved = true);
    server.apply("McpServerRemoved", |s, _e: Value, _evt, _ctx| {
        s.approved = false;
        s.command.clear();
    });
    server.command("AddMcpServer", |_s, e: McpServerAdded, cmd, _ctx| {
        let ok = name_ok(&e.name) && cmd.aggregate_id == e.name;
        if !ok {
            return Err(Rejected::new("name: lowercase letters, digits and -"));
        }
        if e.command.is_empty() || e.approved {
            return Err(Rejected::new("a command is needed; approval comes after"));
        }
        Ok(vec![NewEvent::new("McpServerAdded", e)])
    });
    server.command("ApproveMcpServer", |s, e: Value, _cmd, _ctx| {
        if s.command.is_empty() || e["command"] != json!(s.command) {
            return Err(Rejected::new("this is not the command that was added"));
        }
        let given: Vec<String> = serde_json::from_value(e["effects"].clone()).map_err(|_| Rejected::new("name what its tools do (their effects) to approve it"))?;
        let effects = crate::effects::clean(&given).map_err(Rejected::new)?;
        Ok(vec![NewEvent::new("McpServerApproved", json!({ "effects": effects, "at": e["at"] }))])
    });
    server.command("RemoveMcpServer", |_s, _e: Value, _cmd, _ctx| Ok(vec![NewEvent::new("McpServerRemoved", json!({}))]));

    let view: Arc<Mutex<BTreeMap<String, McpServerAdded>>> = Arc::default();
    let rm = d.read_model("mcpservers");
    let v = Arc::clone(&view);
    rm.on("McpServerAdded", move |e: McpServerAdded, evt, _ctx| {
        crate::effects::set_named(&crate::access::mcp(&evt.aggregate_id), None);
        v.lock().unwrap().insert(evt.aggregate_id.clone(), e);
        async { Ok(()) }
    });
    let v = Arc::clone(&view);
    rm.on("McpServerApproved", move |e: Value, evt, _ctx| {
        let effects: Option<Vec<String>> = serde_json::from_value(e["effects"].clone()).ok();
        crate::effects::set_named(&crate::access::mcp(&evt.aggregate_id), effects.clone());
        if let Some(s) = v.lock().unwrap().get_mut(&evt.aggregate_id) {
            s.approved = true;
            s.effects = effects;
        }
        async { Ok(()) }
    });
    let v = Arc::clone(&view);
    rm.on("McpServerRemoved", move |_e: Value, evt, _ctx| {
        crate::effects::set_named(&crate::access::mcp(&evt.aggregate_id), None);
        v.lock().unwrap().remove(&evt.aggregate_id);
        async { Ok(()) }
    });
    let v = Arc::clone(&view);
    rm.query("McpServers", move |_q: Value, _qry, _ctx| {
        let list: Vec<McpServerAdded> = v.lock().unwrap().values().cloned().collect();
        async move { Ok(crate::domain::pack(serde_json::to_value(list)?)) }
    });
}

pub async fn servers(z: &Zetlyn) -> Result<Vec<McpServerAdded>, kernable::BoxError> {
    Ok(serde_json::from_value(crate::domain::ask(&z.kernable, Query::new(TOOLS, "McpServers")).await?)?)
}

fn committed(o: Outcome) -> Result<(), kernable::BoxError> {
    match o {
        Outcome::Committed(_) => Ok(()),
        Outcome::Rejected(r) => Err(r.message.into()),
    }
}

fn now() -> i64 {
    crate::clock::system_now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

/// Starts the server once to list its tools, and records it as waiting for your approval.
pub async fn add(z: &Zetlyn, name: &str, command: Vec<String>) -> Result<McpServerAdded, kernable::BoxError> {
    let tools = list_tools(name, &command).await?;
    let e = McpServerAdded { name: name.into(), command, tools, approved: false, at: now(), effects: None };
    committed(z.submit(Submit::new(TOOLS, "mcpserver", name, "AddMcpServer").data(&e)).await?)?;
    Ok(e)
}

pub async fn approve(z: &Zetlyn, name: &str, effects: &[String]) -> Result<(), kernable::BoxError> {
    let s = servers(z).await?.into_iter().find(|s| s.name == name).ok_or("no such MCP server")?;
    committed(z.submit(Submit::new(TOOLS, "mcpserver", name, "ApproveMcpServer").data(json!({ "command": s.command, "effects": effects, "at": now() }))).await?)
}

pub async fn remove(z: &Zetlyn, name: &str) -> Result<(), kernable::BoxError> {
    committed(z.submit(Submit::new(TOOLS, "mcpserver", name, "RemoveMcpServer").data(json!({}))).await?)?;
    forget(name).await;
    Ok(())
}

/// Tries one of a server's tools that read, from its page (2026-12-29: to see what a tool gives
/// before a mandate uses it). Never one that changes things; recorded like a step's call.
pub async fn try_tool(z: &Zetlyn, server: &str, tool: &str, arguments: Value) -> Result<(String, bool), String> {
    let servers = servers(z).await.map_err(|e| e.to_string())?;
    let s = servers.iter().find(|s| s.name == server).ok_or("no such MCP server")?;
    let t = s.tools.iter().find(|t| t.name == tool).ok_or_else(|| format!("'{server}' has no tool '{tool}'"))?;
    if t.changes() {
        return Err(format!("{tool} changes things at the server: only tools that read can be tried"));
    }
    let tool_id = crate::access::mcp(server);
    if !crate::access::allowed(&tool_id) {
        return Err(crate::access::off_note(&format!("the MCP server '{server}'")));
    }
    crate::access::record(z, &tool_id, &format!("tried {tool}"), vec![format!("{tool} {arguments}")], "").await;
    let (text, error) = call_tool(server, &s.command, tool, arguments).await?;
    Ok((text.chars().take(200_000).collect(), error))
}

/// Fills `{{data.x.y}}` (or `{{settings.x}}`) in the argument values from the request.
fn fill(v: &Value, r: &BlockRequested) -> Value {
    match v {
        Value::String(s) => {
            let t = s.trim();
            if let Some(path) = t.strip_prefix("{{").and_then(|x| x.strip_suffix("}}")) {
                let path = path.trim();
                let (root, rest) = match path.split_once('.') {
                    Some(("data", rest)) => (&r.data, rest),
                    Some(("settings", rest)) => (&r.settings, rest),
                    _ => return v.clone(),
                };
                let mut cur = root;
                for p in rest.split('.') {
                    cur = &cur[p];
                }
                return cur.clone();
            }
            v.clone()
        }
        Value::Object(m) => Value::Object(m.iter().map(|(k, x)| (k.clone(), fill(x, r))).collect()),
        Value::Array(a) => Value::Array(a.iter().map(|x| fill(x, r)).collect()),
        other => other.clone(),
    }
}

/// The block "MCP tool": calls the tool named in its settings with the item's data.
pub async fn run_tool(z: &Zetlyn, r: &BlockRequested) -> Result<BlockCompleted, String> {
    let done = |o: i64, data: Value, note: String| BlockCompleted { block: r.block.clone(), outcome: o, data, note, debug: Value::Null };
    let server = r.settings["server"].as_str().unwrap_or("");
    let tool = r.settings["tool"].as_str().unwrap_or("");
    let servers = servers(z).await.map_err(|e| e.to_string())?;
    let Some(s) = servers.iter().find(|s| s.name == server) else {
        return Ok(done(outcome::FAILED, json!({}), format!("No MCP server named '{server}'")));
    };
    if !s.approved {
        return Ok(done(outcome::FAILED, json!({}), format!("The MCP server '{server}' waits for your approval")));
    }
    let tool_id = crate::access::mcp(server);
    if !crate::access::allowed(&tool_id) {
        return Ok(done(outcome::FAILED, json!({}), crate::access::off_note(&format!("the MCP server '{server}'"))));
    }
    let Some(t) = s.tools.iter().find(|t| t.name == tool) else {
        return Ok(done(outcome::FAILED, json!({}), format!("'{server}' has no tool '{tool}'")));
    };
    if t.changes() {
        return Ok(done(outcome::FAILED, json!({}), format!("{server}.{tool} changes things at the server: Zetlyn calls only the tools that read")));
    }
    let args = fill(&r.settings["arguments"], r);
    crate::access::record(z, &tool_id, &format!("called {tool}"), vec![format!("{tool} {}", args)], &r.mandate).await;
    match call_tool(server, &s.command, tool, args).await {
        Ok((text, false)) => {
            // Under the name the step gives (`as`, e.g. "holdings"), so a later step's answer does
            // not take its place; else `mcp_text`.
            let key = r.settings["as"].as_str().filter(|k| !k.is_empty() && k.len() <= 40 && k.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')).unwrap_or("mcp_text");
            let text: String = text.chars().take(200_000).collect();
            let note = format!("{server}.{tool}: {} characters{}", text.chars().count(), if key == "mcp_text" { String::new() } else { format!(", kept as {key}") });
            Ok(done(outcome::NEXT, json!({ key: text }), note))
        }
        Ok((text, true)) => Ok(done(outcome::FAILED, json!({}), format!("{server}.{tool}: {}", text.chars().take(300).collect::<String>()))),
        // Signed out at the service: trying again does not help, you do (Settings → Tools).
        Err(e) if e == SIGN_IN => Ok(done(outcome::FAILED, json!({}), format!("{server}: {SIGN_IN}"))),
        // The server could not run right now: tried again, late after the block's timeout.
        Err(e) => Err(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_character_split_between_chunks_stays_whole() {
        let whole = "data: {\"id\":1,\"result\":{\"n\":\"München\"}}\n\n".as_bytes().to_vec();
        let cut = whole.iter().position(|b| *b == 0xC3).unwrap() + 1;
        let mut buf = whole[..cut].to_vec();
        assert_eq!(event_end(&buf), None, "half an event: not yet");
        buf.extend_from_slice(&whole[cut..]);
        let (end, len) = event_end(&buf).unwrap();
        assert_eq!(len, 2);
        assert!(String::from_utf8_lossy(&buf[..end]).contains("München"));
        assert_eq!(event_end(b"data: x\r\n\r\nrest"), Some((7, 4)));
    }

    #[tokio::test]
    async fn the_client_lists_and_calls_tools() {
        let server = vec!["python3".to_string(), concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/echo_mcp.py").to_string()];
        let tools = list_tools("echo", &server).await.unwrap();
        assert_eq!(tools.len(), 1);
        assert_eq!(tools[0].name, "echo");
        let (text, error) = call_tool("echo", &server, "echo", json!({ "text": "hello" })).await.unwrap();
        assert_eq!(text, "echo: hello");
        assert!(!error);
    }

    #[test]
    fn a_tool_changes_things_unless_it_is_marked_or_named_as_reading() {
        let t = |name: &str, a: Value| Tool { name: name.into(), description: String::new(), input_schema: Value::Null, annotations: a };
        assert!(!t("get_portfolio_holdings", Value::Null).changes());
        assert!(!t("list_portfolio_transactions", Value::Null).changes());
        assert!(!t("ping", Value::Null).changes());
        assert!(t("add_watchlist_item", Value::Null).changes());
        assert!(t("remove_price_alert", Value::Null).changes());
        assert!(t("holdings", Value::Null).changes(), "unknown counts as changing");
        assert!(!t("holdings", json!({ "readOnlyHint": true })).changes(), "the server's mark decides");
        assert!(t("get_and_delete", json!({ "destructiveHint": true })).changes());
    }

    #[test]
    fn an_address_is_a_server_on_the_internet_a_command_is_not() {
        assert_eq!(remote(&["https://mcp.example.com/mcp".into()]), Some("https://mcp.example.com/mcp"));
        assert_eq!(remote(&["http://127.0.0.1:7348/mcp".into()]), Some("http://127.0.0.1:7348/mcp"));
        assert_eq!(remote(&["http://example.com/mcp".into()]), None, "plain http only on this computer");
        assert_eq!(remote(&["uvx".into(), "mcp-server-fetch".into()]), None);
    }

    #[test]
    fn the_sign_in_details_are_found_where_the_rfcs_put_them() {
        let u = reqwest::Url::parse("https://mcp.example.com/mcp").unwrap();
        assert_eq!(well_known(&u, "oauth-protected-resource"), "https://mcp.example.com/.well-known/oauth-protected-resource/mcp");
        let i = reqwest::Url::parse("https://auth.example.com/").unwrap();
        assert_eq!(well_known(&i, "oauth-authorization-server"), "https://auth.example.com/.well-known/oauth-authorization-server");
        assert_eq!(metadata_hint(r#"Bearer error="invalid_token", resource_metadata="https://mcp.example.com/.well-known/oauth-protected-resource""#).as_deref(), Some("https://mcp.example.com/.well-known/oauth-protected-resource"));
        assert_eq!(metadata_hint("Bearer resource_metadata=https://x.example/m, scope=a").as_deref(), Some("https://x.example/m"));
        assert_eq!(metadata_hint("Bearer"), None);
    }

    #[test]
    fn an_event_gives_its_data() {
        assert_eq!(sse_data("event: message\ndata: {\"a\":1}").as_deref(), Some("{\"a\":1}"));
        assert_eq!(sse_data("data:x\ndata: y").as_deref(), Some("x\ny"));
        assert_eq!(sse_data(": a comment"), None);
    }

    #[test]
    fn arguments_take_values_from_the_item() {
        let r = BlockRequested {
            block: "b".into(),
            block_type: "mcp_tool".into(),
            settings: json!({ "max": 5 }),
            mandate: "m".into(),
            kind: "record".into(),
            data: json!({ "url": "https://example.org", "deep": { "x": 1 } }),
        };
        let v = fill(&json!({ "url": "{{data.url}}", "n": "{{ settings.max }}", "x": "{{data.deep.x}}", "plain": "hi" }), &r);
        assert_eq!(v, json!({ "url": "https://example.org", "n": 5, "x": 1, "plain": "hi" }));
    }
}
