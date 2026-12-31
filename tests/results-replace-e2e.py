#!/usr/bin/env python3
"""A result that comes back with another text is replaced by the newer one (a daily report run again
the same day), made-up texts only: a throwaway Zetlyn gets a "report" from a made-up MCP tool and
keeps it under a title with the day in it, three times. No model needed. Builds nothing: run
`cargo build --release` and `./get-kernable.sh` first. Stops what it started, removes its folders.

    python3 tests/results-replace-e2e.py     ports 7460, 7461 (kernel UI), 9346 (Chrome)

Checks: the first run keeps it; a second run with another text replaces its text, makes it new again,
keeps your note and says it replaced it; a third run with the same text finds it again and changes
nothing; there is one result all along. On the Results page (headless Chrome, real clicks) the long
text shows cut with "Show all", and a click opens all of it with its lines and bold (2026-12-31:
the swing report showed only its first 300 characters)."""
import json, os, shutil, subprocess, sys, tempfile, time, urllib.request

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from zproc import BIN, browser, spawn, stop as stop_group

PORT = 7460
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
        return {"status": e.code, "error": e.read().decode()[:300]}


def run_and_wait(mid, n):
    call("POST", "/api/mandates/%s/run" % mid, {})
    for _ in range(240):
        items = call("GET", "/api/mandates/%s/items" % mid)
        if isinstance(items, list) and len(items) >= n and items[0]["status"] not in ("new", "running"):
            return items
        time.sleep(0.5)
    return call("GET", "/api/mandates/%s/items" % mid)


def flow(mid, text):
    call("POST", "/api/mandates/%s/flow/set" % mid, {"segments": [{"id": "t", "input": "tick", "every_minutes": 100000, "blocks": [
        {"id": "g", "type": "mcp_tool", "settings": {"server": "lists", "tool": "give", "arguments": {"text": text}, "as": "brief"}},
        {"id": "keep", "type": "keep", "settings": {"title": "Made-up report · {date}"}}]}]})


DRIVER = r"""
import { connect } from './browser.mjs';
const [, , url, modelJson] = process.argv;
const b = await connect(9346, { model: JSON.parse(modelJson) });
await b.go(url);
const listed = await b.until("!!document.querySelector('.res details.ressum summary')");
const cut = await b.ev("document.querySelector('.res details.ressum summary')?.innerText");
const before = await b.ev("document.querySelector('.res details.ressum').open");
await b.click('.res details.ressum summary');
await b.until("document.querySelector('.res details.ressum').open");
const all = await b.ev("document.querySelector('.res details.ressum > div')?.innerText");
const bold = await b.ev("[...document.querySelectorAll('.res details.ressum > div b')].map(x => x.innerText)");
console.log(JSON.stringify({ listed, cut, before, all, bold, errs: b.errs }));
b.close();
"""


def keep_note(item):
    return next((h.get("note", "") for h in item.get("history", []) if h.get("block") == "keep"), "")


if not os.path.isfile(BIN):
    sys.exit("build first: cargo build --release")
here = tempfile.mkdtemp(prefix="zetlyn-results-replace-e2e-")
inst = spawn([BIN], cwd=here, env={**os.environ, "ZETLYN_NO_NOTIFY": "1", "ZETLYN_PORT": str(PORT), "ZETLYN_KERNEL_UI": str(PORT + 1)}, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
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
    mid = call("POST", "/api/mandates", {"name": "Made-up report", "kind": "ongoing", "goal": "keep a made-up daily report", "needs": [], "area": "default"})["id"]
    A = "Markt: ruhig\n\n**Orrin Sensors** · KAUFEN\n  ⚠ Orrin Sensors: **erste Fassung**"
    B = "Markt: ruhig\n\n**Orrin Sensors** · KAUFEN\n  ⚠ Orrin Sensors: **zweite Fassung**"

    flow(mid, A)
    items = run_and_wait(mid, 1)
    res = call("GET", "/api/mandates/%s/results" % mid)
    check("the first run keeps it", keep_note(items[0]) == "Kept as a result" and len(res) == 1 and res[0]["summary"] == A and res[0]["state"] == "new", (keep_note(items[0]), res))
    rid = res[0]["id"]
    call("POST", "/api/results/%s/mark" % rid, {"state": "seen", "note": "my note"})

    flow(mid, B)
    items = run_and_wait(mid, 2)
    res = call("GET", "/api/mandates/%s/results" % mid)
    r = res[0] if res else {}
    check("another text replaces it, new again, with your note, and the run says so",
          len(res) == 1 and r.get("summary") == B and r.get("state") == "new" and r.get("note") == "my note" and r.get("item") == items[0]["id"] and "replaced" in keep_note(items[0]),
          (keep_note(items[0]), res))

    call("POST", "/api/results/%s/mark" % rid, {"state": "seen"})
    items = run_and_wait(mid, 3)
    res = call("GET", "/api/mandates/%s/results" % mid)
    r = res[0] if res else {}
    check("the same text again: found again, nothing changes", len(res) == 1 and r.get("summary") == B and r.get("state") == "seen" and keep_note(items[0]) == "Kept before: found again", (keep_note(items[0]), res))

    # A long report: cut in the list, all of it behind "Show all".
    LONG = B + "\n" + "\n".join(f"**Name {n}** · HALTEN: nichts zu tun, nur ein langer Bericht" for n in range(12))
    flow(mid, LONG)
    run_and_wait(mid, 4)
    model = call("GET", "/api/model")
    model["space"] = {**(model.get("space") or {}), "model": "builtin/made-up"}
    res = browser(DRIVER, [f"{U}/mandates/{mid}/results", json.dumps(model)], os.path.join(here, "b"), 9346)
    if res is None:
        print("skip  the Results page in a browser (needs Chrome and node)")
    else:
        check("on Results the long text shows cut, with Show all, closed", res.get("listed") and "Show all" in (res.get("cut") or "") and "Name 11" not in (res.get("cut") or "") and res.get("before") is False, res)
        check("a click shows all of it, with its lines and bold, without a script error",
              "Name 11" in (res.get("all") or "") and "\n" in (res.get("all") or "") and "**" not in (res.get("all") or "") and "zweite Fassung" in (res.get("bold") or []) and not res.get("errs"), res)
finally:
    stop_group(inst)
    shutil.rmtree(here, ignore_errors=True)

print(f"{sum(checks)}/{len(checks)} passed")
sys.exit(0 if all(checks) else 1)
