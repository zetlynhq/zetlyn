//! A folder on this computer as the start of a flow: each new file in it (subfolders included) goes into
//! the flow as an item of its own, like a mail's PDFs. Read only: Zetlyn never changes, moves,
//! renames or deletes a file there. Files that were there before the flow was set up only if you
//! said so ("include existing files").

use std::path::{Path, PathBuf};
use std::time::{Duration, UNIX_EPOCH};

use serde_json::json;
use sha2::{Digest, Sha256};

use crate::{
    domain::{self, WORK, Zetlyn},
    flows::{self, Flow, ItemEntered},
};

/// How often the folders are looked at.
const EVERY: Duration = Duration::from_secs(300);
/// The largest file taken (the data store's default limit).
const MAX_BYTES: u64 = 16 << 20;
/// The kinds of files taken: documents, scans and text.
pub const KINDS: [&str; 11] = ["pdf", "png", "jpg", "jpeg", "tif", "tiff", "webp", "txt", "md", "csv", "text"];

/// The content type a file is kept with, from its name.
pub fn content_type(name: &str) -> &'static str {
    match name.rsplit('.').next().unwrap_or("").to_lowercase().as_str() {
        "pdf" => "application/pdf",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "tif" | "tiff" => "image/tiff",
        "webp" => "image/webp",
        "md" => "text/markdown; charset=utf-8",
        "csv" => "text/csv; charset=utf-8",
        _ => "text/plain; charset=utf-8",
    }
}

/// The files of a folder Zetlyn takes, with their change time: subfolders included, hidden ones
/// and links left out.
pub fn files(folder: &Path) -> Vec<(PathBuf, i64)> {
    fn walk(dir: &Path, out: &mut Vec<(PathBuf, i64)>, depth: usize) {
        let Ok(entries) = std::fs::read_dir(dir) else { return };
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            let Ok(meta) = e.metadata() else { continue };
            if name.starts_with('.') || meta.file_type().is_symlink() {
                continue;
            }
            if meta.is_dir() {
                if depth < 8 {
                    walk(&e.path(), out, depth + 1);
                }
            } else if KINDS.contains(&name.rsplit('.').next().unwrap_or("").to_lowercase().as_str()) && meta.len() <= MAX_BYTES && meta.len() > 0 {
                let at = meta.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map(|d| d.as_secs() as i64).unwrap_or(0);
                out.push((e.path(), at));
            }
        }
    }
    let mut out = vec![];
    walk(folder, &mut out, 0);
    out.sort();
    out
}

/// Looks at the folders now and then every few minutes, as long as Zetlyn runs.
pub fn start(z: Zetlyn) {
    tokio::spawn(async move {
        loop {
            match scan(&z, None).await {
                Ok(n) if n > 0 => println!("folders: {n} new file(s) entered into flows"),
                Ok(_) => {}
                Err(e) => eprintln!("folders: {e}"),
            }
            tokio::time::sleep(EVERY).await;
        }
    });
}

/// Puts the new files of the folders tasks start from into their flows (`only`: one task). The
/// number of items entered.
pub async fn scan(z: &Zetlyn, only: Option<&str>) -> Result<usize, kernable::BoxError> {
    if !crate::access::allowed(crate::access::FILES) {
        crate::access::looked(crate::access::FILES, "not looked: access is off", Some(now() + EVERY.as_secs() as i64));
        return Ok(0);
    }
    let o = domain::overview(z).await?;
    let mut n = 0;
    for (id, m) in o["mandates"].as_object().into_iter().flatten() {
        if only.is_some_and(|x| x != id) || m["paused"].as_bool() == Some(true) {
            continue;
        }
        let Ok(Some(flow)) = serde_json::from_value::<Option<Flow>>(m["flow"].clone()) else { continue };
        // A folder starts a flow, or a part of one beside mail ("My contracts", M2 2.6).
        let Some(seg) = flow.segments.iter().find(|s| s.input == "folder") else { continue };
        // A process of its own starts at its part; a folder beside the mail feeds the first.
        let part = flows::starts(&flow).into_iter().find(|(_, s)| s.id == seg.id).map(|(i, _)| i).unwrap_or(0);
        if !flows::missing(&flow).is_empty() {
            continue;
        }
        let Some(folder) = seg.folder.as_deref().map(PathBuf::from).filter(|f| f.is_dir()) else { continue };
        let since = if seg.existing { 0 } else { seg.since.unwrap_or_else(now) };
        let mut read = vec![];
        for (path, at) in files(&folder) {
            if at < since {
                continue;
            }
            let Ok(bytes) = std::fs::read(&path) else { continue };
            let sha256 = hex::encode(Sha256::digest(&bytes));
            let item = format!("fs-{}-{}", &hex::encode(Sha256::digest(id.as_bytes()))[..8], &sha256[..16]);
            // The same file (by its content) goes in once per task.
            if !flows::items(z, json!({ "id": item })).await?.is_empty() {
                continue;
            }
            let rel = rel_name(&path, &folder);
            let name = path.file_name().map(|x| x.to_string_lossy().into_owned()).unwrap_or_default();
            let key = format!("documents/{sha256}");
            let size = bytes.len();
            let stored = z.kernable.data().put(WORK, &key, bytes, content_type(&name)).await?;
            if stored != sha256 {
                continue;
            }
            let e = ItemEntered {
                mandate: id.clone(),
                segment: seg.id.clone(),
                part,
                kind: "file".into(),
                data: json!({ "name": name, "key": key, "sha256": sha256, "size": size, "path": rel, "folder": folder.to_string_lossy(), "modified": at, "content_type": content_type(&name) }),
                parent: None,
                at: now(),
                from: 0,
                retry_of: None,
                approved: vec![],
            };
            if flows::enter(z, &item, &e).await? {
                read.push(rel);
                n += 1;
            }
        }
        if !read.is_empty() {
            crate::access::record(z, crate::access::FILES, "read new files", read, id).await;
        }
    }
    crate::access::looked(crate::access::FILES, "looked at the folders", Some(now() + EVERY.as_secs() as i64));
    Ok(n)
}

fn now() -> i64 {
    crate::clock::system_now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

/// A file's name inside the watched folder, with `/` between folders on every system (Windows
/// writes `\`), so the same file has the same name everywhere.
fn rel_name(path: &std::path::Path, folder: &std::path::Path) -> String {
    let rel = path.strip_prefix(folder).map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
    if cfg!(windows) { rel.replace('\\', "/") } else { rel }
}

#[cfg(test)]
mod tests {
    #[test]
    fn only_documents_scans_and_text_are_taken() {
        let dir = std::env::temp_dir().join(format!("zetlyn-folder-test-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        std::fs::write(dir.join("a.pdf"), b"%PDF").unwrap();
        std::fs::write(dir.join("sub/b.JPG"), b"x").unwrap();
        std::fs::write(dir.join("c.exe"), b"x").unwrap();
        std::fs::write(dir.join(".hidden.pdf"), b"x").unwrap();
        std::fs::write(dir.join("empty.txt"), b"").unwrap();
        let names: Vec<String> = super::files(&dir).into_iter().map(|(p, _)| super::rel_name(&p, &dir)).collect();
        assert_eq!(names, vec!["a.pdf", "sub/b.JPG"]);
        assert_eq!(super::content_type("Scan.JPG"), "image/jpeg");
        std::fs::remove_dir_all(dir).unwrap();
    }
}
