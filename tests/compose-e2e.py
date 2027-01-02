#!/usr/bin/env python3
"""A mandate in words (PRODUCT.md §7.6, phase 2 of the core plan, 2027-01-01), end to end with made-up
data, a stand-in for Claude Code (a script named `claude` first on the PATH: it writes the builder's
files in the mandate's folder, one turn per call, in one session) and the built-in model (Qwen3 8B)
for a new model skill's test examples. Needs Rust and the model. Builds nothing of Zetlyn: run
`cargo build --release` and `./get-kernable.sh` first. Stops what it started, removes its folders.

    python3 tests/compose-e2e.py     ports 7510, 7511 (kernel UI), 9352 (Chrome)

Checks: what goes to the builder is shown first and nothing goes before Send; the first turn's
questions come with suggestions; the answer goes on in the same session; the plan becomes a paused
mandate with named processes, the new code skill built and tested (waiting for approval), the new
model skill in the library, no gap between the steps; "Try it" approves the new skill, runs the
process once on the made-up data and holds the step that would keep, saying so, and keeps nothing;
"Start" lets the mandate run and its new skill joins the library; a plan naming a step that is not
there fails plainly and can be cancelled, which takes its mandate away; on the Mandates page the one
question opens the new mandate with what would go to the builder, and the started plan shows its
plan card (headless Chrome, real typing and clicks)."""
import json, os, shutil, subprocess, sys, tempfile, time, urllib.request

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from zproc import BIN, browser, spawn, stop as stop_group

PORT = 7510
U = f"http://127.0.0.1:{PORT}"
FIX = os.path.join(os.path.dirname(os.path.abspath(__file__)), "fixtures", "list_mcp.py")
checks = []


def check(name, ok, detail=""):
    checks.append(bool(ok))
    print(("ok   " if ok else "FAIL ") + name + ("" if ok else " " + json.dumps(detail, default=str, ensure_ascii=False)[:1500]), flush=True)


def call(m, p, b=None, t=300):
    r = urllib.request.Request(U + p, data=None if b is None else json.dumps(b).encode(), method=m, headers={"X-Zetlyn": "1", "Content-Type": "application/json"})
    try:
        return json.loads(urllib.request.urlopen(r, timeout=t).read() or b"null")
    except urllib.error.HTTPError as e:
        return {"status": e.code, "error": e.read().decode()[:600]}


FAKE = r'''#!/usr/bin/env python3
import json, os, sys
a = sys.argv[1:]
if a[:1] == ["--version"]:
    print("9.9.9 (Claude Code stand-in)"); sys.exit(0)
if a[:2] == ["auth", "status"]:
    print(json.dumps({"loggedIn": True, "authMethod": "stand-in"})); sys.exit(0)
rec = os.environ["FAKE_CLAUDE_LOG"]
sid = a[a.index("--session-id") + 1] if "--session-id" in a else None
rid = a[a.index("--resume") + 1] if "--resume" in a else None
open(rec, "a").write(json.dumps({"session": sid, "resume": rid, "prompt": a[a.index("-p") + 1], "job": os.path.exists("JOB.md"), "lib": sorted(os.listdir("library"))}) + "\n")
mode = open(os.environ["FAKE_CLAUDE_MODE"]).read().strip()
def done(t):
    print(json.dumps({"type": "result", "result": t, "num_turns": 2}), flush=True)
if sid:
    json.dump([{"id": "q1", "question": "Which made-up firms should be greeted?", "suggestions": ["the ones in my list", "all"]}], open("questions.json", "w"))
    done("One question before I build it."); sys.exit(0)
if mode == "bad":
    json.dump({"mandate": {"name": "Broken"}, "processes": [{"name": "X", "start": {"input": "tick"}, "steps": [{"id": "t", "type": "teleport"}]}], "new_skills": []}, open("plan.json", "w"))
    done("Here is a plan."); sys.exit(0)
os.makedirs("skills/count-items/src", exist_ok=True)
os.makedirs("skills/count-items/skills", exist_ok=True)
import shutil
shutil.copy("library/zetlyn_block.rs", "skills/count-items/src/zetlyn_block.rs")
open("skills/count-items/Cargo.toml", "w").write("""[package]
name = "count-items"
version = "1.0.0"
edition = "2024"
publish = false

[dependencies]
kernable = { package = "kernable-sdk", version = "=0.7.0" }
tokio = { version = "1", features = ["rt-multi-thread", "macros"] }
serde = { version = "1", features = ["derive"] }
serde_json = "1"
""")
open("skills/count-items/src/main.rs", "w").write("""mod zetlyn_block;
use zetlyn_block::{Out, Request};

async fn handle(req: Request) -> Out {
    let list = match &req.data["list"] {
        serde_json::Value::Array(a) => a.len(),
        serde_json::Value::String(s) => serde_json::from_str::<Vec<serde_json::Value>>(s).map(|v| v.len()).unwrap_or(0),
        _ => 0,
    };
    Out::passed(serde_json::json!({ "count": list }), format!("{list} made-up entries"))
}

#[tokio::main]
async fn main() {
    zetlyn_block::run(handle).await;
}
""")
json.dump({"kind": "count_items", "name": "Count items", "does": "Counts the entries of a list", "version": "1", "input": "record", "output": "record", "timeout": "1m",
           "reaches": {"network": [], "files": False, "paths": []}, "settings": {}}, open("skills/count-items/block.json", "w"))
json.dump([{"request": {"data": {"list": [1, 2]}}, "expect": {"outcome": "passed", "data_has": ["count"]}}, {"request": {"data": {}}, "expect": {"outcome": "passed", "data_has": ["count"]}}], open("skills/count-items/tests.json", "w"))
meta = {"zetlyn": {"runs": "count_items", "settings": {}, "input": [{"name": "list", "what": "the entries", "type": "any", "needed": True}], "output": [{"name": "count", "what": "how many", "type": "number", "needed": True}]}}
open("skills/count-items/skills/count-items.md", "w").write("---\nname: count-items\ndescription: Counts the entries of a list\nmetadata: " + json.dumps(meta) + "\n---\n\n# Count items\n\nCounts.\n")
os.makedirs("skills/greet-firm", exist_ok=True)
# The first plan's examples cannot pass on a small model; told so, the builder fixes them.
fixing = "test examples of the new model skills" in a[a.index("-p") + 1]
impossible = [{"entry": {"name": "Orrin Sensors"}, "contains": ["Orrin", "XQZWV-never-written"]}]
gm = {"zetlyn": {"runs": "model_write", "settings": {"instructions": "Schreiben Sie einen sehr kurzen Gruß an die genannte Firma.", "max_words": 20, "show": "name",
      "examples": ([] if fixing or mode == "bad" else impossible) + [{"entry": {"name": "Orrin Sensors"}, "contains": ["Orrin"]}, {"entry": {"name": "Calder Foods"}, "contains": ["Calder"]}]},
      "input": [{"name": "name", "what": "the firm"}], "output": [{"name": "note", "what": "the greeting", "type": "text"}]}}
open("skills/greet-firm/SKILL.md", "w").write("---\nname: greet-firm\ndescription: A short greeting per firm\nmetadata: " + json.dumps(gm) + "\n---\n\n# Greet a firm\n")
json.dump({"mandate": {"name": "Made-up greetings", "goal": "Greet the made-up firms each morning", "limits": ["never sends anything"]},
           "processes": [{"name": "Mornings", "start": {"input": "tick", "at": "07:00", "weekdays_only": True},
                          "steps": [{"id": "read", "type": "mcp_tool", "settings": {"server": "lists", "tool": "give", "arguments": {"text": json.dumps([{"name": "Pell Mobility"}])}, "as": "list"}},
                                    {"id": "count", "skill": "count-items", "settings": {}},
                                    {"id": "greet", "skill": "greet-firm", "settings": {"each": "list"}},
                                    {"id": "keep", "type": "keep", "settings": {"title": "Greetings {date}"}}]}],
           "new_skills": ["count-items", "greet-firm"]}, open("plan.json", "w"))
done("The plan is ready: it counts the firms and greets each one.")
'''
DRIVER = r"""
import { connect } from './browser.mjs';
const [, , url, modelJson, started] = process.argv;
const b = await connect(9352, { model: JSON.parse(modelJson) });
await b.go(url + '/mandates');
await b.until("!!document.getElementById('mnnew-t')");
await b.ev("document.getElementById('mnnew-t').focus(); 1");
await b.send('Input.insertText', { text: 'Every morning greet my made-up firms, never send anything.' });
await b.click('#mnnew button[type=submit]');
const opened = await b.until("location.pathname.startsWith('/mandates/new/') && !!document.querySelector('[data-cmsend]')", 15);
// What goes to the builder is one click away, under "Exactly what goes" (2027-01-02).
const pre = await b.ev("document.querySelector('#composebody details.cm-out pre')?.textContent || ''");
await b.go(url + '/mandates/new/' + started);
await b.until("!!document.querySelector('.plancard')");
const card = await b.ev("document.querySelector('.plancard')?.textContent || ''");
const runs = await b.ev("document.body.innerText.includes('taking care of it from now on')");
console.log(JSON.stringify({ opened, pre, card, runs, errs: b.errs }));
b.close();
"""


def wait_state(cid, not_in=("working",), secs=600):
    c = {}
    for _ in range(secs):
        c = call("GET", f"/api/compose/{cid}")
        if c.get("state") not in not_in:
            return c
        time.sleep(1)
    return c


if not os.path.isfile(BIN):
    sys.exit("build first: cargo build --release")
here = tempfile.mkdtemp(prefix="zetlyn-compose-e2e-")
fakebin = os.path.join(here, "fakebin")
os.makedirs(fakebin)
open(os.path.join(fakebin, "claude"), "w").write(FAKE)
os.chmod(os.path.join(fakebin, "claude"), 0o755)
mode, log = os.path.join(here, "mode"), os.path.join(here, "calls.jsonl")
open(mode, "w").write("good")
zdir = os.path.join(here, "z")
os.makedirs(zdir)
env = {**os.environ, "ZETLYN_NO_NOTIFY": "1", "ZETLYN_PORT": str(PORT), "ZETLYN_KERNEL_UI": str(PORT + 1), "PATH": fakebin + os.pathsep + os.environ.get("PATH", ""), "FAKE_CLAUDE_MODE": mode, "FAKE_CLAUDE_LOG": log}
inst = spawn([BIN], cwd=zdir, env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
calls = lambda: [json.loads(l) for l in open(log)] if os.path.exists(log) else []
try:
    for _ in range(120):
        time.sleep(0.5)
        try:
            urllib.request.urlopen(U + "/api/overview", timeout=2); break
        except Exception:
            pass
    call("POST", "/api/model/pull", {"model": "builtin/qwen3-8b"})
    for _ in range(120):
        if call("GET", "/api/model").get("pull", {}).get("done"): break
        time.sleep(2)
    call("POST", "/api/model/use", {"model": "builtin/qwen3-8b"})
    # A made-up stand-in, approved by the test in its own instance.
    call("POST", "/api/mcp", {"name": "lists", "command": [sys.executable, FIX]})
    call("POST", "/api/mcp/lists/approve", {"effects": ["reads"]})

    c = call("POST", "/api/compose", {"wish": "Every morning greet my made-up firms, never send anything."})
    check("what goes to the builder is shown first (the words, the library); nothing goes before Send",
          c.get("state") == "draft" and "greet my made-up firms" in c.get("outgoing", "") and "library/built-in.md" in c.get("files", []) and not calls(), (c.get("state"), c.get("files"), calls()))
    cid = c["id"]
    call("POST", f"/api/compose/{cid}/send", {})
    c = wait_state(cid)
    check("the first turn: the builder's questions, with suggestions, and its sentence",
          c.get("state") == "asking" and c["questions"][0]["suggestions"] == ["the ones in my list", "all"] and c["turns"][-1]["text"].startswith("One question"), c)
    call("POST", f"/api/compose/{cid}/answer", {"text": "Which made-up firms should be greeted?\n→ the ones in my list"})
    c = wait_state(cid, not_in=("working", "asking"))
    cl = calls()
    check("the answer goes on in the same session", len(cl) >= 2 and cl[0]["session"] and cl[1]["resume"] == cl[0]["session"] and "the ones in my list" in cl[1]["prompt"], cl)
    check("a new model skill's examples that fail on the local model go back to the builder, in the same session, and come back fixed",
          len(cl) == 3 and cl[2]["resume"] == cl[0]["session"] and "XQZWV-never-written" in cl[2]["prompt"] and any(t["from"] == "zetlyn" for t in c.get("turns", [])) and c.get("state") == "planned",
          ([x["prompt"][:200] for x in cl], c.get("state"), c.get("error")))
    pc = c.get("plan_card") or {}
    procs = pc.get("processes", [])
    news = {n["id"]: n for n in c.get("new_skills", [])}
    mid = c.get("mandate")
    m = call("GET", "/api/overview")["mandates"].get(mid or "", {})
    check("the plan becomes a paused mandate: the named process in words, its steps, no gap",
          c.get("state") == "planned" and m.get("paused") is True and procs and procs[0]["name"] == "Mornings" and procs[0]["start"] == "Monday to Friday at 07:00"
          and [s["id"] for s in procs[0]["steps"]] == ["read", "count", "greet", "keep"] and procs[0]["gaps"] == [], (c.get("state"), c.get("error"), procs, m.get("paused")))
    lib = {s["id"]: s for s in call("GET", "/api/skills").get("skills", [])}
    check("the new code skill is built and tested and waits for approval; the new model skill is in the library",
          news.get("count-items", {}).get("kind") == "code" and news["count-items"]["tests"] == 2 and "count-items" not in lib and "greet-firm" in lib, (news, list(lib)))

    t = call("POST", f"/api/compose/{cid}/try", {})
    for _ in range(300):
        c = call("GET", f"/api/compose/{cid}")
        top = [d for d in c.get("dry", []) if not d.get("parent")]
        if top and top[0]["status"] not in ("running", "new"):
            break
        time.sleep(1)
    d = top[0] if top else {}
    results = call("GET", f"/api/mandates/{mid}/results")
    steps = {s["block"]: s for s in d.get("steps", [])}
    check("\"Try it\" approves the new skill and runs the process once on the data: it counts, greets, and holds the step that would keep",
          t.get("ok") and d.get("status") == "held back" and "1 made-up entries" in steps.get("count", {}).get("note", "") and "written" in steps.get("greet", {}).get("note", "")
          and "dry run" in (d.get("held") or {}).get("why", "") and results == [], (t, d, results))

    s = call("POST", f"/api/compose/{cid}/start", {})
    m = call("GET", "/api/overview")["mandates"].get(mid, {})
    lib = {x["id"]: x for x in call("GET", "/api/skills").get("skills", [])}
    check("\"Start\" lets it run; the new code skill joins the library with its app",
          s.get("mandate") == mid and m.get("paused") is not True and lib.get("count-items", {}).get("origin") == "block:count_items" and call("GET", f"/api/compose/{cid}").get("state") == "started", (s, m.get("paused"), lib.get("count-items")))

    open(mode, "w").write("bad")
    b = call("POST", "/api/compose", {"wish": "A made-up wish that leads to a broken plan."})
    call("POST", f"/api/compose/{b['id']}/send", {})
    wait_state(b["id"])
    call("POST", f"/api/compose/{b['id']}/answer", {"text": "you decide"})
    bb = wait_state(b["id"], not_in=("working", "asking"))
    x = call("POST", f"/api/compose/{b['id']}/cancel", {})
    check("a plan naming a step that is not there fails plainly; it can be cancelled",
          bb.get("state") == "failed" and "teleport" in (bb.get("error") or "") and x.get("ok") and call("GET", f"/api/compose/{b['id']}").get("state") == "cancelled", (bb.get("state"), bb.get("error"), x))

    model = call("GET", "/api/model")
    model["space"] = {**(model.get("space") or {}), "model": "builtin/made-up"}
    ui = browser(DRIVER, [U, json.dumps(model), cid], os.path.join(here, "b"), 9352)
    if ui is None:
        print("skip  the pages in a browser (needs Chrome and node)")
    else:
        check("on the Mandates page the one question opens the new mandate with what would go to the builder",
              ui.get("opened") and "greet my made-up firms" in (ui.get("pre") or "") and not ui.get("errs"), ui)
        check("the started hand-over says Zetlyn takes care of it from now on, with the plan one click away", "Count items" in (ui.get("card") or "") and ui.get("runs") and not ui.get("errs"), ui)
finally:
    stop_group(inst)
    shutil.rmtree(here, ignore_errors=True)

print(f"{sum(checks)}/{len(checks)} passed")
sys.exit(0 if all(checks) else 1)
