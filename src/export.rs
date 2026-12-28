//! The export of your world (MILESTONE.md M0 0.1, decided 2026-12-28): everything Zetlyn knows and
//! keeps for you as readable files in a folder you choose, so it is never locked into Zetlyn. It is
//! not a backup (Zetlyn cannot be restored from it; see `backup`).
//!
//! `zetlyn-export-<date>-<time>/`:
//! - `README.md`: what is where;
//! - `world/<kind>.md`: what Zetlyn knows of your world, one file per kind (people, contracts,
//!   promises, …), each with its dates, notes and where it came from;
//! - `about-you.md`: what you told Zetlyn about yourself;
//! - `mandates.md`: what you handed over, with its steps;
//! - `results.md`: what the mandates kept for you;
//! - `from-your-mail.md`: the decisions you made on what reading your archive found;
//! - `zetlyn.json`: all of it as JSON;
//! - `documents/`: your documents as their original files (by mandate, and those you added).

use std::{fs, path::Path};

use serde_json::json;

use crate::domain::{WORK, Zetlyn};

/// Writes an export into `folder` (it must exist); the new folder's name.
pub async fn write(z: &Zetlyn, folder: &str) -> Result<(String, usize), String> {
    let base = Path::new(folder.trim());
    if !base.is_absolute() || !base.is_dir() {
        return Err("the folder needs its whole path and must exist, like /Users/you/Documents".into());
    }
    let name = format!("zetlyn-export-{}", crate::world::day_string(crate::world::today_days()) + &format!("-{}", clock_part()));
    let out = base.join(&name);
    fs::create_dir(&out).map_err(|e| format!("{}: {e}", out.display()))?;
    match fill(z, &out).await {
        Ok(n) => Ok((name, n)),
        Err(e) => {
            let _ = fs::remove_dir_all(&out);
            Err(e)
        }
    }
}

fn clock_part() -> String {
    let l = crate::calendar::unix_now() + crate::briefing::utc_offset();
    let s = l.rem_euclid(86_400);
    format!("{:02}{:02}{:02}", s / 3600, s % 3600 / 60, s % 60)
}

/// A kind of thing as a file name and a heading.
fn kind_names(kind: &str) -> (&'static str, &'static str) {
    match kind {
        "person" => ("people", "People"),
        "organisation" => ("organisations", "Organisations"),
        "project" => ("projects", "Projects"),
        "responsibility" => ("responsibilities", "Responsibilities"),
        "commitment" => ("promises", "Promises"),
        "waiting" => ("waiting-for", "Waiting for"),
        "decision" => ("decisions", "Decisions"),
        "agreement" => ("contracts", "Contracts"),
        "asset" => ("things-you-own", "Things you own"),
        "routine" => ("routines", "Routines"),
        "opportunity" => ("opportunities", "Opportunities"),
        "resource" => ("resources", "Resources"),
        "state" => ("states", "States"),
        _ => ("other", "Other"),
    }
}

/// A file name that works on every system.
fn safe(name: &str) -> String {
    let s: String = name.chars().map(|c| if c.is_alphanumeric() || " .-_()".contains(c) { c } else { '_' }).collect();
    let s = s.trim().trim_start_matches('.').chars().take(120).collect::<String>();
    if s.is_empty() { "document".into() } else { s }
}

/// One line of Markdown: no line breaks, so a value cannot become a heading or a list.
fn md(s: &str) -> String {
    s.replace(['\r', '\n'], " ").trim().to_string()
}

fn day(t: i64) -> String {
    crate::world::day_string((t + crate::briefing::utc_offset()).div_euclid(86_400))
}

async fn fill(z: &Zetlyn, out: &Path) -> Result<usize, String> {
    let e = |x: kernable::BoxError| x.to_string();
    let world = crate::world::get(z).await.map_err(e)?;
    let you = crate::you::list(z, None).await.map_err(e)?;
    let overview = crate::domain::overview(z).await.map_err(e)?;
    let results = crate::results::list(z, None, None).await.map_err(e)?;
    let documents = crate::domain::documents(z, None).await.map_err(e)?;
    let decisions = crate::archive::decisions();
    let mut files = 0usize;
    let write = |path: &Path, text: &str| fs::write(path, text).map_err(|e| format!("{}: {e}", path.display()));

    // Your world, one file per kind.
    fs::create_dir_all(out.join("world")).map_err(|e| e.to_string())?;
    let mut kinds: Vec<&str> = world.things.values().map(|t| t.kind.as_str()).collect();
    kinds.sort();
    kinds.dedup();
    for kind in kinds {
        let (file, heading) = kind_names(kind);
        let mut text = format!("# {heading}\n");
        let mut things: Vec<_> = world.things.values().filter(|t| t.kind == kind).collect();
        things.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
        for t in things {
            text.push_str(&format!("\n## {}\n\n", md(&t.name)));
            let mut line = |label: &str, v: &str| {
                if !v.is_empty() {
                    text.push_str(&format!("- {label}: {}\n", md(v)));
                }
            };
            line("State", &t.state);
            line("Due", &t.due);
            line("Notice", &t.notice);
            line("Every", &t.every);
            line("Last done", &t.last);
            line("Waiting for", &t.condition);
            line("Area", &t.area);
            line("Another source says", &t.conflict);
            line("In your words", &t.quote);
            line("Noted", &day(t.at));
            if !t.note.is_empty() {
                text.push_str(&format!("\n{}\n", t.note.trim()));
            }
        }
        write(&out.join("world").join(format!("{file}.md")), &text)?;
        files += 1;
    }

    // About you.
    let mut text = "# About you\n\nWhat you told Zetlyn about yourself.\n\n".to_string();
    for s in &you {
        text.push_str(&format!("- {} ({})\n", md(&s.text), md(&s.kind)));
    }
    write(&out.join("about-you.md"), &text)?;
    files += 1;

    // Mandates and their steps.
    let mut text = "# Mandates\n\nWhat you handed over to Zetlyn.\n".to_string();
    for (id, m) in overview["mandates"].as_object().into_iter().flatten() {
        text.push_str(&format!("\n## {}\n\n", md(m["name"].as_str().unwrap_or(id))));
        for (label, k) in [("Goal", "goal"), ("Kind", "kind"), ("Area", "space")] {
            if let Some(v) = m[k].as_str().filter(|v| !v.is_empty()) {
                text.push_str(&format!("- {label}: {}\n", md(v)));
            }
        }
        if m["paused"].as_bool() == Some(true) {
            text.push_str("- Paused\n");
        }
        for seg in m["flow"]["segments"].as_array().into_iter().flatten() {
            let blocks: Vec<&str> = seg["blocks"].as_array().into_iter().flatten().filter_map(|b| b["type"].as_str()).collect();
            text.push_str(&format!("- Starts on {}: {}\n", md(seg["input"].as_str().unwrap_or("")), blocks.join(" → ")));
        }
    }
    write(&out.join("mandates.md"), &text)?;
    files += 1;

    // What the mandates kept.
    let mut text = "# Results\n\nWhat your mandates kept for you, newest first.\n".to_string();
    let mut rs: Vec<_> = results.iter().collect();
    rs.sort_by_key(|r| -r.kept.at);
    for r in &rs {
        text.push_str(&format!("\n## {}\n\n- Kept: {}\n- State: {}\n", md(&r.kept.title), day(r.kept.at), md(&r.state)));
        if !r.kept.url.is_empty() {
            text.push_str(&format!("- Link: {}\n", md(&r.kept.url)));
        }
        if !r.kept.summary.is_empty() {
            text.push_str(&format!("\n{}\n", r.kept.summary.trim()));
        }
    }
    write(&out.join("results.md"), &text)?;
    files += 1;

    // What you decided on what reading your mail found.
    let decisions_json = serde_json::to_value(&decisions).unwrap_or_default();
    let mut text = "# From your mail\n\nWhat you decided on what reading your archive found.\n\n".to_string();
    for d in decisions.iter().filter(|d| d.undone_at == 0) {
        let said = match d.decision.as_str() {
            "watch" => "watched by Zetlyn",
            "not_mine" => "not mine",
            "handover" => "handed over",
            "not_now" => "not now",
            "done" => "done",
            other => other,
        };
        text.push_str(&format!("- {}: {said} ({})\n", md(&d.what), day(d.at)));
    }
    write(&out.join("from-your-mail.md"), &text)?;
    files += 1;

    // Documents, as their original files.
    let docs = out.join("documents");
    fs::create_dir_all(&docs).map_err(|e| e.to_string())?;
    let mut doc_list = vec![];
    let mut taken = std::collections::HashSet::new();
    let mut place = |dir: &Path, name: &str| -> std::path::PathBuf {
        let (stem, ext) = match name.rsplit_once('.') {
            Some((s, x)) if !s.is_empty() => (s.to_string(), format!(".{x}")),
            _ => (name.to_string(), String::new()),
        };
        let mut n = 1;
        loop {
            let candidate = dir.join(if n == 1 { format!("{stem}{ext}") } else { format!("{stem} ({n}){ext}") });
            if taken.insert(candidate.clone()) {
                return candidate;
            }
            n += 1;
        }
    };
    let names: std::collections::HashMap<String, String> = overview["mandates"].as_object().into_iter().flatten().map(|(id, m)| (id.clone(), m["name"].as_str().unwrap_or(id).to_string())).collect();
    for d in &documents {
        let Some(f) = z.kernable.data().get(WORK, &d.data.key).await.map_err(|e| e.to_string())? else { continue };
        let dir = docs.join(safe(names.get(&d.data.mandate).map(String::as_str).unwrap_or("Other")));
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let path = place(&dir, &safe(&d.data.name));
        fs::write(&path, &f.data).map_err(|e| e.to_string())?;
        doc_list.push(json!({ "name": d.data.name, "mandate": names.get(&d.data.mandate), "sha256": d.data.sha256, "file": path.strip_prefix(out).unwrap_or(&path).to_string_lossy() }));
        files += 1;
    }
    for d in crate::archive::documents() {
        let Some(f) = z.kernable.data().get(WORK, &format!("archive/doc/{}", d.sha256)).await.map_err(|e| e.to_string())? else { continue };
        let dir = docs.join("Added by you");
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let path = place(&dir, &safe(&d.name));
        fs::write(&path, &f.data).map_err(|e| e.to_string())?;
        doc_list.push(json!({ "name": d.name, "added": day(d.at), "sha256": d.sha256, "file": path.strip_prefix(out).unwrap_or(&path).to_string_lossy() }));
        files += 1;
    }

    // All of it as JSON.
    let all = json!({
        "format": 1,
        "exported_at": crate::calendar::unix_now(),
        "zetlyn": crate::VERSION,
        "world": world.things.values().collect::<Vec<_>>(),
        "about_you": you,
        "mandates": overview["mandates"],
        "results": results,
        "from_your_mail": decisions_json,
        "documents": doc_list,
    });
    write(&out.join("zetlyn.json"), &serde_json::to_string_pretty(&all).map_err(|e| e.to_string())?)?;
    files += 1;
    write(
        &out.join("README.md"),
        "# Your Zetlyn, exported\n\nEverything Zetlyn knows and keeps for you, as readable files. It is yours: no Zetlyn is needed to read it.\n\n\
- `world/`: what Zetlyn knows of your world, one file per kind (people, contracts, promises, …)\n\
- `about-you.md`: what you told Zetlyn about yourself\n\
- `mandates.md`: what you handed over, with its steps\n\
- `results.md`: what your mandates kept for you\n\
- `from-your-mail.md`: what you decided on what reading your mail found\n\
- `documents/`: your documents as their original files\n\
- `zetlyn.json`: all of it as JSON\n\n\
This is not a backup: Zetlyn cannot be restored from it. Backups are under Settings → Backups.\n",
    )?;
    Ok(files + 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_names_and_lines_stay_harmless() {
        assert_eq!(safe("../../etc/passwd"), "_.._etc_passwd");
        assert_eq!(safe("Rechnung 4711.pdf"), "Rechnung 4711.pdf");
        assert_eq!(safe(""), "document");
        assert_eq!(md("Line one\n# not a heading"), "Line one # not a heading");
        assert_eq!(kind_names("agreement").0, "contracts");
    }
}
