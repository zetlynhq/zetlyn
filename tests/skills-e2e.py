#!/usr/bin/env python3
"""Skills (PRODUCT.md §7.6, founder 2026-12-31): mandate = the matter, process = how it runs, skill =
a reusable ability with input and output, a SKILL.md plus what runs it. End to end with made-up data,
a made-up block app and the built-in model (Qwen3 8B, linked from Ollama's store where it has it).
Needs Rust and the model. Builds nothing of Zetlyn: run `cargo build --release` and
`./get-kernable.sh` first. Stops what it started, removes its folders.

    python3 tests/skills-e2e.py     ports 7480, 7481 (kernel UI), 9348 (Chrome)

Checks: a model step becomes a skill and the step uses it, the run goes on as before; the skill is in
the library with where it is used, its SKILL.md has the Zetlyn part in its metadata and downloads; a
new version of it (brought as SKILL.md) changes every process that uses it, its version before stays
readable; two mandates share it with their own lists; a skill brought from another agent is kept but
not built, and no step can use it yet; a block app brings its skills with its approval and they run
its block with their settings; a skill that comes with a block app cannot be overwritten; a used skill
cannot be removed, an unused one can; a repair of a step that uses a skill shows the skill's
instructions; the Skills page lists it and a click shows its SKILL.md, input and output, and bringing a
SKILL.md works there (headless Chrome, real clicks and typing)."""
import json, os, shutil, subprocess, sys, tempfile, time, urllib.request

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from zproc import BIN, browser, spawn, stop as stop_group

PORT = 7480
U = f"http://127.0.0.1:{PORT}"
FIX = os.path.join(os.path.dirname(os.path.abspath(__file__)), "fixtures", "list_mcp.py")
checks = []


def check(name, ok, detail=""):
    checks.append(bool(ok))
    print(("ok   " if ok else "FAIL ") + name + ("" if ok else " " + json.dumps(detail, default=str, ensure_ascii=False)[:1500]), flush=True)


def call(m, p, b=None, t=300, raw=False):
    r = urllib.request.Request(U + p, data=None if b is None else json.dumps(b).encode(), method=m, headers={"X-Zetlyn": "1", "Content-Type": "application/json"})
    try:
        body = urllib.request.urlopen(r, timeout=t).read()
        return body.decode() if raw else json.loads(body or b"null")
    except urllib.error.HTTPError as e:
        return {"status": e.code, "error": e.read().decode()[:600]}


CARGO = """[package]
name = "made-up-moods"
version = "1.0.0"
edition = "2024"
publish = false

[dependencies]
kernable = { package = "kernable-sdk", version = "=0.7.0" }
tokio = { version = "1", features = ["rt-multi-thread", "macros"] }
serde = { version = "1", features = ["derive"] }
serde_json = "1"
"""
MAIN = """mod zetlyn_block;
use zetlyn_block::{Out, Request};

async fn handle(req: Request) -> Out {
    let mode = req.settings["mode"].as_str().unwrap_or("none").to_string();
    Out::passed(serde_json::json!({ "mood": mode }), format!("made-up mood: {mode}"))
}

#[tokio::main]
async fn main() {
    zetlyn_block::run(handle).await;
}
"""
BLOCK_SKILL = """---
name: cheer-up
description: "Says a cheerful made-up mood"
metadata: {"zetlyn": {"runs": "made_up_moods", "settings": {"mode": "cheerful"}, "input": [], "output": [{"name": "mood", "what": "the mood", "type": "text"}]}}
---

# Cheer up

Gives the mood "cheerful".
"""
FROM_CLAUDE = """---
name: made-up-daily-digest
description: >
  Collect the day's made-up news,
  then write a digest.
---

# Daily digest

1. Fetch the news. 2. Sort them. 3. Write three lines.
"""
DRIVER = r"""
import { connect } from './browser.mjs';
const [, , url, modelJson, skill] = process.argv;
const b = await connect(9348, { model: JSON.parse(modelJson) });
await b.go(url + '/skills');
const listed = await b.until(`!!document.querySelector('[data-go="/skills/${skill}"]')`);
const navOn = await b.ev("document.querySelector('.mainnav a.on')?.dataset.nav");
await b.click(`[data-go="/skills/${skill}"]`);
await b.until("!!document.getElementById('skillmd')");
const md = await b.ev("document.getElementById('skillmd').innerText");
const io = await b.ev("[...document.querySelectorAll('#skillsbody table.atttab code')].map(x => x.innerText)");
await b.go(url + '/skills');
await b.until("!!document.querySelector('[data-skillimport=\"1\"]')");
await b.click('[data-skillimport="1"]');
await b.until("!!document.getElementById('skilltext')");
await b.ev("document.getElementById('skilltext').focus(); 1");
await b.send('Input.insertText', { text: '---\nname: made-up-typed-skill\ndescription: Typed in the page\n---\n\nDo a made-up thing.\n' });
await b.click('[data-skillimportgo]');
const opened = await b.until("location.pathname === '/skills/made-up-typed-skill' && !!document.getElementById('skillmd')", 15);
const typed = await b.ev("document.getElementById('skillmd')?.innerText");
console.log(JSON.stringify({ listed, navOn, md, io, opened, typed, errs: b.errs }));
b.close();
"""


def run_and_wait(mid, n):
    call("POST", "/api/mandates/%s/run" % mid, {})
    for _ in range(600):
        items = call("GET", "/api/mandates/%s/items" % mid)
        if isinstance(items, list) and len(items) >= n and items[0]["status"] not in ("new", "running"):
            return items
        time.sleep(0.5)
    return call("GET", "/api/mandates/%s/items" % mid)


def step(items, sid):
    return next((h for h in items[0].get("history", []) if h.get("block") == sid), {})


def notes(items):
    return [e.get("note", "") for e in (items[0].get("data", {}).get("list") or [])]


def flow_of(mid):
    return call("GET", "/api/overview")["mandates"][mid]["flow"]


if not os.path.isfile(BIN):
    sys.exit("build first: cargo build --release")
here = tempfile.mkdtemp(prefix="zetlyn-skills-e2e-")
src = os.path.join(here, "src")
os.makedirs(os.path.join(src, "src"))
os.makedirs(os.path.join(src, "skills"))
open(os.path.join(src, "Cargo.toml"), "w").write(CARGO)
open(os.path.join(src, "src", "main.rs"), "w").write(MAIN)
open(os.path.join(src, "skills", "cheer-up.md"), "w").write(BLOCK_SKILL)
json.dump({"kind": "made_up_moods", "name": "Made-up moods", "does": "Says a made-up mood", "version": "1", "input": "record", "output": "record", "timeout": "1m",
           "reaches": {"network": [], "files": False, "paths": []}, "settings": {"mode": "none"}}, open(os.path.join(src, "block.json"), "w"))
json.dump([{"request": {"data": {}, "settings": {"mode": "x"}}, "expect": {"outcome": "passed", "data_has": ["mood"]}}], open(os.path.join(src, "tests.json"), "w"))
pkg = os.path.join(here, "pkg")
r = subprocess.run([BIN, "block", "pack", src, pkg], capture_output=True, text=True, timeout=1500)
if r.returncode != 0:
    sys.exit("pack failed: " + r.stdout[-500:] + r.stderr[-500:])
zdir = os.path.join(here, "z")
os.makedirs(zdir)
inst = spawn([BIN], cwd=zdir, env={**os.environ, "ZETLYN_NO_NOTIFY": "1", "ZETLYN_PORT": str(PORT), "ZETLYN_KERNEL_UI": str(PORT + 1)}, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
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
    # Made-up stand-ins, approved by the test in its own instance.
    call("POST", "/api/mcp", {"name": "lists", "command": [sys.executable, FIX]})
    call("POST", "/api/mcp/lists/approve", {"effects": ["reads"]})

    W = {"each": "list", "show": "name", "instructions": "Schreiben Sie einen sehr kurzen Gruß an die genannte Firma. Beginnen Sie mit dem Wort Guten.", "max_words": 20,
         "examples": [{"entry": {"name": "Orrin Sensors"}, "contains": ["Orrin"]}]}

    def set_flow(mid, names, w):
        return call("POST", f"/api/mandates/{mid}/flow/set", {"segments": [{"id": "t", "input": "tick", "every_minutes": 100000, "blocks": [
            {"id": "g", "type": "mcp_tool", "settings": {"server": "lists", "tool": "give", "arguments": {"text": json.dumps([{"name": n} for n in names])}, "as": "list"}},
            w]}]})

    m1 = call("POST", "/api/mandates", {"name": "Made-up greetings", "kind": "ongoing", "goal": "greet made-up firms", "needs": [], "area": "default"})["id"]
    set_flow(m1, ["Calder Foods"], {"id": "w", "type": "model_write", "settings": W})
    items = run_and_wait(m1, 1)
    check("a model step runs as it is", items[0]["status"] == "done" and notes(items) and "Calder" in notes(items)[0], (items[0]["status"], notes(items)))

    s = call("POST", "/api/skills/from-step", {"mandate": m1, "step": "w", "name": "Write a greeting", "description": "One short German greeting per firm"})
    w = next(b for b in flow_of(m1)["segments"][0]["blocks"] if b["id"] == "w")
    check("a model step becomes a skill; the step uses it and keeps only what it goes through",
          s.get("id") == "write-a-greeting" and s.get("built") and w["type"] == "skill" and w["settings"] == {"each": "list", "skill": "write-a-greeting"},
          (s, w))
    items = run_and_wait(m1, 2)
    st = step(items, "w")
    check("the run goes on as before, through the skill", items[0]["status"] == "done" and notes(items) and "Calder" in notes(items)[0] and st.get("input", {}).get("settings", {}).get("skill") == "write-a-greeting",
          (items[0]["status"], notes(items), st.get("note")))

    lib = call("GET", "/api/skills")
    ls = next((x for x in lib.get("skills", []) if x["id"] == "write-a-greeting"), {})
    d = call("GET", "/api/skills/write-a-greeting")
    md = call("GET", "/api/skills/write-a-greeting/SKILL.md", raw=True)
    check("it is in the library: where it is used, how it runs; its SKILL.md has the Zetlyn part in its metadata and downloads",
          ls.get("used_by") == [{"mandate": m1, "step": "w"}] and ls.get("runs") == "model_write" and d.get("tests", {}).get("examples") == 1
          and isinstance(md, str) and md.startswith("---\nname: write-a-greeting\n") and 'metadata: {"zetlyn":' in md and lib.get("built_in"),
          (ls, md[:300] if isinstance(md, str) else md))

    # A second mandate shares it, with its own list.
    m2 = call("POST", "/api/mandates", {"name": "Made-up greetings two", "kind": "ongoing", "goal": "greet other made-up firms", "needs": [], "area": "default"})["id"]
    set_flow(m2, ["Pell Mobility"], {"id": "w2", "type": "skill", "settings": {"each": "list", "skill": "write-a-greeting"}})
    items2 = run_and_wait(m2, 1)
    check("two mandates share the skill, each with its own list", items2[0]["status"] == "done" and notes(items2) and "Pell" in notes(items2)[0], (items2[0]["status"], notes(items2)))

    # A new version, brought as SKILL.md: every process with it follows; the one before stays.
    md2 = md.replace("Beginnen Sie mit dem Wort Guten.", "Beginnen Sie immer mit dem Wort HALLO in Großbuchstaben.").replace('"contains":["Orrin"]', '"contains":["HALLO","Orrin"]')
    v2 = call("POST", "/api/skills/import", {"text": md2})
    items = run_and_wait(m1, 3)
    items2 = run_and_wait(m2, 2)
    old = call("GET", "/api/skills/write-a-greeting/versions/1")
    check("a new version changes every process that uses it; the version before stays readable",
          v2.get("version") == 2 and notes(items) and "HALLO" in notes(items)[0] and notes(items2) and "HALLO" in notes(items2)[0] and "Guten" in old.get("text", ""),
          (v2.get("version"), notes(items), notes(items2), old.get("text", "")[:200]))

    # A skill from another agent: kept, not built, no step can use it yet.
    c = call("POST", "/api/skills/import", {"text": FROM_CLAUDE})
    bad = set_flow(m2, ["Pell Mobility"], {"id": "w2", "type": "skill", "settings": {"each": "list", "skill": "made-up-daily-digest"}})
    check("a skill from another agent is kept, not built; no step can use it yet",
          c.get("origin") == "imported" and c.get("built") is False and "then write a digest" in c.get("description", "") and bad.get("status") == 400 and "not built yet" in bad.get("error", ""),
          (c, bad))

    # A block app brings its skills with its approval.
    call("POST", "/api/blocks/install", {"path": pkg})
    app = next((x for x in call("GET", "/api/blocks").get("apps", []) if x["app"].get("kind") == "made_up_moods"), {})
    call("POST", "/api/blocks/made_up_moods/approve", {"code_sha256": app["app"]["proposed"]["code_sha256"], "effects": []})
    for _ in range(60):
        a = next((x for x in call("GET", "/api/blocks").get("apps", []) if x["app"].get("kind") == "made_up_moods"), {})
        if (a.get("running") or {}).get("state") == "running": break
        time.sleep(0.5)
    time.sleep(3)
    cu = call("GET", "/api/skills/cheer-up")
    m3 = call("POST", "/api/mandates", {"name": "Made-up moods", "kind": "ongoing", "goal": "a made-up mood", "needs": [], "area": "default"})["id"]
    call("POST", f"/api/mandates/{m3}/flow/set", {"segments": [{"id": "t", "input": "tick", "every_minutes": 100000, "blocks": [{"id": "m", "type": "skill", "settings": {"skill": "cheer-up"}}]}]})
    items3 = run_and_wait(m3, 1)
    check("a block app brings its skills with its approval; they run its block with their settings",
          cu.get("origin") == "block:made_up_moods" and cu.get("built") and step(items3, "m").get("output", {}).get("mood") == "cheerful", (cu, step(items3, "m")))
    over = call("POST", "/api/skills/import", {"text": BLOCK_SKILL.replace("cheerful", "grumpy")})
    check("a skill that comes with a block app cannot be overwritten", over.get("status") == 409, over)

    rm_used = call("POST", "/api/skills/write-a-greeting/remove", {})
    rm_free = call("POST", "/api/skills/made-up-daily-digest/remove", {})
    check("a used skill cannot be removed (it says where it is used); an unused one can", rm_used.get("status") == 409 and m1 in rm_used.get("error", "") and rm_free.get("ok"), (rm_used, rm_free))

    rp = call("POST", f"/api/mandates/{m1}/repair/prepare", {"complaint": "The greeting is too long.", "step": "w"})
    check("a repair of a step that uses a skill shows the skill's instructions", "HALLO in Großbuchstaben" in rp.get("outgoing", "") and rp.get("model_steps") == ["w"], rp.get("outgoing", "")[-800:] if isinstance(rp, dict) else rp)
    call("POST", f"/api/repairs/{rp.get('id')}/cancel", {})

    model = call("GET", "/api/model")
    model["space"] = {**(model.get("space") or {}), "model": "builtin/made-up"}
    ui = browser(DRIVER, [U, json.dumps(model), "write-a-greeting"], os.path.join(here, "b"), 9348)
    if ui is None:
        print("skip  the Skills page in a browser (needs Chrome and node)")
    else:
        check("the Skills page lists it (under About me in the navigation since 2027-01-02); a click shows its SKILL.md and its input and output",
              ui.get("listed") and ui.get("navOn") == "world" and "name: write-a-greeting" in (ui.get("md") or "") and "note" in (ui.get("io") or []) and not ui.get("errs"), ui)
        check("bringing a SKILL.md on the page keeps it and opens it", ui.get("opened") and "name: made-up-typed-skill" in (ui.get("typed") or "") and not ui.get("errs"), ui)
finally:
    stop_group(inst)
    shutil.rmtree(here, ignore_errors=True)

print(f"{sum(checks)}/{len(checks)} passed")
sys.exit(0 if all(checks) else 1)
