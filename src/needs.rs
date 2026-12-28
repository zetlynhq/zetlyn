//! "Needs you": everything that waits for you, from every task, in one ordered list.
//!
//! Gathered from what is already there (nothing new is stored): items waiting for your answer,
//! problems, changes Zetlyn proposed in a conversation, block apps waiting for your approval,
//! flows that wait for such a block, and new results. Most pressing first.

use serde::Serialize;
use serde_json::{Value, json};

use crate::{blockapps, conversations, domain, domain::Zetlyn, flows, problems, results};

#[derive(Serialize)]
pub struct Need {
    /// `answer`, `problem`, `proposal`, `approve`, `learned`, `results`.
    pub kind: &'static str,
    /// The task it belongs to (empty: the whole space).
    pub mandate: String,
    pub mandate_name: String,
    /// The area of life it belongs to (the task's; empty: all of Zetlyn).
    pub area: String,
    pub title: String,
    pub detail: String,
    /// Unix seconds: since when.
    pub at: i64,
    /// What it is about: an item, a problem, a conversation and message, a block app's kind.
    pub refs: Value,
}

/// How pressing a kind is (lower first).
fn rank(kind: &str) -> u8 {
    match kind {
        "problem" => 0,
        "answer" => 1,
        "due" => 1,
        "follow_up" => 1,
        "stuck" => 1,
        "closed" => 4,
        "disagree" => 2,
        "unusual" => 2,
        "sovereign_failed" => 2,
        "meet" => 2,
        "shared" => 4,
        "shared_due" => 1,
        "unpaid" => 2,
        "recurring" => 4,
        "raise" => 5,
        "approve" => 2,
        "agent" => 2,
        "agent_answer" => 3,
        "proposal" => 3,
        "learned" => 4,
        _ => 5,
    }
}

pub async fn gather(z: &Zetlyn) -> Result<Vec<Need>, kernable::BoxError> {
    let o = domain::overview(z).await?;
    let names: std::collections::HashMap<String, String> =
        o["mandates"].as_object().map(|m| m.iter().map(|(k, v)| (k.clone(), v["name"].as_str().unwrap_or(k).to_string())).collect()).unwrap_or_default();
    let name = |m: &str| names.get(m).cloned().unwrap_or_default();
    let mut out = vec![];

    for p in problems::list(z, None).await? {
        out.push(Need {
            area: String::new(),
            kind: "problem",
            mandate_name: name(&p.opened.mandate),
            title: p.opened.title.clone(),
            detail: format!("{}{}", p.opened.detail, if p.times > 1 { format!(" ({} times)", p.times) } else { String::new() }),
            at: p.since,
            refs: json!({ "problem": p.id, "item": p.opened.item, "items": p.items, "kind": p.opened.kind, "subject": p.opened.subject }),
            mandate: p.opened.mandate,
        });
    }

    for i in flows::items(z, json!({ "status": "waiting" })).await? {
        let d = &i.data;
        let title = [d["subject"].as_str(), d["title"].as_str(), d["name"].as_str()].into_iter().flatten().find(|s| !s.is_empty()).unwrap_or(&i.id).to_string();
        let question = i.history.iter().rev().find_map(|s| s.output["question"].as_str().map(String::from)).unwrap_or_else(|| "Take it?".into());
        let from = d["sender_name"].as_str().filter(|s| !s.is_empty()).or(d["sender"].as_str()).unwrap_or("");
        out.push(Need {
            area: String::new(),
            kind: "answer",
            mandate_name: name(&i.mandate),
            title,
            detail: if from.is_empty() { question } else { format!("From {from}. {question}") },
            at: i.at,
            refs: json!({ "item": i.id, "sender": d["sender"] }),
            mandate: i.mandate,
        });
    }

    for a in blockapps::list(z).await? {
        if let (Some(p), None, false) = (&a.proposed, &a.approved, a.removed) {
            out.push(Need {
                area: String::new(),
                kind: "approve",
                mandate: String::new(),
                mandate_name: String::new(),
                title: format!("The building block “{}” waits for your OK", a.manifest.name),
                detail: a.manifest.does.clone(),
                at: p.at,
                refs: json!({ "app": a.kind, "go": "/settings/advanced" }),
            });
        }
    }

    // Programs and MCP servers that wait for your OK (or changed since), and approved tools whose
    // effects are not named yet (the gate holds them back until you do).
    for p in crate::programs::list(z).await.unwrap_or_default() {
        let changed = p.approved
            && crate::programs::scripts(std::path::Path::new(&p.folder)).ok().is_some_and(|s| crate::programs::fingerprint(&p.folder, &p.command, &s) != p.fingerprint);
        let unnamed = p.approved && p.effects.is_none();
        if p.approved && !changed && !unnamed {
            continue;
        }
        out.push(Need {
            area: String::new(),
            kind: "approve",
            mandate: String::new(),
            mandate_name: String::new(),
            title: format!("The program “{}” waits for your OK", p.title),
            detail: if changed { "It changed since you approved it: look at it again.".into() } else if unnamed { "Say what it does, so Zetlyn may run it.".into() } else { format!("It would run `{}` in {}.", p.command.join(" "), p.folder) },
            at: p.at,
            refs: json!({ "go": format!("/settings/tools/{}", crate::access::program(&p.name)) }),
        });
    }
    for m in crate::mcp::servers(z).await.unwrap_or_default() {
        if m.approved && m.effects.is_some() {
            continue;
        }
        out.push(Need {
            area: String::new(),
            kind: "approve",
            mandate: String::new(),
            mandate_name: String::new(),
            title: format!("The MCP server “{}” waits for your OK", m.name),
            detail: if m.approved { "Say what its tools do, so Zetlyn may use them.".into() } else { format!("Started with `{}`.", m.command.join(" ")) },
            at: m.at,
            refs: json!({ "go": format!("/settings/tools/{}", crate::access::mcp(&m.name)) }),
        });
    }

    for (id, m) in o["mandates"].as_object().into_iter().flatten() {
        // Changes Zetlyn proposed in a conversation, not applied or discarded yet.
        if let Some(list) = conversations::list(z, id).await?.as_array() {
            for c in list {
                let Some(cid) = c["id"].as_str() else { continue };
                let Some(conv) = conversations::get(z, cid).await? else { continue };
                for (n, msg) in conv.messages.iter().enumerate() {
                    if let (Some(p), None) = (&msg.proposal, &msg.resolved) {
                        out.push(Need {
                            area: String::new(),
                            kind: "proposal",
                            mandate: id.clone(),
                            mandate_name: name(id),
                            title: p.summary.clone(),
                            detail: format!("In the conversation “{}”", conv.title),
                            at: msg.at,
                            refs: json!({ "conversation": cid, "message": n }),
                        });
                    }
                }
            }
        }
        let _ = m;
    }

    // What Zetlyn learned about you and you have not looked at yet.
    for s in crate::you::list(z, Some("new")).await? {
        out.push(Need {
            area: String::new(),
            kind: "learned",
            mandate: s.from.mandate.clone(),
            mandate_name: name(&s.from.mandate),
            title: s.text.clone(),
            detail: if s.quote.is_empty() { String::new() } else { format!("From your words: “{}”", s.quote.chars().take(160).collect::<String>()) },
            at: s.at,
            refs: json!({ "statement": s.id, "kind": s.kind }),
        });
    }

    // What Zetlyn learned about your world and you have not looked at yet; and what of it is due
    // now (open loops within their lead time, overdue, or whose "Later" date has come).
    if let Ok(w) = crate::world::get(z).await {
        // What you wait for, followed up (MILESTONE M1 1.1): a follow-up ready, or two unanswered.
        let today = crate::world::today_days();
        let mut followed: std::collections::HashSet<String> = Default::default();
        for t in w.things.values().filter(|t| crate::matters::waiting(t)) {
            if !t.follow_ups.is_empty() {
                followed.insert(t.id.clone());
            }
            if let Some(f) = crate::matters::pending(t) {
                out.push(Need {
                    area: String::new(),
                    kind: "follow_up",
                    mandate: String::new(),
                    mandate_name: String::new(),
                    title: t.name.clone(),
                    detail: if f.to.is_empty() { "A follow-up is ready: send it yourself.".into() } else { format!("A follow-up to {} is ready: send it yourself.", f.to) },
                    at: f.prepared_at,
                    refs: json!({ "thing": t.id, "text": f.text, "to": f.to, "draft": f.draft_link, "number": t.follow_ups.len() }),
                });
            } else if crate::matters::stuck(t, today) {
                out.push(Need {
                    area: String::new(),
                    kind: "stuck",
                    mandate: String::new(),
                    mandate_name: String::new(),
                    title: t.name.clone(),
                    detail: format!("No answer after {} follow-ups.", t.follow_ups.len()),
                    at: t.follow_ups.last().map(|f| f.sent_at).unwrap_or(t.at),
                    refs: json!({ "thing": t.id }),
                });
            }
        }
        // Closed by a mail (MILESTONE M1 1.1b): shown once, with the mail, until you saw it.
        let now = crate::calendar::unix_now();
        for t in w.things.values().filter(|t| t.finished_at > 0 && now - t.finished_at < 3 * 86_400) {
            let Some(e) = t.evidence.last().filter(|e| e.kind == "mail" && !e.seen) else { continue };
            out.push(Need {
                area: String::new(),
                kind: "closed",
                mandate: String::new(),
                mandate_name: String::new(),
                title: t.name.clone(),
                detail: format!("Closed by {}{}", e.what, if e.what.ends_with(['.', '?', '!']) { "" } else { "." }),
                at: e.at,
                refs: json!({ "thing": t.id, "kind": t.kind, "link": e.link }),
            });
        }
        for l in crate::world::open_loops(&w, today).into_iter().filter(|l| l.due_now && !followed.contains(&l.id)) {
            let when = match l.days {
                Some(d) if d < 0 => format!("{} day(s) overdue", -d),
                Some(0) => "today".to_string(),
                Some(d) => format!("in {d} day(s)"),
                None => "you asked to be reminded".to_string(),
            };
            out.push(Need {
                area: String::new(),
                kind: "due",
                mandate: String::new(),
                mandate_name: String::new(),
                title: l.name.clone(),
                detail: format!("{}{}{}", if l.why.is_empty() { String::new() } else { format!("{}: ", l.why) }, when, if l.by.is_empty() { String::new() } else { format!(" ({})", l.by) }),
                at: l.since,
                refs: json!({ "thing": l.id, "kind": l.kind, "ball": l.ball, "by": l.by, "days": l.days }),
            });
        }
        for t in w.things.values().filter(|t| t.new) {
            let kind = match t.kind.as_str() {
                "person" => "a person",
                "project" => "a project",
                "responsibility" => "a responsibility",
                "commitment" => "something you promised",
                "waiting" => "something you wait for",
                "decision" => "a decision",
                "agreement" => "a contract or agreement",
                "asset" => "something you own",
                "routine" => "a routine",
                "opportunity" => "an opportunity",
                "resource" => "a resource",
                "organisation" => "an organisation",
                _ => "your state",
            };
            out.push(Need {
                area: String::new(),
                kind: "learned",
                mandate: t.from.mandate.clone(),
                mandate_name: name(&t.from.mandate),
                title: if t.conflict.is_empty() { format!("{}{}", t.name, if t.note.is_empty() { String::new() } else { format!(": {}", t.note) }) } else { format!("Two sources disagree: {}", t.name) },
                detail: if t.conflict.is_empty() {
                    format!("In your world, {kind}{}", if t.due.is_empty() { String::new() } else { format!(", by {}", t.due) })
                } else {
                    format!("In your world by {}; another word says {}. Say “Right” if {} stands, or correct it.", t.due, t.conflict, t.due)
                },
                at: t.at,
                refs: json!({ "thing": t.id, "kind": t.kind }),
            });
        }
    }

    // Two sources disagree in what your archive found (MILESTONE M1 1.2): both values with where
    // they come from; your pick is kept and used.
    for g in crate::archive::suggestions()["disagree"].as_array().into_iter().flatten() {
        for d in g["disagree"].as_array().into_iter().flatten() {
            let opts: Vec<String> = d["options"].as_array().into_iter().flatten().map(|o| format!("{} (“{}”, {})", o["label"].as_str().unwrap_or(""), o["source"]["title"].as_str().unwrap_or(""), crate::conversations::day(o["source"]["at"].as_i64().unwrap_or(0)))).collect();
            out.push(Need {
                area: String::new(),
                kind: "disagree",
                mandate: String::new(),
                mandate_name: String::new(),
                title: format!("Two sources disagree: {} · {}", g["kind"].as_str().unwrap_or(""), g["title"].as_str().unwrap_or("")),
                detail: format!("{}: {}. Which is right?", d["label"].as_str().unwrap_or(""), opts.join(" or ")),
                at: d["options"][0]["source"]["at"].as_i64().unwrap_or(0),
                refs: json!({ "key": g["key"], "field": d["field"], "options": d["options"] }),
            });
        }
    }

    // Other people's agents: requests that wait for your consent, answers you asked for.
    for (kind, title, detail, at, refs) in crate::a2a::needs(z).await {
        out.push(Need { kind: if kind == "agent" { "agent" } else { "agent_answer" }, mandate: String::new(), mandate_name: String::new(), area: String::new(), title, detail, at, refs });
    }

    // Messages left on your public profile page, fetched by this computer.
    for (title, detail, at, refs) in crate::portrait::needs(z).await {
        out.push(Need { kind: "portrait_message", mandate: String::new(), mandate_name: String::new(), area: String::new(), title, detail, at, refs });
    }

    // New results, one line per task.
    let mut by_task: std::collections::BTreeMap<String, Vec<results::ResultView>> = Default::default();
    for r in results::list(z, None, Some("new")).await? {
        by_task.entry(r.kept.mandate.clone()).or_default().push(r);
    }
    for (m, list) in by_task {
        let newest = list.iter().map(|r| r.kept.at).max().unwrap_or(0);
        let titles: Vec<String> = list.iter().take(3).map(|r| r.kept.title.chars().take(80).collect()).collect();
        out.push(Need {
            area: String::new(),
            kind: "results",
            mandate_name: name(&m),
            title: format!("{} new result{}", list.len(), if list.len() > 1 { "s" } else { "" }),
            detail: titles.join(" · "),
            at: newest,
            refs: json!({ "count": list.len() }),
            mandate: m,
        });
    }

    // Each need in its area: the task's, or for what Zetlyn learned, the statement's.
    let areas = crate::you::list(z, None).await.unwrap_or_default();
    for n in &mut out {
        n.area = if n.kind == "learned" {
            areas.iter().find(|s| Some(s.id.as_str()) == n.refs["statement"].as_str()).map(|s| crate::you::area_of(s).to_string()).unwrap_or_default()
        } else {
            o["mandates"][&n.mandate]["space"].as_str().unwrap_or("").to_string()
        };
    }
    // Ready for more (PRODUCT.md, trust loop): the same question of the same step answered as
    // suggested five times in a row, under the same conditions → the offer to do it alone.
    for (mid, step, streak) in ready_for_more(z, &o).await {
        out.push(Need {
            area: o["mandates"][&mid]["space"].as_str().unwrap_or("").to_string(),
            kind: "ready",
            mandate_name: name(&mid),
            title: format!("Take it alone from now on, then tell you?"),
            detail: format!("You answered “Take” {streak} times in a row for this step. Zetlyn can take them itself and tell you each time (about 30 seconds of your attention saved each time). A changed flow or model asks you again; never for paying, signing or deleting."),
            at: now_secs(),
            refs: json!({ "block": step, "streak": streak }),
            mandate: mid,
        });
    }
    // Trust per kind of action (MILESTONE M2 2.3): a good record → Zetlyn suggests a higher level; only
    // you raise it. Not where "Ready for more" already asks about the same mandate.
    if let Ok(record) = crate::outcomes::summary(z, None).await {
        for (mid, m) in o["mandates"].as_object().into_iter().flatten() {
            let Some(rec) = record.get(mid) else { continue };
            for (kind, level, why) in crate::autonomy::suggestions(m, rec) {
                if crate::outcomes::said_not_now(mid, kind) || (kind == "decide" && out.iter().any(|n| n.kind == "ready" && n.mandate == *mid)) {
                    continue;
                }
                let what = if kind == "decide" { "take its decisions on its own" } else { "take what it finds into Your world on its own" };
                out.push(Need {
                    area: m["space"].as_str().unwrap_or("").to_string(),
                    kind: "raise",
                    mandate_name: name(mid),
                    title: format!("Let it {what}?"),
                    detail: format!("{why} since its flow last changed. It would tell you each time; you can lower it again with one click. Sending, paying, signing and deleting stay yours."),
                    at: now_secs(),
                    refs: json!({ "kind": kind, "level": level }),
                    mandate: mid.clone(),
                });
            }
        }
    }
    // Shared matters (MILESTONE M3 3.2): what others changed since you looked.
    let mine = crate::portrait::public_key();
    for m in crate::shared::list() {
        let new: Vec<&crate::shared::Op> = m.ops.iter().skip(m.seen).filter(|o| o.by.key != mine).collect();
        if new.is_empty() {
            continue;
        }
        let (title, _) = crate::shared::state(&m.ops);
        let mut who: Vec<&str> = new.iter().map(|o| o.by.name.as_str()).collect();
        who.dedup();
        out.push(Need { area: m.area.clone(), kind: "shared", mandate: String::new(), mandate_name: String::new(), title: format!("{title}: {} change(s)", new.len()), detail: format!("By {}.", who.join(", ")), at: new.iter().map(|o| o.at / 1000).max().unwrap_or(0), refs: json!({ "matter": m.id }) });
    }
    // Shared matters' reminders (M3 3.2c): your tasks and the dates; for the maker, others' tasks.
    let today = crate::world::today_days();
    for m in crate::shared::list() {
        let (title, _) = crate::shared::state(&m.ops);
        for r in crate::shared::reminders(&m, today) {
            let theirs = r.kind == "theirs";
            out.push(Need { area: m.area.clone(), kind: "shared_due", mandate: String::new(), mandate_name: String::new(),
                title: if theirs { format!("{}: {} for {}", title, r.title, r.who) } else { format!("{}: {}", title, r.title) },
                detail: if theirs { format!("{}’s task, by {}, not done yet.", r.who, r.day) } else if r.done_able { format!("Your task, by {}.", r.day) } else { format!("On {}.", r.day) },
                at: 0, refs: json!({ "matter": m.id, "item": r.item, "key": r.key, "theirs": theirs, "done_able": r.done_able, "text": if theirs { crate::shared::nudge_text(&m, &r) } else { String::new() } }) });
        }
    }
    // Answers to an invitation to find a time (MILESTONE M3 3.1): new ones, with the best time so far.
    for i in crate::meet::list().into_iter().filter(|i| i.state == "open" && i.answers.len() > i.seen) {
        let (counts, best) = crate::meet::tally(&i);
        let all = i.expect > 0 && i.answers.len() >= i.expect;
        let names: Vec<&str> = i.answers.iter().map(|a| a.name.as_str()).collect();
        out.push(Need { area: String::new(), kind: "meet", mandate: String::new(), mandate_name: String::new(),
            title: format!("{}: {}", i.title, if all { "everyone answered".to_string() } else { format!("{} answer(s)", i.answers.len()) }),
            detail: format!("From {}. {}", names.join(", "), best.map(|b| format!("Best so far: {} ({} of {}).", crate::meet::when(&i.slots[b]), counts[b], i.answers.len())).unwrap_or_else(|| "None of the times suits anyone yet.".into())),
            at: i.answers.iter().map(|a| a.at).max().unwrap_or(0), refs: json!({ "invitation": i.id, "best": best, "all": all }) });
    }
    // The verified outside model could not be checked (sovereign inference): nothing was sent, the
    // steps ran on this computer; said once, until a check passes.
    if !crate::sovereign::settings().areas.is_empty() {
        let t = crate::sovereign::today();
        if let Some(f) = t["failed"].as_object() {
            out.push(Need { area: String::new(), kind: "sovereign_failed", mandate: String::new(), mandate_name: String::new(), title: "The verified outside model could not be checked".into(),
                detail: format!("Nothing was sent: the steps ran on this computer. {}", f.get("error").and_then(|e| e.as_str()).unwrap_or("")), at: f.get("at").and_then(|a| a.as_i64()).unwrap_or(0), refs: json!({}) });
        }
    }
    // What your bank statements say (MILESTONE M2 2.7b): unusual debits, bills still open after
    // their due date, and recurring payments not in Your world (one card for all of them).
    if !crate::bank::list().is_empty() {
        let f = crate::bank::findings(z).await;
        let at = crate::calendar::unix_now();
        let personal = crate::domain::PERSONAL.to_string();
        for u in f["unusual"].as_array().into_iter().flatten() {
            out.push(Need { area: personal.clone(), kind: "unusual", mandate: String::new(), mandate_name: String::new(), title: u["title"].as_str().unwrap_or("").into(), detail: u["detail"].as_str().unwrap_or("").into(), at, refs: json!({ "key": u["key"], "kind": u["kind"] }) });
        }
        for b in f["bills"].as_array().into_iter().flatten().filter(|b| b["state"] == "open") {
            out.push(Need { area: personal.clone(), kind: "unpaid", mandate: String::new(), mandate_name: String::new(), title: format!("Not paid yet: {}", b["sender"].as_str().filter(|s| !s.is_empty()).or(b["name"].as_str()).unwrap_or("a bill")),
                detail: format!("€{:.2}, due {}; no booking pays it in your statements up to {}.", b["amount"].as_f64().unwrap_or(0.0), b["due"].as_str().unwrap_or(""), f["covered_until"].as_str().unwrap_or("")), at, refs: json!({ "key": b["key"], "document": b["id"] }) });
        }
        let rec = f["recurring"].as_array().map_or(0, Vec::len);
        if rec > 0 {
            out.push(Need { area: personal, kind: "recurring", mandate: String::new(), mandate_name: String::new(), title: format!("{rec} recurring payment(s) not in Your world"), detail: "Found in your bank statements: subscriptions, insurances or contracts? Watch them, and My contracts reminds you before each can be ended.".into(), at, refs: json!({ "count": rec }) });
        }
    }
    out.sort_by(|a, b| rank(a.kind).cmp(&rank(b.kind)).then(b.at.cmp(&a.at)));
    Ok(out)
}

fn now_secs() -> i64 {
    crate::clock::system_now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

/// How many times in a row you answered as suggested ("taken by you"), the newest last; any other
/// answer resets it.
pub fn streak(notes: &[&str]) -> usize {
    notes.iter().rev().take_while(|n| n.starts_with("taken by you")).count()
}

/// Steps whose question you answered "Take" five times in a row since their flow and model were set
/// (and since you last said "keep asking"), not let alone yet; none in a flow that pays, signs or deletes.
pub async fn ready_for_more(z: &Zetlyn, o: &Value) -> Vec<(String, String, usize)> {
    let mut out = vec![];
    for (mid, m) in o["mandates"].as_object().into_iter().flatten() {
        if m["paused"].as_bool() == Some(true) {
            continue;
        }
        let Ok(Some(flow)) = serde_json::from_value::<Option<flows::Flow>>(m["flow"].clone()) else { continue };
        let risky = flow.segments.iter().flat_map(|s| &s.blocks).any(|b| crate::effects::of_step(&b.kind, &b.settings).unwrap_or_default().iter().any(|e| crate::effects::NEEDS_YOU.contains(&e.as_str())));
        if risky {
            continue;
        }
        let model_at = o["spaces"][m["space"].as_str().unwrap_or("default")]["model_at"].as_i64().unwrap_or(0);
        let since = m["flow_at"].as_i64().unwrap_or(0).max(model_at);
        let asks: Vec<&str> = flow.segments.iter().flat_map(|s| &s.blocks).filter(|b| b.kind == "ask_you").map(|b| b.id.as_str()).collect();
        if asks.is_empty() {
            continue;
        }
        let items = flows::items(z, json!({ "mandate": mid })).await.unwrap_or_default();
        for step in asks {
            let choice = &m["alone"][step];
            if choice["answer"] == "take" {
                continue;
            }
            let after = since.max(choice["at"].as_i64().unwrap_or(0));
            let mut answers: Vec<(i64, &str)> = items.iter().flat_map(|i| i.history.iter()).filter(|h| h.block == step && h.outcome == -1 && h.at > after && h.note.ends_with("by you")).map(|h| (h.at, h.note.as_str())).collect();
            answers.sort_by_key(|a| a.0);
            let notes: Vec<&str> = answers.iter().map(|a| a.1).collect();
            let n = streak(&notes);
            if n >= 5 {
                out.push((mid.clone(), step.to_string(), n));
            }
        }
    }
    out
}

#[cfg(test)]
mod ready_tests {
    #[test]
    fn five_in_a_row_any_other_answer_resets() {
        let t = "taken by you";
        let n = "not needed by you";
        assert_eq!(super::streak(&[t, t, t, t, t]), 5);
        assert_eq!(super::streak(&[t, t, t, n, t, t]), 2);
        assert_eq!(super::streak(&[]), 0);
    }
}
