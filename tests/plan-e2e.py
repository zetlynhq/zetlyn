#!/usr/bin/env python3
"""Processes and the plan card (PRODUCT.md §7.6, phase 1 of the core plan, 2027-01-01), end to end with
made-up data and no model: a mandate with two processes, each with its own schedule; the plan card's
data with each step's reads and writes, the seam check and the reliability line; "Run now" for one
process; the schedule starting both; and in headless Chrome the plan card on the mandate page and a
process added in the flow editor with real clicks and typing. Builds nothing: run
`cargo build --release` and `./get-kernable.sh` first. Stops what it started, removes its folders.

    python3 tests/plan-e2e.py     ports 7500, 7501 (kernel UI), 9351 (Chrome)

Checks: a named part that does not start from a schedule, mail or a folder is refused, so are two
processes with one name; the plan card lists both processes with their start in words and their
steps, a field that no step before gives is a gap (named, before any run), a field given by the step
before is read from it; each process is checked on its own; "Run now" for the second process runs
only its steps; the schedule starts each process once; the mandate's How it works shows the plan card with
both processes, the gap and the reliability line, its "Run now" runs that process; in the flow editor
"+ Add a process", a name and a step, saved, give a third process."""
import json, os, shutil, subprocess, sys, tempfile, time, urllib.request

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from zproc import BIN, browser, spawn, stop as stop_group

PORT = 7500
U = f"http://127.0.0.1:{PORT}"
FIX = os.path.join(os.path.dirname(os.path.abspath(__file__)), "fixtures", "list_mcp.py")
checks = []


def check(name, ok, detail=""):
    checks.append(bool(ok))
    print(("ok   " if ok else "FAIL ") + name + ("" if ok else " " + json.dumps(detail, default=str, ensure_ascii=False)[:1500]), flush=True)


def call(m, p, b=None, t=60):
    r = urllib.request.Request(U + p, data=None if b is None else json.dumps(b).encode(), method=m, headers={"X-Zetlyn": "1", "Content-Type": "application/json"})
    try:
        return json.loads(urllib.request.urlopen(r, timeout=t).read() or b"null")
    except urllib.error.HTTPError as e:
        return {"status": e.code, "error": e.read().decode()[:600]}


DRIVER = r"""
import { connect } from './browser.mjs';
const [, , url, modelJson, mid] = process.argv;
const b = await connect(9351, { model: JSON.parse(modelJson) });
// The plan card is under "How it works" since 2027-01-02; the overview says it in plain words.
await b.go(`${url}/mandates/${mid}/description`);
const card = await b.until("!!document.querySelector('.plancard .pc-steps')");
const procs = await b.ev("[...document.querySelectorAll('.plancard .pc-proc')].map(p => p.querySelector('.pc-when').innerText)");
const gap = await b.ev("document.querySelector('.plancard .pc-gaps')?.innerText || ''");
const reli = await b.ev("document.querySelector('.plancard .pc-reli')?.innerText || ''");
const font = await b.ev("getComputedStyle(document.body).fontFamily");
await b.click('.plancard .pc-proc:nth-of-type(2) [data-runnow]');
await b.sleep(1500);
await b.go(`${url}/mandates/${mid}/flow`);
await b.until("!!document.querySelector('[data-editflow]')");
await b.click('[data-editflow]');
await b.until("!!document.querySelector('[data-newprocess]')");
await b.click('[data-newprocess]');
await b.until("!!document.getElementById('pname')");
await b.ev("const i = document.getElementById('pname'); i.focus(); i.select(); 1");
await b.send('Input.insertText', { text: 'Made-up weekly' });
await b.key('Tab');
await b.sleep(300);
const plus = await b.ev("[...document.querySelectorAll('[data-insert]')].map(x => x.dataset.insert).pop()");
await b.click(`[data-insert="${plus}"]`);
await b.until("!!document.querySelector('[data-place$=\":keep\"]')");
await b.click('[data-place$=":keep"]');
await b.sleep(300);
await b.click('#saveflow');
const saved = await b.until("!document.getElementById('saveflow')", 10);
console.log(JSON.stringify({ card, procs, gap, reli, font, saved, errs: b.errs }));
b.close();
"""

if not os.path.isfile(BIN):
    sys.exit("build first: cargo build --release")
here = tempfile.mkdtemp(prefix="zetlyn-plan-e2e-")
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
    # A made-up stand-in, approved by the test in its own instance.
    call("POST", "/api/mcp", {"name": "lists", "command": [sys.executable, FIX]})
    call("POST", "/api/mcp/lists/approve", {"effects": ["reads"]})
    mid = call("POST", "/api/mandates", {"name": "Made-up reports", "kind": "ongoing", "goal": "two made-up reports", "needs": [], "area": "default"})["id"]
    give = lambda text, as_: {"id": "g_" + as_, "type": "mcp_tool", "settings": {"server": "lists", "tool": "give", "arguments": {"text": text}, "as": as_}}
    bad = call("POST", f"/api/mandates/{mid}/flow/set", {"segments": [
        {"id": "d", "input": "tick", "name": "Daily", "every_minutes": 100000, "blocks": [give("a", "list")]},
        {"id": "e", "input": "record", "name": "Evening", "blocks": [{"id": "k", "type": "keep", "settings": {}}]}]})
    same = call("POST", f"/api/mandates/{mid}/flow/set", {"segments": [
        {"id": "d", "input": "tick", "name": "Daily", "every_minutes": 100000, "blocks": [give("a", "list")]},
        {"id": "e", "input": "tick", "name": "daily", "every_minutes": 100000, "blocks": [{"id": "k", "type": "keep", "settings": {}}]}]})
    check("a named part without a start of its own is refused, so are two processes with one name",
          bad.get("status") == 400 and "start of its own" in bad.get("error", "") and same.get("status") == 400 and "two processes" in same.get("error", ""), (bad, same))
    ok = call("POST", f"/api/mandates/{mid}/flow/set", {"segments": [
        {"id": "d", "input": "tick", "name": "Daily", "every_minutes": 5, "blocks": [give("[]", "list"), {"id": "w", "type": "model_sort", "settings": {"each": "list", "labels": "a, b"}}, {"id": "k1", "type": "keep", "settings": {"title": "Daily {time}"}}]},
        {"id": "e", "input": "tick", "name": "Evening", "at": "21:30", "weekdays_only": True, "blocks": [give("[]", "other"), {"id": "x", "type": "model_sort", "settings": {"each": "list", "labels": "a, b"}}]}]})
    plan = call("GET", f"/api/mandates/{mid}/plan")
    ps = plan.get("processes", [])
    check("the plan lists both processes with their start in words and their steps",
          ok.get("ok") and [p["name"] for p in ps] == ["Daily", "Evening"] and ps[0]["start"] == "Every 5 minutes" and ps[1]["start"] == "Monday to Friday at 21:30"
          and [s["id"] for s in ps[0]["steps"]] == ["g_list", "w", "k1"], (ok, ps))
    w = ps[0]["steps"][1] if ps else {}
    check("a field the step before gives is read from it; the step writes into its list",
          w.get("reads") == [{"field": "list", "from": "g_list", "unchecked": False}] and w.get("writes") == ["list"] and w.get("runs_as") == "local model", w)
    check("each process is checked on its own: a field only the other process gives is a gap, named before any run",
          ps[0]["gaps"] == [] and len(ps[1]["gaps"]) == 1 and "list" in ps[1]["gaps"][0] and plan.get("reliability", {}).get("runs") == 0, [p["gaps"] for p in ps])

    # Run now for the second process only (its gap makes it fail at the model step, after its first step).
    r = call("POST", f"/api/mandates/{mid}/run?process=e", {})
    time.sleep(4)
    items = [i for i in call("GET", f"/api/mandates/{mid}/items") if i.get("parent") is None]
    ev = [i for i in items if i["segment"] == "e"]
    check("\"Run now\" for the second process runs only its steps", r.get("ok") and ev and [h["block"] for h in ev[0]["history"]][:1] == ["g_other"] and not any(h["block"] == "g_list" for h in ev[0]["history"]),
          (r, [(i["segment"], [h["block"] for h in i["history"]]) for i in items]))

    # The schedule: the daily one (every 5 minutes, not run yet) starts by itself within the minute.
    deadline = time.time() + 90
    seen = []
    while time.time() < deadline:
        seen = [i for i in call("GET", f"/api/mandates/{mid}/items") if i.get("parent") is None and i["id"].startswith("tick-") and "-now-" not in i["id"]]
        if any(i["segment"] == "d" for i in seen):
            break
        time.sleep(3)
    check("the schedule starts a process by its own start (the daily one; the evening one waits for 21:30 on a weekday)",
          any(i["segment"] == "d" for i in seen), [(i["id"], i["segment"]) for i in seen])

    model = call("GET", "/api/model")
    model["space"] = {**(model.get("space") or {}), "model": "builtin/made-up"}
    before = len([i for i in call("GET", f"/api/mandates/{mid}/items") if i["segment"] == "e" and i.get("parent") is None])
    ui = browser(DRIVER, [U, json.dumps(model), mid], os.path.join(here, "b"), 9351)
    if ui is None:
        print("skip  the mandate page in a browser (needs Chrome and node)")
    else:
        after = len([i for i in call("GET", f"/api/mandates/{mid}/items") if i["segment"] == "e" and i.get("parent") is None])
        check("the mandate's How it works shows the plan card: both processes, the gap, the reliability line, in the new typeface",
              ui.get("card") and ui.get("procs") == ["Every 5 minutes", "Monday to Friday at 21:30"] and "list" in (ui.get("gap") or "") and "in the last 30 days" in (ui.get("reli") or "") and "Hanken Grotesk" in (ui.get("font") or "") and not ui.get("errs"), ui)
        check("its \"Run now\" runs that process", after == before + 1, (before, after))
        ps = call("GET", f"/api/mandates/{mid}/plan").get("processes", [])
        check("in the flow editor \"+ Add a process\", a name and a step, saved, give a third process",
              ui.get("saved") and [p["name"] for p in ps] == ["Daily", "Evening", "Made-up weekly"] and ps[2]["steps"] and ps[2]["steps"][0]["id"].startswith("keep"), (ui, [p["name"] for p in ps]))
finally:
    stop_group(inst)
    shutil.rmtree(here, ignore_errors=True)

print(f"{sum(checks)}/{len(checks)} passed")
sys.exit(0 if all(checks) else 1)
