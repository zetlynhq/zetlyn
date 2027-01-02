//! The plan of a mandate (PRODUCT.md §7.6, the plan card of the workflow page, 2027-01-01): its
//! processes, each as steps in plain words with the skill it uses, what it reads and writes, how
//! it runs, what it reaches, where it asks or holds; the seam check between the steps; and the
//! reliability line from its runs. One shape for the mandate page, the builder and the dry run.
//!
//! The seam check: each field a step needs must come from the process's start or an earlier step
//! of the same process. A step whose outputs are not known (a block without a contract) makes
//! everything after it "not checked" rather than wrong; a field nobody before gives is a gap,
//! named before a run, not found by a failure.

use serde::Serialize;
use serde_json::{Value, json};

use crate::flows::{self, BlockSpec, Flow, Segment};

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Read {
    pub field: String,
    /// The step (or `start`) that gives it; none: a gap, or not checked.
    pub from: Option<String>,
    /// Not known whether it is there (a step before has no contract).
    pub unchecked: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct Step {
    pub id: String,
    /// In plain words: the skill's name, or the built-in step's.
    pub name: String,
    pub does: String,
    /// `skill`, `built-in`, `app` (a block app without a skill).
    pub kind: String,
    /// `code`, `local model`, `built in`.
    pub runs_as: String,
    pub skill: Option<Value>,
    pub reads: Vec<Read>,
    pub writes: Vec<String>,
    /// What it reaches outside Zetlyn (hosts, a folder, an MCP server, your mail).
    pub reaches: Vec<String>,
    /// It asks you (a decision) or waits for your OK before it acts (sends, pays …).
    pub asks: bool,
    pub holds: Vec<String>,
    /// Test examples or cases it has (0: none).
    pub tests: usize,
}

#[derive(Clone, Debug, Serialize)]
pub struct Process {
    /// The id of the part it starts at.
    pub id: String,
    pub name: String,
    pub start: String,
    pub steps: Vec<Step>,
    /// Fields a step needs that nothing before gives.
    pub gaps: Vec<String>,
}

/// What a process's start gives each run.
fn start_gives(s: &Segment) -> Option<Vec<&'static str>> {
    match s.input.as_str() {
        "tick" => Some(vec!["at", "by", "date"]),
        // The text of a mail or a file is read for the first step that needs it.
        "mail" => Some(vec!["subject", "sender", "sender_name", "text", "message", "message_id", "date", "connection", "files"]),
        "folder" | "file" => Some(vec!["name", "key", "sha256", "size", "path", "content_type", "files", "text"]),
        "each" => Some(vec!["each"]),
        "all" => Some(vec!["each", "finished", "values"]),
        _ => None,
    }
}

/// When a process starts, in words.
pub fn start_words(s: &Segment) -> String {
    match s.input.as_str() {
        "tick" => match s.at.as_deref() {
            Some(at) => format!("{} at {at}", flows::days_words(s)),
            None => {
                let e = s.every_minutes.unwrap_or(360);
                if e % 1440 == 0 { format!("Every {} day(s)", e / 1440) } else if e % 60 == 0 { format!("Every {} hour(s)", e / 60) } else { format!("Every {e} minutes") }
            }
        },
        "mail" => if s.all_mail { "Each new mail".into() } else { "Each new mail with PDFs".into() },
        "folder" => format!("Each new file in {}", s.folder.as_deref().unwrap_or("a folder")),
        "file" => "Each file".into(),
        other => format!("Each {other}"),
    }
}

fn list_of(v: &Value) -> Vec<String> {
    v.as_str().unwrap_or("").split(',').map(|x| x.trim().split(':').next().unwrap_or("").trim().to_string()).filter(|x| !x.is_empty()).collect()
}

/// What a step needs and gives, as far as known (`None` gives: not known).
fn contract(kind: &str, settings: &Value, skill: Option<&crate::skills::Skill>) -> (Vec<String>, Option<Vec<String>>) {
    let each = settings["each"].as_str().map(String::from);
    if let Some(s) = skill {
        if kind == "model_sort" || kind == "model_write" {
            // A model skill goes through a list the step names; it writes into its entries.
            return match each {
                Some(e) => (vec![e.clone()], Some(vec![e])),
                None => (vec![], Some(s.zetlyn.output.iter().map(|f| f.name.clone()).collect())),
            };
        }
        // What it needs: the inputs marked needed (a typed input may still be optional, e.g. sample
        // data for its tests; found in a real builder run 2027-01-01).
        let needs = s.zetlyn.input.iter().filter(|f| !f.setting && f.needed).map(|f| f.name.clone()).collect();
        let gives = s.zetlyn.output.iter().map(|f| f.name.clone()).collect();
        return (needs, Some(gives));
    }
    match kind {
        "mcp_tool" => (vec![], Some(vec![settings["as"].as_str().filter(|x| !x.is_empty()).or(settings["tool"].as_str()).unwrap_or("result").to_string()])),
        "model_sort" => match each {
            Some(e) => (vec![e.clone()], Some(vec![e])),
            None => (vec![], Some(vec!["label".into(), "label_why".into()])),
        },
        "model_write" => match each {
            Some(e) => (vec![e.clone()], Some(vec![e])),
            None => (vec![], None),
        },
        "model_read" => (vec![], Some(list_of(&settings["fields"]))),
        "keep" => (vec![], Some(vec!["result".into()])),
        "ask_you" => (vec![], Some(vec![])),
        _ => (vec![], None),
    }
}

/// What a built-in step gives, as far as known (for the builder's list of built-in steps).
pub fn gives_of(kind: &str, settings: &Value) -> Option<Vec<String>> {
    contract(kind, settings, None).1
}

/// What a step reaches outside Zetlyn.
fn reaches(kind: &str, settings: &Value) -> Vec<String> {
    match kind {
        "mcp_tool" => vec![format!("MCP server {}", settings["server"].as_str().unwrap_or("?"))],
        "fetch_feed" | "fetch_page" | "web_page" => settings["url"].as_str().map(|u| vec![u.to_string()]).unwrap_or_default(),
        "run_program" => vec![format!("program {}", settings["program"].as_str().unwrap_or("?"))],
        k => {
            let app = crate::flows::block_type(k).filter(|t| t.origin != "built-in");
            match app {
                Some(_) => crate::blockapps::reaches_of(k),
                None => vec![],
            }
        }
    }
}

/// The steps of a flow's processes with their seams.
pub fn processes(flow: &Flow) -> Vec<Process> {
    let mut out = vec![];
    for span in flows::processes(flow) {
        let start = &flow.segments[span.start];
        let mut have: Vec<(String, String)> = start_gives(start).unwrap_or_default().into_iter().map(|f| (f.to_string(), "start".to_string())).collect();
        let mut unknown = start_gives(start).is_none();
        let mut steps = vec![];
        let mut gaps = vec![];
        for (si, seg) in flow.segments[span.start..span.end].iter().enumerate() {
            if si > 0 {
                // A later part of the process: what the step before split off, one by one.
                if let Some(g) = start_gives(seg) {
                    have.extend(g.into_iter().map(|f| (f.to_string(), seg.id.clone())));
                } else {
                    unknown = true;
                }
            }
            for b in &seg.blocks {
                let s = step(b, &mut have, &mut unknown);
                for r in s.reads.iter().filter(|r| r.from.is_none() && !r.unchecked) {
                    gaps.push(format!("{} needs {}, which no step before gives", s.name, r.field));
                }
                steps.push(s);
            }
        }
        out.push(Process { id: start.id.clone(), name: span.name, start: start_words(start), steps, gaps });
    }
    out
}

fn step(b: &BlockSpec, have: &mut Vec<(String, String)>, unknown: &mut bool) -> Step {
    let skill = (b.kind == "skill").then(|| b.settings["skill"].as_str().and_then(crate::skills::get)).flatten();
    let (kind, settings) = crate::skills::resolve(b).unwrap_or((b.kind.clone(), b.settings.clone()));
    let t = flows::block_type(&kind);
    let (needs, gives) = contract(&kind, &settings, skill.as_ref());
    let reads = needs
        .into_iter()
        .map(|f| {
            let from = have.iter().rev().find(|(n, _)| *n == f).map(|(_, s)| s.clone());
            Read { unchecked: from.is_none() && *unknown, from, field: f }
        })
        .collect();
    let writes = gives.clone().unwrap_or_default();
    match gives {
        Some(g) => have.extend(g.into_iter().map(|f| (f, b.id.clone()))),
        None => *unknown = true,
    }
    let effects = crate::effects::of_step(&kind, &settings).unwrap_or_default();
    let holds: Vec<String> = effects.iter().filter(|e| ["sends", "pays", "signs", "deletes"].contains(&e.as_str())).map(|e| crate::effects::label(e).to_string()).collect();
    let runs_as = match kind.as_str() {
        "model_sort" | "model_write" | "model_read" => "local model",
        k if t.as_ref().is_some_and(|t| t.origin == "built-in") && !k.is_empty() => "built in",
        _ => "code",
    };
    let tests = match (&skill, kind.as_str()) {
        (_, "model_sort" | "model_write") => settings["examples"].as_array().map(|a| a.len()).unwrap_or(0),
        (Some(_), _) | (None, _) => crate::blockapps::tests_of(&kind),
    };
    Step {
        id: b.id.clone(),
        name: skill.as_ref().map(|s| s.name.clone()).or(t.as_ref().map(|t| t.name.clone())).unwrap_or_else(|| kind.clone()),
        does: skill.as_ref().map(|s| s.description.clone()).or(t.as_ref().map(|t| t.does.clone())).unwrap_or_default(),
        kind: if skill.is_some() { "skill" } else if runs_as == "code" { "app" } else { "built-in" }.into(),
        runs_as: runs_as.into(),
        skill: skill.map(|s| json!({ "id": s.id, "name": s.name, "version": s.version })),
        reads,
        writes,
        reaches: reaches(&kind, &settings),
        asks: t.as_ref().is_some_and(|t| t.asks) || !holds.is_empty(),
        holds,
        tests,
    }
}

/// How a mandate's runs went: runs in the last 30 days, how many went through without you, how
/// many asked you, how many stopped (failed or held), how many a test caught.
pub fn reliability(items: &[flows::ItemView], now: i64) -> Value {
    let runs: Vec<&flows::ItemView> = items.iter().filter(|i| i.parent.is_none() && now - i.at <= 30 * 86_400 && i.status != "running").collect();
    let asked = runs.iter().filter(|i| i.status == "waiting" || i.history.iter().any(|h| h.outcome == flows::outcome::ASK)).count();
    let stopped = runs.iter().filter(|i| matches!(i.status.as_str(), "failed" | "late" | "held back" | "stopped")).count();
    let caught = runs.iter().filter(|i| i.history.iter().any(|h| h.output["examples_failed"] == true || h.note.contains("does not pass its tests"))).count();
    let alone = runs.len().saturating_sub(asked + stopped);
    json!({ "runs": runs.len(), "alone": alone, "asked": asked, "stopped": stopped, "caught": caught })
}

#[cfg(test)]
mod tests {
    fn line(id: &str, text: &str) -> crate::flows::Line {
        crate::flows::Line { id: id.into(), text: text.into(), instructions: None, guided: false, outside: false }
    }

    #[tokio::test]
    async fn a_gist_without_a_model_says_when_and_the_goal_and_a_kept_one_is_used_per_version() {
        let dir = std::env::temp_dir().join(format!("zetlyn-gist-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let lines = [line("when:daily", "Weekdays at 08:00:"), line("step:a", "Reads a made-up list."), line("step:b", "Keeps it.")];
        let g = gist(&dir, None, "m", "Made-up", "a made-up goal", 1, &lines).await;
        assert_eq!(g["sentence"], "Weekdays at 08:00: a made-up goal");
        assert_eq!(g["made"], false);
        // A sentence kept for this flow version and goal is used as it is; another version is not.
        let key = gist_key(1, "a made-up goal", &lines);
        std::fs::write(dir.join("gists.json"), serde_json::json!({ "m": { "key": key, "sentence": "Kept.", "rules": ["I never trade"] } }).to_string()).unwrap();
        let kept = gist(&dir, None, "m", "Made-up", "a made-up goal", 1, &lines).await;
        assert_eq!((kept["sentence"].as_str(), kept["rules"][0].as_str()), (Some("Kept."), Some("I never trade")));
        let other = gist(&dir, None, "m", "Made-up", "a made-up goal", 2, &lines).await;
        assert_eq!(other["sentence"], "Weekdays at 08:00: a made-up goal");
        let _ = std::fs::remove_dir_all(&dir);
    }

    use super::*;

    fn flow(v: Value) -> Flow {
        serde_json::from_value(v).unwrap()
    }

    #[test]
    fn a_field_nobody_before_gives_is_a_gap() {
        let f = flow(json!({ "segments": [{ "id": "t", "input": "tick", "blocks": [
            { "id": "g", "type": "mcp_tool", "settings": { "server": "s", "tool": "give", "as": "list" } },
            { "id": "w", "type": "model_write", "settings": { "each": "list" } },
            { "id": "x", "type": "model_sort", "settings": { "each": "nothing" } } ] }] }));
        let p = processes(&f);
        assert_eq!(p[0].steps[1].reads, vec![Read { field: "list".into(), from: Some("g".into()), unchecked: false }]);
        assert_eq!(p[0].gaps, vec!["Model sorts needs nothing, which no step before gives".to_string()]);
    }

    #[test]
    fn after_a_step_without_a_contract_it_is_not_checked() {
        let f = flow(json!({ "segments": [{ "id": "t", "input": "tick", "blocks": [
            { "id": "a", "type": "some_app", "settings": {} },
            { "id": "w", "type": "model_write", "settings": { "each": "list" } } ] }] }));
        let p = processes(&f);
        assert!(p[0].gaps.is_empty());
        assert!(p[0].steps[1].reads[0].unchecked);
    }

    #[test]
    fn each_process_is_checked_on_its_own() {
        let f = flow(json!({ "segments": [
            { "id": "d", "input": "tick", "name": "Daily", "blocks": [{ "id": "g", "type": "mcp_tool", "settings": { "as": "list" } }] },
            { "id": "e", "input": "tick", "name": "Earnings", "at": "07:00", "blocks": [{ "id": "w", "type": "model_write", "settings": { "each": "list" } }] }] }));
        let p = processes(&f);
        assert_eq!(p.iter().map(|x| x.name.as_str()).collect::<Vec<_>>(), vec!["Daily", "Earnings"]);
        assert_eq!(p[1].start, "Every day at 07:00");
        assert_eq!(p[1].gaps.len(), 1, "the list of another process is not there");
    }
}

/// A matter in one sentence and its own rules, for its page (the warm look, 2027-01-02): the local
/// model writes them once from the plain-words description and the goal; kept per flow version and
/// goal in `data/gists.json`. Without a model: the start in words and the goal.
pub async fn gist(data: &std::path::Path, model: Option<String>, id: &str, name: &str, goal: &str, flow_at: i64, lines: &[flows::Line]) -> Value {
    let key = gist_key(flow_at, goal, lines);
    let path = data.join("gists.json");
    let mut all: serde_json::Map<String, Value> = std::fs::read_to_string(&path).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    if let Some(g) = all.get(id).filter(|g| g["key"] == key.as_str()) {
        return json!({ "sentence": g["sentence"], "rules": g["rules"], "made": true });
    }
    let fallback = gist_fallback(lines, goal);
    let Some(model) = model else { return json!({ "sentence": fallback, "rules": [], "made": false }) };
    let what = lines.iter().map(|l| if l.id.starts_with("when:") { l.text.clone() } else { format!("- {}", l.text) }).collect::<Vec<_>>().join("\n");
    let schema = json!({ "type": "object", "properties": { "sentence": { "type": "string" }, "rules": { "type": "array", "items": { "type": "string" } } }, "required": ["sentence", "rules"] });
    match crate::model::ask_json(&model, GIST_SYSTEM, &format!("Name: {name}\nGoal: {goal}\nWhat runs:\n{what}"), schema).await {
        Ok(v) => {
            let sentence = v["sentence"].as_str().map(str::trim).filter(|s| !s.is_empty() && s.chars().count() <= 280).map(String::from).unwrap_or(fallback);
            let rules: Vec<String> = v["rules"].as_array().into_iter().flatten().filter_map(|r| r.as_str()).map(str::trim).filter(|r| !r.is_empty() && r.chars().count() <= 80).take(3).map(String::from).collect();
            all.insert(id.to_string(), json!({ "key": key, "sentence": sentence, "rules": rules }));
            let _ = std::fs::write(&path, serde_json::to_string_pretty(&Value::Object(all)).unwrap_or_default());
            json!({ "sentence": sentence, "rules": rules, "made": true })
        }
        Err(_) => json!({ "sentence": fallback, "rules": [], "made": false }),
    }
}

/// What a kept sentence belongs to: the instructions' version, the flow version, the goal, the steps.
fn gist_key(flow_at: i64, goal: &str, lines: &[flows::Line]) -> String {
    use sha2::{Digest, Sha256};
    hex::encode(Sha256::digest(format!("{GIST_VERSION}\n{flow_at}\n{goal}\n{}", lines.iter().map(|l| l.text.as_str()).collect::<Vec<_>>().join("\n"))))[..16].to_string()
}

/// Changes with the instructions below, so sentences kept from earlier ones are written again.
const GIST_VERSION: u32 = 2;
const GIST_SYSTEM: &str = "You describe a task a personal assistant runs for its owner, in the assistant's own voice (first person, \"I\"), speaking to the owner (\"you\", \"your watchlist\", never \"my watchlist\"), in plain English for someone who is not technical. \
Return JSON with: sentence: one sentence, at most 30 words, that starts with when it runs if it runs on a schedule (e.g. \"Weekdays at 08:00:\") and says what it does, without technical words (never: step, skill, block, MCP, model, tool, flow, process); \
rules: up to 3 short first-person rules that the goal states as limits (e.g. \"I never trade\", \"I send only after your OK\"), each under 8 words; only rules the goal states, none invented; an empty list if it states none.";

fn gist_fallback(lines: &[flows::Line], goal: &str) -> String {
    let when = lines.iter().find(|l| l.id.starts_with("when:")).map(|l| l.text.trim_end_matches(':').to_string()).unwrap_or_default();
    let goal = goal.trim();
    let goal = if goal.chars().count() > 200 { String::new() } else { goal.to_string() };
    match (when.is_empty(), goal.is_empty()) {
        (false, false) => format!("{when}: {goal}"),
        (false, true) => format!("{when}."),
        (true, false) => goal,
        (true, true) => String::new(),
    }
}
