//! Cloud models (2026-12-22, founder: offered in the setup, with a warning): OpenAI, Anthropic and
//! Mistral, each through an API key. What Zetlyn reads then leaves this computer: a model of this
//! kind is set only with the person's consent, recorded as the data rule "leaves-this-computer".
//!
//! - Keys live sealed in `data/secrets.sealed` under `cloud:<provider>` (see `secrets`): never shown
//!   again, sent only to their provider. A key is kept only after the provider accepted it.
//! - Models are named `<provider>/<model id>` (`openai/gpt-…`, `anthropic/claude-…`, `mistral/…`).
//! - Requests come in Ollama's shape (model, messages, format, options) and leave in the
//!   provider's; the answer goes back in Ollama's shape, so the rest of Zetlyn needs no change.
//!   A JSON schema (`format`) becomes the provider's JSON mode plus the schema in the instructions.

use std::time::{Duration, Instant};

use serde_json::{Value, json};

/// The providers: id, name, API base.
pub const PROVIDERS: [(&str, &str, &str); 3] = [
    ("openai", "OpenAI", "https://api.openai.com/v1"),
    ("anthropic", "Anthropic", "https://api.anthropic.com/v1"),
    ("mistral", "Mistral", "https://api.mistral.ai/v1"),
];
const ANTHROPIC_VERSION: &str = "2023-06-01";

fn provider(id: &str) -> Option<(&'static str, &'static str, &'static str)> {
    PROVIDERS.iter().copied().find(|p| p.0 == id)
}

/// The provider and model of a cloud model's name, or None for a local one.
pub fn split(model: &str) -> Option<(&'static str, &str)> {
    let (p, m) = model.split_once('/')?;
    provider(p).map(|x| (x.0, m))
}

pub fn is_cloud(model: &str) -> bool {
    split(model).is_some()
}

/// The provider's name ("OpenAI"), for what people read.
pub fn name(id: &str) -> &'static str {
    provider(id).map(|p| p.1).unwrap_or("a cloud provider")
}

/// The provider's API base. `ZETLYN_CLOUD_BASE` (tests only) sends every provider to
/// `<base>/<provider>` instead, e.g. a stand-in server on this computer.
pub fn base(id: &str) -> String {
    match std::env::var("ZETLYN_CLOUD_BASE") {
        Ok(b) if !b.is_empty() => format!("{}/{id}", b.trim_end_matches('/')),
        _ => provider(id).map(|p| p.2.to_string()).unwrap_or_default(),
    }
}

fn secret_id(p: &str) -> String {
    format!("cloud:{p}")
}

fn key(p: &str) -> Option<String> {
    crate::secrets::get(&secret_id(p)).filter(|k| !k.is_empty())
}

/// The providers and whether a key is kept for each (never the key itself).
pub fn providers() -> Value {
    json!(PROVIDERS.iter().map(|(id, name, _)| json!({ "id": id, "name": name, "has_key": key(id).is_some() })).collect::<Vec<_>>())
}

/// Removes a provider's key.
pub fn forget(p: &str) -> Result<(), String> {
    provider(p).ok_or("no such provider")?;
    crate::secrets::remove(&secret_id(p))
}

fn client(secs: u64) -> Result<reqwest::Client, String> {
    reqwest::Client::builder().connect_timeout(Duration::from_secs(10)).timeout(Duration::from_secs(secs)).build().map_err(|e| e.to_string())
}

fn request(c: &reqwest::Client, method: reqwest::Method, p: &str, path: &str, key: &str) -> reqwest::RequestBuilder {
    let r = c.request(method, format!("{}{path}", base(p)));
    if p == "anthropic" { r.header("x-api-key", key).header("anthropic-version", ANTHROPIC_VERSION) } else { r.bearer_auth(key) }
}

/// What the provider said, briefly, without echoing anything of the key.
async fn refused(r: reqwest::Response) -> String {
    let status = r.status();
    let body: Value = r.json().await.unwrap_or(Value::Null);
    let msg = body["error"]["message"].as_str().or(body["message"].as_str()).or(body["detail"].as_str()).unwrap_or("").chars().take(200).collect::<String>();
    match status.as_u16() {
        401 | 403 => "the provider did not accept the key".into(),
        429 => format!("the provider asks to slow down or has no credit left{}", if msg.is_empty() { String::new() } else { format!(": {msg}") }),
        _ => format!("the provider answered {status}{}", if msg.is_empty() { String::new() } else { format!(": {msg}") }),
    }
}

/// The chat models an account may use: id and a name.
pub async fn models(p: &str, key: &str) -> Result<Vec<Value>, String> {
    provider(p).ok_or("no such provider")?;
    let c = client(20)?;
    let path = if p == "anthropic" { "/models?limit=100" } else { "/models" };
    let r = request(&c, reqwest::Method::GET, p, path, key).send().await.map_err(|e| format!("the provider could not be reached: {e}"))?;
    if !r.status().is_success() {
        return Err(refused(r).await);
    }
    let v: Value = r.json().await.map_err(|e| e.to_string())?;
    let mut list: Vec<Value> = v["data"].as_array().cloned().unwrap_or_default().into_iter().filter_map(|m| {
        let id = m["id"].as_str()?.to_string();
        let chat = match p {
            "openai" => (id.starts_with("gpt-") || id.starts_with('o')) && !["audio", "realtime", "tts", "transcribe", "image", "search", "embedding", "moderation", "instruct", "codex"].iter().any(|x| id.contains(x)),
            "mistral" => m["capabilities"]["completion_chat"].as_bool().unwrap_or(true) && !id.contains("embed") && !id.contains("moderation") && !id.contains("ocr"),
            _ => true,
        };
        chat.then(|| json!({ "id": id, "name": m["display_name"].as_str().unwrap_or(&id) }))
    }).collect();
    list.sort_by(|a, b| a["id"].as_str().cmp(&b["id"].as_str()));
    list.dedup_by(|a, b| a["id"] == b["id"]);
    if list.is_empty() {
        return Err("the account has no chat models".into());
    }
    Ok(list)
}

/// Checks a key with the provider (it lists the models) and, only then, keeps it sealed.
pub async fn save_key(p: &str, key: &str) -> Result<Vec<Value>, String> {
    let key = key.trim();
    if key.len() < 8 || key.len() > 400 || key.chars().any(|c| c.is_whitespace()) {
        return Err("that does not look like an API key".into());
    }
    let list = models(p, key).await?;
    crate::secrets::set(&secret_id(p), key)?;
    Ok(list)
}

/// The kept key's models (the key itself stays where it is).
pub async fn kept_models(p: &str) -> Result<Vec<Value>, String> {
    let k = key(p).ok_or_else(|| format!("no API key for {} yet", name(p)))?;
    models(p, &k).await
}

/// A model that answers fast and costs little, to suggest first.
pub fn suggest(p: &str, list: &[Value]) -> Option<String> {
    let ids: Vec<&str> = list.iter().filter_map(|m| m["id"].as_str()).collect();
    let prefer: &[&str] = match p {
        "openai" => &["mini", "gpt-4o"],
        "anthropic" => &["haiku", "sonnet"],
        _ => &["small", "medium"],
    };
    prefer.iter().find_map(|w| ids.iter().rev().find(|id| id.contains(w)).map(|s| s.to_string())).or_else(|| ids.first().map(|s| s.to_string()))
}

/// A chat request in Ollama's shape, sent to the cloud provider; the answer in Ollama's shape.
pub async fn chat(body: Value, timeout: u64) -> Result<Value, String> {
    let model = body["model"].as_str().unwrap_or("");
    let (p, id) = split(model).ok_or("not a cloud model")?;
    let key = key(p).ok_or_else(|| format!("no API key for {}: add it in Settings → Model", name(p)))?;
    let mut messages: Vec<Value> = body["messages"].as_array().cloned().unwrap_or_default();
    let schema = body.get("format").filter(|f| f.is_object()).cloned();
    if let Some(s) = &schema {
        messages.insert(0, json!({ "role": "system", "content": format!("Answer only with one JSON object, no other text, matching this JSON schema: {s}") }));
    }
    let max = body["options"]["num_predict"].as_u64().filter(|&n| n > 0).unwrap_or(2048);
    let temperature = body["options"]["temperature"].as_f64();
    let c = client(timeout)?;
    let started = Instant::now();
    let (text, tin, tout) = if p == "anthropic" {
        let system = messages.iter().filter(|m| m["role"] == "system").filter_map(|m| m["content"].as_str()).collect::<Vec<_>>().join("\n\n");
        let msgs: Vec<Value> = messages.iter().filter(|m| m["role"] != "system").map(|m| json!({ "role": m["role"], "content": m["content"] })).collect();
        let mut req = json!({ "model": id, "max_tokens": max, "messages": msgs });
        if !system.is_empty() { req["system"] = json!(system); }
        if let Some(t) = temperature { req["temperature"] = json!(t); }
        let r = request(&c, reqwest::Method::POST, p, "/messages", &key).json(&req).send().await.map_err(|e| format!("{} could not be reached: {e}", name(p)))?;
        if !r.status().is_success() { return Err(refused(r).await); }
        let v: Value = r.json().await.map_err(|e| e.to_string())?;
        let text = v["content"].as_array().map(|a| a.iter().filter_map(|b| b["text"].as_str()).collect::<String>()).unwrap_or_default();
        (text, v["usage"]["input_tokens"].as_u64().unwrap_or(0), v["usage"]["output_tokens"].as_u64().unwrap_or(0))
    } else {
        let mut req = json!({ "model": id, "messages": messages });
        req[if p == "openai" { "max_completion_tokens" } else { "max_tokens" }] = json!(max);
        if schema.is_some() { req["response_format"] = json!({ "type": "json_object" }); }
        if let Some(t) = temperature { req["temperature"] = json!(t); }
        let mut r = request(&c, reqwest::Method::POST, p, "/chat/completions", &key).json(&req).send().await.map_err(|e| format!("{} could not be reached: {e}", name(p)))?;
        // Some models take only their own temperature: ask again without one.
        if r.status() == 400 && temperature.is_some() {
            let again = req.as_object_mut().map(|o| o.remove("temperature")).is_some();
            let text = r.text().await.unwrap_or_default();
            if !(again && text.contains("temperature")) { return Err(format!("{} answered 400: {}", name(p), text.chars().take(200).collect::<String>())); }
            r = request(&c, reqwest::Method::POST, p, "/chat/completions", &key).json(&req).send().await.map_err(|e| format!("{} could not be reached: {e}", name(p)))?;
        }
        if !r.status().is_success() { return Err(refused(r).await); }
        let v: Value = r.json().await.map_err(|e| e.to_string())?;
        (v["choices"][0]["message"]["content"].as_str().unwrap_or("").to_string(), v["usage"]["prompt_tokens"].as_u64().unwrap_or(0), v["usage"]["completion_tokens"].as_u64().unwrap_or(0))
    };
    let text = strip_fence(&text);
    Ok(json!({ "message": { "content": text }, "prompt_eval_count": tin, "eval_count": tout, "eval_duration": started.elapsed().as_nanos() as u64 }))
}

/// An answer wrapped in a ```json fence, without it.
fn strip_fence(s: &str) -> String {
    let t = s.trim();
    let Some(rest) = t.strip_prefix("```") else { return t.to_string() };
    let rest = rest.trim_start_matches(|c: char| c.is_ascii_alphabetic());
    rest.trim_end().strip_suffix("```").unwrap_or(rest).trim().to_string()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    #[test]
    fn cloud_models_are_named_by_their_provider() {
        assert_eq!(super::split("openai/gpt-x-mini"), Some(("openai", "gpt-x-mini")));
        assert_eq!(super::split("anthropic/claude-haiku-5-5"), Some(("anthropic", "claude-haiku-5-5")));
        assert!(super::split("builtin/qwen3-8b").is_none());
        assert!(super::split("qwen3:8b").is_none());
    }

    #[test]
    fn a_fenced_answer_is_read_as_json() {
        assert_eq!(super::strip_fence("```json\n{\"ok\": true}\n```"), "{\"ok\": true}");
        assert_eq!(super::strip_fence("{\"ok\": true}"), "{\"ok\": true}");
    }

    #[test]
    fn a_small_fast_model_is_suggested_first() {
        let l = [json!({"id": "gpt-big"}), json!({"id": "gpt-small-mini"})];
        assert_eq!(super::suggest("openai", &l).as_deref(), Some("gpt-small-mini"));
        let l = [json!({"id": "claude-opus-5-5"}), json!({"id": "claude-haiku-5-5"})];
        assert_eq!(super::suggest("anthropic", &l).as_deref(), Some("claude-haiku-5-5"));
    }
}
