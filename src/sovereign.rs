//! Sovereign inference (MILESTONE, decided 2026-12-28): besides the local model, what Zetlyn reads may
//! go to a model outside this computer only when the provider provably cannot see it.
//!
//! - **Provider:** Tinfoil. Before anything is sent, Zetlyn itself checks, on this computer, the
//!   enclave's hardware report (AMD SEV-SNP or Intel TDX, NVIDIA GPUs in confidential-computing mode),
//!   that the code it runs is the code published and signed for it (Sigstore), and pins every
//!   connection to the key the report endorses (`tinfoil` crate, Apache-2.0). A failed check sends
//!   nothing. Tinfoil keeps no prompts or answers and trains on none (its statement; the code that
//!   enforces it is the code the check proves).
//! - **Off by default.** You switch it on per area of life; your own API key, sealed here.
//! - **Only when the local model is not enough:** a step you mark, or a step the local model failed.
//!   Things about health and feelings never leave, whatever the area.
//! - **Every use is recorded,** never its content: when, for which mandate and step, why, which
//!   verified code; shown on Today and in Activity. A failed check is said on Today.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

const SECRET: &str = "sovereign:tinfoil";
/// Tinfoil's models that answer in JSON by a schema; the first is the default.
pub const MODELS: [&str; 3] = ["gpt-oss-120b", "llama3-3-70b", "deepseek-v4-1-flash"];

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Settings {
    /// The areas of life it is switched on for.
    #[serde(default)]
    pub areas: BTreeSet<String>,
    #[serde(default)]
    pub model: String,
}

static DIR: OnceLock<PathBuf> = OnceLock::new();

pub fn set_dir(data: &Path) {
    let _ = DIR.set(data.join("sovereign"));
}

fn dir() -> PathBuf {
    DIR.get().cloned().unwrap_or_else(|| PathBuf::from("data/sovereign"))
}

fn now() -> i64 {
    crate::calendar::unix_now()
}

pub fn settings() -> Settings {
    std::fs::read_to_string(dir().join("settings.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

pub fn save(s: &Settings) -> Result<(), String> {
    std::fs::create_dir_all(dir()).map_err(|e| e.to_string())?;
    std::fs::write(dir().join("settings.json"), serde_json::to_vec_pretty(s).map_err(|e| e.to_string())?).map_err(|e| e.to_string())
}

pub fn model(s: &Settings) -> String {
    if MODELS.contains(&s.model.as_str()) { s.model.clone() } else { MODELS[0].into() }
}

pub fn has_key() -> bool {
    crate::secrets::get(SECRET).is_some_and(|k| !k.is_empty())
}

/* ---------- the rule ---------- */

/// Where a model step runs.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Route {
    Local,
    /// The verified outside model first (the step is marked).
    Outside,
    /// The local model first; the outside one if it fails.
    LocalThenOutside,
}

/// The rule, in code: off unless set up and switched on for the area; health and feelings never.
pub fn route(s: &Settings, key: bool, area: &str, marked: bool, sensitive: bool) -> Route {
    if !key || sensitive || !s.areas.contains(area) {
        return Route::Local;
    }
    if marked { Route::Outside } else { Route::LocalThenOutside }
}

/* ---------- the check and the call ---------- */

/// What the last check established, for the settings page and for each use.
#[derive(Clone, Debug, Default, Serialize)]
pub struct Check {
    pub ok: bool,
    pub at: i64,
    pub enclave: String,
    pub code_repo: String,
    pub code_tag: String,
    pub code_digest: String,
    pub tls_key: String,
    pub steps: Vec<Value>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub error: String,
}

static LAST: Mutex<Option<Check>> = Mutex::new(None);
static CLIENT: tokio::sync::Mutex<Option<tinfoil::RouterHttpClient>> = tokio::sync::Mutex::const_new(None);

pub fn last_check() -> Option<Check> {
    LAST.lock().unwrap().clone()
}

fn checked(report: &tinfoil::verifier::VerificationReport, enclave: &str) -> Check {
    let steps = report.steps().iter().map(|s| json!({ "layer": s.layer.as_str(), "status": s.status.as_str(), "message": s.message })).collect();
    match report.verified_facts() {
        Some(f) => Check {
            ok: true,
            at: now(),
            enclave: enclave.into(),
            code_repo: f.config_repo().into(),
            code_tag: f.code_tag().into(),
            code_digest: f.code_digest().into(),
            tls_key: f.tls_public_key_fp().unwrap_or("").into(),
            steps,
            error: String::new(),
        },
        None => Check { ok: false, at: now(), enclave: enclave.into(), steps, error: "the enclave was not verified".into(), ..Default::default() },
    }
}

fn failed(e: impl std::fmt::Display) -> Check {
    Check { ok: false, at: now(), error: e.to_string(), ..Default::default() }
}

/// A test provider on this computer (`ZETLYN_SOVEREIGN_TEST=http://127.0.0.1:<port>`), for Zetlyn's
/// own tests only: loopback only, never verified, and said so everywhere it shows.
fn test_provider() -> Option<String> {
    std::env::var("ZETLYN_SOVEREIGN_TEST").ok().filter(|u| u.starts_with("http://127.0.0.1:"))
}

pub fn is_test() -> bool {
    test_provider().is_some()
}

/// Checks the enclave now (connecting first if needed): its hardware report, its code, its key.
pub async fn check() -> Check {
    if let Some(u) = test_provider() {
        let ok = reqwest::get(format!("{u}/check")).await.map(|r| r.status().is_success()).unwrap_or(false);
        let c = if ok { Check { ok: true, at: now(), enclave: u, code_repo: "test provider on this computer (not verified)".into(), code_digest: "test".into(), ..Default::default() } } else { failed("the test provider refused the check") };
        *LAST.lock().unwrap() = Some(c.clone());
        return c;
    }
    let mut guard = CLIENT.lock().await;
    let result = match guard.as_ref() {
        Some(c) => c.reverify().await.map(|r| checked(&r, c.enclave())),
        None => match tinfoil::RouterHttpClient::connect().await {
            Ok(c) => {
                let r = c.current_verification().map(|r| checked(&r, c.enclave())).unwrap_or_else(|| failed("no verification after connecting"));
                *guard = Some(c);
                Ok(r)
            }
            Err(e) => Err(e),
        },
    };
    let c = result.unwrap_or_else(failed);
    if !c.ok {
        // A failed check discards the connection: the next use connects and checks again.
        *guard = None;
    }
    *LAST.lock().unwrap() = Some(c.clone());
    c
}

/// Asks the verified outside model for JSON by `schema`. The enclave is verified (again, when its
/// verification has expired) before anything is sent; a failed check sends nothing.
pub async fn ask_json(system: &str, user: &str, schema: Value) -> Result<(Value, Check), String> {
    let key = crate::secrets::get(SECRET).filter(|k| !k.is_empty()).ok_or("no API key for the verified outside model")?;
    let s = settings();
    let body = json!({
        "model": model(&s),
        "messages": [ { "role": "system", "content": system }, { "role": "user", "content": user } ],
        "response_format": { "type": "json_schema", "json_schema": { "name": "answer", "schema": schema, "strict": true } },
        "temperature": 0,
        "max_tokens": 2000,
    });
    let (res, c) = if let Some(u) = test_provider() {
        let c = check().await;
        if !c.ok {
            return Err(format!("the check failed: {}", c.error));
        }
        let r = reqwest::Client::new().post(format!("{u}/v1/chat/completions")).bearer_auth(&key).json(&body).send().await.map_err(|e| e.to_string())?;
        (r.json::<Value>().await.map_err(|e| e.to_string())?, c)
    } else {
        let mut guard = CLIENT.lock().await;
        if guard.is_none() {
            match tinfoil::RouterHttpClient::connect().await {
                Ok(c) => *guard = Some(c),
                Err(e) => {
                    let c = failed(&e);
                    *LAST.lock().unwrap() = Some(c);
                    return Err(format!("the check failed: {e}"));
                }
            }
        }
        let client = guard.as_ref().ok_or("no client")?.clone();
        drop(guard);
        let report = match client.ensure_verified().await {
            Ok(r) => r,
            Err(e) => {
                *CLIENT.lock().await = None;
                *LAST.lock().unwrap() = Some(failed(&e));
                return Err(format!("the check failed: {e}"));
            }
        };
        let c = checked(&report, client.enclave());
        *LAST.lock().unwrap() = Some(c.clone());
        if !c.ok {
            *CLIENT.lock().await = None;
            return Err(format!("the check failed: {}", c.error));
        }
        let url = client.base_url().join("v1/chat/completions").map_err(|e| e.to_string())?;
        let r = client.post(url).bearer_auth(&key).json(&body).send().await.map_err(|e| e.to_string())?;
        let status = r.status();
        let v: Value = r.json().await.map_err(|e| e.to_string())?;
        if !status.is_success() {
            return Err(format!("the outside model answered {status}: {}", v["error"]["message"].as_str().unwrap_or("")));
        }
        (v, c)
    };
    let text = res["choices"][0]["message"]["content"].as_str().ok_or("the outside model gave no answer")?;
    let v = serde_json::from_str(text.trim()).map_err(|_| "the outside model did not answer with JSON".to_string())?;
    Ok((v, c))
}

/// Keeps your API key once the provider accepted it, through a verified connection.
pub async fn save_key(key: &str) -> Result<Check, String> {
    let key = key.trim();
    if key.len() < 8 || key.contains(char::is_whitespace) {
        return Err("that does not look like an API key".into());
    }
    let c = check().await;
    if !c.ok {
        return Err(format!("the check failed, so the key was not tried: {}", c.error));
    }
    let ok = if let Some(u) = test_provider() {
        reqwest::Client::new().get(format!("{u}/v1/models")).bearer_auth(key).send().await.map(|r| r.status().is_success()).unwrap_or(false)
    } else {
        let client = CLIENT.lock().await.as_ref().ok_or("no client")?.clone();
        let url = client.base_url().join("v1/models").map_err(|e| e.to_string())?;
        client.get(url).bearer_auth(key).send().await.map(|r| r.status().is_success()).unwrap_or(false)
    };
    if !ok {
        return Err("the provider did not accept the key".into());
    }
    crate::secrets::set(SECRET, key)?;
    Ok(c)
}

pub fn forget_key() -> Result<(), String> {
    crate::secrets::set(SECRET, "")
}

/* ---------- the record ---------- */

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Use {
    pub at: i64,
    pub area: String,
    pub mandate: String,
    pub step: String,
    /// `marked` (you marked the step) or `local failed`.
    pub why: String,
    pub model: String,
    /// The verified code it went to.
    pub code: String,
    pub chars: usize,
    /// Whether it answered; a failed check is recorded with `ok: false` and nothing sent.
    pub ok: bool,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub error: String,
}

pub fn record(u: &Use) {
    use std::io::Write;
    let _ = std::fs::create_dir_all(dir());
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(dir().join("uses.jsonl")) {
        let _ = writeln!(f, "{}", serde_json::to_string(u).unwrap_or_default());
    }
}

pub fn uses() -> Vec<Use> {
    std::fs::read_to_string(dir().join("uses.jsonl")).unwrap_or_default().lines().filter_map(|l| serde_json::from_str(l).ok()).collect()
}

/// What Today says: uses today, and a check that failed since the last one that passed.
pub fn today() -> Value {
    let all = uses();
    let day = crate::world::today_days();
    // Today as you see it: your local day, not the UTC one (from midnight to 01:00 they differ).
    let off = crate::briefing::utc_offset();
    let mine: Vec<&Use> = all.iter().filter(|u| (u.at + off).div_euclid(86_400) == day).collect();
    // A check that passed since (by "Check now") clears it.
    let passed_at = last_check().filter(|c| c.ok).map_or(0, |c| c.at);
    let failed = all.iter().rev().take_while(|u| !u.ok).last().filter(|u| u.error.starts_with("the check failed") && u.at > passed_at).map(|u| json!({ "at": u.at, "error": u.error }));
    json!({ "sent": mine.iter().filter(|u| u.ok).count(), "failed": failed, "test": is_test() })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn off_unless_set_up_and_switched_on_and_never_for_health() {
        let mut s = Settings::default();
        assert_eq!(route(&s, true, "work", true, false), Route::Local, "off by default");
        s.areas.insert("work".into());
        assert_eq!(route(&s, false, "work", true, false), Route::Local, "no key");
        assert_eq!(route(&s, true, "family", true, false), Route::Local, "another area");
        assert_eq!(route(&s, true, "work", true, true), Route::Local, "health and feelings never leave");
        assert_eq!(route(&s, true, "work", true, false), Route::Outside, "a marked step");
        assert_eq!(route(&s, true, "work", false, false), Route::LocalThenOutside, "local first");
    }

    #[test]
    fn a_model_not_offered_falls_back_to_the_default() {
        assert_eq!(model(&Settings { model: "something".into(), ..Default::default() }), "gpt-oss-120b");
        assert_eq!(model(&Settings { model: "llama3-3-70b".into(), ..Default::default() }), "llama3-3-70b");
    }
}
