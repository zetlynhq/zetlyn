//! The MCP adapter: existing MCP servers as building blocks.
//!
//! - An MCP server is added like a connection: its start command (e.g. `uvx mcp-server-fetch`).
//!   Zetlyn starts it once, lists its tools and shows them to you; after your approval the block
//!   "MCP tool" may call them. A changed command is a new approval.
//! - The block "MCP tool" calls one tool per item. Its settings name the server, the tool and the
//!   arguments; an argument can take a value from the item (`"{{data.url}}"`). The tool's text
//!   answer goes on in `data.mcp_text`.
//! - The client speaks MCP over stdio (JSON-RPC, one message per line) and starts the server for
//!   each call, so nothing keeps running in between.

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
        s.request("initialize", json!({ "protocolVersion": PROTOCOL, "capabilities": {}, "clientInfo": { "name": "zetlyn", "version": env!("CARGO_PKG_VERSION") } }))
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

pub async fn list_tools(command: &[String]) -> Result<Vec<Tool>, String> {
    let mut s = Session::start(command).await?;
    let r = s.request("tools/list", json!({})).await;
    s.close().await;
    serde_json::from_value(r?["tools"].clone()).map_err(|e| format!("tools/list: {e}"))
}

pub async fn call_tool(command: &[String], tool: &str, arguments: Value) -> Result<(String, bool), String> {
    let mut s = Session::start(command).await?;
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
        let ok = !e.name.is_empty() && e.name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-') && cmd.aggregate_id == e.name;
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
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

/// Starts the server once to list its tools, and records it as waiting for your approval.
pub async fn add(z: &Zetlyn, name: &str, command: Vec<String>) -> Result<McpServerAdded, kernable::BoxError> {
    let tools = list_tools(&command).await?;
    let e = McpServerAdded { name: name.into(), command, tools, approved: false, at: now(), effects: None };
    committed(z.submit(Submit::new(TOOLS, "mcpserver", name, "AddMcpServer").data(&e)).await?)?;
    Ok(e)
}

pub async fn approve(z: &Zetlyn, name: &str, effects: &[String]) -> Result<(), kernable::BoxError> {
    let s = servers(z).await?.into_iter().find(|s| s.name == name).ok_or("no such MCP server")?;
    committed(z.submit(Submit::new(TOOLS, "mcpserver", name, "ApproveMcpServer").data(json!({ "command": s.command, "effects": effects, "at": now() }))).await?)
}

pub async fn remove(z: &Zetlyn, name: &str) -> Result<(), kernable::BoxError> {
    committed(z.submit(Submit::new(TOOLS, "mcpserver", name, "RemoveMcpServer").data(json!({}))).await?)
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
    if !s.tools.iter().any(|t| t.name == tool) {
        return Ok(done(outcome::FAILED, json!({}), format!("'{server}' has no tool '{tool}'")));
    }
    let args = fill(&r.settings["arguments"], r);
    crate::access::record(z, &tool_id, &format!("called {tool}"), vec![format!("{tool} {}", args)], &r.mandate).await;
    match call_tool(&s.command, tool, args).await {
        Ok((text, false)) => {
            let text: String = text.chars().take(20_000).collect();
            let note = format!("{server}.{tool}: {} characters", text.chars().count());
            Ok(done(outcome::NEXT, json!({ "mcp_text": text }), note))
        }
        Ok((text, true)) => Ok(done(outcome::FAILED, json!({}), format!("{server}.{tool}: {}", text.chars().take(300).collect::<String>()))),
        // The server could not run right now: tried again, late after the block's timeout.
        Err(e) => Err(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn the_client_lists_and_calls_tools() {
        let server = vec!["python3".to_string(), concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/echo_mcp.py").to_string()];
        let tools = list_tools(&server).await.unwrap();
        assert_eq!(tools.len(), 1);
        assert_eq!(tools[0].name, "echo");
        let (text, error) = call_tool(&server, "echo", json!({ "text": "hello" })).await.unwrap();
        assert_eq!(text, "echo: hello");
        assert!(!error);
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
