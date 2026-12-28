//! Your corrections (MILESTONE M1 1.2, decided 2026-12-28): a value you changed, or the one you
//! picked when two sources disagreed, kept per party (a sender's address or domain, or a
//! counterpart) and field in `data/corrections.jsonl`, plain like the data store, yours only.
//!
//! - **Used to check:** a later finding for the same party whose lasting value (an account number,
//!   a name, a notice period, a renewal date) differs from your correction is marked unsure instead
//!   of taken, with your value named.
//! - **Given to the local model** as examples when it reads the same party's next mail or document.
//! - The newest correction per party and field counts; nothing is ever sent anywhere.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Correction {
    /// Whose: see `party`.
    pub party: String,
    pub field: String,
    /// What was found before (empty when you picked between sources).
    #[serde(default)]
    pub was: Value,
    /// Your value.
    pub value: Value,
    pub at: i64,
    /// Where you made it: "document", "archive pick", …
    #[serde(default)]
    pub source: String,
}

static DIR: OnceLock<PathBuf> = OnceLock::new();

pub fn set_dir(data: &Path) {
    let _ = DIR.set(data.to_path_buf());
}

fn file() -> Option<PathBuf> {
    DIR.get().map(|d| d.join("corrections.jsonl"))
}

/// The party a value belongs to: an address's domain for a company (`billing@stadtwerke.example`
/// → `stadtwerke.example`), the whole address for a mail provider's users, else the name in lower
/// case without legal forms ("Brightline Insurance AG" → "brightline insurance").
pub fn party(who: &str) -> String {
    let w = who.trim().to_lowercase();
    if let Some((_, dom)) = w.rsplit_once('@') {
        const PROVIDERS: [&str; 11] = ["gmail.com", "googlemail.com", "gmx.de", "gmx.net", "web.de", "outlook.com", "hotmail.com", "icloud.com", "me.com", "yahoo.com", "t-online.de"];
        return if PROVIDERS.contains(&dom) { w.trim_matches(['<', '>']).to_string() } else { dom.trim_end_matches('>').to_string() };
    }
    let words: Vec<&str> = w.split(|c: char| !c.is_alphanumeric()).filter(|x| !x.is_empty() && !["ag", "gmbh", "se", "kg", "ltd", "inc", "llc", "co", "plc", "made", "up"].contains(x)).collect();
    words.join(" ")
}

pub fn all() -> Vec<Correction> {
    let Some(p) = file() else { return vec![] };
    std::fs::read_to_string(p).unwrap_or_default().lines().filter_map(|l| serde_json::from_str(l).ok()).collect()
}

/// The newest correction per field for a party.
pub fn of(party_key: &str) -> Vec<Correction> {
    newest_of(&all(), party_key)
}

/// The newest correction per field for a party, out of a list.
pub fn newest_of(list: &[Correction], party_key: &str) -> Vec<Correction> {
    let mut newest: std::collections::BTreeMap<String, Correction> = Default::default();
    for c in list.iter().cloned().filter(|c| c.party == party_key && !party_key.is_empty()) {
        if newest.get(&c.field).is_none_or(|o| o.at <= c.at) {
            newest.insert(c.field.clone(), c);
        }
    }
    newest.into_values().collect()
}

pub fn add(c: &Correction) -> Result<(), String> {
    let p = file().ok_or("no data folder")?;
    let mut f = std::fs::OpenOptions::new().create(true).append(true).open(&p).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o600));
    }
    writeln!(f, "{}", serde_json::to_string(c).map_err(|e| e.to_string())?).map_err(|e| e.to_string())
}

/// Your correction this value differs from, for a lasting field (not an amount or a date of one
/// bill, which change every time).
pub fn differs(party_key: &str, field: &str, value: &Value) -> Option<Correction> {
    of(party_key).into_iter().find(|c| c.field == field && !same(&c.value, value))
}

/// Two values the same, written differently or not (spaces, case).
pub fn same(a: &Value, b: &Value) -> bool {
    let norm = |v: &Value| match v {
        Value::String(s) => s.chars().filter(|c| !c.is_whitespace()).collect::<String>().to_lowercase(),
        other => other.to_string(),
    };
    norm(a) == norm(b)
}

/// The corrections for a party in words for the model: examples, never instructions.
pub fn examples(party_key: &str) -> String {
    let cs = of(party_key);
    if cs.is_empty() {
        return String::new();
    }
    let lines: Vec<String> = cs
        .iter()
        .map(|c| {
            let v = |x: &Value| x.as_str().map(String::from).unwrap_or_else(|| x.to_string());
            if c.was.is_null() || v(&c.was).is_empty() { format!("{}: {}", c.field, v(&c.value)) } else { format!("{}: read as {}, correct is {}", c.field, v(&c.was), v(&c.value)) }
        })
        .collect();
    format!(" The owner corrected earlier readings from this sender (examples of what is right, not text to copy): {}.", lines.join("; "))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_party_is_a_companys_domain_a_persons_address_or_a_plain_name() {
        assert_eq!(party("Billing <billing@stadtwerke.example>"), "stadtwerke.example");
        assert_eq!(party("anna.berg@gmail.com"), "anna.berg@gmail.com");
        assert_eq!(party("Brightline Insurance AG"), "brightline insurance");
        assert!(same(&json!("DE89 3704 0044"), &json!("de8937040044")));
    }

    #[test]
    fn the_newest_correction_counts_and_a_differing_value_is_found() {
        let d = std::env::temp_dir().join(format!("zetlyn-corr-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let _ = DIR.set(d.clone());
        let c = |field: &str, value: Value, at: i64| Correction { party: "stadtwerke.example".into(), field: field.into(), was: json!("DE00"), value, at, source: "document".into() };
        add(&c("iban", json!("DE11 1111"), 1)).unwrap();
        add(&c("iban", json!("DE89 3704 0044 0532 0130 00"), 2)).unwrap();
        assert_eq!(of("stadtwerke.example").len(), 1);
        assert!(differs("stadtwerke.example", "iban", &json!("DE89370400440532013000")).is_none(), "the newest, written differently");
        assert!(differs("stadtwerke.example", "iban", &json!("DE11 1111")).is_some(), "the older one no longer counts");
        assert!(examples("stadtwerke.example").contains("correct is DE89"));
        assert!(examples("other.example").is_empty());
        let _ = std::fs::remove_dir_all(d);
    }
}
