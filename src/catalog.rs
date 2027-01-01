//! Ready starts and block apps to find on zetlyn.com (MILESTONE M5, decided 2026-12-28): published
//! signed by their author's key (yours: this computer's), listed only after the founder approved
//! them (`zetlyn-relay`'s `catalog`), installed only after you approve them, as before.
//!
//! - **Publishing** a ready start sends its file (how a mandate works, never your data: see
//!   `starts`); a block app, its package (its `block.json`, program and source). Signed here.
//! - **Adding** one checks its signature again here; a ready start comes in like one from a file
//!   (its limits only narrow), a block app is proposed and waits for your approval in Tools, with
//!   its author named.
//! - No payments.

use std::path::Path;

use serde_json::{Value, json};
use zetlyn_relay::core::{b64, canonical_json, unb64, verify_sig};

use crate::domain::Zetlyn;

fn http() -> reqwest::Client {
    reqwest::Client::builder().timeout(std::time::Duration::from_secs(60)).build().unwrap_or_default()
}

fn now() -> i64 {
    crate::calendar::unix_now()
}

async fn author(z: &Zetlyn) -> Value {
    let name = crate::a2a::overview(z).await.ok().and_then(|o| o["me"]["name"].as_str().map(String::from)).unwrap_or_else(|| "Zetlyn".into());
    json!({ "name": name, "key": crate::portrait::public_key() })
}

async fn send(z: &Zetlyn, kind: &str, name: &str, about: &str, content: Value) -> Result<Value, String> {
    let entry = json!({ "v": 1, "kind": kind, "name": name.trim().chars().take(80).collect::<String>(), "about": about.trim().chars().take(600).collect::<String>(), "author": author(z).await, "content": content, "published_at": now() });
    let signature = crate::portrait::sign_bytes(canonical_json(&entry).as_bytes());
    let r = http().post(format!("{}/api/catalog", crate::meet::relay())).json(&json!({ "entry": entry, "signature": signature })).send().await.map_err(|e| format!("the relay cannot be reached: {e}"))?;
    let status = r.status();
    let v: Value = r.json().await.unwrap_or(json!({}));
    if !status.is_success() {
        return Err(format!("the relay refused it: {}", v["error"].as_str().unwrap_or(status.as_str())));
    }
    Ok(v)
}

/// Publishes one of your ready starts: it waits for the founder's review.
pub async fn publish_start(z: &Zetlyn, id: &str, about: &str) -> Result<Value, String> {
    let s = crate::starts::get(id).ok_or("no such ready start")?;
    if s.origin == "file" {
        return Err("only a start you made yourself can be published by you".into());
    }
    let about = if about.trim().is_empty() { s.goal.clone() } else { about.to_string() };
    send(z, "start", &s.name, &about, crate::starts::file(&s)).await
}

/// The files of a block app's package, for publishing: no build folders, at most 8 MB.
/// A new private folder in the temporary folder: made with create_dir (not create_dir_all), so one
/// that is there already (or a link) is refused, and readable only by you on Unix.
fn fresh_dir(prefix: &str) -> Result<std::path::PathBuf, String> {
    use sha2::{Digest, Sha256};
    for n in 0..16u32 {
        let seed = format!("{:?}{}{n}{:?}", crate::clock::system_now(), std::process::id(), std::thread::current().id());
        let p = std::env::temp_dir().join(format!("{prefix}-{}", &hex::encode(Sha256::digest(seed.as_bytes()))[..16]));
        #[cfg(unix)]
        let made = {
            use std::os::unix::fs::DirBuilderExt;
            std::fs::DirBuilder::new().mode(0o700).create(&p)
        };
        #[cfg(not(unix))]
        let made = std::fs::create_dir(&p);
        if made.is_ok() {
            return Ok(p);
        }
    }
    Err("could not make a temporary folder".into())
}

fn package_files(from: &Path) -> Result<Value, String> {
    if !from.join("block.json").is_file() {
        return Err("a block app's package: a folder with its block.json".into());
    }
    let mut files = serde_json::Map::new();
    let mut total = 0usize;
    let root = std::fs::canonicalize(from).map_err(|e| e.to_string())?;
    let mut stack = vec![from.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).map_err(|e| e.to_string())?.flatten() {
            let p = e.path();
            let name = e.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') || name == "target" || name == "__pycache__" {
                continue;
            }
            // Only the package's own files: a link out of it (or back up to a parent) is left out,
            // so nothing of yours outside it is published and the walk always ends (review 2027-01-01).
            let Ok(meta) = std::fs::symlink_metadata(&p) else { continue };
            if meta.file_type().is_symlink() || std::fs::canonicalize(&p).map(|c| !c.starts_with(&root)).unwrap_or(true) {
                continue;
            }
            if meta.is_dir() {
                stack.push(p);
                continue;
            }
            let rel = p.strip_prefix(from).map_err(|e| e.to_string())?.to_string_lossy().replace('\\', "/");
            let b = std::fs::read(&p).map_err(|e| e.to_string())?;
            total += b.len();
            if total > 6 * 1024 * 1024 {
                return Err("the package is larger than 6 MB".into());
            }
            files.insert(rel, json!(b64(&b)));
        }
    }
    Ok(json!({ "files": files }))
}

/// Publishes a block app's package from a folder: it waits for the founder's review.
pub async fn publish_block(z: &Zetlyn, folder: &str) -> Result<Value, String> {
    let from = Path::new(folder.trim());
    let content = package_files(from)?;
    let manifest: Value = serde_json::from_str(&std::fs::read_to_string(from.join("block.json")).map_err(|e| e.to_string())?).map_err(|e| format!("block.json: {e}"))?;
    send(z, "block", manifest["name"].as_str().unwrap_or("A block app"), manifest["does"].as_str().unwrap_or(""), content).await
}

/// What is listed on zetlyn.com (approved), searchable.
pub async fn list(q: &str) -> Result<Value, String> {
    let r = http().get(format!("{}/api/catalog", crate::meet::relay())).query(&[("q", q)]).send().await.map_err(|e| format!("the relay cannot be reached: {e}"))?;
    r.json().await.map_err(|e| e.to_string())
}

/// A relative path inside a package, safe to write: no going up, no absolute path.
fn safe_rel(rel: &str) -> bool {
    !rel.is_empty() && !rel.starts_with('/') && !rel.contains('\\') && !rel.contains(':') && rel.split('/').all(|p| !p.is_empty() && p != "." && p != "..")
}

/// Adds a listed entry: its signature checked here; a start comes in like one from a file, a block
/// app is proposed and waits for your approval.
pub async fn add(z: &Zetlyn, id: &str) -> Result<Value, String> {
    if id.len() != 20 || !id.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("no such entry".into());
    }
    let r = http().get(format!("{}/api/catalog/{id}", crate::meet::relay())).send().await.map_err(|e| format!("the relay cannot be reached: {e}"))?;
    if !r.status().is_success() {
        return Err("no such entry (or not approved)".into());
    }
    let env: Value = r.json().await.map_err(|e| e.to_string())?;
    let e = &env["entry"];
    let key = e["author"]["key"].as_str().unwrap_or("");
    verify_sig(key, canonical_json(e).as_bytes(), env["signature"].as_str().unwrap_or("")).map_err(|_| "its signature does not hold: not added".to_string())?;
    let by = format!("{} ({})", e["author"]["name"].as_str().unwrap_or("someone"), crate::a2a::fingerprint(key));
    match e["kind"].as_str() {
        Some("start") => {
            let s = crate::starts::parse(&e["content"].to_string())?;
            let s = crate::starts::save(s, "file")?;
            Ok(json!({ "kind": "start", "start": s, "by": by }))
        }
        Some("block") => {
            let files = e["content"]["files"].as_object().ok_or("the package has no files")?;
            // A fresh folder of its own, made here and now (never one someone else made first).
            let place = fresh_dir(&format!("zetlyn-catalog-{id}"))?;
            for (rel, data) in files {
                if !safe_rel(rel) {
                    let _ = std::fs::remove_dir_all(&place);
                    return Err(format!("the package names a path outside itself ({rel}): not added"));
                }
                let bytes = unb64(data.as_str().unwrap_or("")).ok_or("a file of the package is damaged")?;
                let p = place.join(rel);
                std::fs::create_dir_all(p.parent().unwrap_or(&place)).map_err(|e| e.to_string())?;
                std::fs::write(&p, bytes).map_err(|e| e.to_string())?;
                #[cfg(unix)]
                if rel.starts_with("bin/") {
                    use std::os::unix::fs::PermissionsExt;
                    let _ = std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755));
                }
            }
            let proposal = crate::blockapps::install(z, &place, &format!("zetlyn.com, by {by}")).await.map_err(|e| e.to_string());
            let _ = std::fs::remove_dir_all(&place);
            Ok(json!({ "kind": "block", "proposal": proposal?, "by": by }))
        }
        _ => Err("not a start or a block app".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn a_package_publishes_only_its_own_files() {
        let d = fresh_dir("zetlyn-test-pkg").unwrap();
        let outside = fresh_dir("zetlyn-test-outside").unwrap();
        std::fs::write(outside.join("private.txt"), "made-up private").unwrap();
        std::fs::write(d.join("block.json"), "{}").unwrap();
        std::fs::create_dir(d.join("src")).unwrap();
        std::fs::write(d.join("src/main.rs"), "fn main() {}").unwrap();
        std::os::unix::fs::symlink(&outside, d.join("data")).unwrap();
        std::os::unix::fs::symlink("..", d.join("src/loop")).unwrap();
        let files = package_files(&d).unwrap();
        let names: Vec<&String> = files["files"].as_object().unwrap().keys().collect();
        assert_eq!(names, vec!["block.json", "src/main.rs"], "no link out, no loop");
        assert!(fresh_dir("zetlyn-test-pkg").unwrap() != d, "a fresh folder each time");
        let _ = std::fs::remove_dir_all(&d);
        let _ = std::fs::remove_dir_all(&outside);
    }

    #[test]
    fn a_package_writes_only_inside_itself() {
        assert!(safe_rel("block.json") && safe_rel("bin/app") && safe_rel("source/src/main.rs"));
        for bad in ["../evil", "/etc/passwd", "a/../../b", "C:\\x", "a//b", "./x"] {
            assert!(!safe_rel(bad), "{bad}");
        }
    }
}
