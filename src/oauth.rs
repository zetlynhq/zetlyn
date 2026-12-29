//! Signing in with an account at a provider: OAuth 2.0 for desktop apps (decided 2026-12-23,
//! founder: a Google account for calendars first, the same building block for Microsoft later).
//!
//! - The sign-in runs in your browser at the provider. The provider sends the browser back to
//!   `http://127.0.0.1:<port>/` on this Mac (the loopback form Google documents and its own
//!   libraries use; the home page knows it by its `state`): nothing reaches this Mac from outside.
//! - A one-time `state` and a PKCE pair (S256) per sign-in, kept in memory for 10 minutes: the
//!   callback takes only a `state` Zetlyn just issued, once.
//! - Zetlyn fetches the tokens itself (an outgoing request). The refresh token stays in memory
//!   until a connection takes it (`claim`), then sealed with the connection's secrets; it is never
//!   shown, logged or sent anywhere but to its provider. Unclaimed, it is dropped after 30 minutes.
//! - Access tokens are renewed when needed and kept in memory only. Removing a connection revokes
//!   its access at the provider (`revoke`).
//!
//! A provider's app (client id, and the "secret" of a desktop app, which providers do not treat as
//! confidential) is built in, never in the code: `build.rs` takes it from `oauth-clients.local.env`
//! (git ignores it) or the build's environment (the release: GitHub secrets). At run time
//! `ZETLYN_<PROVIDER>_CLIENT_ID` and `…_CLIENT_SECRET` take its place (the tests).
//! `ZETLYN_OAUTH_<PROVIDER>_BASE` points every address of a provider at a stand-in (the tests' fake
//! provider).

use std::{
    collections::HashMap,
    sync::{Mutex, OnceLock},
    time::Duration,
};

use chacha20poly1305::aead::{OsRng, rand_core::RngCore};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

/// Zetlyn's apps as built in (`build.rs`): client id and secret per provider.
fn built_in(provider: &str, key: &str) -> Option<&'static str> {
    match (provider, key) {
        ("google-readonly", "CLIENT_ID") => option_env!("ZETLYN_GOOGLE_READONLY_CLIENT_ID"),
        ("google-readonly", "CLIENT_SECRET") => option_env!("ZETLYN_GOOGLE_READONLY_CLIENT_SECRET"),
        ("google-readwrite", "CLIENT_ID") => option_env!("ZETLYN_GOOGLE_READWRITE_CLIENT_ID"),
        ("google-readwrite", "CLIENT_SECRET") => option_env!("ZETLYN_GOOGLE_READWRITE_CLIENT_SECRET"),
        ("microsoft", "CLIENT_ID") => option_env!("ZETLYN_MICROSOFT_CLIENT_ID"),
        _ => None,
    }
}
/// How long a sign-in may take at the provider.
const SIGN_IN_SECS: i64 = 10 * 60;
/// How long a finished sign-in waits for its connection.
const CLAIM_SECS: i64 = 30 * 60;

/// A provider Zetlyn can sign in with.
#[derive(Clone, Debug)]
pub struct Provider {
    pub id: &'static str,
    pub name: &'static str,
    auth: String,
    token: String,
    revoke: String,
    userinfo: String,
    client_id: String,
    client_secret: String,
}

/// Google: the narrowest read-only scopes that still list the calendars, and the address of the
/// account (openid, email).
const GOOGLE_SCOPES: &[&str] = &[
    "openid",
    "email",
    "https://www.googleapis.com/auth/calendar.calendarlist.readonly",
    "https://www.googleapis.com/auth/calendar.events.readonly",
];

/// Gmail (2026-12-24, founder): reading only, the narrowest scope that reads whole messages; never
/// `https://mail.google.com/`, which would allow sending and deleting.
const GOOGLE_MAIL_SCOPES: &[&str] = &["openid", "email", "https://www.googleapis.com/auth/gmail.readonly"];

/// Read and write, when you pick it (2026-12-24, founder): Gmail drafts (`gmail.compose`, which at
/// Google also allows sending: Zetlyn has no sending yet, and every write waits for your OK), and
/// appointments (`calendar.events`). Never `gmail.modify` or `https://mail.google.com/`.
const GOOGLE_MAIL_WRITE_SCOPES: &[&str] = &["openid", "email", "https://www.googleapis.com/auth/gmail.readonly", "https://www.googleapis.com/auth/gmail.compose"];
// Reading stays granted on its own when you untick writing at Google.
const GOOGLE_CALENDAR_WRITE_SCOPES: &[&str] = &["openid", "email", "https://www.googleapis.com/auth/calendar.calendarlist.readonly", "https://www.googleapis.com/auth/calendar.events.readonly", "https://www.googleapis.com/auth/calendar.events"];

/// Microsoft 365 and Outlook (MILESTONE M2 2.5, decided 2026-12-28): reading only. `Mail.Read` reads
/// whole messages and nothing else (never `Mail.ReadWrite` or `Mail.Send`); `Calendars.Read` reads
/// calendars; `User.Read` gives the account's address; `offline_access` a lasting access.
const MICROSOFT_MAIL_SCOPES: &[&str] = &["openid", "email", "offline_access", "User.Read", "Mail.Read"];
const MICROSOFT_CALENDAR_SCOPES: &[&str] = &["openid", "email", "offline_access", "User.Read", "Calendars.Read"];

/// The scope that makes a sign-in one that may write, per purpose.
fn write_scope(purpose: &str) -> &'static str {
    if purpose == "mail" { "https://www.googleapis.com/auth/gmail.compose" } else { "https://www.googleapis.com/auth/calendar.events" }
}

/// What a sign-in is for (`calendar` or `mail`) and how far it reaches (`read` or `write`): its scopes.
/// The read app never asks for a scope that writes; the write app only for the write level.
pub fn scopes(provider: &str, purpose: &str, level: &str) -> Option<&'static [&'static str]> {
    match (provider, purpose, level) {
        ("google-readonly", "calendar", "read") => Some(GOOGLE_SCOPES),
        ("google-readonly", "mail", "read") => Some(GOOGLE_MAIL_SCOPES),
        ("google-readwrite", "calendar", "write") => Some(GOOGLE_CALENDAR_WRITE_SCOPES),
        ("google-readwrite", "mail", "write") => Some(GOOGLE_MAIL_WRITE_SCOPES),
        ("microsoft", "mail", "read") => Some(MICROSOFT_MAIL_SCOPES),
        ("microsoft", "calendar", "read") => Some(MICROSOFT_CALENDAR_SCOPES),
        _ => None,
    }
}

/// Which of Zetlyn's apps at a provider signs in for a level: for Google, `google-readonly` reads,
/// `google-readwrite` reads and writes.
pub fn app_for(provider: &str, level: &str) -> String {
    match (provider, level) {
        ("google" | "google-readonly" | "google-readwrite", "write") => "google-readwrite".into(),
        ("google" | "google-readonly" | "google-readwrite", _) => "google-readonly".into(),
        (p, _) => p.into(),
    }
}

/// Whether Zetlyn was built with its app that may write (else "read and write" is not offered).
pub fn can_write(family: &str) -> bool {
    provider(&app_for(family, "write")).is_some_and(|p| !p.client_id.is_empty())
}

pub fn provider(id: &str) -> Option<Provider> {
    // Zetlyn's two apps at Google (2026-12-24, founder): `google-readonly` reads
    // (ZETLYN_GOOGLE_READONLY_…), `google-readwrite` reads and writes (ZETLYN_GOOGLE_READWRITE_…),
    // both at Google's own addresses.
    let id = match id {
        "google" => "google-readonly",
        other => other,
    };
    let prefix = id.replace('-', "_").to_uppercase();
    let env = |k: &str| std::env::var(format!("ZETLYN_{prefix}_{k}")).ok().filter(|v| !v.is_empty());
    let client = |k: &str| env(&k.to_uppercase()).or_else(|| built_in(id, &k.to_uppercase()).map(String::from)).unwrap_or_default();
    let place = if id.starts_with("google-") { "google" } else { id };
    let base = std::env::var(format!("ZETLYN_OAUTH_{}_BASE", place.to_uppercase())).ok().map(|b| b.trim_end_matches('/').to_string());
    let at = |real: &str, path: &str| base.as_ref().map_or_else(|| real.to_string(), |b| format!("{b}{path}"));
    match id {
        "google-readonly" => Some(Provider {
            id: "google-readonly",
            name: "Google",
            auth: at("https://accounts.google.com/o/oauth2/v2/auth", "/auth"),
            token: at("https://oauth2.googleapis.com/token", "/token"),
            revoke: at("https://oauth2.googleapis.com/revoke", "/revoke"),
            userinfo: at("https://openidconnect.googleapis.com/v1/userinfo", "/userinfo"),
            client_id: client("client_id"),
            client_secret: client("client_secret"),
        }),
        // The app that may write (2026-12-24, founder: two apps, not one): asked only for connections
        // you allow to read and write. At Google an access is withdrawn per app, so going back to read
        // only never ends a reading connection of the same account.
        "google-readwrite" => Some(Provider {
            id: "google-readwrite",
            name: "Google",
            auth: at("https://accounts.google.com/o/oauth2/v2/auth", "/auth"),
            token: at("https://oauth2.googleapis.com/token", "/token"),
            revoke: at("https://oauth2.googleapis.com/revoke", "/revoke"),
            userinfo: at("https://openidconnect.googleapis.com/v1/userinfo", "/userinfo"),
            client_id: client("client_id"),
            client_secret: client("client_secret"),
        }),
        // Microsoft (M2 2.5): a public desktop app, no secret; one address for work and personal
        // accounts (`common`). It has no revocation address for such an app: removing a connection
        // forgets its access here, and you withdraw it in your Microsoft account.
        "microsoft" => Some(Provider {
            id: "microsoft",
            name: "Microsoft",
            auth: at("https://login.microsoftonline.com/common/oauth2/v2.0/authorize", "/auth"),
            token: at("https://login.microsoftonline.com/common/oauth2/v2.0/token", "/token"),
            revoke: String::new(),
            userinfo: at("https://graph.microsoft.com/v1.0/me", "/v1.0/me"),
            client_id: client("client_id"),
            client_secret: client("client_secret"),
        }),
        _ => None,
    }
}

/// The address the provider sends the browser back to.
pub fn redirect_uri() -> String {
    let port: u16 = std::env::var("ZETLYN_PORT").ok().and_then(|p| p.parse().ok()).unwrap_or(7240);
    format!("http://127.0.0.1:{port}/")
}

fn now() -> i64 {
    crate::calendar::unix_now()
}

pub(crate) fn random(n: usize) -> String {
    let mut b = vec![0u8; n];
    OsRng.fill_bytes(&mut b);
    b64url(&b)
}

/// Base64url without padding (RFC 7636).
fn b64url(b: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut s = String::with_capacity(b.len() * 4 / 3 + 3);
    for c in b.chunks(3) {
        let n = (u32::from(c[0]) << 16) | (u32::from(*c.get(1).unwrap_or(&0)) << 8) | u32::from(*c.get(2).unwrap_or(&0));
        for i in 0..=c.len() {
            s.push(A[(n >> (18 - 6 * i) & 63) as usize] as char);
        }
    }
    s
}

/// The PKCE challenge of a verifier (S256).
pub(crate) fn challenge(verifier: &str) -> String {
    b64url(&Sha256::digest(verifier.as_bytes()))
}

/// What a sign-in is at, for the page that waits for it.
#[derive(Clone, Debug, Serialize)]
#[serde(tag = "state", rename_all = "lowercase")]
pub enum Status {
    Waiting,
    Done { account: String },
    Failed { note: String },
}

struct SignIn {
    provider: String,
    /// `calendar` or `mail`: a connection of the other kind cannot take it.
    purpose: String,
    /// `read` or `write`, as asked for; what was granted is in `granted`.
    level: String,
    granted: Vec<String>,
    state: String,
    verifier: String,
    started: i64,
    /// The provider sent the browser back with it (a state counts once).
    used: bool,
    status: Status,
    finished: i64,
    refresh: Option<String>,
    /// The first access, for listing what the account holds before a connection takes it.
    access: Option<String>,
}

fn sign_ins() -> &'static Mutex<HashMap<String, SignIn>> {
    static M: OnceLock<Mutex<HashMap<String, SignIn>>> = OnceLock::new();
    M.get_or_init(Default::default)
}

/// Drops sign-ins that took too long, and finished ones nobody took.
fn prune(m: &mut HashMap<String, SignIn>, t: i64) {
    m.retain(|_, s| match s.status {
        Status::Waiting => t - s.started < SIGN_IN_SECS,
        _ => t - s.finished < CLAIM_SECS,
    });
}

/// Starts a sign-in: its id (for the page to ask after it) and the provider's address to open.
/// `hint`: the account to sign in again with, if known.
pub fn start(provider_id: &str, purpose: &str, level: &str, hint: Option<&str>) -> Result<(String, String), String> {
    let app = app_for(provider_id, level);
    let p = provider(&app).ok_or("no such provider")?;
    let scopes = scopes(&app, purpose, level).ok_or("a sign-in is for calendars or mail, to read or to read and write")?;
    if p.client_id.is_empty() {
        return Err(if level == "write" {
            format!("Zetlyn has no {} app for reading and writing yet: it was built without it (oauth-clients.local.env). Reading works.", p.name)
        } else {
            format!("Zetlyn has no {} app yet: it was built without its client id (oauth-clients.local.env).", p.name)
        });
    }
    let (id, state, verifier) = (random(12), random(24), random(32));
    let mut url = reqwest::Url::parse(&p.auth).map_err(|e| e.to_string())?;
    {
        let mut q = url.query_pairs_mut();
        q.append_pair("client_id", &p.client_id)
            .append_pair("redirect_uri", &redirect_uri())
            .append_pair("response_type", "code")
            .append_pair("scope", &scopes.join(" "))
            .append_pair("state", &state)
            .append_pair("code_challenge", &challenge(&verifier))
            .append_pair("code_challenge_method", "S256")
            .append_pair("prompt", if p.id == "microsoft" { "select_account" } else { "consent" });
        // Google: a refresh token every time, also when signing in again (Microsoft: offline_access).
        if p.id != "microsoft" {
            q.append_pair("access_type", "offline");
        }
        if let Some(h) = hint.filter(|h| h.contains('@')) {
            q.append_pair("login_hint", h);
        }
    }
    let t = now();
    let mut m = sign_ins().lock().unwrap();
    prune(&mut m, t);
    m.insert(id.clone(), SignIn { provider: p.id.into(), purpose: purpose.into(), level: level.into(), granted: vec![], state, verifier, started: t, used: false, status: Status::Waiting, finished: 0, refresh: None, access: None });
    Ok((id, url.into()))
}

pub fn status(id: &str) -> Option<Status> {
    let mut m = sign_ins().lock().unwrap();
    prune(&mut m, now());
    m.get(id).map(|s| s.status.clone())
}

fn client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder().connect_timeout(Duration::from_secs(10)).timeout(Duration::from_secs(30)).build().map_err(|e| e.to_string())
}

/// A form body (application/x-www-form-urlencoded), encoded as a URL's query is.
pub(crate) fn form_body(pairs: &[(&str, &str)]) -> String {
    let mut u = reqwest::Url::parse("http://form.invalid/").expect("a fixed address");
    u.query_pairs_mut().extend_pairs(pairs);
    u.query().unwrap_or("").to_string()
}

#[derive(Deserialize)]
struct Tokens {
    access_token: String,
    #[serde(default)]
    expires_in: Option<i64>,
    #[serde(default)]
    refresh_token: Option<String>,
    /// The scopes granted, separated by spaces (Google lets you untick some).
    #[serde(default)]
    scope: Option<String>,
}

/// The provider's error in words a person can act on.
fn token_error(status: u16, body: &str) -> String {
    let e: Value = serde_json::from_str(body).unwrap_or_default();
    match e["error"].as_str().unwrap_or("") {
        "invalid_grant" => "the provider no longer allows this access: sign in again".into(),
        "invalid_client" | "unauthorized_client" => "the provider does not know Zetlyn's app (its client id or secret)".into(),
        other if !other.is_empty() => format!("the provider refused: {other}"),
        _ => format!("the provider answered {status}"),
    }
}

/// The browser is back from the provider: the one-time code for tokens, and the account's address.
/// Returns what the tab shows.
pub async fn callback(q: &HashMap<String, String>) -> Result<String, String> {
    let state = q.get("state").map(String::as_str).unwrap_or("");
    // The sign-in this state belongs to, taken out of waiting at once: a state counts once.
    let (id, provider_id, verifier) = {
        let mut m = sign_ins().lock().unwrap();
        prune(&mut m, now());
        let found = m.iter_mut().find(|(_, s)| !s.used && !state.is_empty() && s.state == state);
        let Some((id, s)) = found else { return Err("This sign-in is unknown or has expired. Start it again in Zetlyn.".into()) };
        s.used = true;
        (id.clone(), s.provider.clone(), s.verifier.clone())
    };
    let result = finish(&provider_id, q, &verifier).await;
    let mut m = sign_ins().lock().unwrap();
    let Some(s) = m.get_mut(&id) else { return Err("This sign-in has expired. Start it again in Zetlyn.".into()) };
    s.finished = now();
    match result {
        Ok((account, refresh, access, granted)) => {
            s.status = Status::Done { account: account.clone() };
            s.refresh = Some(refresh);
            s.access = Some(access);
            s.granted = granted;
            Ok(account)
        }
        Err(note) => {
            s.status = Status::Failed { note: note.clone() };
            Err(note)
        }
    }
}

async fn finish(provider_id: &str, q: &HashMap<String, String>, verifier: &str) -> Result<(String, String, String, Vec<String>), String> {
    let p = provider(provider_id).ok_or("no such provider")?;
    if let Some(e) = q.get("error") {
        return Err(if e == "access_denied" { "You did not allow it: nothing is read.".into() } else { format!("{} refused: {e}", p.name) });
    }
    let code = q.get("code").filter(|c| !c.is_empty()).ok_or("The provider sent no code back.")?;
    let c = client()?;
    let redirect = redirect_uri();
    let mut form = vec![("grant_type", "authorization_code"), ("code", code.as_str()), ("redirect_uri", redirect.as_str()), ("client_id", p.client_id.as_str()), ("code_verifier", verifier)];
    // A public app (Microsoft's desktop app) sends no secret at all: Microsoft refuses one.
    if !p.client_secret.is_empty() {
        form.push(("client_secret", p.client_secret.as_str()));
    }
    let r = c.post(&p.token).header(reqwest::header::CONTENT_TYPE, "application/x-www-form-urlencoded").body(form_body(&form)).send().await.map_err(|_| format!("{} cannot be reached", p.name))?;
    let st = r.status().as_u16();
    let body = r.text().await.map_err(|e| e.to_string())?;
    if !(200..300).contains(&st) {
        return Err(token_error(st, &body));
    }
    let t: Tokens = serde_json::from_str(&body).map_err(|_| format!("{} answered something unexpected", p.name))?;
    let refresh = t.refresh_token.filter(|r| !r.is_empty()).ok_or_else(|| format!("{} gave no lasting access: sign in again", p.name))?;
    let me: Value = c.get(&p.userinfo).bearer_auth(&t.access_token).send().await.map_err(|_| format!("{} cannot be reached", p.name))?.json().await.map_err(|e| e.to_string())?;
    // Google's userinfo says `email`; Microsoft's /me says `mail`, or `userPrincipalName` for an
    // account without a mailbox address of its own.
    let account = ["email", "mail", "userPrincipalName"].iter().find_map(|k| me[*k].as_str().filter(|e| e.contains('@'))).ok_or("The account's address did not come back.")?.to_string();
    let granted = t.scope.unwrap_or_default().split_whitespace().map(String::from).collect();
    Ok((account, refresh, t.access_token, granted))
}

/// A finished sign-in's account and first access (to list its calendars before a connection
/// takes it).
pub fn pending(id: &str) -> Option<(String, String)> {
    let mut m = sign_ins().lock().unwrap();
    prune(&mut m, now());
    let s = m.get(id)?;
    let Status::Done { account } = &s.status else { return None };
    Some((account.clone(), s.access.clone()?))
}

/// What a connection keeps sealed: which provider, the account, the refresh token, and whether
/// Google granted writing (`write`) or only reading (`read`).
#[derive(Serialize, Deserialize)]
struct Kept {
    provider: String,
    account: String,
    refresh: String,
    #[serde(default = "read_level")]
    level: String,
}

fn read_level() -> String {
    "read".into()
}

/// A connection takes a finished sign-in: its refresh token goes into the connection's sealed
/// secret. Returns the provider and the account.
/// Returns the provider, the account and the level granted: `write` only when writing was asked
/// for and Google granted its scope.
/// `level`: the connection's own (`read` or `write`); a sign-in for the other is refused, so a
/// read-only connection never holds an access of the app that may write, nor the other way round.
pub fn claim(id: &str, connection: &str, purpose: &str, level: &str) -> Result<(String, String, String), String> {
    let s = {
        let mut m = sign_ins().lock().unwrap();
        prune(&mut m, now());
        match m.get(id) {
            None => return Err("This sign-in has expired: sign in again.".into()),
            Some(s) if !matches!(s.status, Status::Done { .. }) => return Err("The sign-in is not finished.".into()),
            Some(s) if s.level != level => {
                return Err(if level == "write" { "This sign-in was for reading only: sign in again here, allowing writing.".into() } else { "This sign-in was for reading and writing; this connection only reads: sign in again here.".into() });
            }
            Some(s) if s.purpose != purpose => {
                let what = |p: &str| if p == "mail" { "mail" } else { "calendars" };
                return Err(format!("This sign-in allowed reading your {}, not your {}: sign in again here.", what(&s.purpose), what(purpose)));
            }
            Some(_) => m.remove(id).unwrap(),
        }
    };
    let level = if s.level == "write" && s.granted.iter().any(|g| g == write_scope(&s.purpose)) { "write" } else { "read" }.to_string();
    let (Status::Done { account }, Some(refresh)) = (s.status, s.refresh) else { return Err("The sign-in is not finished.".into()) };
    let kept = Kept { provider: s.provider.clone(), account: account.clone(), refresh, level: level.clone() };
    crate::secrets::set(connection, &serde_json::to_string(&kept).map_err(|e| e.to_string())?)?;
    tokens().lock().unwrap().remove(connection);
    Ok((s.provider, account, level))
}

/// Whether a connection's access at the provider may write (`write`) or only read (`read`).
pub fn level(connection: &str) -> Option<String> {
    Some(kept(connection)?.level)
}

fn kept(connection: &str) -> Option<Kept> {
    let mut k: Kept = serde_json::from_str(&crate::secrets::get(connection)?).ok()?;
    // Kept before the two apps (0.0.3): `google` was the app that reads.
    if k.provider == "google" {
        k.provider = "google-readonly".into();
    }
    Some(k)
}

/// Whether a connection holds an account's access, and which account.
pub fn account(connection: &str) -> Option<String> {
    Some(kept(connection)?.account)
}

fn tokens() -> &'static Mutex<HashMap<String, (String, i64)>> {
    static M: OnceLock<Mutex<HashMap<String, (String, i64)>>> = OnceLock::new();
    M.get_or_init(Default::default)
}

/// A valid access token for a connection, renewed when needed. The error says what to do.
pub async fn access_token(connection: &str) -> Result<String, String> {
    if let Some((tok, until)) = tokens().lock().unwrap().get(connection) {
        if *until > now() + 60 {
            return Ok(tok.clone());
        }
    }
    let k: Kept = crate::secrets::get(connection).and_then(|s| serde_json::from_str(&s).ok()).ok_or("not signed in: sign in again")?;
    let p = provider(&k.provider).ok_or("no such provider")?;
    let mut form = vec![("grant_type", "refresh_token"), ("refresh_token", k.refresh.as_str()), ("client_id", p.client_id.as_str())];
    if !p.client_secret.is_empty() {
        form.push(("client_secret", p.client_secret.as_str()));
    }
    let r = client()?.post(&p.token).header(reqwest::header::CONTENT_TYPE, "application/x-www-form-urlencoded").body(form_body(&form)).send().await.map_err(|_| format!("{} cannot be reached", p.name))?;
    let st = r.status().as_u16();
    let body = r.text().await.map_err(|e| e.to_string())?;
    if !(200..300).contains(&st) {
        crate::activity::requests(connection, 1);
        return Err(token_error(st, &body));
    }
    crate::activity::renewed(connection);
    let t: Tokens = serde_json::from_str(&body).map_err(|_| format!("{} answered something unexpected", p.name))?;
    // Some providers (Microsoft) hand out a new lasting access with each renewal: keep that one.
    if let Some(r) = t.refresh_token.as_ref().filter(|r| !r.is_empty() && **r != k.refresh) {
        let new = Kept { provider: k.provider.clone(), account: k.account.clone(), refresh: r.clone(), level: k.level.clone() };
        crate::secrets::set(connection, &serde_json::to_string(&new).map_err(|e| e.to_string())?)?;
    }
    tokens().lock().unwrap().insert(connection.to_string(), (t.access_token.clone(), now() + t.expires_in.unwrap_or(3600)));
    Ok(t.access_token)
}

/// Forgets a connection's access token (the provider refused it): the next one is renewed.
pub fn drop_access(connection: &str) {
    tokens().lock().unwrap().remove(connection);
}

/// Withdraws a connection's access at its provider and forgets it here. Forgotten here even when
/// the provider cannot be reached (the access then ends when you remove Zetlyn at the provider).
/// `others`: the connections that stay. If one of them reads the same account, the access is only
/// forgotten here: a provider such as Google withdraws an account's whole access to Zetlyn at once,
/// which would end the other connection too. What was done, in words (`None`: no access held).
pub async fn revoke(connection: &str, others: &[String]) -> Result<Option<String>, String> {
    tokens().lock().unwrap().remove(connection);
    let Some(k) = kept(connection) else { return Ok(None) };
    let shared = others.iter().filter(|o| o.as_str() != connection).filter_map(|o| kept(o)).any(|o| o.provider == k.provider && o.account.eq_ignore_ascii_case(&k.account));
    let name = provider(&k.provider).map(|p| p.name.to_string()).unwrap_or_else(|| k.provider.clone());
    let mut said = Ok(Some(format!("withdrew Zetlyn's access at {name} ({})", k.account)));
    if shared {
        crate::secrets::remove(connection)?;
        return Ok(Some(format!("forgot the access to {} here; not withdrawn at {name}, as another connection reads the same account", k.account)));
    }
    if let Some(p) = provider(&k.provider).filter(|p| p.revoke.is_empty()) {
        // No revocation address (Microsoft): forgotten here; you withdraw it at the provider.
        crate::secrets::remove(connection)?;
        let _ = p;
        return Ok(Some(format!("forgot the access to {} here; withdraw Zetlyn in your Microsoft account too (account.microsoft.com → Privacy → Apps and services, or for work myapps.microsoft.com)", k.account)));
    }
    if let Some(p) = provider(&k.provider) {
        let r = match client() {
            Ok(c) => c.post(&p.revoke).header(reqwest::header::CONTENT_TYPE, "application/x-www-form-urlencoded").body(form_body(&[("token", k.refresh.as_str())])).send().await.map_err(|_| format!("{} cannot be reached", p.name)),
            Err(e) => Err(e),
        };
        if let Err(e) = r {
            said = Err(format!("{e}: remove Zetlyn's access in your {} account yourself", p.name));
        }
    }
    crate::secrets::remove(connection)?;
    said
}

/// The page the browser tab shows after the provider: plain, no script.
pub fn page(result: &Result<String, String>) -> String {
    let (title, body) = match result {
        Ok(account) => ("Connected".to_string(), format!("Connected as <b>{}</b>. You can close this tab and go back to Zetlyn.", esc(account))),
        Err(note) => ("Not connected".to_string(), format!("{} You can close this tab.", esc(note))),
    };
    page_with(&title, &body)
}

pub(crate) fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

/// The tab's page with its title and body (HTML, escaped by the caller).
pub(crate) fn page_with(title: &str, body: &str) -> String {
    format!(
        "<!DOCTYPE html><html lang=\"en\"><head><meta charset=\"utf-8\"><title>Zetlyn · {title}</title><style>body{{font:17px/1.5 -apple-system,system-ui,sans-serif;background:#f2efe8;color:#1b1f24;display:grid;place-items:center;min-height:90vh;margin:0}}main{{max-width:460px;padding:28px 32px;background:#faf9f5;border:1.5px solid #1b1f24;box-shadow:6px 6px 0 #d5d0c4}}h1{{margin:0 0 8px;font-size:24px}}</style></head><body><main><h1>{title}</h1><p>{body}</p></main></body></html>"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pkce_is_base64url_of_sha256() {
        // Computed independently (Python: urlsafe_b64encode(sha256(verifier)), without padding).
        assert_eq!(challenge("dBjftJeZ4CVP-mB92K1uhbF8kVsOD1N7m_cF9bFh0aM"), "CCNux9gaGiotik6PwMHa48ZbelQGEK6y1AfspWq5RU0");
        assert_eq!(b64url(b"f"), "Zg");
        assert_eq!(b64url(b"fo"), "Zm8");
        assert_eq!(b64url(b"foo"), "Zm9v");
        assert_eq!(random(32).len(), 43);
    }

    #[test]
    fn a_sign_in_asks_for_reading_only_and_counts_once() {
        // SAFETY: tests in this module alone set these.
        unsafe {
            std::env::set_var("ZETLYN_GOOGLE_READONLY_CLIENT_ID", "test-client");
            std::env::set_var("ZETLYN_GOOGLE_READWRITE_CLIENT_ID", "test-write-client");
            std::env::set_var("ZETLYN_OAUTH_GOOGLE_BASE", "http://127.0.0.1:9/fake");
        }
        let (id, url) = start("google", "calendar", "read", Some("me@example.com")).unwrap();
        let u = reqwest::Url::parse(&url).unwrap();
        let q: HashMap<String, String> = u.query_pairs().into_owned().collect();
        assert!(url.starts_with("http://127.0.0.1:9/fake/auth?"));
        assert_eq!(q["client_id"], "test-client");
        assert_eq!(q["code_challenge_method"], "S256");
        assert_eq!(q["login_hint"], "me@example.com");
        assert!(q["redirect_uri"].starts_with("http://127.0.0.1:"));
        // Only reading scopes, besides who you are.
        for s in q["scope"].split(' ') {
            assert!(matches!(s, "openid" | "email") || s.ends_with(".readonly"), "{s}");
        }
        assert!(matches!(status(&id), Some(Status::Waiting)));
        // A state Zetlyn did not issue is refused; so is a sign-in nobody finished.
        let rt = tokio::runtime::Runtime::new().unwrap();
        let wrong: HashMap<String, String> = [("state".into(), "made-up".into()), ("code".into(), "x".into())].into();
        assert!(rt.block_on(callback(&wrong)).is_err());
        assert!(claim(&id, "c1", "calendar", "read").is_err());
        assert!(matches!(status(&id), Some(Status::Waiting)), "asking does not end it");
        assert!(start("nobody", "calendar", "read", None).is_err());
        assert!(start("google", "contacts", "read", None).is_err(), "only calendars or mail");
        assert!(start("google", "mail", "delete", None).is_err(), "only read or write");
        // Two apps: reading signs in with the read app, reading and writing with the other; the read
        // app is never asked for a scope that writes.
        let client_of = |level: &str| -> String {
            let (_, url) = start("google", "mail", level, None).unwrap();
            reqwest::Url::parse(&url).unwrap().query_pairs().find(|(k, _)| k == "client_id").unwrap().1.into_owned()
        };
        assert_eq!((client_of("read"), client_of("write")), ("test-client".to_string(), "test-write-client".to_string()));
        assert!(scopes("google-readonly", "mail", "write").is_none() && scopes("google-readonly", "calendar", "write").is_none());
        assert!(scopes("google-readwrite", "mail", "read").is_none(), "the write app is only for writing connections");
        assert_eq!((app_for("google", "read"), app_for("google", "write")), ("google-readonly".to_string(), "google-readwrite".to_string()));
        let scope_of = |purpose: &str, level: &str| -> Vec<String> {
            let (_, url) = start("google", purpose, level, None).unwrap();
            let q: HashMap<String, String> = reqwest::Url::parse(&url).unwrap().query_pairs().into_owned().collect();
            q["scope"].split(' ').map(String::from).collect()
        };
        // Mail: reading only, never the scope that may send and delete.
        assert_eq!(scope_of("mail", "read"), ["openid", "email", "https://www.googleapis.com/auth/gmail.readonly"]);
        // Read and write: drafts and appointments, never modify (archive, trash) or the full mailbox.
        let w = scope_of("mail", "write");
        assert!(w.contains(&"https://www.googleapis.com/auth/gmail.compose".to_string()));
        assert!(scope_of("calendar", "write").contains(&"https://www.googleapis.com/auth/calendar.events".to_string()));
        for x in [w, scope_of("calendar", "write")] {
            assert!(!x.iter().any(|s| s.ends_with("gmail.modify") || s.contains("mail.google.com") || s.ends_with("/auth/calendar")), "{x:?}");
        }
    }
}
