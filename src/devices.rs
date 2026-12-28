//! Your phone (MILESTONE.md M0 0.5b, decided 2026-12-28): Today, Needs you and your decisions on a
//! phone you paired, through the relay on zetlyn.com, end to end encrypted (the relay's device channel,
//! zetlyn-relay `src/devices.rs`).
//!
//! - **Pairing:** Settings → Your phone shows a QR code: the relay's address, this Zetlyn's channel
//!   and keys, a token for the relay (one pairing, ten minutes) and a secret only this Zetlyn checks.
//!   The phone sends a hello sealed to this Zetlyn with a proof it saw the secret; you allow it here,
//!   to watch or to decide. The relay cannot pair a device of its own.
//! - **Messages:** what the phone sends is sealed to this Zetlyn ("web1": X25519 + AES-256-GCM, which
//!   browsers do themselves) and signed inside by the phone's own key; the answer is sealed to that
//!   phone and signed by this Zetlyn. The relay can neither read nor forge either side.
//! - **What a phone may do:** watching, read Today (what needs you, dates close at hand), what Zetlyn
//!   took off your hands, and Ahead; deciding, also mark a date done, put it off, answer a question
//!   of a run. Never pay, sign or delete; nothing else. Every decision is counted and shows in
//!   Activity ("decided on your phone").
//! - **Asking the relay only with a reason:** nothing at all while no phone is paired and none is
//!   being paired; then every few seconds, slower when nothing happens.
//! - **Notifications without content:** when something cannot wait, paired phones are woken with an
//!   empty push (the same switch as the computer's notification).
//!
//! Kept in `data/devices.json` (no secret: the phones' public keys, their names, how each may act).

use std::{
    fs,
    path::PathBuf,
    sync::{Mutex, OnceLock},
    time::Duration,
};

use ed25519_dalek::{Signer, SigningKey, Verifier, VerifyingKey};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use zetlyn_relay::core::{b64, canonical, drop_public, open_web, seal_to_web, unb64};

use crate::domain::Zetlyn;

struct Keys {
    sign: SigningKey,
    drop: [u8; 32],
}

static KEYS: OnceLock<Keys> = OnceLock::new();
static DIR: OnceLock<PathBuf> = OnceLock::new();

/// The channel's keys, from the instance key with their own labels.
pub fn init(seed: &[u8; 32], data: &std::path::Path) {
    let mut h = Sha256::new();
    h.update(b"zetlyn devices drop\0");
    h.update(seed);
    let _ = KEYS.set(Keys { sign: crate::keys::derive(seed, "devices"), drop: h.finalize().into() });
    let _ = DIR.set(data.to_path_buf());
}

fn keys() -> Result<&'static Keys, String> {
    KEYS.get().ok_or_else(|| "the phone channel is not ready yet".to_string())
}

fn public_key() -> Result<String, String> {
    Ok(b64(keys()?.sign.verifying_key().as_bytes()))
}

fn drop_key() -> Result<String, String> {
    Ok(b64(&drop_public(&keys()?.drop)))
}

/// The channel's name at the relay: the first 16 hex digits of the key's SHA-256.
fn channel() -> Result<String, String> {
    Ok(hex::encode(Sha256::digest(keys()?.sign.verifying_key().as_bytes()))[..16].to_string())
}

/// The relay: zetlyn.com, or the tests' (`ZETLYN_RELAY_URL`).
fn relay() -> String {
    std::env::var("ZETLYN_RELAY_URL").ok().filter(|u| !u.is_empty()).unwrap_or_else(|| "https://zetlyn.com".into()).trim_end_matches('/').to_string()
}

fn now() -> i64 {
    crate::calendar::unix_now()
}

/* ---------- what is kept ---------- */

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Device {
    /// Its Ed25519 key (base64url): who it is.
    pub key: String,
    /// Its X25519 key: what answers are sealed to.
    pub drop: String,
    pub name: String,
    /// `watch` or `decide`.
    pub mode: String,
    pub paired_at: i64,
    #[serde(default)]
    pub last_seen: i64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct State {
    /// `live` (a message waits two minutes) or `keep` (up to seven days while this computer is off).
    #[serde(default = "live")]
    keep: String,
    #[serde(default)]
    devices: Vec<Device>,
    /// Phones that proved they saw the QR code, waiting for you to allow them.
    #[serde(default)]
    asking: Vec<Device>,
}

fn live() -> String {
    "live".into()
}

fn file() -> PathBuf {
    DIR.get().cloned().unwrap_or_else(|| PathBuf::from("data")).join("devices.json")
}

static LOCK: Mutex<()> = Mutex::new(());

fn load() -> State {
    let mut s: State = fs::read_to_string(file()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    if s.keep.is_empty() {
        s.keep = live();
    }
    s
}

fn save(s: &State) -> Result<(), String> {
    let p = file();
    let tmp = p.with_extension("json.tmp");
    fs::write(&tmp, serde_json::to_vec_pretty(s).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    fs::rename(&tmp, &p).map_err(|e| e.to_string())
}

/// A pairing waiting for its phone (in memory: a restart ends it).
struct Pending {
    token: String,
    secret: [u8; 32],
    until: i64,
}

static PENDING: Mutex<Option<Pending>> = Mutex::new(None);

fn random32() -> [u8; 32] {
    use chacha20poly1305::{ChaCha20Poly1305, KeyInit, aead::OsRng};
    ChaCha20Poly1305::generate_key(&mut OsRng).into()
}

/// HMAC-SHA256 (RFC 2104): the proof that a phone saw the QR code's secret.
fn hmac(key: &[u8; 32], msg: &[u8]) -> String {
    let mut k = [0u8; 64];
    k[..32].copy_from_slice(key);
    let (mut ipad, mut opad) = ([0x36u8; 64], [0x5cu8; 64]);
    for i in 0..64 {
        ipad[i] ^= k[i];
        opad[i] ^= k[i];
    }
    let mut inner = Sha256::new();
    inner.update(ipad);
    inner.update(msg);
    let mut outer = Sha256::new();
    outer.update(opad);
    outer.update(inner.finalize());
    hex::encode(outer.finalize())
}

/* ---------- the relay ---------- */

fn client() -> reqwest::Client {
    reqwest::Client::builder().timeout(Duration::from_secs(20)).build().unwrap_or_default()
}

/// A signed request's time in ms, always later than the last: the relay takes the same time twice
/// as a replay.
fn signed_time() -> i64 {
    static LAST: Mutex<i64> = Mutex::new(0);
    let mut l = LAST.lock().unwrap();
    *l = (now() * 1000).max(*l + 1);
    *l
}

fn sign_lines(what: &str, ch: &str, t: i64, extra: &[&str]) -> Result<String, String> {
    let mut msg = format!("{what}\n{ch}\n{t}");
    for x in extra {
        msg.push('\n');
        msg.push_str(x);
    }
    Ok(b64(&keys()?.sign.sign(msg.as_bytes()).to_bytes()))
}

async fn post(path: &str, body: Value) -> Result<Value, String> {
    let r = client().post(format!("{}{path}", relay())).json(&body).send().await.map_err(|_| "the relay cannot be reached".to_string())?;
    let st = r.status();
    let v: Value = r.json().await.unwrap_or_default();
    if !st.is_success() {
        return Err(v["error"].as_str().unwrap_or("the relay refused").to_string());
    }
    Ok(v)
}

/// Tells the relay how this channel is set: who is paired (keys only, never names), how long
/// messages wait, a pairing it waits for.
async fn configure(s: &State, pairing: Option<(&str, i64)>) -> Result<(), String> {
    let devices: Vec<Value> = s.devices.iter().map(|d| json!({ "key": d.key, "drop": d.drop })).collect();
    let pairing = match pairing {
        Some((token, until)) => json!({ "token_hash": hex::encode(Sha256::digest(token.as_bytes())), "until": until }),
        None => Value::Null,
    };
    let cfg = json!({ "drop": drop_key()?, "keep": s.keep, "devices": devices, "pairing": pairing });
    let ch = channel()?;
    let t = signed_time();
    let sig = sign_lines("config", &ch, t, &[&hex::encode(Sha256::digest(canonical(&cfg)))])?;
    let mut body = cfg;
    body["key"] = json!(public_key()?);
    body["time"] = json!(t);
    body["signature"] = json!(sig);
    post("/api/ch", body).await.map(|_| ())
}

/// Seals an answer to a phone: signed by this Zetlyn inside, so the relay cannot forge it either.
async fn reply(d: &Device, re: &str, body: Value) -> Result<(), String> {
    let inner = json!({ "re": re, "time": now(), "body": body }).to_string();
    let sig = b64(&keys()?.sign.sign(inner.as_bytes()).to_bytes());
    let sealed = seal_to_web(&d.drop, json!({ "msg": inner, "sig": sig }).to_string().as_bytes())?;
    let ch = channel()?;
    let t = signed_time();
    let sha = hex::encode(Sha256::digest(sealed.as_bytes()));
    let sig = sign_lines("reply", &ch, t, &[&d.key, &sha])?;
    post(&format!("/api/ch/{ch}/reply"), json!({ "to": d.key, "re": re, "sealed": sealed, "time": t, "signature": sig })).await.map(|_| ())
}

/// Wakes the paired phones with an empty push: no content at all. How many were reached.
pub async fn wake() -> Result<u64, String> {
    if load().devices.is_empty() {
        return Ok(0);
    }
    let ch = channel()?;
    let t = signed_time();
    let sig = sign_lines("notify", &ch, t, &[])?;
    let r = post(&format!("/api/ch/{ch}/notify"), json!({ "time": t, "signature": sig })).await?;
    Ok(r["sent"].as_u64().unwrap_or(0))
}

/* ---------- pairing ---------- */

/// Starts a pairing: the address the QR code carries (fragment only: nothing of it reaches a server
/// in a URL) and the QR code itself as SVG.
pub async fn start_pairing() -> Result<Value, String> {
    let (token, secret, until) = (b64(&random32()), random32(), now() + 600);
    let s = load();
    if s.devices.len() >= 10 {
        return Err("ten phones are paired already: remove one first".into());
    }
    configure(&s, Some((&token, until))).await?;
    *PENDING.lock().unwrap() = Some(Pending { token: token.clone(), secret, until });
    let url = format!("{}/m/#c={}&t={}&s={}&k={}&d={}", relay(), channel()?, token, b64(&secret), public_key()?, drop_key()?);
    let svg = qrcode::QrCode::new(url.as_bytes()).map(|q| q.render::<qrcode::render::svg::Color>().min_dimensions(240, 240).quiet_zone(true).build()).map_err(|e| e.to_string())?;
    Ok(json!({ "url": url, "svg": svg, "until": until }))
}

/// A phone's hello: sealed to this Zetlyn; it names the phone's keys and proves it saw the secret.
fn hello(sealed: &str) -> Result<Device, String> {
    let plain = open_web(&keys()?.drop, sealed)?;
    let h: Value = serde_json::from_slice(&plain).map_err(|_| "not a hello")?;
    let (key, drop) = (h["key"].as_str().unwrap_or(""), h["drop"].as_str().unwrap_or(""));
    if unb64(key).is_none_or(|k| k.len() != 32) || unb64(drop).is_none_or(|k| k.len() != 32) {
        return Err("a hello names the phone's keys".into());
    }
    let mut pending = PENDING.lock().unwrap();
    let p = pending.as_ref().filter(|p| p.until >= now()).ok_or("no pairing is waiting")?;
    if h["proof"].as_str() != Some(hmac(&p.secret, format!("pair\n{key}\n{drop}").as_bytes()).as_str()) {
        return Err("the phone did not see this pairing's QR code".into());
    }
    let _ = &p.token;
    *pending = None;
    let name: String = h["name"].as_str().unwrap_or("A phone").chars().filter(|c| !c.is_control()).take(40).collect();
    Ok(Device { key: key.into(), drop: drop.into(), name: if name.trim().is_empty() { "A phone".into() } else { name }, mode: String::new(), paired_at: 0, last_seen: now() })
}

/// You allow a phone that asked, to watch or to decide; the relay is told, the phone too.
pub async fn allow(key: &str, mode: &str) -> Result<(), String> {
    if !matches!(mode, "watch" | "decide") {
        return Err("watch or decide".into());
    }
    let (s, d) = {
        let _g = LOCK.lock().unwrap();
        let mut s = load();
        let i = s.asking.iter().position(|d| d.key == key).ok_or("this phone is not asking")?;
        let mut d = s.asking.remove(i);
        d.mode = mode.into();
        d.paired_at = now();
        s.devices.retain(|x| x.key != key);
        s.devices.push(d.clone());
        save(&s)?;
        (s, d)
    };
    configure(&s, None).await?;
    reply(&d, "pair", json!({ "paired": true, "mode": mode })).await
}

pub fn refuse(key: &str) -> Result<(), String> {
    let _g = LOCK.lock().unwrap();
    let mut s = load();
    s.asking.retain(|d| d.key != key);
    save(&s)
}

pub async fn set_mode(key: &str, mode: &str) -> Result<(), String> {
    if !matches!(mode, "watch" | "decide") {
        return Err("watch or decide".into());
    }
    let _g = LOCK.lock().unwrap();
    let mut s = load();
    let d = s.devices.iter_mut().find(|d| d.key == key).ok_or("no such phone")?;
    d.mode = mode.into();
    save(&s)
}

/// Removes a phone: the relay refuses it from now on, and what waited for it is gone there.
pub async fn remove(key: &str) -> Result<(), String> {
    let s = {
        let _g = LOCK.lock().unwrap();
        let mut s = load();
        s.devices.retain(|d| d.key != key);
        save(&s)?;
        s
    };
    configure(&s, None).await
}

/// How long messages wait at the relay while this computer is off: `live` or `keep`.
pub async fn set_keep(keep: &str) -> Result<(), String> {
    if !matches!(keep, "live" | "keep") {
        return Err("live or keep".into());
    }
    let s = {
        let _g = LOCK.lock().unwrap();
        let mut s = load();
        s.keep = keep.into();
        save(&s)?;
        s
    };
    if s.devices.is_empty() { Ok(()) } else { configure(&s, None).await }
}

/// The settings page's view.
pub fn status() -> Value {
    let s = load();
    let pending = PENDING.lock().unwrap().as_ref().map(|p| p.until).filter(|u| *u >= now());
    json!({ "relay": relay(), "keep": s.keep, "devices": s.devices, "asking": s.asking, "pairing_until": pending })
}

/* ---------- what a phone asks ---------- */

/// Messages a phone sent, already done (against a relay that sends an old one again).
static SEEN: Mutex<Vec<String>> = Mutex::new(Vec::new());

async fn handle(z: &Zetlyn, d: &Device, sealed: &str) -> Result<(), String> {
    let outer: Value = serde_json::from_slice(&open_web(&keys()?.drop, sealed)?).map_err(|_| "not a message")?;
    let msg = outer["msg"].as_str().unwrap_or("");
    let vk = VerifyingKey::from_bytes(&unb64(&d.key).and_then(|k| k.try_into().ok()).ok_or("not a key")?).map_err(|_| "not a key")?;
    let sig = ed25519_dalek::Signature::from_slice(&unb64(outer["sig"].as_str().unwrap_or("")).unwrap_or_default()).map_err(|_| "not signed")?;
    vk.verify(msg.as_bytes(), &sig).map_err(|_| "not signed by this phone")?;
    let m: Value = serde_json::from_str(msg).map_err(|_| "not a message")?;
    let id = m["id"].as_str().unwrap_or("").to_string();
    if id.is_empty() || (now() - m["time"].as_i64().unwrap_or(0)).abs() > 600 {
        return Err("an old message".into());
    }
    {
        let mut seen = SEEN.lock().unwrap();
        if seen.contains(&id) {
            return Err("seen before".into());
        }
        seen.push(id.clone());
        let skip = seen.len().saturating_sub(500);
        seen.drain(..skip);
    }
    let body = match act(z, d, m["op"].as_str().unwrap_or(""), &m["args"]).await {
        Ok(v) => json!({ "ok": true, "data": v }),
        Err(e) => json!({ "ok": false, "error": e }),
    };
    reply(d, &id, body).await
}

/// What a phone may ask: reading when it watches; deciding too when it decides; nothing else.
async fn act(z: &Zetlyn, d: &Device, op: &str, args: &Value) -> Result<Value, String> {
    let e = |x: kernable::BoxError| x.to_string();
    let decide = d.mode == "decide";
    let decided = |what: String| async move {
        crate::attention::record(z, "phone", &format!("{what} (on {})", d.name), "", "", "phone").await;
    };
    match op {
        "today" => {
            let s = crate::situation::situation(z).await.map_err(e)?;
            let needs: Vec<Value> = s["needs"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|n| json!({ "kind": n["kind"], "level": n["level"], "title": n["title"], "why": n["why"], "detail": n["detail"], "thing": n["refs"]["thing"], "item": n["refs"]["item"] }))
                .collect();
            Ok(json!({ "needs": needs, "close": s["close"], "next_date": s["next_date"], "was_off": s["was_off"], "counts": s["counts"], "mode": d.mode }))
        }
        "relief" => {
            let r = crate::relief::report(z, 2).await.map_err(e)?;
            Ok(r["weeks"].clone())
        }
        "ahead" => {
            let a = crate::situation::ahead(z).await.map_err(e)?;
            Ok(json!(a.into_iter().filter(|x| x.at != 0).take(30).map(|x| json!({ "when": x.when, "at": x.at, "title": x.title, "kind": x.kind, "note": x.note })).collect::<Vec<_>>()))
        }
        "done" | "later" | "answer" if !decide => Err("this phone may watch, not decide: allow it to decide on the computer (Settings → Your phone)".into()),
        "done" => {
            let id = args["thing"].as_str().unwrap_or("");
            let w = crate::world::get(z).await.map_err(e)?;
            let t = w.things.get(id).ok_or("no such date")?;
            let state = crate::world::states(&t.kind).iter().find(|s| crate::world::FINISHED.contains(s)).ok_or("this cannot be marked done")?;
            crate::world::act(z, id, "state", &json!({ "state": state })).await.map_err(e)?;
            decided(format!("marked done: {}", t.name)).await;
            Ok(json!({ "state": state }))
        }
        "later" => {
            let id = args["thing"].as_str().unwrap_or("");
            let days = args["days"].as_i64().unwrap_or(3).clamp(1, 30);
            let name = crate::world::get(z).await.map_err(e)?.things.get(id).map(|t| t.name.clone()).ok_or("no such date")?;
            crate::world::act(z, id, "later", &json!({ "days": days })).await.map_err(e)?;
            decided(format!("put off by {days} day(s): {name}")).await;
            Ok(json!({ "days": days }))
        }
        "answer" => {
            let item = args["item"].as_str().unwrap_or("");
            let take = args["take"].as_bool().unwrap_or(false);
            crate::intake::answer(z, item, take, false).await.map_err(e)?;
            decided(format!("answered a question: {}", if take { "take it" } else { "not needed" })).await;
            Ok(json!({ "take": take }))
        }
        // Nothing else: never pay, sign or delete, nothing a phone was not meant to reach.
        _ => Err("a phone can read Today, the weekly report and Ahead, and decide dates and questions; nothing else".into()),
    }
}

/// Fetches what phones sent and answers it. Asks the relay only while a phone is paired or a
/// pairing waits: every 3 seconds after something happened, else every 15.
pub fn start(z: Zetlyn) {
    tokio::spawn(async move {
        let mut quiet = 0u32;
        loop {
            let waiting = PENDING.lock().unwrap().as_ref().is_some_and(|p| p.until >= now());
            let paired = !load().devices.is_empty();
            if !(waiting || paired) {
                tokio::time::sleep(Duration::from_secs(3)).await;
                continue;
            }
            let got = take_once(&z).await.unwrap_or(0);
            quiet = if got > 0 || waiting { 0 } else { quiet + 1 };
            tokio::time::sleep(Duration::from_secs(if quiet < 20 { 3 } else { 15 })).await;
        }
    });
}

async fn take_once(z: &Zetlyn) -> Result<usize, String> {
    let ch = channel()?;
    let t = signed_time();
    let sig = sign_lines("take", &ch, t, &[])?;
    let list = post(&format!("/api/ch/{ch}/take"), json!({ "time": t, "signature": sig })).await?;
    let mut n = 0;
    for m in list.as_array().into_iter().flatten() {
        n += 1;
        let sealed = m["sealed"].as_str().unwrap_or("");
        if m["kind"] == "pair" {
            if let Ok(d) = hello(sealed) {
                let _g = LOCK.lock().unwrap();
                let mut s = load();
                s.asking.retain(|x| x.key != d.key);
                s.asking.push(d);
                let _ = save(&s);
            }
            continue;
        }
        let from = m["from"].as_str().unwrap_or("");
        let Some(d) = load().devices.into_iter().find(|d| d.key == from) else { continue };
        {
            let _g = LOCK.lock().unwrap();
            let mut s = load();
            if let Some(x) = s.devices.iter_mut().find(|x| x.key == from) {
                x.last_seen = now();
            }
            let _ = save(&s);
        }
        let _ = handle(z, &d, sealed).await;
    }
    Ok(n)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hmac_is_rfc_2104() {
        // RFC 4231 test case 2 has a short key; here: a 32-byte key, checked against Python's hmac.
        let key = [0x0bu8; 32];
        assert_eq!(hmac(&key, b"Hi There"), "198a607eb44bfbc69903a0f1cf2bbdc5ba0aa3f3d9ae3c1c7a3b1696a0b68cf7");
    }
}
