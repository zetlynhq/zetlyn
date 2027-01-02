#!/usr/bin/env python3
"""Quiet when all is well, loud when a run looks wrong (PRODUCT.md §7.6, phase 3 of the core plan,
2027-01-01), end to end with made-up data and no model: a scheduled process that reads a made-up list
and keeps a result. Builds nothing: run `cargo build --release` and `./get-kernable.sh` first. Stops
what it started, removes its folders.

    python3 tests/guard-e2e.py     ports 7530, 7531 (kernel UI), 9353 (Chrome)

Checks: before the step that keeps, a guard compares the run with the last one: a first run and a
run like the last go through and say so; a run where a field is empty in every entry (the last had
it) stops before anything is kept, says why, and keeps nothing; Today's line for the mandate says
what it noticed; "Try again" goes on past the guard (you looked) and keeps; a dry run passes the
guard too and keeps nothing; on Results, "That was wrong" opens the repair with the words begun
(headless Chrome, real clicks)."""
import json, os, shutil, subprocess, sys, tempfile, time, urllib.request

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from zproc import BIN, browser, spawn, stop as stop_group

PORT = 7530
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


def flow(mid, rows):
    return call("POST", f"/api/mandates/{mid}/flow/set", {"segments": [{"id": "t", "input": "tick", "every_minutes": 100000, "blocks": [
        {"id": "g", "type": "mcp_tool", "settings": {"server": "lists", "tool": "give", "arguments": {"text": json.dumps(rows)}, "as": "facts"}},
        {"id": "keep", "type": "keep", "settings": {"title": "Made-up facts {time}"}}]}]})


def run(mid, n, path="/run"):
    call("POST", f"/api/mandates/{mid}{path}", {})
    for _ in range(120):
        items = [i for i in call("GET", f"/api/mandates/{mid}/items") if i.get("parent") is None]
        if len(items) >= n and items[0]["status"] not in ("new", "running"):
            return items
        time.sleep(0.5)
    return items


def notes(item):
    return {h["block"]: h["note"] for h in item.get("history", [])}


DRIVER = r"""
import { connect } from './browser.mjs';
const [, , url, modelJson, mid] = process.argv;
const b = await connect(9353, { model: JSON.parse(modelJson) });
await b.go(`${url}/mandates/${mid}/results`);
await b.until("!!document.querySelector('[data-reswrong]')");
await b.click('[data-reswrong]');
const opened = await b.until("!!document.getElementById('repairtext')", 10);
const text = await b.ev("document.getElementById('repairtext')?.value || ''");
await b.go(url + '/');
await b.until("!!document.querySelector('.ml-row')", 10);
const line = await b.ev("document.querySelector('.ml-row')?.innerText || ''");
// A matter that keeps a result on a schedule: its page shows the latest one first (2027-01-02), and
// "Something wrong in it?" opens the repair right there.
await b.go(`${url}/mandates/${mid}/overview`);
await b.until("!!document.querySelector('.rm-latest .rm-body')", 15);
const rm = { tabs: await b.ev("[...document.querySelectorAll('.tabs [data-tab]')].map(x => x.innerText.trim())"), head: await b.ev("document.querySelector('.rm-latest h2')?.innerText"), facts: await b.ev("[...document.querySelectorAll('.rm-facts .k')].map(x => x.innerText)"), subnav: await b.ev("document.getElementById('subnav').innerText.trim()") };
await b.click('.rm-latest [data-repairask]');
rm.repair = await b.until("!!document.querySelector('.rm-latest #repairtext')", 10);
console.log(JSON.stringify({ opened, text, line, rm, errs: b.errs }));
b.close();
"""

if not os.path.isfile(BIN):
    sys.exit("build first: cargo build --release")
here = tempfile.mkdtemp(prefix="zetlyn-guard-e2e-")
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
    mid = call("POST", "/api/mandates", {"name": "Made-up facts", "kind": "ongoing", "goal": "keep made-up facts", "needs": [], "area": "default"})["id"]
    good = [{"t": "A", "pc": 0.5}, {"t": "B", "pc": 1.1}]
    flow(mid, good)
    items = run(mid, 1)
    check("a first run goes through the guard and says so", items[0]["status"] == "done" and "first run" in notes(items[0]).get("keep__guard", ""), notes(items[0]))
    time.sleep(1.1)
    items = run(mid, 2)
    check("a run like the last goes through", items[0]["status"] == "done" and "like the last run" in notes(items[0]).get("keep__guard", ""), notes(items[0]))
    kept = len(call("GET", f"/api/mandates/{mid}/results"))
    flow(mid, [{"t": "A", "pc": None}, {"t": "B", "pc": None}])
    time.sleep(1.1)
    items = run(mid, 3)
    bad = items[0]
    g = notes(bad).get("keep__guard", "")
    check("a run where a field is empty everywhere stops before it keeps, says why, keeps nothing",
          bad["status"] == "failed" and "Stopped before keep" in g and "pc is empty in all 2 entries" in g and "keep" not in notes(bad) and len(call("GET", f"/api/mandates/{mid}/results")) == kept,
          (bad["status"], notes(bad)))
    lines = {l["id"]: l for l in call("GET", "/api/mandate-lines")}
    check("Today's line for the mandate says what it noticed", lines.get(mid, {}).get("noticed") and any("pc is empty" in n for n in lines[mid]["noticed"]), lines.get(mid))
    r = call("POST", f"/api/items/{bad['id']}/retry", {})
    time.sleep(3)
    att = next((i for i in call("GET", f"/api/mandates/{mid}/items") if i["id"] == r.get("attempt", r.get("id", ""))), None) or [i for i in call("GET", f"/api/mandates/{mid}/items") if "~" in i["id"]][0]
    check("\"Try again\" goes on past the guard and keeps (you looked)", att["status"] == "done" and "keep" in notes(att) and "keep__guard" not in notes(att), (r, att["status"], notes(att)))
    flow(mid, good)
    kept = len(call("GET", f"/api/mandates/{mid}/results"))
    dr = call("POST", f"/api/mandates/{mid}/dry", {})
    time.sleep(3)
    dry = next((i for i in call("GET", f"/api/mandates/{mid}/items") if i["id"] == dr.get("run")), {})
    check("a dry run passes the guard, is held where it would keep, keeps nothing",
          dr.get("ok") and dry.get("status") == "held back" and "dry run" in (dry.get("data", {}).get("held") or {}).get("why", "") and len(call("GET", f"/api/mandates/{mid}/results")) == kept,
          (dr, dry.get("status"), notes(dry), dry.get("data", {}).get("held")))
    model = call("GET", "/api/model")
    model["space"] = {**(model.get("space") or {}), "model": "builtin/made-up"}
    ui = browser(DRIVER, [U, json.dumps(model), mid], os.path.join(here, "b"), 9353)
    if ui is None:
        print("skip  the pages in a browser (needs Chrome and node)")
    else:
        check("on Results \"That was wrong\" opens the repair with the words begun", ui.get("opened") and ui.get("text", "").startswith("This result is wrong") and not ui.get("errs"), ui)
        rm = ui.get("rm") or {}
        check("a matter that keeps a result on a schedule shows its latest report first, earlier ones and its rules, and \"Something wrong in it?\" opens the repair there",
              rm.get("tabs", [])[:2] == ["Latest report", "Earlier reports"] and rm.get("head") in ("Today’s report", "Latest report") and rm.get("facts") == ["Earlier reports", "Reliable", "My rules here"] and not rm.get("subnav") and rm.get("repair") and not ui.get("errs"), rm)
        check("Today shows one line for the matter with how it stands, in plain words (2027-01-02)", "Made-up facts" in ui.get("line", "") and any(w in ui.get("line", "") for w in ("All fine", "Something looks wrong", "Something went wrong", "Waits for you")), ui)
finally:
    stop_group(inst)
    shutil.rmtree(here, ignore_errors=True)

print(f"{sum(checks)}/{len(checks)} passed")
sys.exit(0 if all(checks) else 1)
