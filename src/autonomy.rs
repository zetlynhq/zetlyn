//! How much a mandate does on its own (MILESTONE M2 2.1, decided 2026-12-28): a level per kind of
//! action, set on the mandate's page.
//!
//! - **Levels:** 0 watch only · 1 suggest · 2 prepare · 3 after your OK · 4 on its own (you are told) ·
//!   5 only exceptions (told only when something is unusual).
//! - **Caps:** sending, paying, signing and deleting never above 3: every send needs its own OK
//!   (founder, 2026-12-28), and paying, signing, deleting are never done alone. Keeping and sorting
//!   stay on your computer and run on their own; drafts go no further than prepared (sending is a kind
//!   of its own).
//! - **Defaults:** what a mandate did before levels existed, so nothing changes until you change it:
//!   asking steps ask (or not, where "Ready for more" let a step take it alone), things found are
//!   proposed (the open-matters step takes them in), drafts are prepared.
//! - **Raising:** Zetlyn suggests (as "Ready for more" does); only you raise a level, lowering is one
//!   click.

use serde_json::{Value, json};

use crate::flows::Flow;

pub const LEVELS: [&str; 6] = ["Watch only", "Suggest", "Prepare", "After your OK", "On its own", "Only exceptions"];

/// The kinds of action, in the order shown, with what they mean for you.
pub const KINDS: [(&str, &str, &str); 6] = [
    ("decide", "Decisions in its steps", "the questions its steps would ask you (an \"Ask you\" step)"),
    ("world", "Your world", "what it finds goes into Your world: proposed for you to confirm, or taken in"),
    ("drafts", "Drafts", "replies and texts it writes for you, inside Zetlyn"),
    ("keep", "Keeping and sorting", "documents and results kept and sorted on your computer"),
    ("send", "Sending", "anything that leaves your computer: always after your OK, each time"),
    ("pay_sign_delete", "Paying, signing, deleting", "never on its own"),
];

/// The levels a kind may have: (lowest, highest).
pub fn range(kind: &str) -> (u8, u8) {
    match kind {
        "decide" => (3, 5),
        "world" => (1, 5),
        "drafts" => (0, 2),
        "keep" => (4, 4),
        "send" | "pay_sign_delete" => (3, 3),
        _ => (0, 0),
    }
}

pub fn allowed(kind: &str, level: u8) -> bool {
    let (lo, hi) = range(kind);
    KINDS.iter().any(|k| k.0 == kind) && (lo..=hi).contains(&level)
}

fn blocks(flow: &Flow) -> impl Iterator<Item = &crate::flows::BlockSpec> {
    flow.segments.iter().flat_map(|s| s.blocks.iter())
}

/// The kinds of action a flow has.
pub fn present(flow: &Flow) -> Vec<&'static str> {
    let flow = &crate::skills::resolved(flow);
    let has = |f: &dyn Fn(&crate::flows::BlockSpec) -> bool| blocks(flow).any(f);
    let effects = |b: &crate::flows::BlockSpec| crate::effects::of_step(&b.kind, &b.settings).unwrap_or_default();
    let mut out = vec![];
    if has(&|b| b.kind == "ask_you") {
        out.push("decide");
    }
    if has(&|b| matches!(b.kind.as_str(), "keep" | "matters" | "contracts")) {
        out.push("world");
    }
    if has(&|b| b.kind == "model_write" && b.settings["write"] == "reply") {
        out.push("drafts");
    }
    if has(&|b| matches!(b.kind.as_str(), "keep" | "model_sort" | "attachments" | "filter")) {
        out.push("keep");
    }
    if has(&|b| effects(b).iter().any(|e| e == "sends")) {
        out.push("send");
    }
    if has(&|b| effects(b).iter().any(|e| crate::effects::NEEDS_YOU.contains(&e.as_str()))) {
        out.push("pay_sign_delete");
    }
    out
}

/// What a kind did before levels existed (and does until you change it).
fn default(m: &Value, flow: &Flow, kind: &str) -> u8 {
    match kind {
        "decide" => {
            let asks: Vec<&str> = blocks(flow).filter(|b| b.kind == "ask_you").map(|b| b.id.as_str()).collect();
            if !asks.is_empty() && asks.iter().all(|a| m["alone"][a]["answer"] == "take") { 4 } else { 3 }
        }
        "world" => {
            if blocks(flow).any(|b| b.kind == "matters") { 4 } else { 2 }
        }
        "drafts" => 2,
        "keep" => 4,
        _ => 3,
    }
}

/// A mandate's level for a kind (its overview row): yours if you set one, else its default.
pub fn level(m: &Value, kind: &str) -> u8 {
    let Ok(Some(flow)) = serde_json::from_value::<Option<Flow>>(m["flow"].clone()) else { return range(kind).0 };
    m["levels"][kind].as_u64().map(|l| l as u8).filter(|l| allowed(kind, *l)).unwrap_or_else(|| default(m, &flow, kind))
}

/// The table on the mandate's page: each kind it has, its level, what it may be set to, whether it is
/// yours or as before.
pub fn table(m: &Value, outcome: Option<&Value>) -> Vec<Value> {
    let Ok(Some(flow)) = serde_json::from_value::<Option<Flow>>(m["flow"].clone()) else { return vec![] };
    present(&flow)
        .into_iter()
        .map(|k| {
            let (lo, hi) = range(k);
            let (_, label, means) = KINDS.iter().find(|x| x.0 == k).copied().unwrap_or((k, k, ""));
            json!({ "kind": k, "label": label, "means": means, "level": level(m, k), "min": lo, "max": hi, "yours": m["levels"][k].is_u64(), "trust": outcome.and_then(|o| trust(o, k)),
                    "levels": (lo..=hi).map(|l| json!({ "level": l, "label": LEVELS[l as usize] })).collect::<Vec<_>>() })
        })
        .collect()
}

/// How far a kind of action is trusted, from what came of it (MILESTONE M2 2.3): the share that worked
/// out and what it rests on; none where nothing could work out or not.
pub fn trust(outcome: &Value, kind: &str) -> Option<Value> {
    let (good, all, what) = match kind {
        "decide" => {
            let a = outcome["decide"]["recent_accepted"].as_u64().unwrap_or(0);
            (a, a + outcome["decide"]["recent_declined"].as_u64().unwrap_or(0), "taken as suggested")
        }
        "world" => {
            let k = outcome["world"]["kept"].as_u64().unwrap_or(0);
            (k, k + outcome["world"]["not_wanted"].as_u64().unwrap_or(0), "kept")
        }
        "drafts" => {
            let d = &outcome["drafts"];
            let sent = d["sent_as_drafted"].as_u64().unwrap_or(0);
            (sent, sent + d["edited"].as_u64().unwrap_or(0) + d["rewritten"].as_u64().unwrap_or(0), "sent as drafted")
        }
        _ => return None,
    };
    (all > 0).then(|| json!({ "share": good as f64 / all as f64, "good": good, "of": all, "what": what }))
}

/// At least this many, and this share, before Zetlyn suggests a higher level.
pub const SUGGEST_AFTER: u64 = 10;
pub const SUGGEST_SHARE: f64 = 0.9;

/// What Zetlyn suggests raising, from the record: (kind, level, why). Never for sending, paying,
/// signing or deleting (capped), never for drafts (they stay prepared), never in a mandate that pays,
/// signs or deletes, never for Your world where contracts or decisions are among what it found.
pub fn suggestions(m: &Value, outcome: &Value) -> Vec<(&'static str, u8, String)> {
    let Ok(Some(flow)) = serde_json::from_value::<Option<Flow>>(m["flow"].clone()) else { return vec![] };
    let kinds = present(&flow);
    if kinds.contains(&"pay_sign_delete") || m["paused"].as_bool() == Some(true) {
        return vec![];
    }
    let mut out = vec![];
    for kind in ["decide", "world"] {
        if !kinds.contains(&kind) || level(m, kind) >= 4 || (kind == "world" && outcome["world"]["contracts"] == true) {
            continue;
        }
        let Some(t) = trust(outcome, kind) else { continue };
        let (good, of, share) = (t["good"].as_u64().unwrap_or(0), t["of"].as_u64().unwrap_or(0), t["share"].as_f64().unwrap_or(0.0));
        if of >= SUGGEST_AFTER && share >= SUGGEST_SHARE {
            out.push((kind, 4, format!("{good} of {of} {}", t["what"].as_str().unwrap_or(""))));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mandate(blocks: Value, levels: Value, alone: Value) -> Value {
        json!({ "flow": { "segments": [{ "id": "s", "input": "mail", "blocks": blocks }] }, "levels": levels, "alone": alone })
    }

    #[test]
    fn levels_keep_what_a_mandate_did_and_never_go_past_the_caps() {
        let b = |id: &str, kind: &str, settings: Value| json!({ "id": id, "type": kind, "settings": settings });
        let m = mandate(json!([b("ask", "ask_you", json!({})), b("w", "model_write", json!({ "write": "reply" })), b("k", "keep", json!({}))]), json!({}), json!({}));
        let kinds: Vec<String> = table(&m, None).iter().map(|r| r["kind"].as_str().unwrap().to_string()).collect();
        assert_eq!(kinds, vec!["decide", "world", "drafts", "keep"]);
        assert_eq!((level(&m, "decide"), level(&m, "world"), level(&m, "drafts"), level(&m, "keep")), (3, 2, 2, 4), "as before levels");
        let alone = mandate(json!([b("ask", "ask_you", json!({}))]), json!({}), json!({ "ask": { "answer": "take" } }));
        assert_eq!(level(&alone, "decide"), 4, "a step let alone by Ready for more");
        let matters = mandate(json!([b("m", "matters", json!({}))]), json!({}), json!({}));
        assert_eq!(level(&matters, "world"), 4, "open matters were taken in");
        let set = mandate(json!([b("ask", "ask_you", json!({})), b("k", "keep", json!({}))]), json!({ "decide": 5, "world": 9 }), json!({}));
        assert_eq!(level(&set, "decide"), 5);
        assert_eq!(level(&set, "world"), 2, "a level out of range is not taken");
        for k in ["send", "pay_sign_delete"] {
            assert!(allowed(k, 3) && !allowed(k, 4) && !allowed(k, 5), "{k}: never on its own");
        }
        assert!(!allowed("drafts", 3), "a draft is no send");
        assert!(!allowed("nonsense", 1));
    }

    #[test]
    fn a_higher_level_is_suggested_only_on_a_good_record_and_never_for_risky_things() {
        let b = |id: &str, kind: &str| json!({ "id": id, "type": kind, "settings": {} });
        let m = mandate(json!([b("ask", "ask_you"), b("k", "keep")]), json!({}), json!({}));
        let rec = |acc: u64, dec: u64, kept: u64, no: u64, contracts: bool| json!({ "decide": { "recent_accepted": acc, "recent_declined": dec }, "world": { "kept": kept, "not_wanted": no, "contracts": contracts } });
        assert!(suggestions(&m, &rec(9, 0, 0, 0, false)).is_empty(), "not yet ten");
        let s = suggestions(&m, &rec(19, 1, 10, 0, false));
        assert_eq!(s.iter().map(|x| (x.0, x.1)).collect::<Vec<_>>(), vec![("decide", 4), ("world", 4)]);
        assert_eq!(s[0].2, "19 of 20 taken as suggested");
        assert!(suggestions(&m, &rec(8, 2, 0, 0, false)).is_empty(), "80% is not enough");
        assert!(suggestions(&m, &rec(0, 0, 12, 0, true)).is_empty(), "contracts and decisions stay yours");
        let raised = mandate(json!([b("ask", "ask_you"), b("k", "keep")]), json!({ "decide": 4 }), json!({}));
        assert_eq!(suggestions(&raised, &rec(30, 0, 0, 0, false)).len(), 0, "already on its own");
        assert_eq!(trust(&rec(19, 1, 0, 0, false), "decide").unwrap()["share"], 0.95);
        assert!(trust(&rec(0, 0, 0, 0, false), "decide").is_none());
    }
}
