#!/usr/bin/env python3
"""Every page once, in headless Chrome (2026-12-30): a fresh Zetlyn with a made-up mandate, each view
and each settings section opened by its address; none may throw a script error, and each stays at
its address (an unknown one falls back to Today). Also: with ZETLYN_UI_DIR the page is assembled
from that folder on every request, so a change shows without building Zetlyn again. The safety net
for changes all over the page, such as splitting it into parts. Needs Chrome and node. Builds
nothing: run `cargo build --release` and `./get-kernable.sh` first. Stops what it started, removes
its folders.

    python3 tests/ui-smoke-e2e.py     ports 7454, 7455 (kernel UI), 9343 (Chrome)"""
import json, os, shutil, subprocess, sys, tempfile, time, urllib.request

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from zproc import BIN, ROOT, browser, spawn, stop as stop_group

Z = "http://127.0.0.1:7454"
checks = []


def check(name, ok, detail=""):
    checks.append(bool(ok))
    print(("ok   " if ok else "FAIL ") + name + ("" if ok else " " + json.dumps(detail, default=str, ensure_ascii=False)[:1500]), flush=True)


def call(m, p, b=None):
    r = urllib.request.Request(Z + p, data=None if b is None else json.dumps(b).encode(), method=m, headers={"X-Zetlyn": "1", "Content-Type": "application/json"})
    try:
        return json.loads(urllib.request.urlopen(r, timeout=60).read() or b"null")
    except urllib.error.HTTPError as e:
        return {"status": e.code, "error": e.read().decode()[:300]}


PAGES = ["/", "/mandates", "/world", "/activity", "/problems", "/attention", "/open", "/how", "/start/day", "/start/bills", "/ahead", "/care", "/coverage", "/relief", "/did", "/archive",
         "/settings/connections", "/settings/connections/calendar", "/settings/connections/agents", "/settings/connections/other", "/settings/connections/new/mail",
         "/settings/agent", "/settings/agents/new", "/settings/portraits", "/settings/tools", "/settings/tools/active", "/settings/tools/waiting", "/settings/tools/available",
         "/settings/tools/available/block-app", "/settings/tools/available/program", "/settings/tools/available/mcp", "/settings/tools/mail",
         "/settings/areas", "/settings/models", "/settings/model", "/settings/phone", "/settings/backups", "/settings/notifications", "/settings/about"]
MANDATE_TABS = ["overview", "conversations", "waiting", "record", "runs", "documents", "results", "knowledge", "description", "flow", "settings"]

DRIVER = r"""
import { connect } from './browser.mjs';
const [, , url, pagesJson, modelJson] = process.argv;
const b = await connect(9343, { model: JSON.parse(modelJson) });
const seen = [];
for (const p of JSON.parse(pagesJson)) {
  const before = b.errs.length;
  await b.go(url + p);
  // Settled: the page drew something into its main area and stopped changing for a moment.
  let last = '', same = 0;
  for (let i = 0; i < 30 && same < 3; i++) { await b.sleep(250); const t = await b.ev("document.querySelector('main, body').innerText.length + ':' + location.pathname"); same = t === last ? same + 1 : 0; last = t; }
  seen.push({ p, at: await b.ev('location.pathname'), text: await b.ev("document.body.innerText.replace(/\\s+/g, ' ').trim().length"), errs: b.errs.slice(before) });
}
// With a mandate the examples are one click away (2026-12-30: clicking one seemed to do nothing).
await b.go(url + '/mandates');
await b.until("!!document.getElementById('morexbtn')");
await b.click('#morexbtn');
await b.until("!!document.querySelector('#examples [data-example]')?.offsetParent");
await b.click('#examples [data-example]');
await b.until("!document.getElementById('dock').hidden && !!document.getElementById('dn')", 10);
const example = { dock: await b.ev("!document.getElementById('dock').hidden"), name: await b.ev("document.getElementById('dn')?.value"), thread: await b.ev("document.querySelector('#dthreads .dthr.on')?.innerText") };
// A step's text correction, as a run shows it (2026-12-30: its words were lost, the chat broke on it).
const norm = await b.ev("(() => { try { return normView({ outcome: 'corrected', text: 'made-up text', ms: 3, changes: [['teh', 'the']] }).replace(/<[^>]+>/g, ' ').replace(/\\s+/g, ' ').trim(); } catch (e) { return 'ERR ' + e.message; } })()");
// The warm look (2027-01-02): Today lists each matter; a click on it opens its page with the four
// questions; About me has what Zetlyn may do, did, and how it works; the first start asks one
// question, and what you type waits to be handed over.
await b.go(url + '/');
await b.until("!!document.querySelector('.ml-row')", 10);
const today = { h: await b.ev("document.querySelector('h1.today-h')?.innerText"), bar: await b.ev("!!document.getElementById('askin')?.offsetParent") };
await b.click('.ml-row');
await b.until("location.pathname.endsWith('/overview') && document.querySelectorAll('.ov-q h2').length >= 4", 10);
const matter = { at: await b.ev('location.pathname'), qs: await b.ev("[...document.querySelectorAll('.ov-q h2, .ov-q > summary')].map(h => h.innerText.trim())") };
// Talk has its own field; the panel beside it stays closed there (2027-01-02).
await b.click('#chatbtn');
await b.sleep(300);
await b.go(url + `/mandates/${matter.at.split('/')[2]}/conversations`);
await b.until("!!document.getElementById('talkin')", 10);
const talk = { dock: await b.ev("!document.getElementById('dock').hidden") };
await b.click('#talkin');
await b.send('Input.insertText', { text: 'made-up question' });
await b.key('Enter');
talk.sent = await b.until("[...document.querySelectorAll('.conv .msg.mine .body')].some(x => x.innerText === 'made-up question')", 10);
await b.go(url + '/world');
await b.until("document.querySelectorAll('.about-card h2').length === 3", 10);
const about = await b.ev("[...document.querySelectorAll('.about-card h2')].map(h => h.innerText)");
await b.go(url + '/setup');
await b.until("!!document.getElementById('frwish')", 10);
await b.click('#frwish');
await b.send('Input.insertText', { text: 'made-up: keep an eye on my bills' });
await b.key('Enter');
await b.until("location.pathname === '/setup/model'", 15);
const first = { at: await b.ev('location.pathname'), wish: await b.ev("localStorage.getItem('zfirstwish')") };
await b.ev("localStorage.removeItem('zfirstwish')");
console.log(JSON.stringify({ seen, example, norm, today, matter, talk, about, first, errs: b.errs, logs: b.logs }));
b.close();
"""

TYPING = r"""
import { connect } from './browser.mjs';
const [, , url, modelJson] = process.argv;
const b = await connect(9343, { model: JSON.parse(modelJson) });
await b.go(url + '/mandates');
await b.until("!!document.getElementById('mnchatin')");
await b.click('#mnchatin');
for (const ch of 'a b c') await b.send('Input.dispatchKeyEvent', { type: 'keyDown', key: ch, code: ch === ' ' ? 'Space' : 'Key' + ch.toUpperCase(), text: ch, windowsVirtualKeyCode: ch === ' ' ? 32 : ch.toUpperCase().charCodeAt(0) }), await b.send('Input.dispatchKeyEvent', { type: 'keyUp', key: ch, code: ch === ' ' ? 'Space' : 'Key' + ch.toUpperCase(), windowsVirtualKeyCode: ch === ' ' ? 32 : ch.toUpperCase().charCodeAt(0) });
const value = await b.ev("document.getElementById('mnchatin').value");
// A new mandate needs a sentence: the rest typed in one go.
await b.send('Input.insertText', { text: ' sort my made-up bills' });
await b.key('Enter');
// Since 2027-01-01 the words go to a new mandate in words (what goes to the builder is shown first).
const sent = await b.until("location.pathname.startsWith('/mandates/new/') && !!document.querySelector('[data-cmsend]')", 10);
console.log(JSON.stringify({ value, sent, errs: b.errs }));
b.close();
"""

if not os.path.isfile(BIN):
    sys.exit("build first: cargo build --release")
tmp = tempfile.mkdtemp(prefix="zetlyn-ui-smoke-e2e-")
z = None
try:
    # The page from a copy of ui/: assembled on every request.
    ui = os.path.join(tmp, "ui")
    shutil.copytree(os.path.join(ROOT, "ui"), ui)
    here = os.path.join(tmp, "z")
    os.makedirs(here)
    z = spawn([BIN], cwd=here, env={**os.environ, "ZETLYN_NO_NOTIFY": "1", "ZETLYN_PORT": "7454", "ZETLYN_KERNEL_UI": "7455", "ZETLYN_UI_DIR": ui}, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    for _ in range(120):
        time.sleep(0.5)
        try:
            urllib.request.urlopen(Z + "/api/overview", timeout=2); break
        except Exception:
            pass
    first = urllib.request.urlopen(Z + "/", timeout=10).read().decode()
    with open(os.path.join(ui, "js", "core.js"), "a") as f:
        f.write("// made-up change while Zetlyn runs\n")
    second = urllib.request.urlopen(Z + "/", timeout=10).read().decode()
    check("with ZETLYN_UI_DIR the page is assembled from that folder: a change shows at once, no build", "<!--include" not in first and "made-up change while Zetlyn runs" not in first and "made-up change while Zetlyn runs" in second)

    model = call("GET", "/api/model")
    model["space"] = {**(model.get("space") or {}), "model": "builtin/made-up"}
    # Mandates with none yet (2026-12-30: its text field took no spaces): real key presses.
    typed = browser(TYPING, [Z, json.dumps(model)], os.path.join(tmp, "b0"), 9343)
    if typed is not None:
        check("on Mandates with none yet, the text field takes spaces as you type, and Enter opens a new mandate in words with them", typed.get("value") == "a b c" and typed.get("sent") is True and not typed.get("errs"), typed)
    mid = call("POST", "/api/mandates", {"name": "Made-up reports", "kind": "ongoing", "goal": "A made-up report every week.", "needs": [], "area": "default"}).get("id")
    pages = PAGES + ([f"/mandates/{mid}/{t}" for t in MANDATE_TABS] if mid else [])
    check("a made-up mandate to open", mid, mid)
    res = browser(DRIVER, [Z, json.dumps(pages), json.dumps(model)], os.path.join(tmp, "b"), 9343, timeout=600)
    if res is None:
        print("skip  the pages in a browser (needs Chrome and node)")
    else:
        seen = res.get("seen", [])
        broken = [s for s in seen if s["errs"]]
        check(f"{len(seen)} pages opened, none throws a script error", seen and len(seen) == len(pages) and not broken, broken or res)
        moved = [s for s in seen if s["at"] != s["p"] and not (s["p"] == "/settings/tools" and s["at"] == "/settings/tools")]
        check("each stays at its address (none falls back to Today)", not moved, moved)
        empty = [s["p"] for s in seen if (s.get("text") or 0) < 40]
        check("each shows something", not empty, empty)
        check("a step's text correction shows how it ended (Corrected, the change)", (res.get("norm") or "").startswith("Corrected · 3 ms") and "teh → the" in (res.get("norm") or ""), res.get("norm"))
        ex = res.get("example") or {}
        check("an example (behind \"Start from an example\") opens its draft in the panel", ex.get("dock") is True and ex.get("name") and ex.get("thread"), ex)
        t = res.get("today") or {}
        check("Today says how things stand in one headline, with the hand-over bar", t.get("h") in ("All under control", "Something needs a look") and t.get("bar"), t)
        m = res.get("matter") or {}
        check("a click on a matter on Today opens its page with the four questions", (m.get("at") or "").endswith("/overview") and all(q in (m.get("qs") or []) for q in ("What I take care of", "What I did", "What matters now", "What I may do alone")), m)
        tk = res.get("talk") or {}
        check("Talk has its own field: the panel beside it stays closed, and what you type goes into the conversation on the page", tk.get("dock") is False and tk.get("sent"), tk)
        check("About me shows what Zetlyn may do, what it did and how it works", res.get("about") == ["What Zetlyn may do", "What Zetlyn did", "How Zetlyn works"], res.get("about"))
        f = res.get("first") or {}
        check("the first start asks one question; what you type waits to be handed over", f.get("at") == "/setup/model" and f.get("wish") == "made-up: keep an eye on my bills", f)
finally:
    if z:
        stop_group(z)
    shutil.rmtree(tmp, ignore_errors=True)
print(f"{sum(checks)}/{len(checks)} checks passed")
sys.exit(0 if checks and all(checks) else 1)
