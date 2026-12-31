#!/usr/bin/env python3
"""Repair in Zetlyn (PRODUCT.md §7.5 piece 3, founder 2026-12-31), end to end with a made-up block,
made-up data and a stand-in for Claude Code (a script named `claude` first on the PATH, approved by
nothing: it only edits files in the repair's folder). The model step's test examples run on the
built-in model (Qwen3 8B, linked from Ollama's store where it has it). Needs Rust and the model.
Builds nothing of Zetlyn: run `cargo build --release` and `./get-kernable.sh` first. Stops what it
started, removes its folders.

    python3 tests/repair-e2e.py     ports 7470, 7471 (kernel UI), 9347 (Chrome)

Checks: on Results, "Something wrong?" shows exactly what would go to Claude Code (headless
Chrome, real clicks and typing), and nothing goes before "Send"; what goes has the complaint and
the run's status lines but none of the run's data and no setting outside a model step's
instructions; a repair that passes its tests is applied by itself: the block's next version runs
(its key takes over), the model step's instructions change and its other settings stay; the next
run uses both; Undo brings back the version and the instructions before; a repair whose tests fail
is not applied; a repair that wants to reach more is not applied and waits for approval; a step
that is built into Zetlyn cannot be repaired."""
import json, os, shutil, stat, subprocess, sys, tempfile, time, urllib.request

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from zproc import BIN, browser, spawn, stop as stop_group

PORT = 7470
U = f"http://127.0.0.1:{PORT}"
FIX = os.path.join(os.path.dirname(os.path.abspath(__file__)), "fixtures", "list_mcp.py")
checks = []


def check(name, ok, detail=""):
    checks.append(bool(ok))
    print(("ok   " if ok else "FAIL ") + name + ("" if ok else " " + json.dumps(detail, default=str, ensure_ascii=False)[:1500]), flush=True)


def call(m, p, b=None, t=120):
    r = urllib.request.Request(U + p, data=None if b is None else json.dumps(b).encode(), method=m, headers={"X-Zetlyn": "1", "Content-Type": "application/json"})
    try:
        return json.loads(urllib.request.urlopen(r, timeout=t).read() or b"null")
    except urllib.error.HTTPError as e:
        return {"status": e.code, "error": e.read().decode()[:600]}


CARGO = """[package]
name = "made-up-greeting"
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

async fn handle(_req: Request) -> Out {
    Out::passed(serde_json::json!({ "word": "helo" }), "made-up greeting: helo")
}

#[tokio::main]
async fn main() {
    zetlyn_block::run(handle).await;
}
"""
# The stand-in for Claude Code: what it does depends on the mode the test writes.
FAKE = r'''#!/usr/bin/env python3
import json, os, sys
mode_file = os.environ.get("FAKE_CLAUDE_MODE", "")
if sys.argv[1:2] == ["--version"]:
    print("9.9.9 (Claude Code stand-in)"); sys.exit(0)
if sys.argv[1:3] == ["auth", "status"]:
    print(json.dumps({"loggedIn": True, "authMethod": "stand-in"})); sys.exit(0)
mode = open(mode_file).read().strip()
job = open("REPAIR.md").read()
open(mode_file + ".job-" + mode, "w").write(job)
b = "blocks/made_up_greeting"
main = open(b + "/src/main.rs").read()
def say(t):
    print(json.dumps({"type": "assistant", "message": {"content": [{"type": "text", "text": t}]}}), flush=True)
if mode == "fix":
    open(b + "/src/main.rs", "w").write(main.replace('json!({ "word": "helo" })', 'json!({ "word": "hello", "spelled": true })').replace("made-up greeting: helo", "made-up greeting: hello"))
    cases = json.load(open(b + "/tests.json")); cases.append({"request": {"data": {}}, "expect": {"outcome": "passed", "data_has": ["spelled"]}})
    json.dump(cases, open(b + "/tests.json", "w"))
    s = json.load(open("steps/w.json"))
    s["instructions"] = "Schreiben Sie einen sehr kurzen Gruß an die genannte Firma. Beginnen Sie immer mit dem Wort HALLO in Großbuchstaben."
    s["examples"] = [{"entry": {"name": "Orrin Sensors"}, "contains": ["HALLO", "Orrin"]}]
    s["tickers"] = "WRITTEN-BY-THE-STAND-IN"
    json.dump(s, open("steps/w.json", "w"))
    say("Edit main.rs")
    result = "Cause: the greeting was misspelled. Fixed the word in the block and told the note step to start with HALLO."
elif mode == "break":
    open(b + "/src/main.rs", "w").write(main.replace('Out::passed(serde_json::json!({ "word": "helo" }), "made-up greeting: helo")', 'Out::failed("broken on purpose")'))
    result = "Changed the block."
elif mode == "reach":
    open(b + "/src/main.rs", "w").write(main.replace("helo", "hallo"))
    m = json.load(open(b + "/block.json")); m["reaches"]["network"] = ["example.com"]; json.dump(m, open(b + "/block.json", "w"))
    result = "Fetches the greeting from example.com now."
print(json.dumps({"type": "result", "result": result, "num_turns": 2}), flush=True)
'''
DRIVER = r"""
import { connect } from './browser.mjs';
const [, , url, modelJson] = process.argv;
const b = await connect(9347, { model: JSON.parse(modelJson) });
await b.go(url);
await b.until("[...document.querySelectorAll('[data-repairask]')].some(x => x.offsetParent)");
const asked = await b.click('.res [data-repairask]');
await b.until("!!document.getElementById('repairtext')");
await b.ev("document.getElementById('repairtext').focus(); 1");
await b.send('Input.insertText', { text: 'The greeting is misspelled: helo instead of hello.' });
await b.click('[data-repairprep]');
const shown = await b.until("!!document.querySelector('#repairbox pre')", 30);
const pre = await b.ev("document.querySelector('#repairbox pre')?.innerText");
const sendBtn = await b.ev("!!document.querySelector('[data-repairsend]')");
await b.click('[data-repaircancel]');
const gone = await b.until("!document.querySelector('#repairbox pre')", 10);
console.log(JSON.stringify({ asked, shown, pre, sendBtn, gone, errs: b.errs }));
b.close();
"""


NOTICED = r"""
import { connect } from './browser.mjs';
const [, , url, modelJson] = process.argv;
const b = await connect(9347, { model: JSON.parse(modelJson) });
await b.go(url);
const banner = await b.until("!!document.querySelector('#repairbox [data-noticed]')");
await b.click('#repairbox [data-noticed]');
await b.until("!!document.getElementById('repairtext')");
const text = await b.ev("document.getElementById('repairtext').value");
console.log(JSON.stringify({ banner, text, errs: b.errs }));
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


def repair_wait(rid):
    for _ in range(600):
        r = next((x for x in call("GET", f"/api/mandates/{mid}/repairs").get("repairs", []) if x["id"] == rid), {})
        if r.get("state") not in ("working", "testing"):
            return r
        time.sleep(1)
    return r


def app():
    return next((x for x in call("GET", "/api/blocks").get("apps", []) if x["app"].get("kind") == "made_up_greeting"), {})


def step_settings(sid):
    f = call("GET", "/api/overview")["mandates"][mid]["flow"]
    return next(b for b in f["segments"][0]["blocks"] if b["id"] == sid)["settings"]


def word(items):
    return next((h.get("output", {}).get("word") for h in items[0].get("history", []) if h.get("block") == "lbl"), None)


if not os.path.isfile(BIN):
    sys.exit("build first: cargo build --release")
here = tempfile.mkdtemp(prefix="zetlyn-repair-e2e-")
fakebin = os.path.join(here, "fakebin")
os.makedirs(fakebin)
open(os.path.join(fakebin, "claude"), "w").write(FAKE)
os.chmod(os.path.join(fakebin, "claude"), 0o755)
mode = os.path.join(here, "mode")
open(mode, "w").write("fix")
src = os.path.join(here, "src")
os.makedirs(os.path.join(src, "src"))
open(os.path.join(src, "Cargo.toml"), "w").write(CARGO)
open(os.path.join(src, "src", "main.rs"), "w").write(MAIN)
json.dump({"kind": "made_up_greeting", "name": "Made-up greeting", "does": "Gives a made-up greeting word", "version": "1", "input": "record", "output": "record", "timeout": "1m",
           "reaches": {"network": [], "files": False, "paths": []}, "settings": {}}, open(os.path.join(src, "block.json"), "w"))
json.dump([{"request": {"data": {}}, "expect": {"outcome": "passed", "data_has": ["word"]}}], open(os.path.join(src, "tests.json"), "w"))
pkg = os.path.join(here, "pkg")
r = subprocess.run([BIN, "block", "pack", src, pkg], capture_output=True, text=True, timeout=1500)
if r.returncode != 0:
    sys.exit("pack failed: " + r.stdout[-500:] + r.stderr[-500:])
env = {**os.environ, "ZETLYN_NO_NOTIFY": "1", "ZETLYN_PORT": str(PORT), "ZETLYN_KERNEL_UI": str(PORT + 1), "PATH": fakebin + os.pathsep + os.environ.get("PATH", ""), "FAKE_CLAUDE_MODE": mode}
zdir = os.path.join(here, "z")
os.makedirs(zdir)
inst = spawn([BIN], cwd=zdir, env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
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
    p = call("POST", "/api/blocks/install", {"path": pkg})
    sha1 = next((x["app"]["proposed"]["code_sha256"] for x in [app()] if x.get("app", {}).get("proposed")), None)
    call("POST", "/api/blocks/made_up_greeting/approve", {"code_sha256": sha1, "effects": []})
    for _ in range(60):
        if (app().get("running") or {}).get("state") == "running": break
        time.sleep(0.5)
    time.sleep(3)
    mid = call("POST", "/api/mandates", {"name": "Made-up greetings", "kind": "ongoing", "goal": "greet made-up firms", "needs": [], "area": "default"})["id"]
    LIST = [{"name": "Orrin Sensors", "account": "SECRET-ACCOUNT-4711"}]
    W = {"each": "list", "show": "name", "instructions": "Schreiben Sie einen sehr kurzen Gruß an die genannte Firma.", "max_words": 20, "tickers": "SECRET-TICKER-0815"}
    call("POST", f"/api/mandates/{mid}/flow/set", {"segments": [{"id": "t", "input": "tick", "every_minutes": 100000, "blocks": [
        {"id": "g", "type": "mcp_tool", "settings": {"server": "lists", "tool": "give", "arguments": {"text": json.dumps(LIST)}, "as": "list"}},
        {"id": "lbl", "type": "made_up_greeting", "settings": {}},
        {"id": "w", "type": "model_write", "settings": W},
        {"id": "keep", "type": "keep", "settings": {"title": "Made-up greetings · {date} {time}"}}]}]})
    items = run_and_wait(mid, 1)
    item1 = items[0]["id"]
    check("the made-up block runs as version 1 (the misspelled word)", items[0]["status"] == "done" and word(items) == "helo", (items[0]["status"], word(items), [h.get("note") for h in items[0]["history"]]))

    # On Results, in a browser: what would go, nothing sent.
    model = call("GET", "/api/model")
    model["space"] = {**(model.get("space") or {}), "model": "builtin/made-up"}
    ui = browser(DRIVER, [f"{U}/mandates/{mid}/results", json.dumps(model)], os.path.join(here, "b"), 9347)
    if ui is None:
        print("skip  the Results page in a browser (needs Chrome and node)")
    else:
        pre = ui.get("pre") or ""
        check("on Results \"Something wrong?\" shows what would go to Claude Code, with Send and Cancel, without a script error",
              ui.get("asked") and ui.get("shown") and "helo instead of hello" in pre and ui.get("sendBtn") and ui.get("gone") and not ui.get("errs"), ui)
        check("nothing went before Send (the stand-in did not run)", not os.path.exists(mode + ".job-fix"), os.listdir(here))

    # Built-in steps are not repaired.
    r = call("POST", f"/api/mandates/{mid}/repair/prepare", {"complaint": "The list is wrong.", "step": "g", "item": item1})
    check("a step built into Zetlyn cannot be repaired, said plainly", r.get("status") == 409 and "built into Zetlyn" in r.get("error", ""), r)

    # The repair: prepared (shown), sent, applied by itself.
    d = call("POST", f"/api/mandates/{mid}/repair/prepare", {"complaint": "The greeting is misspelled: helo instead of hello.", "item": item1})
    out = d.get("outgoing", "")
    check("what goes: the complaint, the run's status lines, the model step's instructions; the block's code named",
          "helo instead of hello" in out and "lbl · passed · made-up greeting: helo" in out and "sehr kurzen Gruß" in out and "blocks/made_up_greeting/src/main.rs" in d.get("files", []), d)
    check("what does not go: the run's data, a setting outside a model step's instructions",
          "SECRET-ACCOUNT-4711" not in out and "SECRET-TICKER-0815" not in out and set(json.loads(out.split("```json")[1].split("```")[0])) <= {"instructions", "hints", "labels", "examples", "never", "max_words", "fallback", "show"}, out[-1500:])
    s = call("POST", f"/api/repairs/{d['id']}/send", {})
    r = repair_wait(d["id"])
    job = open(mode + ".job-fix").read() if os.path.exists(mode + ".job-fix") else ""
    check("Claude Code got exactly what was shown", job == out, (len(job), len(out)))
    a = app()
    ap = (a.get("app") or {}).get("approved") or {}
    check("a repair that passes its tests is applied by itself: the block's version 2 runs, the step changed, said so",
          r.get("state") == "applied" and ap.get("manifest", {}).get("version") == "2" and ap.get("code_sha256") != sha1 and (a.get("running") or {}).get("state") == "running"
          and {c["kind"] for c in r.get("changes", [])} == {"block", "step"} and "misspelled" in (r.get("summary") or ""), (r, ap.get("manifest", {}).get("version"), a.get("running")))
    w = step_settings("w")
    check("the step's instructions and examples changed; its list, its other settings stay; what the stand-in wrote outside them did not get in",
          "HALLO" in w.get("instructions", "") and w.get("examples") and w.get("each") == "list" and w.get("tickers") == "SECRET-TICKER-0815" and w.get("max_words") == 20, w)
    time.sleep(3)
    items = run_and_wait(mid, 2)
    note = (items[0].get("data", {}).get("list") or [{}])[0].get("note", "")
    check("the next run uses both: the repaired block's word, the step's new instruction", word(items) == "hello" and "HALLO" in note, (word(items), note, [h.get("note") for h in items[0]["history"]]))

    u = call("POST", f"/api/repairs/{d['id']}/undo", {})
    time.sleep(3)
    a = app()
    ap = (a.get("app") or {}).get("approved") or {}
    w = step_settings("w")
    items = run_and_wait(mid, 3)
    check("Undo brings back version 1 and the step's instructions before; the next run is as before",
          u.get("ok") and ap.get("code_sha256") == sha1 and "HALLO" not in w.get("instructions", "") and not w.get("examples") and w.get("tickers") == "SECRET-TICKER-0815" and word(items) == "helo",
          (u, ap.get("manifest", {}).get("version"), w, word(items)))

    # Tests fail: not applied.
    open(mode, "w").write("break")
    d = call("POST", f"/api/mandates/{mid}/repair/prepare", {"complaint": "Make it better.", "step": "lbl"})
    call("POST", f"/api/repairs/{d['id']}/send", {})
    r = repair_wait(d["id"])
    ap = (app().get("app") or {}).get("approved") or {}
    check("a repair whose tests fail is not applied, said so", r.get("state") == "failed" and "does not pass its tests" in (r.get("error") or "") and ap.get("code_sha256") == sha1, (r.get("state"), r.get("error"), ap.get("manifest", {}).get("version")))

    # It wants to reach more: not applied, waits for your approval.
    open(mode, "w").write("reach")
    d = call("POST", f"/api/mandates/{mid}/repair/prepare", {"complaint": "Use a better greeting.", "step": "lbl"})
    call("POST", f"/api/repairs/{d['id']}/send", {})
    r = repair_wait(d["id"])
    a = (app().get("app") or {})
    check("a repair that wants to reach more is not applied by itself; it waits for approval",
          r.get("state") == "failed" and "wants to reach more" in (r.get("error") or "") and a.get("approved", {}).get("code_sha256") == sha1 and (a.get("proposed") or {}).get("manifest", {}).get("reaches", {}).get("network") == ["example.com"],
          (r.get("state"), r.get("error"), a.get("proposed")))

    # Zetlyn notices a failed step by itself and offers the repair, your words prefilled.
    W2 = {**W, "each": "nothing_here"}
    call("POST", f"/api/mandates/{mid}/flow/set", {"segments": [{"id": "t", "input": "tick", "every_minutes": 100000, "blocks": [
        {"id": "g", "type": "mcp_tool", "settings": {"server": "lists", "tool": "give", "arguments": {"text": json.dumps(LIST)}, "as": "list"}},
        {"id": "lbl", "type": "made_up_greeting", "settings": {}},
        {"id": "w", "type": "model_write", "settings": W2}]}]})
    items = run_and_wait(mid, 4)
    n = call("GET", f"/api/mandates/{mid}/repairs")
    check("Zetlyn notices the failed step in the latest run", n.get("item") == items[0]["id"] and any(x.startswith("Step w failed") for x in n.get("noticed", [])), n.get("noticed"))
    if ui is not None:
        nb = browser(NOTICED, [f"{U}/mandates/{mid}/runs", json.dumps(model)], os.path.join(here, "b2"), 9347)
        check("on Runs it says what it noticed, and \"Have this repaired\" opens the form with it filled in", nb.get("banner") and "Step w failed" in (nb.get("text") or "") and not nb.get("errs"), nb)
finally:
    stop_group(inst)
    shutil.rmtree(here, ignore_errors=True)

print(f"{sum(checks)}/{len(checks)} passed")
sys.exit(0 if all(checks) else 1)
