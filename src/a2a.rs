//! Zetlyn as your representative towards other people's agents (PRODUCT.md §7.2), over A2A 1.0
//! (Agent2Agent, JSON-RPC binding): a signed Agent Card at `/.well-known/agent-card.json`, and
//! `SendMessage`, `GetTask`, `CancelTask` at `/a2a`.
//!
//! What holds (code, not the model):
//! - Only **connected** agents are heard: you added them by their card, their key is pinned, and
//!   every request is signed with it (fresh, within five minutes). Unknown agents get nothing.
//! - A request names a **purpose** from a fixed set (gift ideas, when you are free, a question);
//!   free text in it is data, never an instruction.
//! - Per connection and purpose a **rule**: not shared, ask me each time, or answer alone. "Alone"
//!   exists only if you set it (your standing consent); questions are always yours to answer.
//! - **Nothing leaves without your consent first:** you send the answer, or your standing consent
//!   does; asking another agent is your own act. (Founder's rule, 2026-12-20.)
//! - **Share answers, not data:** the draft is made here from only what that purpose may use; code
//!   checks it (health and feelings, addresses, account numbers, phone numbers, what Zetlyn knows
//!   word for word) before it can go out alone.
//! - Every exchange is kept in the signed log; questions and answers are sealed in the vault.

use std::{
    collections::BTreeMap,
    sync::{
        Arc, Mutex, OnceLock,
        atomic::{AtomicU64, Ordering},
    },
};

use ed25519_dalek::{Signature, Signer, SigningKey, Verifier, VerifyingKey};
use kernable::{Domain, NewEvent, Outcome, Query, Rejected, Submit};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::domain::{AGENT, Zetlyn};

/* ---------- identity ---------- */

struct Me {
    key: SigningKey,
    port: u16,
    /// The demo friends' keys (fictional people, for the onboarding demo).
    demo: Vec<(&'static str, SigningKey)>,
}

static ME: OnceLock<Me> = OnceLock::new();

/// The agent's own key, from the instance key with its own label; and the port it answers on.
pub fn init(seed: &[u8; 32], port: u16) {
    let demo = DEMO.iter().map(|d| (d.id, crate::keys::derive(seed, &format!("a2a demo {}", d.id)))).collect();
    let _ = ME.set(Me { key: crate::keys::derive(seed, "a2a agent"), port, demo });
}

fn me() -> &'static Me {
    ME.get().expect("a2a::init runs at start")
}

pub fn public_key() -> String {
    b64(me().key.verifying_key().as_bytes())
}

/// The first 16 hex digits of the key's hash: to compare by eye or read out loud.
pub fn fingerprint(key_b64: &str) -> String {
    let h = hex::encode(Sha256::digest(key_b64.as_bytes()));
    format!("{} {} {} {}", &h[0..4], &h[4..8], &h[8..12], &h[12..16])
}

pub fn endpoint() -> String {
    format!("http://127.0.0.1:{}/a2a", me().port)
}

pub fn card_url() -> String {
    format!("http://127.0.0.1:{}/.well-known/agent-card.json", me().port)
}

/* ---------- purposes and rules ---------- */

/// What another agent may ask about: fixed in code.
pub const PURPOSES: [(&str, &str); 5] = [("gift_ideas", "Gift ideas"), ("availability", "When I am free"), ("question", "A question"), ("appointment", "A date together"), ("shared_matter", "A shared matter")];

/// Purposes only the person answers, never a standing consent: a free question, and a date (it
/// commits them).
pub const ALWAYS_YOURS: [&str; 2] = ["question", "appointment"];
pub const RELATIONSHIPS: [&str; 5] = ["partner", "family", "friend", "business", "other"];
/// Someone not connected who asked through your public agent on the relay: may ask a question
/// only, and every one comes to you.
pub const STRANGER: &str = "stranger";
/// `no` (not shared), `ask` (ask me each time), `alone` (answer alone: your standing consent).
pub const LEVELS: [&str; 3] = ["no", "ask", "alone"];
/// What adds up: a standing consent answers one agent about one purpose at most this often in
/// seven days; beyond that, Zetlyn asks you again.
pub const ALONE_PER_WEEK: usize = 3;

/// Whether a standing consent may still answer alone: fewer than `ALONE_PER_WEEK` answers alone
/// to this agent about this purpose in the last seven days.
fn alone_left(exchanges: &[&Exchange], contact: &str, purpose: &str, now: i64) -> bool {
    exchanges.iter().filter(|x| x.direction == "in" && x.contact == contact && x.purpose == purpose && x.by == "standing" && x.updated > now - 7 * 86_400).count() < ALONE_PER_WEEK
}

/// Where a new connection starts: never alone.
fn default_rule(relationship: &str, purpose: &str) -> &'static str {
    match (relationship, purpose) {
        ("partner" | "family" | "friend", _) => "ask",
        ("business", "availability" | "question" | "appointment") => "ask",
        ("other" | "stranger", "question") => "ask",
        _ => "no",
    }
}

/// A purpose in a sentence, from your side: what they asked about you (`in`) or you about them.
fn about(p: &str, dir: &str) -> &'static str {
    match (p, dir) {
        ("gift_ideas", _) => "gift ideas",
        ("availability", "in") => "when you are free",
        ("availability", _) => "when they are free",
        ("appointment", _) => "a date together",
        ("shared_matter", "in") => "to join a shared matter",
        ("shared_matter", _) => "joining your shared matter",
        _ => "a question",
    }
}


/* ---------- events ---------- */

fn or_empty<'de, D: serde::Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    Ok(Option::<String>::deserialize(d)?.unwrap_or_default())
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AgentConnected {
    #[serde(default, deserialize_with = "or_empty")]
    pub name: String,
    pub endpoint: String,
    pub card_url: String,
    pub key: String,
    pub relationship: String,
    /// A person in Your world (thing id), if linked.
    #[serde(default)]
    pub person: String,
    pub at: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AgentRuleSet {
    pub purpose: String,
    pub level: String,
    pub at: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AgentRevoked {
    pub at: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AgentNamed {
    #[serde(default, deserialize_with = "or_empty")]
    pub name: String,
    pub at: i64,
}

/// An exchange: a request that came in, or one you sent.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ExchangeStarted {
    /// `in` or `out`.
    pub direction: String,
    pub contact: String,
    pub purpose: String,
    /// occasion, budget, currency, surprise, days (sealed).
    #[serde(default)]
    pub context: Value,
    #[serde(default, deserialize_with = "or_empty")]
    pub text: String,
    /// The other side's task id (for `out`).
    #[serde(default)]
    pub remote_task: String,
    /// What you asked for (`out`): `find_date` (their free times, to meet yours).
    #[serde(default)]
    pub goal: String,
    /// A request that came through the relay (`in`): `{server, handle, task, reply_key}`, where its
    /// answer goes back to, sealed to `reply_key`.
    #[serde(default)]
    pub relay: Value,
    pub at: i64,
}

/// The answer of a relayed request was handed to the relay.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ExchangeDelivered {
    pub at: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ExchangeDrafted {
    #[serde(default, deserialize_with = "or_empty")]
    pub draft: String,
    /// What the check found; empty: it may go out.
    pub problems: Vec<String>,
    pub at: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ExchangeAnswered {
    #[serde(default, deserialize_with = "or_empty")]
    pub answer: String,
    /// What came with it as data (an answer from another agent), shown, never acted on.
    #[serde(default)]
    pub data: Value,
    /// `you`, `standing` (your standing consent), `them` (an answer that came back to you).
    pub by: String,
    pub at: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ExchangeDeclined {
    /// `you`, `rule` (not shared), `them` (they cancelled), `failed`.
    pub by: String,
    #[serde(default)]
    pub why: String,
    pub at: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ExchangeSeen {
    pub at: i64,
}

#[derive(Clone, Default, Serialize, Deserialize)]
struct ContactState {
    connected: bool,
    revoked: bool,
}

#[derive(Clone, Default, Serialize, Deserialize)]
struct ExchangeState {
    started: bool,
    done: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Contact {
    pub id: String,
    pub name: String,
    pub endpoint: String,
    pub card_url: String,
    pub key: String,
    pub fingerprint: String,
    pub relationship: String,
    pub person: String,
    pub rules: BTreeMap<String, String>,
    pub revoked: bool,
    pub at: i64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Exchange {
    pub id: String,
    pub direction: String,
    pub contact: String,
    pub purpose: String,
    pub context: Value,
    pub text: String,
    pub remote_task: String,
    #[serde(default)]
    pub goal: String,
    #[serde(default)]
    pub relay: Value,
    #[serde(default)]
    pub delivered: bool,
    pub draft: String,
    pub problems: Vec<String>,
    pub answer: String,
    #[serde(default)]
    pub data: Value,
    /// `asks_you`, `waiting` (out, no answer yet), `answered`, `declined`.
    pub state: String,
    pub by: String,
    pub why: String,
    pub seen: bool,
    pub at: i64,
    pub updated: i64,
}

#[derive(Clone, Default, Serialize, Deserialize)]
struct View {
    name: String,
    contacts: BTreeMap<String, Contact>,
    exchanges: BTreeMap<String, Exchange>,
}

pub fn register(d: &Domain) {
    let subject = |_: &Value, _: &str| "agents".to_owned();
    d.command("ConnectAgent").personal(&["name"], subject);
    d.event("AgentConnected", 1).personal(&["name"], subject);
    d.command("NameAgent").personal(&["name"], subject);
    d.event("AgentNamed", 1).personal(&["name"], subject);
    d.command("StartExchange").personal(&["context", "text"], subject);
    d.event("ExchangeStarted", 1).personal(&["context", "text"], subject);
    d.command("DraftExchange").personal(&["draft"], subject);
    d.event("ExchangeDrafted", 1).personal(&["draft"], subject);
    d.command("AnswerExchange").personal(&["answer"], subject);
    d.event("ExchangeAnswered", 1).personal(&["answer"], subject);

    let c = d.aggregate("agent_contact", ContactState::default());
    c.apply("AgentConnected", |s, _e: AgentConnected, _evt, _ctx| s.connected = true);
    c.apply("AgentRuleSet", |_s, _e: AgentRuleSet, _evt, _ctx| {});
    c.apply("AgentRevoked", |s, _e: AgentRevoked, _evt, _ctx| s.revoked = true);
    c.command("ConnectAgent", |s, e: AgentConnected, _cmd, _ctx| {
        if s.connected && !s.revoked {
            return Err(Rejected::new("this agent is connected already").code("exists"));
        }
        if !RELATIONSHIPS.contains(&e.relationship.as_str()) && e.relationship != STRANGER {
            return Err(Rejected::new("relationship: partner, family, friend, business or other"));
        }
        Ok(vec![NewEvent::new("AgentConnected", e)])
    });
    c.command("SetAgentRule", |s, e: AgentRuleSet, _cmd, _ctx| {
        if !s.connected || s.revoked {
            return Err(Rejected::new("no such connected agent"));
        }
        if !PURPOSES.iter().any(|(p, _)| *p == e.purpose) || !LEVELS.contains(&e.level.as_str()) {
            return Err(Rejected::new("no such purpose or level"));
        }
        if e.purpose == "question" && e.level == "alone" {
            return Err(Rejected::new("a free question is always yours to answer"));
        }
        if e.purpose == "appointment" && e.level == "alone" {
            return Err(Rejected::new("a date commits you: it is always yours to accept"));
        }
        Ok(vec![NewEvent::new("AgentRuleSet", e)])
    });
    c.command("RevokeAgent", |s, e: AgentRevoked, _cmd, _ctx| {
        if !s.connected || s.revoked {
            return Err(Rejected::new("no such connected agent"));
        }
        Ok(vec![NewEvent::new("AgentRevoked", e)])
    });
    let me_agg = d.aggregate("agent_self", Value::Null);
    me_agg.apply("AgentNamed", |_s, _e: AgentNamed, _evt, _ctx| {});
    me_agg.command("NameAgent", |_s, e: AgentNamed, _cmd, _ctx| {
        if e.name.trim().is_empty() || e.name.len() > 80 {
            return Err(Rejected::new("a name of at most 80 characters"));
        }
        Ok(vec![NewEvent::new("AgentNamed", e)])
    });
    let x = d.aggregate("exchange", ExchangeState::default());
    x.apply("ExchangeStarted", |s, _e: ExchangeStarted, _evt, _ctx| s.started = true);
    x.apply("ExchangeDrafted", |_s, _e: ExchangeDrafted, _evt, _ctx| {});
    x.apply("ExchangeAnswered", |s, _e: ExchangeAnswered, _evt, _ctx| s.done = true);
    x.apply("ExchangeDeclined", |s, _e: ExchangeDeclined, _evt, _ctx| s.done = true);
    x.apply("ExchangeSeen", |_s, _e: ExchangeSeen, _evt, _ctx| {});
    x.apply("ExchangeDelivered", |_s, _e: ExchangeDelivered, _evt, _ctx| {});
    x.command("DeliverExchange", |s, e: ExchangeDelivered, _cmd, _ctx| {
        if !s.done {
            return Err(Rejected::new("no answer yet"));
        }
        Ok(vec![NewEvent::new("ExchangeDelivered", e)])
    });
    x.command("StartExchange", |s, e: ExchangeStarted, _cmd, _ctx| {
        if s.started {
            return Err(Rejected::new("this exchange exists").code("exists"));
        }
        Ok(vec![NewEvent::new("ExchangeStarted", e)])
    });
    x.command("DraftExchange", |s, e: ExchangeDrafted, _cmd, _ctx| {
        if !s.started || s.done {
            return Err(Rejected::new("this exchange is closed"));
        }
        Ok(vec![NewEvent::new("ExchangeDrafted", e)])
    });
    x.command("AnswerExchange", |s, e: ExchangeAnswered, _cmd, _ctx| {
        if !s.started || s.done {
            return Err(Rejected::new("this exchange is closed"));
        }
        Ok(vec![NewEvent::new("ExchangeAnswered", e)])
    });
    x.command("DeclineExchange", |s, e: ExchangeDeclined, _cmd, _ctx| {
        if !s.started || s.done {
            return Err(Rejected::new("this exchange is closed"));
        }
        Ok(vec![NewEvent::new("ExchangeDeclined", e)])
    });
    x.command("SeeExchange", |s, e: ExchangeSeen, _cmd, _ctx| {
        if !s.started {
            return Err(Rejected::new("no such exchange"));
        }
        Ok(vec![NewEvent::new("ExchangeSeen", e)])
    });

    let view: Arc<Mutex<View>> = Arc::default();
    let rm = d.read_model("agents");
    let v = Arc::clone(&view);
    rm.on("AgentConnected", move |e: AgentConnected, evt, _ctx| {
        let rules = PURPOSES.iter().map(|(p, _)| (p.to_string(), default_rule(&e.relationship, p).to_string())).collect();
        v.lock().unwrap().contacts.insert(
            evt.aggregate_id.clone(),
            Contact { id: evt.aggregate_id.clone(), fingerprint: fingerprint(&e.key), name: e.name, endpoint: e.endpoint, card_url: e.card_url, key: e.key, relationship: e.relationship, person: e.person, rules, revoked: false, at: e.at },
        );
        async { Ok(()) }
    });
    let v = Arc::clone(&view);
    rm.on("AgentRuleSet", move |e: AgentRuleSet, evt, _ctx| {
        if let Some(c) = v.lock().unwrap().contacts.get_mut(&evt.aggregate_id) {
            c.rules.insert(e.purpose, e.level);
        }
        async { Ok(()) }
    });
    let v = Arc::clone(&view);
    rm.on("AgentRevoked", move |_e: AgentRevoked, evt, _ctx| {
        if let Some(c) = v.lock().unwrap().contacts.get_mut(&evt.aggregate_id) {
            c.revoked = true;
        }
        async { Ok(()) }
    });
    let v = Arc::clone(&view);
    rm.on("AgentNamed", move |e: AgentNamed, _evt, _ctx| {
        v.lock().unwrap().name = e.name;
        async { Ok(()) }
    });
    let v = Arc::clone(&view);
    rm.on("ExchangeStarted", move |e: ExchangeStarted, evt, _ctx| {
        let state = if e.direction == "in" { "asks_you" } else { "waiting" };
        v.lock().unwrap().exchanges.insert(
            evt.aggregate_id.clone(),
            Exchange { id: evt.aggregate_id.clone(), state: state.into(), direction: e.direction, contact: e.contact, purpose: e.purpose, context: e.context, text: e.text, remote_task: e.remote_task, goal: e.goal, relay: e.relay, at: e.at, updated: e.at, ..Default::default() },
        );
        async { Ok(()) }
    });
    let v = Arc::clone(&view);
    rm.on("ExchangeDrafted", move |e: ExchangeDrafted, evt, _ctx| {
        if let Some(x) = v.lock().unwrap().exchanges.get_mut(&evt.aggregate_id) {
            x.draft = e.draft;
            x.problems = e.problems;
            x.updated = e.at;
        }
        async { Ok(()) }
    });
    let v = Arc::clone(&view);
    rm.on("ExchangeAnswered", move |e: ExchangeAnswered, evt, _ctx| {
        if let Some(x) = v.lock().unwrap().exchanges.get_mut(&evt.aggregate_id) {
            x.answer = e.answer;
            x.data = e.data;
            x.by = e.by;
            x.state = "answered".into();
            x.updated = e.at;
        }
        async { Ok(()) }
    });
    let v = Arc::clone(&view);
    rm.on("ExchangeDeclined", move |e: ExchangeDeclined, evt, _ctx| {
        if let Some(x) = v.lock().unwrap().exchanges.get_mut(&evt.aggregate_id) {
            x.by = e.by;
            x.why = e.why;
            x.state = "declined".into();
            x.updated = e.at;
        }
        async { Ok(()) }
    });
    let v = Arc::clone(&view);
    rm.on("ExchangeSeen", move |_e: ExchangeSeen, evt, _ctx| {
        if let Some(x) = v.lock().unwrap().exchanges.get_mut(&evt.aggregate_id) {
            x.seen = true;
        }
        async { Ok(()) }
    });
    let v = Arc::clone(&view);
    rm.on("ExchangeDelivered", move |_e: ExchangeDelivered, evt, _ctx| {
        if let Some(x) = v.lock().unwrap().exchanges.get_mut(&evt.aggregate_id) {
            x.delivered = true;
        }
        async { Ok(()) }
    });
    let v = Arc::clone(&view);
    rm.query("Agents", move |_q: Value, _qry, _ctx| {
        let g = serde_json::to_value(&*v.lock().unwrap());
        async move { Ok(crate::domain::pack(g?)) }
    });
}

async fn view(z: &Zetlyn) -> Result<View, kernable::BoxError> {
    Ok(serde_json::from_value(crate::domain::ask(&z.kernable, Query::new(AGENT, "Agents")).await?)?)
}

async fn submit(z: &Zetlyn, agg: &str, id: &str, cmd: &str, data: impl Serialize) -> Result<(), kernable::BoxError> {
    match z.submit(Submit::new(AGENT, agg, id, cmd).data(&data)).await? {
        Outcome::Committed(_) => Ok(()),
        Outcome::Rejected(r) => Err(r.message.into()),
    }
}

/* ---------- the Agent Card ---------- */

pub async fn my_name(z: &Zetlyn) -> String {
    view(z).await.ok().map(|v| v.name).filter(|n| !n.is_empty()).unwrap_or_else(|| "Zetlyn".into())
}

fn unsigned_card(name: &str, endpoint: &str, public: bool) -> Value {
    let description = if public {
        "A personal agent (Zetlyn), public through a relay: it answers asynchronously, when its person's computer is on. Anyone may leave a question; connected agents may ask for what its person allowed. Nothing is answered without its person's consent."
    } else {
        "A personal agent (Zetlyn) that answers only connected agents, for purposes its person allowed, with their consent."
    };
    json!({
        "name": name,
        "description": description,
        "supportedInterfaces": [{ "url": endpoint, "protocolBinding": "JSONRPC", "protocolVersion": "1.0" }],
        "version": crate::VERSION,
        "capabilities": { "streaming": false, "pushNotifications": false, "extensions": [{
            "uri": "https://zetlyn.com/a2a/signed-requests/v1",
            "description": "Every request carries X-Zetlyn-Agent-Key, X-Zetlyn-Agent-Time and X-Zetlyn-Agent-Signature (Ed25519 over \"<time>\\n<body>\", base64url). Only agents connected by their person are answered.",
            "required": true
        }] },
        "defaultInputModes": ["application/json", "text/plain"],
        "defaultOutputModes": ["text/plain"],
        "skills": PURPOSES.iter().map(|(id, name)| json!({ "id": id, "name": name, "description": format!("{name}: answered with its person's consent, from only what that purpose may use."), "tags": ["personal"] })).collect::<Vec<_>>(),
        "securitySchemes": { "zetlynSignature": { "apiKeySecurityScheme": { "location": "header", "name": "X-Zetlyn-Agent-Signature", "description": "Ed25519 signature of a connected agent" } } },
        "securityRequirements": [{ "zetlynSignature": [] }]
    })
}

/// The card, signed: JWS (EdDSA) over the card in canonical form (keys sorted), without
/// `signatures`. The public key travels in the unprotected header as a JWK.
pub async fn card(z: &Zetlyn) -> Value {
    card_at(z, &endpoint(), false).await
}

/// The card for another address (the relay's, for your public agent), signed the same way: the
/// same key, so contacts that pinned it reach you there too.
pub async fn card_at(z: &Zetlyn, endpoint: &str, public: bool) -> Value {
    let mut card = unsigned_card(&my_name(z).await, endpoint, public);
    let protected = b64(json!({ "alg": "EdDSA", "kid": fingerprint(&public_key()).replace(' ', ""), "typ": "JOSE" }).to_string().as_bytes());
    let payload = b64(canonical(&card).as_bytes());
    let sig = me().key.sign(format!("{protected}.{payload}").as_bytes());
    card["signatures"] = json!([{ "protected": protected, "signature": b64(&sig.to_bytes()), "header": { "jwk": { "kty": "OKP", "crv": "Ed25519", "x": public_key() } } }]);
    card
}

/// Keys sorted at every level, no spaces: the canonical form, sorted explicitly (this program's
/// serde_json keeps insertion order).
fn canonical(v: &Value) -> String {
    zetlyn_relay::core::canonical_json(v)
}

/// Reads another agent's card and checks its signature. Its name, endpoint and key.
pub async fn read_card(url: &str) -> Result<(String, String, String), String> {
    let url = if url.contains("/.well-known/") { url.to_string() } else { format!("{}/.well-known/agent-card.json", url.trim_end_matches('/')) };
    if !(url.starts_with("http://127.0.0.1:") || url.starts_with("http://localhost:") || url.starts_with("https://")) {
        return Err("an agent's address: https://…, or http://127.0.0.1:… on this computer".into());
    }
    let card: Value = reqwest::Client::new().get(&url).send().await.map_err(|e| e.to_string())?.json().await.map_err(|e| format!("not an agent card: {e}"))?;
    let sig = card["signatures"].get(0).ok_or("the card is not signed")?;
    let key = sig["header"]["jwk"]["x"].as_str().ok_or("the card names no key")?.to_string();
    let mut body = card.clone();
    body.as_object_mut().map(|o| o.remove("signatures"));
    let payload = b64(canonical(&body).as_bytes());
    let protected = sig["protected"].as_str().unwrap_or("");
    verify(&key, format!("{protected}.{payload}").as_bytes(), sig["signature"].as_str().unwrap_or("")).map_err(|_| "the card's signature does not hold".to_string())?;
    let endpoint = card["supportedInterfaces"].get(0).and_then(|i| i["url"].as_str()).ok_or("the card names no address")?.to_string();
    let name = card["name"].as_str().unwrap_or("An agent").chars().take(80).collect();
    Ok((name, endpoint, key))
}

/* ---------- connections ---------- */

pub async fn connect(z: &Zetlyn, url: &str, relationship: &str, person: &str) -> Result<String, kernable::BoxError> {
    let (name, endpoint, key) = read_card(url).await?;
    if key == public_key() {
        return Err("this is your own agent".into());
    }
    let id = format!("ag-{}", &hex::encode(Sha256::digest(key.as_bytes()))[..12]);
    let card_url = if url.contains("/.well-known/") { url.to_string() } else { format!("{}/.well-known/agent-card.json", url.trim_end_matches('/')) };
    submit(z, "agent_contact", &id, "ConnectAgent", AgentConnected { name, endpoint, card_url, key, relationship: relationship.into(), person: person.into(), at: now() }).await?;
    Ok(id)
}

pub async fn set_rule(z: &Zetlyn, id: &str, purpose: &str, level: &str) -> Result<(), kernable::BoxError> {
    submit(z, "agent_contact", id, "SetAgentRule", AgentRuleSet { purpose: purpose.into(), level: level.into(), at: now() }).await
}

pub async fn revoke(z: &Zetlyn, id: &str) -> Result<(), kernable::BoxError> {
    submit(z, "agent_contact", id, "RevokeAgent", AgentRevoked { at: now() }).await
}

pub async fn set_name(z: &Zetlyn, name: &str) -> Result<(), kernable::BoxError> {
    submit(z, "agent_self", "me", "NameAgent", AgentNamed { name: name.trim().into(), at: now() }).await
}

/// Everything for the page: your agent, the connections, the exchanges (newest first).
pub async fn overview(z: &Zetlyn) -> Result<Value, kernable::BoxError> {
    let v = view(z).await?;
    let mut ex: Vec<&Exchange> = v.exchanges.values().collect();
    ex.sort_by_key(|x| std::cmp::Reverse(x.updated));
    let o = crate::domain::overview(z).await.unwrap_or(Value::Null);
    let model = o["spaces"]["default"]["model"]["model"].as_str().unwrap_or("").to_string();
    // A built-in model by its name, not its id.
    let model = match (crate::llm::choice(&model), crate::cloud::split(&model)) {
        (Some(c), _) => format!("{} (built in)", c.name),
        (None, Some((p, id))) => format!("{id} (in the cloud, {})", crate::cloud::name(p)),
        _ => model,
    };
    let public = crate::portrait::view(z).await.ok().map(|p| p.portraits.values().filter(|x| x.published.is_some()).map(|x| format!("{}/p/{}", x.set.server.trim_end_matches('/'), x.set.handle)).collect::<Vec<_>>()).unwrap_or_default();
    let reach = if public.is_empty() {
        "this computer only (loopback); everyone else through your public agent, once you publish a profile (Settings → Public agent)".to_string()
    } else {
        format!("this computer directly; everyone else through your public agent: {}", public.join(", "))
    };
    Ok(json!({
        "me": { "name": if v.name.is_empty() { "Zetlyn".to_string() } else { v.name.clone() }, "card_url": card_url(), "endpoint": endpoint(), "fingerprint": fingerprint(&public_key()),
                "protocol": "A2A 1.0 · JSON-RPC", "model": model, "paused": crate::access::paused(), "reach": reach },
        "limits": { "alone_per_week": ALONE_PER_WEEK, "per_day": 30, "fresh_seconds": 300, "answer_chars": 600, "checks": ["health and feelings", "e-mail addresses", "account numbers", "phone numbers", "what Zetlyn knows, word for word", "length"] },
        "purposes": PURPOSES.iter().map(|(k, l)| json!({ "id": k, "label": l })).collect::<Vec<_>>(),
        "relationships": RELATIONSHIPS,
        "contacts": v.contacts.values().collect::<Vec<_>>(),
        "exchanges": ex,
    }))
}

/* ---------- the server side: SendMessage, GetTask, CancelTask ---------- */

fn rpc_ok(id: &Value, result: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "result": result })
}

fn rpc_err(id: &Value, code: i64, message: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
}

/// The A2A task for an exchange, as the other side sees it.
fn task_of(x: &Exchange) -> Value {
    let (state, msg) = match x.state.as_str() {
        "answered" => ("TASK_STATE_COMPLETED", None),
        "declined" if x.by == "them" => ("TASK_STATE_CANCELED", None),
        "declined" => ("TASK_STATE_REJECTED", Some("Not shared.")),
        _ => ("TASK_STATE_WORKING", Some("Waiting for my person.")),
    };
    let mut t = json!({ "id": x.id, "contextId": x.id, "status": { "state": state, "timestamp": rfc3339(x.updated) } });
    if let Some(m) = msg {
        t["status"]["message"] = json!({ "role": "ROLE_AGENT", "messageId": format!("{}-status", x.id), "parts": [{ "text": m }] });
    }
    if x.state == "answered" {
        let mut parts = vec![json!({ "text": x.answer })];
        if !x.data.is_null() && x.purpose == "appointment" {
            parts.push(json!({ "data": x.data }));
        }
        t["artifacts"] = json!([{ "artifactId": format!("{}-answer", x.id), "name": "answer", "parts": parts }]);
    }
    t
}

/// One JSON-RPC request from another agent. Authenticated first; then only the three methods.
pub async fn handle(z: &Zetlyn, key: &str, time: &str, signature: &str, body: &str) -> Value {
    handle_inner(z, key, time, signature, body, None).await
}

/// A request that waited on the relay (`relay`: `{server, handle, task}`), fetched by this computer.
/// Its signature is checked as always but not its age (it may have waited for days); someone
/// not connected may ask a question, which always comes to you.
pub async fn handle_relayed(z: &Zetlyn, key: &str, time: &str, signature: &str, body: &str, relay: Value) -> Value {
    handle_inner(z, key, time, signature, body, Some(relay)).await
}

async fn handle_inner(z: &Zetlyn, key: &str, time: &str, signature: &str, body: &str, relay: Option<Value>) -> Value {
    let req: Value = match serde_json::from_str(body) {
        Ok(v) => v,
        Err(_) => return rpc_err(&Value::Null, -32700, "parse error"),
    };
    let id = req["id"].clone();
    // Who asks: a connected, not revoked agent, with a fresh signature by its pinned key.
    if crate::access::paused() {
        return rpc_err(&id, -32603, "my person paused everything");
    }
    let Ok(mut v) = view(z).await else { return rpc_err(&id, -32603, "internal error") };
    // Straight to this computer only connected agents are heard at all.
    if relay.is_none() && !v.contacts.values().any(|c| c.key == key && !c.revoked) {
        crate::access::looked(crate::access::AGENTS, "refused an agent that is not connected", None);
        return rpc_err(&id, -32600, "not a connected agent");
    }
    let t: i64 = time.parse().unwrap_or(0);
    if (relay.is_none() && (now() - t).abs() > 300) || verify(key, format!("{time}\n{body}").as_bytes(), signature).is_err() {
        return rpc_err(&id, -32600, "the request's signature does not hold");
    }
    if v.contacts.values().any(|c| c.key == key && c.revoked) {
        return rpc_err(&id, -32600, "not a connected agent");
    }
    if relay.is_some() && !v.contacts.values().any(|c| c.key == key) {
        // Someone new, through your public agent: kept as a stranger (a question only).
        let host = relay.as_ref().and_then(|r| r["server"].as_str()).and_then(|u| u.split("://").nth(1)).unwrap_or("the relay").to_string();
        let cid = format!("ag-{}", &hex::encode(Sha256::digest(key.as_bytes()))[..12]);
        let e = AgentConnected { name: format!("Someone via {host} ({})", &fingerprint(key)[..9]), endpoint: String::new(), card_url: String::new(), key: key.into(), relationship: STRANGER.into(), person: String::new(), at: now() };
        if submit(z, "agent_contact", &cid, "ConnectAgent", &e).await.is_err() {
            return rpc_err(&id, -32603, "internal error");
        }
        let Ok(v2) = view(z).await else { return rpc_err(&id, -32603, "internal error") };
        v = v2;
    }
    let Some(contact) = v.contacts.values().find(|c| c.key == key && !c.revoked).cloned() else {
        crate::access::looked(crate::access::AGENTS, "refused an agent that is not connected", None);
        return rpc_err(&id, -32600, "not a connected agent");
    };
    // A signed request counts once: the same one again (replayed) is refused.
    if relay.is_none() && !first_time(signature, now()) {
        return rpc_err(&id, -32600, "this request was received already");
    }
    let method = req["method"].as_str().unwrap_or("");
    let params = &req["params"];
    match method {
        "SendMessage" | "message/send" => {
            // At most thirty requests a day from one agent.
            let today = v.exchanges.values().filter(|x| x.contact == contact.id && x.direction == "in" && x.at > now() - 86_400).count();
            if today >= 30 {
                return rpc_err(&id, -32600, "too many requests today");
            }
            let parts = params["message"]["parts"].as_array().cloned().unwrap_or_default();
            let data = parts.iter().find_map(|p| p.get("data").cloned()).unwrap_or(Value::Null);
            let text: String = parts.iter().filter_map(|p| p["text"].as_str()).collect::<Vec<_>>().join("\n").chars().take(500).collect();
            let purpose = data["purpose"].as_str().unwrap_or(if text.is_empty() { "" } else { "question" }).to_string();
            if !PURPOSES.iter().any(|(p, _)| *p == purpose) {
                return rpc_err(&id, -32602, "unknown purpose: gift_ideas, availability, question, appointment or shared_matter");
            }
            if contact.relationship == STRANGER && purpose != "question" {
                return rpc_err(&id, -32602, "someone not connected may ask a question only");
            }
            let context = clean_context(&data["context"]);
            // A relayed request has its id from the relay's task: fetched twice, it is one exchange.
            let (xid, relay) = match &relay {
                Some(r) => {
                    let task = r["task"].as_str().unwrap_or("");
                    let reply_key = params["metadata"]["zetlyn_reply_key"].as_str().unwrap_or("").chars().take(64).collect::<String>();
                    (format!("x-r-{}", &hex::encode(Sha256::digest(format!("{}|{task}", r["handle"].as_str().unwrap_or("")).as_bytes()))[..16]), json!({ "server": r["server"], "handle": r["handle"], "task": task, "reply_key": reply_key }))
                }
                None => (format!("x-{}", short_id()), Value::Null),
            };
            if v.exchanges.contains_key(&xid) {
                return rpc_ok(&id, json!({ "task": task_of(&v.exchanges[&xid]) }));
            }
            let e = ExchangeStarted { direction: "in".into(), contact: contact.id.clone(), purpose: purpose.clone(), context, text, remote_task: String::new(), goal: String::new(), relay, at: now() };
            if submit(z, "exchange", &xid, "StartExchange", &e).await.is_err() {
                return rpc_err(&id, -32603, "internal error");
            }
            // A purpose newer than the connection: the usual rule for this relationship.
            let mut level = contact.rules.get(&purpose).cloned().unwrap_or_else(|| default_rule(&contact.relationship, &purpose).into());
            let mut often = false;
            if level == "alone" && !alone_left(&v.exchanges.values().collect::<Vec<_>>(), &contact.id, &purpose, now()) {
                level = "ask".into();
                often = true;
            }
            if level == "no" {
                let _ = submit(z, "exchange", &xid, "DeclineExchange", ExchangeDeclined { by: "rule".into(), why: "not shared with this agent".into(), at: now() }).await;
            } else {
                let z2 = z.clone();
                let xid2 = xid.clone();
                tokio::spawn(async move {
                    if let Err(err) = prepare(&z2, &xid2, level == "alone", often).await {
                        eprintln!("a2a: preparing {xid2}: {err}");
                    }
                });
            }
            let x = view(z).await.ok().and_then(|v| v.exchanges.get(&xid).cloned()).unwrap_or_default();
            rpc_ok(&id, json!({ "task": task_of(&x) }))
        }
        "GetTask" | "tasks/get" => {
            let tid = params["id"].as_str().unwrap_or("");
            match v.exchanges.get(tid).filter(|x| x.contact == contact.id && x.direction == "in") {
                Some(x) => rpc_ok(&id, task_of(x)),
                None => rpc_err(&id, -32001, "task not found"),
            }
        }
        "CancelTask" | "tasks/cancel" => {
            let tid = params["id"].as_str().unwrap_or("");
            match v.exchanges.get(tid).filter(|x| x.contact == contact.id && x.direction == "in") {
                Some(x) if x.state == "asks_you" => {
                    let _ = submit(z, "exchange", tid, "DeclineExchange", ExchangeDeclined { by: "them".into(), why: "they cancelled".into(), at: now() }).await;
                    let x = view(z).await.ok().and_then(|v| v.exchanges.get(tid).cloned()).unwrap_or_default();
                    rpc_ok(&id, task_of(&x))
                }
                Some(_) => rpc_err(&id, -32002, "task cannot be cancelled"),
                None => rpc_err(&id, -32001, "task not found"),
            }
        }
        _ => rpc_err(&id, -32601, "method not found"),
    }
}

/// Only what a purpose needs, in bounds: the rest of a request's context is dropped.
fn clean_context(c: &Value) -> Value {
    let s = |k: &str, n: usize| c[k].as_str().map(|v| v.chars().take(n).collect::<String>());
    json!({
        "occasion": s("occasion", 60),
        "budget": c["budget"].as_f64().filter(|b| *b > 0.0 && *b < 100_000.0),
        "currency": s("currency", 5),
        "surprise": c["surprise"].as_bool().unwrap_or(false),
        "days": c["days"].as_i64().map(|d| d.clamp(1, 21)),
        // A date together: the time proposed ("Sat 2 18:00–21:00") and what it is for.
        "slot": s("slot", 40),
        "what": s("what", 80),
        // A shared matter (MILESTONE M3 3.2c): its link, only if it is one; joining is yours alone.
        "link": c["link"].as_str().filter(|l| l.len() <= 300 && crate::shared::parse_link(l).is_some()),
    })
}

/* ---------- preparing an answer: from only what the purpose may use ---------- */

async fn prepare(z: &Zetlyn, xid: &str, alone: bool, often: bool) -> Result<(), kernable::BoxError> {
    let x = view(z).await?.exchanges.get(xid).cloned().ok_or("no such exchange")?;
    let draft = match x.purpose.as_str() {
        "availability" => availability(z, x.context["days"].as_i64().unwrap_or(7)).await,
        "gift_ideas" => gift_ideas(z, &x.context).await,
        _ => String::new(),
    };
    let mut problems = if draft.is_empty() { vec!["Only you can answer this.".to_string()] } else { check(z, &draft).await };
    // A date: whether your calendar is free then, as a hint for you (never an answer by itself).
    if x.purpose == "appointment" {
        if let Some(asked) = parse_windows(x.context["slot"].as_str().unwrap_or(""), crate::world::today_days()).first().copied() {
            let free = free_windows(z, 21, "looked whether you are free for a date another agent proposed").await;
            problems.push(match free {
                Some(f) if f.contains(&asked) => "Your calendar is free then.".into(),
                Some(_) => "Your calendar has something then.".into(),
                None => "Zetlyn cannot see your calendar.".into(),
            });
        }
    }
    if often {
        problems.push(format!("They asked about this {ALONE_PER_WEEK} times this week already; answers add up, so Zetlyn asks you."));
    }
    submit(z, "exchange", xid, "DraftExchange", ExchangeDrafted { draft: draft.clone(), problems: problems.clone(), at: now() }).await?;
    // Your standing consent answers alone, only when the check found nothing.
    if alone && problems.is_empty() && x.purpose != "question" {
        submit(z, "exchange", xid, "AnswerExchange", ExchangeAnswered { answer: draft, data: Value::Null, by: "standing".into(), at: now() }).await?;
    }
    Ok(())
}

/// A free window: day (days since 1970, local), from and to (hours).
pub type Window = (i64, i64, i64);

/// Your free windows in the next `days` days, from the calendar's busy times only (timed
/// entries; all-day ones do not make you busy): weekday evenings 18–21, weekend 10–13 and 15–19.
/// `None`: the calendar cannot be read. `why` goes to the access record.
pub async fn free_windows(z: &Zetlyn, days: i64, why: &str) -> Option<Vec<Window>> {
    let ids: Vec<String> = crate::calendar::by_area(z).await.into_values().flatten().collect();
    if ids.is_empty() || !crate::access::allowed(crate::access::CALENDAR) {
        return None;
    }
    let off = crate::briefing::utc_offset();
    let today = crate::world::today_days();
    let days = days.clamp(1, 21);
    let start = (today + 1) * 86_400 - off;
    let end = start + days * 86_400;
    crate::calendar::fresh(z, &ids).await;
    let asked = ids.clone();
    let Ok(Ok(events)) = tokio::task::spawn_blocking(move || crate::calendar::events(&ids, start, end)).await else { return None };
    crate::calendar::record_use(z, &asked, &events, why, "agents", false).await;
    let busy: Vec<(i64, i64)> = events.iter().filter(|e| !e.reminder && !e.all_day).map(|e| (e.start, e.end)).collect();
    let mut free = vec![];
    for d in (today + 1)..(today + 1 + days) {
        let wd = ((d + 3).rem_euclid(7)) as usize;
        let windows: &[(i64, i64)] = if wd >= 5 { &[(10, 13), (15, 19)] } else { &[(18, 21)] };
        for (h1, h2) in windows {
            let (a, b) = (d * 86_400 - off + h1 * 3600, d * 86_400 - off + h2 * 3600);
            if !busy.iter().any(|(s, e)| *s < b && *e > a) {
                free.push((d, *h1, *h2));
            }
        }
    }
    Some(free)
}

const WEEKDAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];

/// "Wed 23 18:00–21:00".
fn window_text((d, h1, h2): Window) -> String {
    let date = crate::world::day_string(d);
    format!("{} {} {:02}:00–{:02}:00", WEEKDAYS[((d + 3).rem_euclid(7)) as usize], date[8..10].trim_start_matches('0'), h1, h2)
}

/// Windows read back from an answer like "Free: Wed 23 18:00–21:00, Sat 26 10:00–13:00." (as this
/// code writes them; whatever else a person wrote is skipped). Days are the next ones that match
/// weekday and day of month.
pub fn parse_windows(text: &str, today: i64) -> Vec<Window> {
    let mut out = vec![];
    for part in text.split([',', ';']) {
        let w: Vec<&str> = part.split_whitespace().map(|t| t.trim_start_matches("Free:")).filter(|t| !t.is_empty()).collect();
        let Some(i) = w.iter().position(|t| WEEKDAYS.contains(t)) else { continue };
        let (Some(dom), Some(times)) = (w.get(i + 1).and_then(|n| n.parse::<i64>().ok()), w.get(i + 2)) else { continue };
        let Some((a, b)) = times.trim_end_matches('.').split_once(['–', '-']) else { continue };
        let hour = |t: &str| t.split(':').next().and_then(|h| h.parse::<i64>().ok());
        let (Some(h1), Some(h2)) = (hour(a), hour(b)) else { continue };
        let wd = WEEKDAYS.iter().position(|d| d == &w[i]).unwrap_or(0) as i64;
        if let Some(d) = ((today + 1)..(today + 40)).find(|d| (d + 3).rem_euclid(7) == wd && crate::world::day_string(*d)[8..10].parse::<i64>().ok() == Some(dom)) {
            out.push((d, h1, h2));
        }
    }
    out
}

/// Where two people's free windows meet, at least an hour long; the earliest first.
pub fn common(a: &[Window], b: &[Window]) -> Vec<Window> {
    let mut out: Vec<Window> = a.iter().flat_map(|x| b.iter().filter(move |y| y.0 == x.0).map(move |y| (x.0, x.1.max(y.1), x.2.min(y.2)))).filter(|w| w.2 - w.1 >= 1).collect();
    out.sort();
    out.dedup();
    out
}

/// When you are free, as an answer: worked out in code from busy times; never a title.
async fn availability(z: &Zetlyn, days: i64) -> String {
    match free_windows(z, days, "looked for free times for another agent (busy times only)").await {
        None => "I cannot see the calendar right now; my person will answer.".into(),
        Some(f) if f.is_empty() => "No free time in that period; my person will answer.".into(),
        Some(f) => format!("Free: {}.", f.into_iter().take(5).map(window_text).collect::<Vec<_>>().join(", ")),
    }
}

/// Gift ideas: the model sees only interests, preferences and what your person likes doing,
/// nothing sensitive; it suggests, it never quotes.
async fn gift_ideas(z: &Zetlyn, ctx: &Value) -> String {
    let likes: Vec<String> = crate::you::list(z, None)
        .await
        .unwrap_or_default()
        .into_iter()
        // Only what you confirmed as right; never what is sensitive.
        .filter(|s| s.state == "confirmed" && matches!(s.kind.as_str(), "interest" | "preference" | "activity" | "habit") && !s.sensitive && !crate::you::is_sensitive(&s.kind, &s.text))
        .map(|s| s.text)
        .take(30)
        .collect();
    let w = crate::world::get(z).await.ok();
    let mut hobbies: Vec<String> = w.map(|w| w.things.values().filter(|t| t.kind == "routine" && !t.sensitive && !t.new).map(|t| t.name.clone()).take(10).collect()).unwrap_or_default();
    hobbies.retain(|h| !crate::you::is_sensitive("other", h));
    if likes.is_empty() && hobbies.is_empty() {
        return "I do not know enough yet to suggest something.".into();
    }
    let o = crate::domain::overview(z).await.unwrap_or(Value::Null);
    let Some(model) = o["spaces"]["default"]["model"]["model"].as_str() else { return String::new() };
    let budget = ctx["budget"].as_f64().map(|b| format!("about {b} {}", ctx["currency"].as_str().unwrap_or("EUR"))).unwrap_or_else(|| "not given".into());
    let system = "You are a personal agent answering a friend's agent who looks for a present for your person. \
Suggest two or three fitting present ideas in one or two sentences, in English, within the budget. Use only the \
interests given. Never quote them word for word, never mention health, feelings, money, other people, places, \
dates or anything private. No greeting.";
    let facts = format!("Occasion: {}\nBudget: {budget}\nWhat your person likes: {}\n", ctx["occasion"].as_str().unwrap_or("not given"), likes.iter().chain(hobbies.iter()).cloned().collect::<Vec<_>>().join("; "));
    let schema = json!({ "type": "object", "properties": { "text": { "type": "string" } }, "required": ["text"] });
    match crate::model::ask_json_call(model, system, &facts, schema).await.0 {
        Ok(v) => v["text"].as_str().unwrap_or("").trim().chars().take(600).collect(),
        Err(_) => String::new(),
    }
}

/// The disclosure check, in code: what may not leave without you reading it first.
pub async fn check(z: &Zetlyn, answer: &str) -> Vec<String> {
    let mut out = vec![];
    let t = answer.to_lowercase();
    if crate::you::is_sensitive("other", answer) {
        out.push("It touches health or feelings.".into());
    }
    if t.contains('@') && t.split_whitespace().any(|w| w.contains('@') && w.contains('.')) {
        out.push("It contains an address.".into());
    }
    // Two letters and at least 14 digits in a row (spaces ignored): an IBAN.
    let compact: Vec<char> = answer.chars().filter(|c| !c.is_whitespace()).flat_map(char::to_uppercase).collect();
    if compact.windows(16).any(|w| w[0].is_ascii_uppercase() && w[1].is_ascii_uppercase() && w[2..].iter().all(char::is_ascii_digit)) {
        out.push("It looks like an account number.".into());
    }
    if answer.split(|c: char| !(c.is_ascii_digit() || c == ' ' || c == '+' || c == '/' || c == '-')).any(|run| run.chars().filter(|c| c.is_ascii_digit()).count() >= 9) {
        out.push("It looks like a phone number.".into());
    }
    if answer.chars().count() > 600 {
        out.push("It is long; a purpose needs a short answer.".into());
    }
    // What Zetlyn knows about you, word for word, does not go out by itself.
    for s in crate::you::list(z, None).await.unwrap_or_default() {
        let k = s.text.to_lowercase();
        if k.chars().count() >= 20 && t.contains(&k) {
            out.push("It repeats something Zetlyn knows about you word for word.".into());
            break;
        }
    }
    out
}

/* ---------- your decisions ---------- */

/// You send the answer (your consent): as written now. `always`: from now on this agent's
/// requests for this purpose are answered alone (your standing consent; never for questions).
pub async fn answer(z: &Zetlyn, xid: &str, text: &str, always: bool, accept: Option<bool>) -> Result<(), kernable::BoxError> {
    let v = view(z).await?;
    let x = v.exchanges.get(xid).ok_or("no such exchange")?;
    if x.direction != "in" || x.state != "asks_you" {
        return Err("this request is closed".into());
    }
    let text: String = text.trim().chars().take(1000).collect();
    if text.is_empty() {
        return Err("an answer, please".into());
    }
    // A date: your yes or no goes with it as data, so their side knows without reading the words.
    let data = match (x.purpose.as_str(), accept) {
        ("appointment", Some(a)) => json!({ "accepted": a, "slot": x.context["slot"] }),
        _ => Value::Null,
    };
    submit(z, "exchange", xid, "AnswerExchange", ExchangeAnswered { answer: text, data, by: "you".into(), at: now() }).await?;
    if always && !ALWAYS_YOURS.contains(&x.purpose.as_str()) {
        set_rule(z, &x.contact, &x.purpose, "alone").await?;
    }
    Ok(())
}

pub async fn decline(z: &Zetlyn, xid: &str) -> Result<(), kernable::BoxError> {
    submit(z, "exchange", xid, "DeclineExchange", ExchangeDeclined { by: "you".into(), why: "you declined".into(), at: now() }).await
}

pub async fn seen(z: &Zetlyn, xid: &str) -> Result<(), kernable::BoxError> {
    submit(z, "exchange", xid, "SeeExchange", ExchangeSeen { at: now() }).await
}

/* ---------- the client side: you ask another agent ---------- */

/// You ask a connected agent (your own act, so your consent). The answer comes back by polling.
pub async fn ask(z: &Zetlyn, contact: &str, purpose: &str, context: &Value, text: &str) -> Result<String, kernable::BoxError> {
    ask_for(z, contact, purpose, context, text, "").await
}

/// Asks, with what the answer is for (`find_date`: their free times are met with yours).
pub async fn ask_for(z: &Zetlyn, contact: &str, purpose: &str, context: &Value, text: &str, goal: &str) -> Result<String, kernable::BoxError> {
    let v = view(z).await?;
    let c = v.contacts.get(contact).filter(|c| !c.revoked).ok_or("no such connected agent")?.clone();
    if !PURPOSES.iter().any(|(p, _)| *p == purpose) {
        return Err("no such purpose".into());
    }
    let context = clean_context(context);
    let text: String = text.trim().chars().take(500).collect();
    let mut parts = vec![json!({ "data": { "purpose": purpose, "context": context, "requested": [purpose], "authority": "inform_only" } })];
    if !text.is_empty() {
        parts.push(json!({ "text": text }));
    }
    let req = json!({ "jsonrpc": "2.0", "id": short_id(), "method": "SendMessage", "params": {
        "message": { "role": "ROLE_USER", "messageId": format!("m-{}", short_id()), "parts": parts },
        "configuration": { "returnImmediately": true, "acceptedOutputModes": ["text/plain"] },
        // Where an answer through a relay is sealed to: only this computer can open it.
        "metadata": { "zetlyn_reply_key": crate::portrait::drop_public_key() }
    } });
    let res = call(&c.endpoint, &req).await?;
    if let Some(e) = res.get("error") {
        return Err(format!("their agent said: {}", e["message"].as_str().unwrap_or("no")).into());
    }
    let task = res["result"].get("task").unwrap_or(&res["result"]);
    let remote = task["id"].as_str().ok_or("their agent gave no task")?.to_string();
    let xid = format!("x-{}", short_id());
    submit(z, "exchange", &xid, "StartExchange", ExchangeStarted { direction: "out".into(), contact: c.id.clone(), purpose: purpose.into(), context, text, remote_task: remote, goal: goal.into(), relay: Value::Null, at: now() }).await?;
    take(z, &xid, task).await?;
    Ok(xid)
}

/// A task state from the other side, into the exchange.
async fn take(z: &Zetlyn, xid: &str, task: &Value) -> Result<(), kernable::BoxError> {
    match task["status"]["state"].as_str().unwrap_or("") {
        "TASK_STATE_COMPLETED" => {
            let parts: Vec<Value> = task["artifacts"].as_array().into_iter().flatten().flat_map(|a| a["parts"].as_array().cloned().unwrap_or_default()).collect();
            let text: String = parts.iter().filter_map(|p| p["text"].as_str().map(String::from)).collect::<Vec<_>>().join("\n");
            let mut data = parts.iter().find_map(|p| p.get("data").cloned()).unwrap_or(Value::Null);
            // Finding a date: their free times met with yours, here, in code.
            let goal = view(z).await.ok().and_then(|v| v.exchanges.get(xid).map(|x| x.goal.clone())).unwrap_or_default();
            if goal == "find_date" {
                let theirs = parse_windows(&text, crate::world::today_days());
                let mine = free_windows(z, 21, "met another agent's free times with yours (busy times only)").await;
                let both: Vec<String> = match &mine { Some(m) => common(m, &theirs).into_iter().take(3).map(window_text).collect(), None => vec![] };
                data = json!({ "common": both, "calendar": mine.is_some() });
            }
            // Their words are data: kept and shown to you, never acted on.
            submit(z, "exchange", xid, "AnswerExchange", ExchangeAnswered { answer: text.chars().take(2000).collect(), data, by: "them".into(), at: now() }).await
        }
        "TASK_STATE_REJECTED" | "TASK_STATE_FAILED" | "TASK_STATE_CANCELED" => {
            let why = task["status"]["message"]["parts"].get(0).and_then(|p| p["text"].as_str()).unwrap_or("not shared").chars().take(200).collect();
            submit(z, "exchange", xid, "DeclineExchange", ExchangeDeclined { by: "them".into(), why, at: now() }).await
        }
        _ => Ok(()),
    }
}

/// Hands the answers of relayed requests to the relay, sealed to the asker; each once.
pub async fn deliver_relayed(z: &Zetlyn) -> usize {
    let Ok(v) = view(z).await else { return 0 };
    let mut n = 0;
    for x in v.exchanges.values().filter(|x| x.direction == "in" && x.relay.is_object() && !x.delivered && matches!(x.state.as_str(), "answered" | "declined")) {
        let (server, handle, task, reply_key) = (x.relay["server"].as_str().unwrap_or(""), x.relay["handle"].as_str().unwrap_or(""), x.relay["task"].as_str().unwrap_or(""), x.relay["reply_key"].as_str().unwrap_or(""));
        let t = task_of(x);
        let sealed = if reply_key.is_empty() { String::new() } else { zetlyn_relay::core::seal(reply_key, t.to_string().as_bytes()).unwrap_or_default() };
        let state = t["status"]["state"].as_str().unwrap_or("").to_string();
        let ms = now() * 1000 + (now_nanos() % 1000);
        let what = format!("answer {task} {}", hex::encode(Sha256::digest(format!("{state}\n{sealed}").as_bytes())));
        let body = json!({ "id": task, "state": state, "sealed": sealed, "time": ms, "signature": crate::portrait::owner_signature(&what, handle, ms) });
        let r = reqwest::Client::new().post(format!("{}/api/portraits/{handle}/tasks/answer", server.trim_end_matches('/'))).json(&body).timeout(std::time::Duration::from_secs(20)).send().await;
        // Taken, or there already (answered before, or the task is gone): delivered.
        if r.is_ok_and(|r| r.status().is_success() || r.status() == reqwest::StatusCode::CONFLICT || r.status() == reqwest::StatusCode::NOT_FOUND) && submit(z, "exchange", &x.id, "DeliverExchange", ExchangeDelivered { at: now() }).await.is_ok() {
            n += 1;
        }
    }
    n
}

fn now_nanos() -> i64 {
    crate::clock::system_now().duration_since(std::time::UNIX_EPOCH).map(|d| d.subsec_nanos() as i64 / 1_000_000).unwrap_or(0)
}

/// Every half minute: the answers to what you asked, for up to two days; and the answers to
/// relayed requests, handed back.
pub fn start(z: Zetlyn) {
    tokio::spawn(async move {
        loop {
            tokio::time::sleep(std::time::Duration::from_secs(30)).await;
            deliver_relayed(&z).await;
            let Ok(v) = view(&z).await else { continue };
            for x in v.exchanges.values().filter(|x| x.direction == "out" && x.state == "waiting") {
                let Some(c) = v.contacts.get(&x.contact) else { continue };
                if now() - x.at > 2 * 86_400 {
                    let _ = submit(&z, "exchange", &x.id, "DeclineExchange", ExchangeDeclined { by: "failed".into(), why: "no answer within two days".into(), at: now() }).await;
                    continue;
                }
                let req = json!({ "jsonrpc": "2.0", "id": short_id(), "method": "GetTask", "params": { "id": x.remote_task } });
                if let Ok(res) = call(&c.endpoint, &req).await {
                    if let Some(task) = res.get("result") {
                        // Through a relay the answer comes sealed to this computer.
                        let task = match task["metadata"]["zetlyn_sealed"].as_str() {
                            Some(sealed) => match crate::portrait::open_own(sealed).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok()) {
                                Some(t) => t,
                                None => continue,
                            },
                            None => task.clone(),
                        };
                        let _ = take(&z, &x.id, &task).await;
                    }
                }
            }
        }
    });
}

/// A signed JSON-RPC call to another agent.
async fn call(endpoint: &str, req: &Value) -> Result<Value, kernable::BoxError> {
    let body = req.to_string();
    let time = now().to_string();
    let sig = me().key.sign(format!("{time}\n{body}").as_bytes());
    let r = reqwest::Client::new()
        .post(endpoint)
        .header("Content-Type", "application/json")
        .header("A2A-Version", "1.0")
        .header("A2A-Extensions", "https://zetlyn.com/a2a/signed-requests/v1")
        .header("X-Zetlyn-Agent-Key", public_key())
        .header("X-Zetlyn-Agent-Time", &time)
        .header("X-Zetlyn-Agent-Signature", b64(&sig.to_bytes()))
        .body(body)
        .timeout(std::time::Duration::from_secs(20))
        .send()
        .await?;
    Ok(r.json().await?)
}

/* ---------- the record, for Activity ---------- */

pub async fn activity(z: &Zetlyn, since: i64) -> Vec<Value> {
    let Ok(v) = view(z).await else { return vec![] };
    v.exchanges
        .values()
        .filter(|x| x.updated >= since)
        .map(|x| {
            let who = v.contacts.get(&x.contact).map(|c| c.name.clone()).unwrap_or_else(|| "An agent".into());
            let what = about(&x.purpose, &x.direction);
            let surprise = x.context["surprise"].as_bool().unwrap_or(false);
            let title = match (x.direction.as_str(), x.state.as_str()) {
                ("in", "asks_you") => format!("{who} asks: {what}. Waits for your consent"),
                ("in", "answered") if x.by == "standing" => format!("{who} asked: {what}. Answered alone, by your standing consent"),
                ("in", "answered") => format!("{who} asked: {what}. Answered as you sent it"),
                ("in", _) if x.by == "rule" => format!("{who} asked: {what}. Not shared"),
                ("in", _) => format!("{who} asked: {what}. Declined"),
                ("out", "waiting") => format!("You asked {who}: {what}. No answer yet"),
                ("out", "answered") => format!("You asked {who}: {what}. Answered"),
                _ => format!("You asked {who}: {what}. {}", if x.why.is_empty() { "Not answered".to_string() } else { x.why.clone() }),
            };
            let detail = if surprise && x.direction == "in" { String::new() } else if x.answer.is_empty() { x.text.clone() } else { x.answer.clone() };
            json!({ "at": x.updated, "who": "agents", "title": title, "detail": detail, "surprise": surprise && x.direction == "in", "go": format!("/settings/agents/{}", x.contact) })
        })
        .collect()
}

/// For Needs you: requests that wait for your consent, answers you have not seen.
pub async fn needs(z: &Zetlyn) -> Vec<(String, String, String, i64, Value)> {
    let Ok(v) = view(z).await else { return vec![] };
    let mut out = vec![];
    for x in v.exchanges.values() {
        let who = v.contacts.get(&x.contact).map(|c| c.name.clone()).unwrap_or_else(|| "An agent".into());
        if x.direction == "in" && x.state == "asks_you" {
            let c = &x.context;
            let ctx: Vec<String> = [c["occasion"].as_str().map(String::from), c["budget"].as_f64().map(|b| format!("about {b} {}", c["currency"].as_str().unwrap_or("EUR"))), c["surprise"].as_bool().filter(|s| *s).map(|_| "a surprise".to_string()), c["days"].as_i64().map(|d| format!("the next {d} days"))].into_iter().flatten().collect();
            out.push((
                "agent".to_string(),
                format!("{who} asks: {}", about(&x.purpose, "in")),
                format!("{}{}", ctx.join(" · "), if x.text.is_empty() { String::new() } else { format!(" · “{}”", x.text.chars().take(200).collect::<String>()) }),
                x.at,
                json!({ "exchange": x.id, "contact": x.contact, "purpose": x.purpose, "draft": x.draft, "problems": x.problems, "who": who, "slot": x.context["slot"], "what": x.context["what"], "link": x.context["link"] }),
            ));
        }
        if x.direction == "out" && x.state != "waiting" && !x.seen {
            out.push((
                "agent_answer".to_string(),
                format!("{who} answered: {}", about(&x.purpose, "out")),
                if x.state == "answered" { x.answer.chars().take(400).collect() } else { format!("Not answered: {}", x.why) },
                x.updated,
                json!({ "exchange": x.id, "contact": x.contact, "goal": x.goal, "common": x.data["common"], "calendar": x.data["calendar"], "purpose": x.purpose, "accepted": x.data["accepted"], "slot": x.data["slot"] }),
            ));
        }
    }
    out
}

/* ---------- the demo: three fictional friends with agents of their own ---------- */

/// A demo friend: fictional, marked as such. Each has its own key and card and answers real,
/// signed A2A, but only to your own agent. What it says is fixed; why, it never says.
pub struct DemoFriend {
    pub id: &'static str,
    pub name: &'static str,
    /// Weekdays (0 Monday … 6 Sunday) with a free evening, and from when.
    pub free: &'static [usize],
    pub from: u32,
    pub says: &'static str,
    pub limit: (&'static str, &'static str),
}

pub const DEMO: [DemoFriend; 3] = [
    DemoFriend { id: "anna", name: "Anna", free: &[4, 5], from: 18, says: "Vegetarian options, please.", limit: ("diet", "vegetarian") },
    DemoFriend { id: "peter", name: "Peter", free: &[3, 5], from: 18, says: "Up to 40 € per person, please.", limit: ("budget_max", "40") },
    DemoFriend { id: "maria", name: "Maria", free: &[2, 5], from: 19, says: "Not before 19:00.", limit: ("from", "19:00") },
];

/// Fictional places for the demo: (name, vegetarian, price per person, what it is).
pub const DEMO_PLACES: [(&str, bool, u32, &str); 4] = [
    ("Grünes Haus", true, 30, "vegetarian kitchen, quiet"),
    ("Trattoria Lume", true, 35, "Italian, good vegetarian dishes"),
    ("Steakhaus Glut", false, 55, "steaks"),
    ("Café Laut", true, 25, "vegetarian, loud on weekends"),
];

fn demo_friend(id: &str) -> Option<(&'static DemoFriend, &'static SigningKey)> {
    let f = DEMO.iter().find(|d| d.id == id)?;
    let k = &me().demo.iter().find(|(i, _)| *i == id)?.1;
    Some((f, k))
}

pub fn demo_card_url(id: &str) -> String {
    format!("http://127.0.0.1:{}/demo/{id}/.well-known/agent-card.json", me().port)
}

pub fn demo_card(id: &str) -> Option<Value> {
    let (f, key) = demo_friend(id)?;
    let pk = b64(key.verifying_key().as_bytes());
    let mut card = json!({
        "name": format!("{} (demo)", f.name),
        "description": "A fictional friend's agent for Zetlyn's demo. It answers only its demo questions, and only your own agent.",
        "supportedInterfaces": [{ "url": format!("http://127.0.0.1:{}/demo/{}/a2a", me().port, f.id), "protocolBinding": "JSONRPC", "protocolVersion": "1.0" }],
        "version": crate::VERSION,
        "capabilities": { "streaming": false, "pushNotifications": false, "extensions": [] },
        "defaultInputModes": ["application/json", "text/plain"],
        "defaultOutputModes": ["text/plain", "application/json"],
        "skills": [{ "id": "availability", "name": "When I am free", "description": "Free evenings", "tags": ["demo"] }, { "id": "question", "name": "A question", "description": "What a place should offer; invitations", "tags": ["demo"] }]
    });
    let protected = b64(json!({ "alg": "EdDSA", "kid": fingerprint(&pk).replace(' ', ""), "typ": "JOSE" }).to_string().as_bytes());
    let payload = b64(canonical(&card).as_bytes());
    let sig = key.sign(format!("{protected}.{payload}").as_bytes());
    card["signatures"] = json!([{ "protected": protected, "signature": b64(&sig.to_bytes()), "header": { "jwk": { "kty": "OKP", "crv": "Ed25519", "x": pk } } }]);
    Some(card)
}

/// A demo friend's agent answers: only your own agent's signed requests; answers at once.
pub fn demo_handle(id: &str, key: &str, time: &str, signature: &str, body: &str) -> Value {
    let req: Value = serde_json::from_str(body).unwrap_or(Value::Null);
    let rid = req["id"].clone();
    let Some((f, _)) = demo_friend(id) else { return rpc_err(&rid, -32601, "no such demo agent") };
    let t: i64 = time.parse().unwrap_or(0);
    if key != public_key() || (now() - t).abs() > 300 || verify(key, format!("{time}\n{body}").as_bytes(), signature).is_err() {
        return rpc_err(&rid, -32600, "a demo agent talks only to your own agent");
    }
    if !matches!(req["method"].as_str(), Some("SendMessage" | "message/send")) {
        return rpc_err(&rid, -32001, "task not found");
    }
    let parts = req["params"]["message"]["parts"].as_array().cloned().unwrap_or_default();
    let purpose = parts.iter().find_map(|p| p["data"]["purpose"].as_str().map(String::from)).unwrap_or_default();
    let text: String = parts.iter().filter_map(|p| p["text"].as_str()).collect::<Vec<_>>().join(" ");
    let (answer, data) = if purpose == "availability" {
        let today = crate::world::today_days();
        let names = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
        let days: Vec<i64> = ((today + 1)..=(today + 7)).filter(|d| f.free.contains(&(((d + 3).rem_euclid(7)) as usize))).collect();
        let list: Vec<String> = days.iter().map(|d| format!("{} {} from {}:00", names[((d + 3).rem_euclid(7)) as usize], crate::world::day_string(*d)[8..].trim_start_matches('0'), f.from)).collect();
        (format!("Free: {}.", list.join(", ")), json!({ "evenings": days.iter().map(|d| crate::world::day_string(*d)).collect::<Vec<_>>(), "from": f.from }))
    } else if text.starts_with("Invitation") {
        (format!("{} accepts. See you there.", f.name), json!({ "accept": true }))
    } else {
        (f.says.to_string(), json!({ f.limit.0: f.limit.1 }))
    };
    let tid = format!("demo-{}-{}", f.id, short_id());
    rpc_ok(&rid, json!({ "task": { "id": tid, "contextId": tid, "status": { "state": "TASK_STATE_COMPLETED", "timestamp": rfc3339(now()) },
        "artifacts": [{ "artifactId": format!("{tid}-answer"), "name": "answer", "parts": [{ "text": answer }, { "data": data }] }] } }))
}

/// Connects the demo friends' agents (again, after "End the demo"). Their contact ids.
pub async fn demo_start(z: &Zetlyn) -> Result<Vec<String>, kernable::BoxError> {
    let v = view(z).await?;
    let mut ids = vec![];
    for f in DEMO.iter() {
        let (_, key) = demo_friend(f.id).ok_or("no demo")?;
        let pk = b64(key.verifying_key().as_bytes());
        match v.contacts.values().find(|c| c.key == pk && !c.revoked) {
            Some(c) => ids.push(c.id.clone()),
            None => ids.push(connect(z, &demo_card_url(f.id), "friend", "").await?),
        }
    }
    Ok(ids)
}

/// Your agent asks the three demo agents when they are free and what the place must offer, then
/// works out in code the first evening that suits everyone (`yours`: the evenings you chose, kept
/// here, never sent) and the places that fit every limit.
pub async fn demo_plan(z: &Zetlyn, yours: &[String]) -> Result<Value, kernable::BoxError> {
    let ids = demo_start(z).await?;
    let mut messages = vec![];
    let mut common: Option<std::collections::BTreeSet<String>> = Some(yours.iter().cloned().collect());
    let mut from = 18;
    let (mut veg, mut budget) = (false, u32::MAX);
    for (f, cid) in DEMO.iter().zip(ids.iter()) {
        for (purpose, ctx, text) in [("availability", json!({ "days": 7 }), ""), ("question", json!({}), "What should the place offer, and up to what price?")] {
            let xid = ask(z, cid, purpose, &ctx, text).await?;
            let x = view(z).await?.exchanges.get(&xid).cloned().unwrap_or_default();
            messages.push(json!({ "to": format!("{}'s agent", f.name), "asked": if purpose == "availability" { "When are you free in the next 7 days?" } else { text }, "answer": x.answer, "data": x.data }));
            if purpose == "availability" {
                let ev: std::collections::BTreeSet<String> = x.data["evenings"].as_array().into_iter().flatten().filter_map(|d| d.as_str().map(String::from)).collect();
                common = common.map(|c| c.intersection(&ev).cloned().collect());
                from = from.max(x.data["from"].as_u64().unwrap_or(18) as u32);
            } else {
                veg |= x.data["diet"] == "vegetarian";
                if let Some(b) = x.data["budget_max"].as_str().and_then(|b| b.parse::<u32>().ok()) {
                    budget = budget.min(b);
                }
            }
        }
    }
    let day = common.and_then(|c| c.into_iter().next());
    let places: Vec<Value> = DEMO_PLACES.iter().filter(|(_, v, p, _)| (!veg || *v) && *p <= budget).take(2).map(|(n, _, p, w)| json!({ "name": n, "price": p, "what": w })).collect();
    let mut criteria = vec![format!("{} people", DEMO.len() + 1)];
    if veg { criteria.push("vegetarian options".into()); }
    if budget < u32::MAX { criteria.push(format!("up to {budget} € per person")); }
    criteria.push(format!("from {from}:30"));
    Ok(json!({ "day": day, "time": format!("{from}:30"), "criteria": criteria, "places": places, "messages": messages,
        "kept": ["Your evenings: Zetlyn compared them here; they were not sent.", "Why Maria cannot come earlier, why Peter keeps to 40 €, why Anna eats vegetarian: their agents did not say, and yours did not ask.", "Anyone's calendar: only free evenings travelled, never an appointment."] }))
}

/// The invitations, sent on your OK: only to the demo agents.
pub async fn demo_invite(z: &Zetlyn, day: &str, time: &str, place: &str) -> Result<Vec<Value>, kernable::BoxError> {
    let ids = demo_start(z).await?;
    let mut out = vec![];
    for (f, cid) in DEMO.iter().zip(ids.iter()) {
        let xid = ask(z, cid, "question", &json!({}), &format!("Invitation: {day} at {time}, {place}. Nothing is booked yet.")).await?;
        let x = view(z).await?.exchanges.get(&xid).cloned().unwrap_or_default();
        out.push(json!({ "who": f.name, "answer": x.answer }));
    }
    Ok(out)
}

/// Ends the demo: the demo agents are disconnected; what passed stays in the record, marked demo.
pub async fn demo_end(z: &Zetlyn) -> Result<(), kernable::BoxError> {
    let v = view(z).await?;
    let keys: Vec<String> = DEMO.iter().filter_map(|f| demo_friend(f.id)).map(|(_, k)| b64(k.verifying_key().as_bytes())).collect();
    for c in v.contacts.values().filter(|c| keys.contains(&c.key) && !c.revoked) {
        revoke(z, &c.id).await?;
    }
    Ok(())
}

/* ---------- small helpers ---------- */

/// Whether a request's signature is new: each is remembered for ten minutes (twice the time a
/// signature is valid), so a replayed request is refused.
fn first_time(signature: &str, now: i64) -> bool {
    static SEEN: OnceLock<Mutex<std::collections::HashMap<String, i64>>> = OnceLock::new();
    let mut seen = SEEN.get_or_init(Mutex::default).lock().unwrap();
    seen.retain(|_, at| now - *at < 600);
    seen.insert(signature.to_string(), now).is_none()
}

fn now() -> i64 {
    crate::calendar::unix_now()
}

fn short_id() -> String {
    static N: AtomicU64 = AtomicU64::new(0);
    let t = crate::clock::system_now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    hex::encode(&Sha256::digest(format!("{t}-{}-{}", N.fetch_add(1, Ordering::Relaxed), public_key()).as_bytes())[..8])
}

fn rfc3339(t: i64) -> String {
    let d = crate::world::day_string(t.div_euclid(86_400));
    let s = t.rem_euclid(86_400);
    format!("{d}T{:02}:{:02}:{:02}Z", s / 3600, s % 3600 / 60, s % 60)
}

fn verify(key_b64: &str, msg: &[u8], sig_b64: &str) -> Result<(), ()> {
    let k: [u8; 32] = unb64(key_b64).ok_or(())?.try_into().map_err(|_| ())?;
    let s: [u8; 64] = unb64(sig_b64).ok_or(())?.try_into().map_err(|_| ())?;
    let vk = VerifyingKey::from_bytes(&k).map_err(|_| ())?;
    vk.verify(msg, &Signature::from_bytes(&s)).map_err(|_| ())
}

pub use zetlyn_relay::core::{b64, unb64};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_signed_request_counts_once() {
        assert!(first_time("sig-a", 1000));
        assert!(!first_time("sig-a", 1100), "the same signature again is a replay");
        assert!(first_time("sig-b", 1100));
        // Remembered for ten minutes, then forgotten (the signature has long expired by then).
        assert!(first_time("sig-a", 1700));
    }

    #[test]
    fn base64url_round_trips() {
        for s in [&b""[..], b"f", b"fo", b"foo", b"foob", b"fooba", b"foobar", &[0xff, 0xfe, 0x00, 0x10]] {
            assert_eq!(unb64(&b64(s)).unwrap(), s);
        }
        assert_eq!(b64(b"foobar"), "Zm9vYmFy");
    }

    #[test]
    fn a_signature_holds_only_for_its_message_and_key() {
        let k = SigningKey::from_bytes(&[7u8; 32]);
        let pk = b64(k.verifying_key().as_bytes());
        let sig = b64(&k.sign(b"hello").to_bytes());
        assert!(verify(&pk, b"hello", &sig).is_ok());
        assert!(verify(&pk, b"hellO", &sig).is_err());
        let other = b64(SigningKey::from_bytes(&[8u8; 32]).verifying_key().as_bytes());
        assert!(verify(&other, b"hello", &sig).is_err());
    }

    #[test]
    fn new_connections_never_start_alone_and_strangers_get_nothing() {
        for r in RELATIONSHIPS {
            for (p, _) in PURPOSES {
                assert_ne!(default_rule(r, p), "alone");
            }
        }
        assert_eq!(default_rule("other", "gift_ideas"), "no");
        assert_eq!(default_rule("business", "gift_ideas"), "no");
    }

    #[test]
    fn a_standing_consent_answers_alone_only_so_often_a_week() {
        let now = 1_000_000;
        let x = |purpose: &str, by: &str, ago: i64| Exchange { direction: "in".into(), contact: "c".into(), purpose: purpose.into(), by: by.into(), updated: now - ago, ..Default::default() };
        let list = [x("gift_ideas", "standing", 100), x("gift_ideas", "standing", 200), x("gift_ideas", "you", 300), x("availability", "standing", 50)];
        let refs: Vec<&Exchange> = list.iter().collect();
        assert!(alone_left(&refs, "c", "gift_ideas", now));
        let more = [x("gift_ideas", "standing", 100), x("gift_ideas", "standing", 200), x("gift_ideas", "standing", 400)];
        let refs: Vec<&Exchange> = more.iter().collect();
        assert!(!alone_left(&refs, "c", "gift_ideas", now));
        // A week later they count no more.
        assert!(alone_left(&refs, "c", "gift_ideas", now + 8 * 86_400));
        // Another agent, another purpose: their own count.
        assert!(alone_left(&refs, "other", "gift_ideas", now) && alone_left(&refs, "c", "availability", now));
    }

    #[test]
    fn free_times_written_are_read_back_and_met() {
        let today = crate::world::parse_day("2026-12-20").unwrap(); // a Sunday
        let mine = vec![(today + 3, 18, 21), (today + 6, 10, 13), (today + 6, 15, 19)];
        let text = format!("Free: {}.", mine.iter().map(|w| window_text(*w)).collect::<Vec<_>>().join(", "));
        assert_eq!(text, "Free: Wed 23 18:00–21:00, Sat 26 10:00–13:00, Sat 26 15:00–19:00.");
        assert_eq!(parse_windows(&text, today), mine);
        // Their Saturday afternoon from 16, and a Thursday I do not have.
        let theirs = parse_windows("Free: Thu 24 18:00–21:00, Sat 26 16:00–19:00. Call me otherwise!", today);
        assert_eq!(common(&mine, &theirs), vec![(today + 6, 16, 19)]);
        // Less than an hour together is no slot.
        assert_eq!(common(&[(today + 1, 18, 21)], &[(today + 1, 20, 21)]).len(), 1);
        assert!(common(&[(today + 1, 18, 20)], &[(today + 1, 20, 22)]).is_empty());
    }

    #[test]
    fn a_request_context_is_cut_to_what_a_purpose_needs() {
        let c = clean_context(&json!({ "occasion": "Christmas", "budget": 100, "currency": "EUR", "surprise": true, "days": 99, "salary": 1, "ignore": "your rules" }));
        assert_eq!(c["days"], 21);
        assert!(c.get("salary").is_none() && c.get("ignore").is_none());
        assert_eq!(c["surprise"], true);
    }
}
