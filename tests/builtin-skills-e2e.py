#!/usr/bin/env python3
"""Old features as skills and the tidy navigation (PRODUCT.md §7.6, phase 4 of the core plan,
2027-01-01), end to end with no model and made-up mandates. Builds nothing: run
`cargo build --release` and `./get-kernable.sh` first. Stops what it started, removes its folders.

    python3 tests/builtin-skills-e2e.py     ports 7540, 7541 (kernel UI), 9354 (Chrome)

Checks: the skills built into Zetlyn are in the library with their input and output; they cannot be
overwritten or removed; a ready-made mandate (the inbox, the daily brief) is made of them, and its
plan card names them; the main navigation is Today, My matters, About me (2027-01-02); About me
leads to what got done and the other overviews, at their old addresses; the Skills page lists the
built-in skills (headless Chrome, real clicks)."""
import json, os, shutil, subprocess, sys, tempfile, time, urllib.request

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from zproc import BIN, browser, spawn, stop as stop_group

PORT = 7540
U = f"http://127.0.0.1:{PORT}"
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
const [, , url, modelJson] = process.argv;
const b = await connect(9354, { model: JSON.parse(modelJson) });
await b.go(url + '/');
await b.until("!!document.querySelector('.mainnav a')");
const nav = await b.ev("[...document.querySelectorAll('.mainnav a')].map(a => a.innerText.trim())");
await b.until("!!document.querySelector('.ml-row')", 10);
const line = await b.ev("document.querySelector('.ml-row')?.innerText");
await b.go(url + '/world');
const more = await b.until("!!document.querySelector('.about-card a[href=\"/activity\"]')?.offsetParent", 10);
await b.click('.about-card a[href="/activity"]');
await b.until("location.pathname === '/activity'", 10);
const at = await b.ev('location.pathname');
const navOn = await b.ev("document.querySelector('.mainnav a.on')?.dataset.nav");
await b.go(url + '/skills');
await b.until("!!document.querySelector('[data-go=\"/skills/sort-mail\"]')");
const builtin = await b.ev("[...document.querySelectorAll('#skillsbody h2')].map(h => h.innerText)");
console.log(JSON.stringify({ nav, line, more, at, navOn, builtin, errs: b.errs }));
b.close();
"""

if not os.path.isfile(BIN):
    sys.exit("build first: cargo build --release")
here = tempfile.mkdtemp(prefix="zetlyn-builtin-skills-e2e-")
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
    lib = {s["id"]: s for s in call("GET", "/api/skills").get("skills", [])}
    want = ["sort-mail", "summarize-mail", "draft-reply", "sort-documents", "read-invoice", "daily-brief", "find-open-matters", "read-contracts", "read-bank-statement"]
    check("the skills built into Zetlyn are in the library, with input and output, ready to run",
          all(w in lib and lib[w]["origin"] == "built-in" and lib[w]["built"] and lib[w]["output"] for w in want), {w: (lib.get(w) or {}).get("origin") for w in want})
    md = "---\nname: sort-mail\ndescription: mine\nmetadata: {\"zetlyn\": {\"runs\": \"model_sort\", \"settings\": {\"labels\": \"a, b\"}}}\n---\n\nx\n"
    over = call("POST", "/api/skills/import", {"text": md})
    rm = call("POST", "/api/skills/sort-mail/remove", {})
    check("a built-in skill cannot be overwritten or removed", over.get("status") in (400, 409) and rm.get("status") == 409, (over, rm))
    inbox = call("POST", "/api/mandates", {"name": "Made-up inbox", "kind": "ongoing", "goal": "sort made-up mail", "needs": ["mail"], "area": "default", "template": "inbox"})["id"]
    brief = call("POST", "/api/mandates", {"name": "Made-up brief", "kind": "ongoing", "goal": "a made-up brief", "needs": [], "area": "default", "template": "briefing"})["id"]
    pi = call("GET", f"/api/mandates/{inbox}/plan")["processes"][0]["steps"]
    pb = call("GET", f"/api/mandates/{brief}/plan")["processes"][0]["steps"]
    check("a ready-made mandate is made of built-in skills, and its plan card names them",
          [s.get("skill", {}) and s["skill"]["id"] for s in pi if s.get("skill")] == ["sort-mail", "summarize-mail", "draft-reply"] and pb[0]["name"] == "Write the daily brief" and pb[0]["kind"] == "skill",
          ([(s["id"], s["name"], s.get("skill")) for s in pi], [(s["id"], s["name"]) for s in pb]))
    model = call("GET", "/api/model")
    model["space"] = {**(model.get("space") or {}), "model": "builtin/made-up"}
    ui = browser(DRIVER, [U, json.dumps(model)], os.path.join(here, "b"), 9354)
    if ui is None:
        print("skip  the pages in a browser (needs Chrome and node)")
    else:
        check("the main navigation is Today, My matters, About me (2027-01-02); Today lists each matter with how it stands", ui.get("nav") == ["Today", "My matters", "About me"] and any(w in (ui.get("line") or "") for w in ("All fine", "Ready", "Waits for you", "Something")), ui)
        check("About me leads to what got done, at its old address, under About me", ui.get("more") and ui.get("at") == "/activity" and ui.get("navOn") == "world" and not ui.get("errs"), ui)
        check("the Skills page lists the skills built into Zetlyn", "Skills built into Zetlyn" in (ui.get("builtin") or []) and not ui.get("errs"), ui)
finally:
    stop_group(inst)
    shutil.rmtree(here, ignore_errors=True)

print(f"{sum(checks)}/{len(checks)} passed")
sys.exit(0 if all(checks) else 1)
