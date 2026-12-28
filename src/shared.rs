//! Shared matters in a family (MILESTONE M3 3.2, decided 2026-12-28): "Moving house", "Grandma's
//! 80th", "The school year": dates, tasks with who does them, notes (documents in 3.2b).
//!
//! - **One log of changes per matter**, sealed with a key that lives only in the matter's link
//!   (`https://zetlyn.com/s/#<id>.<key>`), kept at the relay as a sealed mailbox (`zetlyn-relay`'s
//!   `shared`). Every member holds a full copy: a browser with the link, or a Zetlyn that joined.
//! - **Everyone may change everything** (decided); every change is signed inside by its author's key
//!   (this Zetlyn signs with its own), so each shows who made it; a change whose signature does not
//!   hold is not taken. The state is the latest change of each thing.
//! - **Who sees what:** everyone in the matter sees everything in it, and nothing else of yours: only
//!   what someone puts in. A matter belongs to one of your areas of life.
//! - Kept in `data/shared/<id>.sealed` (sealed with this computer's key: the link's key is in it).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use zetlyn_relay::core::{b64, open_sym, random, seal_sym, unb64, verify_sig};

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct By {
    pub name: String,
    pub key: String,
}

/// One change, as every member writes it (the page `/s/` too).
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Op {
    pub v: u32,
    pub op: String,
    /// Milliseconds.
    pub at: i64,
    pub by: By,
    pub item: String,
    /// `title`, `date`, `task`, `note` (and `doc`, 3.2b).
    pub kind: String,
    #[serde(default)]
    pub del: bool,
    /// The thing's fields as JSON text: signed as it is.
    pub body: String,
    pub sig: String,
    /// Its number in the relay's log (not sealed).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub n: Option<u64>,
}

/// What a change's signature covers.
pub fn signed(o: &Op) -> String {
    format!("zetlyn shared v1\n{}\n{}\n{}\n{}\n{}\n{}\n{}", o.op, o.at, o.by.name, o.item, o.kind, if o.del { 1 } else { 0 }, o.body)
}

pub fn valid(o: &Op) -> bool {
    o.v == 1 && verify_sig(&o.by.key, signed(o).as_bytes(), &o.sig).is_ok()
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Matter {
    pub id: String,
    pub key: String,
    /// The maker's token (only the maker deletes the matter); empty for a member.
    #[serde(default)]
    pub token: String,
    /// Your name in this matter.
    pub name: String,
    pub area: String,
    pub relay: String,
    pub joined: i64,
    /// The next number to fetch from the relay's log.
    #[serde(default)]
    pub next: u64,
    #[serde(default)]
    pub ops: Vec<Op>,
    /// Changes not taken (their signature does not hold).
    #[serde(default)]
    pub refused: usize,
    /// Changes you have seen (by count), for Today.
    #[serde(default)]
    pub seen: usize,
    /// Reminders you said "Got it" to: `<item>|<day>` (3.2c).
    #[serde(default)]
    pub reminded: Vec<String>,
}

/// A reminder for Today (3.2c): yours (`mine`), or another member's task close to its date, for the
/// maker to nudge them (`theirs`).
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Reminder {
    pub key: String,
    pub item: String,
    pub kind: &'static str,
    pub title: String,
    pub who: String,
    pub day: String,
    pub done_able: bool,
}

/// What is due: your tasks (by your name) and the matter's dates, within two days or overdue (dates:
/// today or tomorrow); for the maker, others' tasks too. Not what you said "Got it" to.
pub fn reminders(m: &Matter, today: i64) -> Vec<Reminder> {
    let (_, things) = state(&m.ops);
    let me = m.name.trim().to_lowercase();
    let mut out = vec![];
    for t in &things {
        let f = &t.fields;
        let (day, kind) = match t.kind.as_str() {
            "task" if f["done"] != json!(true) => (f["due"].as_str().unwrap_or(""), "task"),
            "date" => (f["day"].as_str().unwrap_or(""), "date"),
            _ => continue,
        };
        let Some(d) = crate::world::parse_day(day) else { continue };
        let who = f["who"].as_str().unwrap_or("").trim().to_string();
        let key = format!("{}|{day}", t.id);
        if m.reminded.contains(&key) {
            continue;
        }
        let close = if kind == "date" { (today..=today + 1).contains(&d) } else { d <= today + 2 };
        if !close {
            continue;
        }
        let mine = kind == "date" || who.to_lowercase() == me;
        let theirs = kind == "task" && !who.is_empty() && !mine && !m.token.is_empty();
        if mine || theirs {
            out.push(Reminder { key, item: t.id.clone(), kind: if mine { "mine" } else { "theirs" }, title: f["title"].as_str().unwrap_or("").into(), who, day: day.into(), done_able: kind == "task" && mine });
        }
    }
    out.sort_by(|a, b| a.day.cmp(&b.day).then(a.title.cmp(&b.title)));
    out
}

/// The text you can send another member about their task.
pub fn nudge_text(m: &Matter, r: &Reminder) -> String {
    let (title, _) = state(&m.ops);
    format!("Hi {}, a reminder for “{title}”: “{}” by {}. {}", r.who, r.title, r.day, link(m))
}

static DIR: OnceLock<PathBuf> = OnceLock::new();

pub fn set_dir(data: &Path) {
    let _ = DIR.set(data.join("shared"));
}

fn dir() -> PathBuf {
    DIR.get().cloned().unwrap_or_else(|| PathBuf::from("data/shared"))
}

/// Milliseconds, never earlier than the matter's latest change: two changes of yours to the same
/// thing keep their order, the later one wins.
fn now_ms(m: &Matter) -> i64 {
    let t = crate::clock::system_now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0);
    t.max(m.ops.iter().map(|o| o.at + 1).max().unwrap_or(0))
}

fn id_ok(id: &str) -> bool {
    id.len() == 22 && unb64(id).is_some_and(|b| b.len() == 16)
}

pub fn save(m: &Matter) -> Result<(), String> {
    std::fs::create_dir_all(dir()).map_err(|e| e.to_string())?;
    let sealed = crate::sealed::seal(&serde_json::to_vec(m).map_err(|e| e.to_string())?)?;
    std::fs::write(dir().join(format!("{}.sealed", m.id)), sealed).map_err(|e| e.to_string())
}

pub fn get(id: &str) -> Option<Matter> {
    if !id_ok(id) {
        return None;
    }
    serde_json::from_slice(&crate::sealed::open(&std::fs::read(dir().join(format!("{id}.sealed"))).ok()?).ok()?).ok()
}

pub fn list() -> Vec<Matter> {
    let mut out: Vec<Matter> = std::fs::read_dir(dir()).into_iter().flatten().flatten().filter_map(|e| e.path().file_stem().map(|s| s.to_string_lossy().into_owned())).filter_map(|id| get(&id)).collect();
    out.sort_by_key(|m| -m.joined);
    out
}

pub fn link(m: &Matter) -> String {
    format!("{}/s/#{}.{}", m.relay, m.id, m.key)
}

/// A link's id and key: `…/s/#<id>.<key>`.
pub fn parse_link(link: &str) -> Option<(String, String, String)> {
    let (base, frag) = link.trim().split_once("/s/#")?;
    let (id, key) = frag.split_once('.')?;
    let key = key.trim();
    (id_ok(id) && unb64(key).is_some_and(|k| k.len() == 32) && (base.starts_with("https://") || base.starts_with("http://127.0.0.1:"))).then(|| (base.to_string(), id.to_string(), key.to_string()))
}

/* ---------- the state ---------- */

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Thing {
    pub id: String,
    pub kind: String,
    pub fields: Value,
    pub by: String,
    pub at: i64,
}

/// The latest valid change of each thing wins (by time, then the change's id); deleted is gone.
pub fn state(ops: &[Op]) -> (String, Vec<Thing>) {
    let mut sorted: Vec<&Op> = ops.iter().collect();
    sorted.sort_by(|a, b| a.at.cmp(&b.at).then(a.op.cmp(&b.op)));
    let mut title = String::new();
    let mut items: BTreeMap<String, Thing> = BTreeMap::new();
    for o in sorted {
        let body: Value = serde_json::from_str(&o.body).unwrap_or(json!({}));
        if o.kind == "title" {
            if let Some(t) = body["text"].as_str() {
                title = t.to_string();
            }
            continue;
        }
        if o.del {
            items.remove(&o.item);
        } else {
            items.insert(o.item.clone(), Thing { id: o.item.clone(), kind: o.kind.clone(), fields: body, by: o.by.name.clone(), at: o.at });
        }
    }
    (title, items.into_values().collect())
}

/// A thing's fields as you set them, checked and trimmed: what the page writes too.
pub fn clean(kind: &str, set: &Value) -> Result<Value, String> {
    let s = |k: &str, max: usize| set[k].as_str().unwrap_or("").trim().chars().take(max).collect::<String>();
    let day_ok = |d: &str| d.is_empty() || crate::world::parse_day(d).is_some();
    Ok(match kind {
        "title" => {
            let t = s("text", 120);
            if t.is_empty() { return Err("a title".into()); }
            json!({ "text": t })
        }
        "date" => {
            let (t, d, h) = (s("title", 120), s("day", 10), s("time", 5));
            if t.is_empty() || d.is_empty() || !day_ok(&d) { return Err("a date needs what and a day".into()); }
            json!({ "title": t, "day": d, "time": h })
        }
        "task" => {
            let (t, due) = (s("title", 160), s("due", 10));
            if t.is_empty() || !day_ok(&due) { return Err("a task needs what (and a day, if any)".into()); }
            json!({ "title": t, "who": s("who", 40), "due": due, "done": set["done"].as_bool() == Some(true) })
        }
        "note" => {
            let t = s("text", 2000);
            if t.is_empty() { return Err("a note needs text".into()); }
            json!({ "text": t })
        }
        // A document (3.2b): what the log says about the sealed file at the relay.
        "doc" => {
            let (name, file, sha) = (s("name", 120), s("file", 22), s("sha", 64));
            let size = set["size"].as_u64().unwrap_or(0);
            if name.is_empty() || unb64(&file).is_none_or(|b| b.len() != 16) || sha.len() != 64 || !sha.bytes().all(|c| c.is_ascii_hexdigit()) || size > 10 * 1024 * 1024 {
                return Err("a document: name, file, sha, size".into());
            }
            json!({ "name": name, "size": size, "type": s("type", 80), "file": file, "sha": sha })
        }
        _ => return Err("a title, date, task, note or document".into()),
    })
}

/* ---------- the relay ---------- */

fn http() -> reqwest::Client {
    reqwest::Client::builder().timeout(std::time::Duration::from_secs(20)).build().unwrap_or_default()
}

fn key_of(m: &Matter) -> Result<[u8; 32], String> {
    unb64(&m.key).and_then(|k| k.try_into().ok()).ok_or("the matter's key is damaged".into())
}

fn token_hash(t: &str) -> String {
    use sha2::Digest;
    hex::encode(sha2::Sha256::digest(t.as_bytes()))
}

/// Makes a matter at the relay and names it.
pub async fn create(title: &str, name: &str, area: &str) -> Result<Matter, String> {
    let (title, name) = (title.trim(), name.trim());
    if title.is_empty() || name.is_empty() {
        return Err("a title and your name".into());
    }
    let (mut idb, mut key, mut tok) = ([0u8; 16], [0u8; 32], [0u8; 32]);
    random(&mut idb);
    random(&mut key);
    random(&mut tok);
    let mut m = Matter { id: b64(&idb), key: b64(&key), token: b64(&tok), name: name.chars().take(40).collect(), area: area.into(), relay: crate::meet::relay(), joined: crate::calendar::unix_now(), ..Default::default() };
    let r = http().post(format!("{}/api/sm", m.relay)).json(&json!({ "id": m.id, "token_hash": token_hash(&m.token) })).send().await.map_err(|e| format!("the relay cannot be reached: {e}"))?;
    if !r.status().is_success() {
        return Err(format!("the relay refused it: {}", r.text().await.unwrap_or_default()));
    }
    save(&m)?;
    change(&mut m, "title", "title", json!({ "text": title.chars().take(120).collect::<String>() }), false).await?;
    Ok(m)
}

/// Joins a matter by its link.
pub async fn join(link: &str, name: &str, area: &str) -> Result<Matter, String> {
    let (relay, id, key) = parse_link(link).ok_or("that is not a shared matter's link (…/s/#…)")?;
    if name.trim().is_empty() {
        return Err("your name, so the others see who changed what".into());
    }
    if get(&id).is_some() {
        return Err("you are in this matter already".into());
    }
    let mut m = Matter { id, key, name: name.trim().chars().take(40).collect(), area: area.into(), relay, joined: crate::calendar::unix_now(), ..Default::default() };
    sync(&mut m).await?;
    if !m.ops.is_empty() && m.ops.iter().all(|o| o.kind != "title") {
        return Err("this link does not open the matter".into());
    }
    m.seen = m.ops.len();
    save(&m)?;
    Ok(m)
}

/// A change by you, signed with this computer's key, sealed and added to the log.
pub async fn change(m: &mut Matter, item: &str, kind: &str, set: Value, del: bool) -> Result<(), String> {
    if !["title", "date", "task", "note", "doc"].contains(&kind) {
        return Err("a title, date, task, note or document".into());
    }
    let mut opb = [0u8; 12];
    random(&mut opb);
    let mut o = Op { v: 1, op: b64(&opb), at: now_ms(m), by: By { name: m.name.clone(), key: crate::portrait::public_key() }, item: item.into(), kind: kind.into(), del, body: set.to_string(), sig: String::new(), n: None };
    o.sig = crate::portrait::sign_bytes(signed(&o).as_bytes());
    let mut plain = serde_json::to_value(&o).map_err(|e| e.to_string())?;
    if let Some(x) = plain.as_object_mut() {
        x.remove("n");
    }
    let sealed = seal_sym(&key_of(m)?, plain.to_string().as_bytes())?;
    let r = http().post(format!("{}/api/sm/{}/ops", m.relay, m.id)).json(&json!({ "sealed": sealed })).send().await.map_err(|e| format!("the relay cannot be reached: {e}"))?;
    if !r.status().is_success() {
        return Err(format!("the relay refused it: {}", r.text().await.unwrap_or_default()));
    }
    sync(m).await?;
    m.seen = m.ops.len();
    save(m)
}

/// Fetches the changes not here yet; keeps the valid ones. Returns how many came.
pub async fn sync(m: &mut Matter) -> Result<usize, String> {
    let key = key_of(m)?;
    let mut n = 0;
    loop {
        let r = http().get(format!("{}/api/sm/{}/ops?from={}", m.relay, m.id, m.next)).send().await.map_err(|e| e.to_string())?;
        if r.status() == reqwest::StatusCode::NOT_FOUND {
            return Err("the matter was deleted at the relay".into());
        }
        let v: Value = r.json().await.map_err(|e| e.to_string())?;
        for x in v["ops"].as_array().into_iter().flatten() {
            let Ok(plain) = open_sym(&key, x["sealed"].as_str().unwrap_or("")) else {
                m.refused += 1;
                continue;
            };
            match serde_json::from_slice::<Op>(&plain) {
                Ok(mut o) if valid(&o) => {
                    o.n = x["n"].as_u64();
                    if !m.ops.iter().any(|p| p.op == o.op) {
                        m.ops.push(o);
                        n += 1;
                    }
                }
                _ => m.refused += 1,
            }
        }
        m.next = v["next"].as_u64().unwrap_or(m.next);
        if m.next >= v["total"].as_u64().unwrap_or(0) {
            break;
        }
    }
    save(m)?;
    Ok(n)
}

/// Adds a document: sealed here with the matter's key, kept at the relay, named in the log.
pub async fn add_doc(m: &mut Matter, name: &str, content_type: &str, bytes: &[u8]) -> Result<(), String> {
    use sha2::Digest;
    if bytes.is_empty() || bytes.len() > 10 * 1024 * 1024 {
        return Err("a document of at most 10 MB".into());
    }
    let sha = hex::encode(sha2::Sha256::digest(bytes));
    let sealed = unb64(&seal_sym(&key_of(m)?, bytes)?).ok_or("could not seal")?;
    let r = http().post(format!("{}/api/sm/{}/files", m.relay, m.id)).header("content-type", "application/octet-stream").body(sealed).send().await.map_err(|e| format!("the relay cannot be reached: {e}"))?;
    let v: Value = r.json().await.map_err(|e| e.to_string())?;
    let file = v["file"].as_str().ok_or_else(|| format!("the relay refused it: {}", v["error"].as_str().unwrap_or("")))?.to_string();
    let set = clean("doc", &json!({ "name": name, "size": bytes.len(), "type": content_type, "file": file, "sha": sha }))?;
    let mut r = [0u8; 9];
    random(&mut r);
    change(m, &b64(&r), "doc", set, false).await
}

/// A document's bytes: fetched, opened with the matter's key, checked against what was shared.
pub async fn get_doc(m: &Matter, item: &str) -> Result<(String, Vec<u8>), String> {
    use sha2::Digest;
    let (_, things) = state(&m.ops);
    let t = things.into_iter().find(|t| t.id == item && t.kind == "doc").ok_or("no such document")?;
    let file = t.fields["file"].as_str().unwrap_or("");
    let r = http().get(format!("{}/api/sm/{}/files/{file}", m.relay, m.id)).send().await.map_err(|e| e.to_string())?;
    if !r.status().is_success() {
        return Err("the document is not there any more".into());
    }
    let sealed = r.bytes().await.map_err(|e| e.to_string())?;
    let plain = open_sym(&key_of(m)?, &b64(&sealed))?;
    if hex::encode(sha2::Sha256::digest(&plain)) != t.fields["sha"].as_str().unwrap_or("") {
        return Err("the document does not match what was shared".into());
    }
    Ok((t.fields["name"].as_str().unwrap_or("document").to_string(), plain))
}

/// Removes a document for everyone: from the log, and its sealed bytes from the relay.
pub async fn remove_doc(m: &mut Matter, item: &str) -> Result<(), String> {
    let (_, things) = state(&m.ops);
    let file = things.iter().find(|t| t.id == item && t.kind == "doc").and_then(|t| t.fields["file"].as_str().map(String::from)).ok_or("no such document")?;
    change(m, item, "doc", json!({}), true).await?;
    let _ = http().post(format!("{}/api/sm/{}/files/{file}/delete", m.relay, m.id)).send().await;
    Ok(())
}

/// The maker deletes the matter at the relay; a member only leaves (here).
pub async fn remove(m: &Matter) -> Result<(), String> {
    if !m.token.is_empty() {
        let r = http().post(format!("{}/api/sm/{}/delete", m.relay, m.id)).json(&json!({ "token": m.token })).send().await.map_err(|e| e.to_string())?;
        if !r.status().is_success() && r.status() != reqwest::StatusCode::NOT_FOUND {
            return Err(format!("the relay refused it: {}", r.text().await.unwrap_or_default()));
        }
    }
    std::fs::remove_file(dir().join(format!("{}.sealed", m.id))).map_err(|e| e.to_string())
}

/// Fetches every matter's new changes every two minutes.
pub fn start() {
    tokio::spawn(async {
        loop {
            tokio::time::sleep(std::time::Duration::from_secs(120)).await;
            for mut m in list() {
                let _ = sync(&mut m).await;
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn op(at: i64, op: &str, item: &str, kind: &str, body: Value, del: bool) -> Op {
        Op { v: 1, op: op.into(), at, by: By { name: "Sam".into(), key: String::new() }, item: item.into(), kind: kind.into(), del, body: body.to_string(), sig: String::new(), n: None }
    }

    #[test]
    fn the_latest_change_of_each_thing_wins_and_deleted_is_gone() {
        let ops = vec![
            op(1, "a", "title", "title", json!({ "text": "Moving house" }), false),
            op(2, "b", "t1", "task", json!({ "title": "Book the van", "done": false }), false),
            op(4, "c", "t1", "task", json!({ "title": "Book the van", "done": true }), false),
            op(3, "d", "n1", "note", json!({ "text": "Keys at Kim's" }), false),
            op(5, "e", "n1", "note", json!({}), true),
        ];
        let (title, things) = state(&ops);
        assert_eq!(title, "Moving house");
        assert_eq!(things.len(), 1);
        assert_eq!(things[0].fields["done"], json!(true), "the later change wins, whatever order they came in");
    }

    #[test]
    fn reminders_for_my_tasks_and_dates_and_for_the_maker_others_tasks() {
        let today = crate::world::parse_day("2027-03-10").unwrap();
        let mut m = Matter { name: "Alex".into(), token: "t".into(), ..Default::default() };
        m.ops = vec![
            op(1, "a", "t1", "task", json!({ "title": "Pack", "who": "alex", "due": "2027-03-11" }), false),
            op(2, "b", "t2", "task", json!({ "title": "Boxes", "who": "Kim", "due": "2027-03-09" }), false),
            op(3, "c", "t3", "task", json!({ "title": "Later", "who": "Alex", "due": "2027-03-20" }), false),
            op(4, "d", "t4", "task", json!({ "title": "Done", "who": "Alex", "due": "2027-03-10", "done": true }), false),
            op(5, "e", "d1", "date", json!({ "title": "Van", "day": "2027-03-11" }), false),
        ];
        let r = reminders(&m, today);
        let got: Vec<(&str, &str)> = r.iter().map(|x| (x.title.as_str(), x.kind)).collect();
        assert_eq!(got, vec![("Boxes", "theirs"), ("Pack", "mine"), ("Van", "mine")]);
        m.token.clear();
        assert!(reminders(&m, today).iter().all(|x| x.kind == "mine"), "only the maker nudges others");
        m.reminded.push("t1|2027-03-11".into());
        assert!(!reminders(&m, today).iter().any(|x| x.title == "Pack"), "Got it: not again");
    }

    #[test]
    fn a_link_is_read_only_when_it_is_one() {
        let id = b64(&[1u8; 16]);
        let key = b64(&[2u8; 32]);
        assert_eq!(parse_link(&format!("https://zetlyn.com/s/#{id}.{key}")).map(|x| x.1), Some(id.clone()));
        assert!(parse_link(&format!("https://zetlyn.com/t/#{id}.{key}")).is_none(), "an invitation is not a matter");
        assert!(parse_link(&format!("http://evil.example/s/#{id}.{key}")).is_none(), "plain http only on this computer");
        assert!(parse_link("nonsense").is_none());
    }
}
