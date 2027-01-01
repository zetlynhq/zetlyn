//! What a step does to the world, and the "never alone" gate (decided 2026-12-17, PRODUCT.md §3).
//!
//! - Every block declares its **effects**: `reads`, `keeps`, `writes_local`, `sends`, `pays`,
//!   `signs`, `deletes`. Built-in blocks declare them here; a program, an MCP server and a block
//!   app get theirs named by you when you approve it.
//! - The gate sits in the item itself (`RequestBlock`), before the block's request is written: a
//!   block, built-in or app, never even sees a step the gate holds back.
//!   - `sends`: never (founder's rule, 2026-12-16); nobody can allow it once.
//!   - `pays`, `signs`, `deletes`: only with your approval for exactly this item, this step and
//!     this content (a fingerprint over them); changed content, no approval.
//!   - effects not named yet (a tool approved before effects existed): held until you name them.
//! - A held step ends the run as "held back" with the reason; it shows in "What I did", without
//!   interrupting you. "Allow this once" starts a new attempt that carries your approval.

use std::{
    collections::HashMap,
    sync::{OnceLock, RwLock},
};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

pub const ALL: [&str; 7] = ["reads", "keeps", "writes_local", "sends", "pays", "signs", "deletes"];
/// Never alone, whatever the trust.
pub const NEEDS_YOU: [&str; 3] = ["pays", "signs", "deletes"];
/// Never at all (founder's rule).
pub const NEVER: [&str; 1] = ["sends"];

/// The words for you.
pub fn label(effect: &str) -> &'static str {
    match effect {
        "reads" => "reads",
        "keeps" => "keeps in Zetlyn",
        "writes_local" => "writes on this computer",
        "sends" => "sends out",
        "pays" => "pays",
        "signs" => "signs",
        "deletes" => "deletes",
        _ => "?",
    }
}

/// The effects of a built-in block (`None`: not a built-in, or it depends on a tool).
pub fn built_in(kind: &str) -> Option<&'static [&'static str]> {
    Some(match kind {
        "fetch_feed" | "check_recent" | "attachments" | "bookings" => &["reads"],
        "keep" => &["keeps"],
        "briefing" => &["reads"],
        // Open matters (MILESTONE M1 1.1b): reads the mail, keeps what is open in Your world.
        "matters" => &["reads", "keeps"],
        // My contracts (M2 2.6): reads the mail or document, keeps contracts in Your world.
        "contracts" => &["reads", "keeps"],
        // Bank statements (M2 2.7): reads the file, keeps its bookings on this computer.
        "bank_statement" => &["reads", "keeps"],
        // Websites (M4 4.1): reads your site in Zetlyn's browser; keeps what it downloads.
        "web_task" => &["reads", "keeps"],
        // A model step reads the item's text the first time a step needs it.
        "model_sort" | "model_read" | "model_write" | "compare" => &["reads"],
        "for_each" | "filter" | "ask_you" | "guard" => &[],
        _ => return None,
    })
}

/// The effects you named per tool (`program:<name>`, `mcp:<name>`, `app:<kind>`), kept in step by
/// the read models so the gate needs no query.
fn named() -> &'static RwLock<HashMap<String, Vec<String>>> {
    static N: OnceLock<RwLock<HashMap<String, Vec<String>>>> = OnceLock::new();
    N.get_or_init(RwLock::default)
}

pub fn set_named(tool: &str, effects: Option<Vec<String>>) {
    let mut n = named().write().unwrap();
    match effects {
        Some(e) => n.insert(tool.into(), e),
        None => n.remove(tool),
    };
}

pub fn named_for(tool: &str) -> Option<Vec<String>> {
    named().read().unwrap().get(tool).cloned()
}

/// Checks effects you name: known words, each once, sorted as in `ALL`.
pub fn clean(given: &[String]) -> Result<Vec<String>, String> {
    if let Some(bad) = given.iter().find(|e| !ALL.contains(&e.as_str())) {
        return Err(format!("\"{bad}\" is not an effect (one of: {})", ALL.join(", ")));
    }
    Ok(ALL.iter().filter(|a| given.iter().any(|g| g == *a)).map(|a| a.to_string()).collect())
}

/// The tool a step's effects come from, if not from the block itself.
pub fn tool_of(kind: &str, settings: &Value) -> Option<String> {
    match kind {
        "run_program" => Some(crate::access::program(settings["program"].as_str().unwrap_or(""))),
        "mcp_tool" => Some(crate::access::mcp(settings["server"].as_str().unwrap_or(""))),
        k if built_in(k).is_some() => None,
        k => Some(format!("app:{k}")),
    }
}

/// A step's effects: `None` while they are not named.
pub fn of_step(kind: &str, settings: &Value) -> Option<Vec<String>> {
    match tool_of(kind, settings) {
        None => built_in(kind).map(|e| e.iter().map(|s| s.to_string()).collect()),
        Some(t) => named_for(&t),
    }
}

/// Your approval of one held step: this block, this content.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct StepApproval {
    pub block: String,
    pub fingerprint: String,
    pub at: i64,
}

/// Keys of an item's data that say how it ran, not what it is about.
const NOT_CONTENT: [&str; 6] = ["attempt", "held", "model_error", "error", "retried_as", "items"];

/// The fingerprint of a step: block, type, settings and the item's data (without what only says
/// how it ran). Keys are sorted, so the same content gives the same fingerprint.
pub fn fingerprint(block: &str, kind: &str, settings: &Value, data: &Value) -> String {
    let mut d = data.clone();
    if let Some(o) = d.as_object_mut() {
        for k in NOT_CONTENT {
            o.remove(k);
        }
    }
    let s = canonical(&json!({ "block": block, "type": kind, "settings": settings, "data": d }));
    Sha256::digest(s.as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
}

fn canonical(v: &Value) -> String {
    match v {
        Value::Object(m) => {
            let mut keys: Vec<&String> = m.keys().collect();
            keys.sort();
            format!("{{{}}}", keys.iter().map(|k| format!("{}:{}", Value::String((*k).clone()), canonical(&m[*k]))).collect::<Vec<_>>().join(","))
        }
        Value::Array(a) => format!("[{}]", a.iter().map(canonical).collect::<Vec<_>>().join(",")),
        other => other.to_string(),
    }
}

/// What the gate says about a step.
#[derive(Debug, PartialEq)]
pub enum Gate {
    Go,
    /// Held: why, the effects, whether "Allow this once" can let it through, the fingerprint.
    Held { why: String, effects: Vec<String>, can_allow: bool, fingerprint: String },
}

pub fn check(block: &str, kind: &str, settings: &Value, data: &Value, approved: &[StepApproval]) -> Gate {
    let fp = fingerprint(block, kind, settings, data);
    let Some(effects) = of_step(kind, settings) else {
        let tool = tool_of(kind, settings).unwrap_or_default();
        return Gate::Held {
            why: format!("what {tool} does is not named yet: name its effects in Settings → Tools, then try again"),
            effects: vec![],
            can_allow: false,
            fingerprint: fp,
        };
    };
    if let Some(e) = effects.iter().find(|e| NEVER.contains(&e.as_str())) {
        return Gate::Held { why: format!("it {}: Zetlyn never does that (founder's rule)", label(e)), effects: effects.clone(), can_allow: false, fingerprint: fp };
    }
    // A dry run (before a mandate starts, 2027-01-01): everything runs on your data, on this
    // computer; a step that would keep, write, pay, sign or delete is held and says what it would do.
    if data["dry"] == true {
        let would: Vec<&String> = effects.iter().filter(|e| e.as_str() != "reads").collect();
        if !would.is_empty() {
            return Gate::Held { why: format!("dry run: this step would act here (it {}); nothing was done", would.iter().map(|e| label(e)).collect::<Vec<_>>().join(", ")), effects: effects.clone(), can_allow: false, fingerprint: fp };
        }
    }
    let needs: Vec<&String> = effects.iter().filter(|e| NEEDS_YOU.contains(&e.as_str())).collect();
    if needs.is_empty() || approved.iter().any(|a| a.block == block && a.fingerprint == fp) {
        return Gate::Go;
    }
    Gate::Held {
        why: format!("it {}: never alone, it needs your approval for this one", needs.iter().map(|e| label(e)).collect::<Vec<_>>().join(", ")),
        effects: effects.clone(),
        can_allow: true,
        fingerprint: fp,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_gate_holds_what_needs_you() {
        assert_eq!(check("k", "keep", &json!({}), &json!({ "a": 1 }), &[]), Gate::Go);
        set_named("app:payer", Some(vec!["pays".into()]));
        let data = json!({ "amount": 12, "attempt": 2 });
        let Gate::Held { can_allow, fingerprint, .. } = check("p", "payer", &json!({}), &data, &[]) else { panic!("not held") };
        assert!(can_allow);
        let ok = StepApproval { block: "p".into(), fingerprint: fingerprint.clone(), at: 0 };
        // The same content in a later attempt goes through; changed content does not.
        assert_eq!(check("p", "payer", &json!({}), &json!({ "attempt": 3, "amount": 12 }), &[ok.clone()]), Gate::Go);
        assert!(matches!(check("p", "payer", &json!({}), &json!({ "amount": 13 }), &[ok]), Gate::Held { .. }));
        // A dry run holds what would keep, and lets what only reads go on.
        let Gate::Held { why, can_allow, .. } = check("k", "keep", &json!({}), &json!({ "dry": true }), &[]) else { panic!("a dry run keeps nothing") };
        assert!(why.starts_with("dry run:") && !can_allow);
        set_named("app:mailer", Some(vec!["sends".into()]));
        assert!(matches!(check("m", "mailer", &json!({}), &json!({}), &[]), Gate::Held { can_allow: false, .. }));
        assert!(matches!(check("u", "unnamed", &json!({}), &json!({}), &[]), Gate::Held { can_allow: false, .. }));
    }
}
