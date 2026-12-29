#!/usr/bin/env python3
"""The box on Today understands first (founder, 2026-12-29: "Erstelle mir einen neuen Bereich: suspero UG"
became a mandate draft on another page). A throwaway Zetlyn, made-up names only.

Without the model (CI): clear words are read by code: making an area (its name and kind), connecting a
mailbox or calendar; a hand-off stays a hand-off.

With ZETLYN_TEST_MODEL=1 (not in CI: the built-in Qwen3 8B, linked from Ollama's store) also in
headless Chrome: the sentence about an area shows the areas you have and where they are, then offers
to make it, on the page you are on; made, it is there. A hand-off shows its draft in the panel, still
on Today. A question is not drafted.

    python3 tests/understand-e2e.py            port 7392
    ZETLYN_TEST_MODEL=1 python3 tests/understand-e2e.py     also 9338 (Chrome); needs node
"""
import base64, json, os, shutil, subprocess, sys, tempfile, time, urllib.request

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from zproc import BIN, spawn, stop as stop_group

CHROME = "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"
U = "http://127.0.0.1:7392"
WITH_MODEL = os.environ.get("ZETLYN_TEST_MODEL") == "1"
checks = []

DRIVER = r"""
const [, , url] = process.argv;
const out = {};
let list = [];
for (let i = 0; i < 40 && !list.some(t => t.type === 'page'); i++) { try { list = await (await fetch('http://127.0.0.1:9338/json/list')).json(); } catch { await new Promise(r => setTimeout(r, 500)); } }
const ws = new WebSocket(list.find(t => t.type === 'page').webSocketDebuggerUrl);
let id = 0; const wait = {}; const errs = [];
ws.onmessage = m => { const d = JSON.parse(m.data); if (wait[d.id]) { wait[d.id](d.result || d.error); delete wait[d.id]; } if (d.method === 'Runtime.exceptionThrown') errs.push(d.params.exceptionDetails.exception?.description || d.params.exceptionDetails.text); };
await new Promise(r => ws.onopen = r);
const send = (method, params = {}) => new Promise(r => { const i = ++id; wait[i] = r; ws.send(JSON.stringify({ id: i, method, params })); });
const ev = async e => (await send('Runtime.evaluate', { expression: e, awaitPromise: true, returnByValue: true })).result?.value;
const sleep = ms => new Promise(r => setTimeout(r, ms));
const until = async (e, secs = 30) => { for (let i = 0; i < secs * 2; i++) { if (await ev(e)) return true; await sleep(500); } return false; };
const tell = async t => { await ev(`(() => { if (document.getElementById('dock').hidden) document.getElementById('chatbtn').click(); const x = document.getElementById('tell'); x.value = ${JSON.stringify(t)}; document.getElementById('f').requestSubmit(); return 1; })()`); };
const draft = () => ev("document.getElementById('draft').innerText");
// A new thread: "+ New" first, so the sentence is not a reply in the thread you are in.
const tellNew = async t => { await ev("(() => { if (document.getElementById('dock').hidden) document.getElementById('chatbtn').click(); document.getElementById('dthnew')?.click(); return 1; })()"); await tell(t); };
await send('Runtime.enable'); await send('Page.enable');
await send('Emulation.setDeviceMetricsOverride', { width: 1280, height: 860, deviceScaleFactor: 1, mobile: false });
await send('Page.navigate', { url });
out.home = await until("!!document.getElementById('chatbtn') && location.pathname === '/' && !document.getElementById('empty').hidden", 30);
await sleep(800);
// No floating Tell button any more: the panel opens with the button beside Settings.
out.one_tell = await ev("getComputedStyle(document.getElementById('dockbtn')).display === 'none' && !!document.getElementById('chatbtn')");
// As the founder typed it: in the box at the bottom of Today.
await ev("document.getElementById('frchatin').value = 'Erstelle mir einen neuen Bereich: Made-up Test UG'; document.getElementById('frchat').requestSubmit(); 1");
out.area_shown = await until("document.getElementById('draft').innerText.includes('A new area')", 60);
out.area_text = await draft();
out.area_path = await ev("location.pathname");
out.area_name = await ev("document.getElementById('maname')?.value");
out.area_kind = await ev("document.getElementById('makind')?.value");
out.shot = (await send('Page.captureScreenshot', { format: 'png' })).data;
await ev("document.getElementById('mago').click(); 1");
out.area_made = await until("document.getElementById('draft').innerText.includes('Area added')", 30);
await tellNew('Sag mir rechtzeitig, bevor eine Kündigungsfrist meiner Verträge abläuft');
// A conversation first: Zetlyn answers and offers to draft it; the draft comes on your click.
out.offered = await until("!!document.getElementById('tdraft') || !!document.getElementById('handover')", 240);
out.first_reply = await ev("[...document.querySelectorAll('#dsaid .msg:not(.mine) .body')].map(b => b.innerText).join(' | ')");
await ev("document.getElementById('tdraft')?.click(); 1");
out.draft_shown = await until("!!document.getElementById('handover')", 240);
out.draft_path = await ev("location.pathname");
out.draft_name = await ev("document.getElementById('dn')?.value");
await ev("document.getElementById('discard').click(); 1");
await tellNew('Wie spät ist es gerade?');
out.other_shown = await until("[...document.querySelectorAll('#dsaid .msg:not(.mine) .body')].some(b => !b.classList.contains('k'))", 240);
out.other_text = await ev("[...document.querySelectorAll('#dsaid .msg:not(.mine) .body')].map(b => b.innerText).join(' | ')");
out.other_card = await ev("!!document.getElementById('handover') || !!document.getElementById('tdraft')");
await tellNew('Welche Bereiche habe ich?');
await until("[...document.querySelectorAll('#dsaid .msg:not(.mine) .body')].some(b => !b.classList.contains('k'))", 240);
out.areas_answer = await ev("[...document.querySelectorAll('#dsaid .msg:not(.mine) .body')].map(b => b.innerText).join(' | ')");
// The panel (founder, 2026-12-29): opened and closed with the button beside Settings, over the whole
// page with its top bar, its width set by dragging its edge, several threads at once.
await ev("document.getElementById('dockclose').click(); 1");
out.closed = await ev("document.getElementById('dock').hidden && document.getElementById('chatbtn').getAttribute('aria-pressed') === 'false'");
await ev("document.getElementById('chatbtn').click(); 1");
out.opened = await ev("!document.getElementById('dock').hidden && document.getElementById('chatbtn').getAttribute('aria-pressed') === 'true'");
out.over_top = await ev("(() => { const d = document.getElementById('dock').getBoundingClientRect(); return d.top === 0 && +getComputedStyle(document.getElementById('dock')).zIndex > +getComputedStyle(document.querySelector('header')).zIndex; })()");
const w0 = await ev("document.getElementById('dock').getBoundingClientRect().width");
const g = await ev("(() => { const r = document.getElementById('dgrip').getBoundingClientRect(); return [r.left + r.width / 2, r.top + r.height / 2]; })()");
await send('Input.dispatchMouseEvent', { type: 'mousePressed', x: g[0], y: g[1], button: 'left', clickCount: 1 });
await send('Input.dispatchMouseEvent', { type: 'mouseMoved', x: g[0] - 120, y: g[1], button: 'left' });
await send('Input.dispatchMouseEvent', { type: 'mouseMoved', x: g[0] - 200, y: g[1], button: 'left' });
await send('Input.dispatchMouseEvent', { type: 'mouseReleased', x: g[0] - 200, y: g[1], button: 'left', clickCount: 1 });
const w1 = await ev("document.getElementById('dock').getBoundingClientRect().width");
out.resized = [Math.round(w0), Math.round(w1), await ev("localStorage.getItem('zetlyn.dockw')")];
// Two threads at once: an area and a hand-off; the draft keeps what you changed when you switch.
await tellNew('Neuer Bereich: Made-up Familie');
await until("document.getElementById('draft').innerText.includes('A new area')", 60);
await tellNew('Erinnere mich jeden Montag an meine offenen Rechnungen');
await until("!!document.getElementById('tdraft') || !!document.getElementById('handover')", 240);
await ev("document.getElementById('tdraft')?.click(); 1");
out.second_draft = await until("!!document.getElementById('handover')", 240);
await ev("document.getElementById('dn').value = 'Made-up Montagsrechnungen'; 1");
out.threads = await ev("[...document.querySelectorAll('#dthreads .dthr[data-thr]')].map(r => r.title)");
await ev("[...document.querySelectorAll('#dthreads .dthr')].find(r => (r.title || '').includes('Made-up Familie')).click(); 1");
await until("!!document.getElementById('maname')", 20);
out.back_to_area = await ev("document.getElementById('maname')?.value");
await ev("[...document.querySelectorAll('#dthreads .dthr')].find(r => (r.title || '').includes('Rechnungen')).click(); 1");
out.draft_kept = await ev("document.getElementById('dn')?.value");
out.dot = await ev("!document.getElementById('chatdot').hidden");
out.chip_width = await ev("Math.max(...[...document.querySelectorAll('#dthreads .dthr')].map(r => r.getBoundingClientRect().width))");
// Replies stay in their thread: the draft is written again, the area takes its new name.
const before = await ev("document.querySelectorAll('#dthreads .dthr[data-thr]').length");
await tell('Nicht montags, sondern dienstags');
out.redrafted = await until("(document.getElementById('dg')?.value || '').toLowerCase().includes('dienstag') || (document.getElementById('dn')?.value || '').toLowerCase().includes('dienstag')", 240);
out.reply_msgs = await ev("document.querySelectorAll('#dsaid .msg.mine').length");
out.same_count = (await ev("document.querySelectorAll('#dthreads .dthr[data-thr]').length")) === before;
await ev("[...document.querySelectorAll('#dthreads .dthr')].find(r => (r.title || '').includes('Made-up Familie')).click(); 1");
await until("!!document.getElementById('maname')", 20);
await tell('Nenn ihn Made-up Großfamilie');
out.renamed = await until("document.getElementById('maname')?.value === 'Made-up Großfamilie'", 60);
out.renamed_kind = await ev("document.getElementById('makind')?.value");
out.shot2 = (await send('Page.captureScreenshot', { format: 'png' })).data;
// + New starts empty; closing the thread you are in leaves nothing of it in view.
await ev("document.getElementById('dthnew').click(); 1");
out.new_empty = await ev("document.getElementById('dsaid').innerText.trim() === '' && document.getElementById('draft').innerText.trim() === ''");
await ev("[...document.querySelectorAll('#dthreads .dthr')].find(r => (r.title || '').includes('Rechnungen')).click(); 1");
await ev("document.querySelector('#dthreads .dthr.on .dthx').click(); 1");
out.closed_empty = await ev("document.getElementById('dsaid').innerText.trim() === '' && document.getElementById('draft').innerText.trim() === '' && ![...document.querySelectorAll('#dthreads .dthr')].some(r => (r.title || '').includes('Rechnungen'))");
await ev("history.pushState(null, '', '/activity'); dispatchEvent(new PopStateEvent('popstate')); 1");
await sleep(1500);
out.stays_open = await ev("!document.getElementById('dock').hidden && location.pathname === '/activity'");
// A click on the page beside the panel closes it.
await send('Input.dispatchMouseEvent', { type: 'mousePressed', x: 120, y: 400, button: 'left', clickCount: 1 });
await send('Input.dispatchMouseEvent', { type: 'mouseReleased', x: 120, y: 400, button: 'left', clickCount: 1 });
await sleep(300);
out.click_beside = await ev("document.getElementById('dock').hidden");
out.errs = errs;
console.log(JSON.stringify(out));
ws.close();
"""


def check(name, ok, detail=""):
    checks.append(bool(ok))
    print(("ok   " if ok else "FAIL ") + name + ("" if ok else " " + json.dumps(detail, default=str, ensure_ascii=False)[:700]), flush=True)


def call(m, p, b=None):
    r = urllib.request.Request(U + p, data=None if b is None else json.dumps(b).encode(), method=m, headers={"X-Zetlyn": "1", "Content-Type": "application/json"})
    try:
        return json.loads(urllib.request.urlopen(r, timeout=300).read() or b"null")
    except urllib.error.HTTPError as e:
        return {"status": e.code, "error": e.read().decode()[:300]}


if not os.path.isfile(BIN):
    sys.exit("build first: cargo build --release")
base = tempfile.mkdtemp(prefix="zetlyn-understand-e2e-")
here = os.path.join(base, "z")
os.makedirs(here)
inst = spawn([BIN], cwd=here, env={**os.environ, "ZETLYN_NO_NOTIFY": "1", "ZETLYN_PORT": "7392", "ZETLYN_KERNEL_UI": "7393"}, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
chrome = None
try:
    for _ in range(120):
        time.sleep(0.5)
        try:
            urllib.request.urlopen(U + "/api/overview", timeout=2); break
        except Exception:
            pass
    a = call("POST", "/api/understand", {"text": "Erstelle mir einen neuen Bereich: Made-up Test UG"})
    check("making an area: read from the words, with its name and kind", a == {"intent": "area", "name": "Made-up Test UG", "kind": "company"}, a)
    a = call("POST", "/api/understand", {"text": "Lege einen Bereich für die Familie an"})
    check("… also said another way", a.get("intent") == "area" and a.get("name") == "Familie" and a.get("kind") == "family", a)
    c = call("POST", "/api/understand", {"text": "Verbinde mein Outlook-Postfach"})
    check("connecting a mailbox: read from the words", c.get("intent") == "connect", c)
    h = call("POST", "/api/understand", {"text": "Sag mir, was neu ist im Bereich Steuern"})
    check("a hand-off that names an area stays a hand-off (without a model)", h.get("intent") == "handover", h)

    if WITH_MODEL:
        call("POST", "/api/model/pull", {"model": "builtin/qwen3-8b"})
        for _ in range(600):
            if call("GET", "/api/model").get("pull", {}).get("done"): break
            time.sleep(1)
        call("POST", "/api/model/use", {"model": "builtin/qwen3-8b"})
        q = call("POST", "/api/understand", {"text": "Wie spät ist es gerade?"})
        check("the model: a question is not a hand-off", q.get("intent") == "other", q)
        k = call("POST", "/api/understand", {"text": "Behalte im Blick, worauf ich warte und was ich zugesagt habe"})
        check("the model: keeping track is a hand-off", k.get("intent") == "handover", k)
        chrome = spawn([CHROME, "--headless=new", "--remote-debugging-port=9338", "--user-data-dir=" + os.path.join(base, "chrome"), "--no-first-run", "about:blank"], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        drv = os.path.join(base, "driver.mjs")
        open(drv, "w").write(DRIVER)
        r = subprocess.run(["node", drv, U + "/"], capture_output=True, text=True, timeout=900)
        try:
            out = json.loads(r.stdout.strip().splitlines()[-1])
        except Exception:
            out = {"stdout": r.stdout[-600:], "stderr": r.stderr[-600:]}
        if out.get("shot"):
            open(os.path.join(tempfile.gettempdir(), "zetlyn-understand-area.png"), "wb").write(base64.b64decode(out.pop("shot")))
        if out.get("shot2"):
            open(os.path.join(tempfile.gettempdir(), "zetlyn-understand-threads.png"), "wb").write(base64.b64decode(out.pop("shot2")))
        check("in the browser: no floating Tell button; the button beside Settings opens the panel", out.get("one_tell"), out)
        check("in the browser: the area sentence, typed in the box at the bottom of Today, shows what you have and where; the page stays", out.get("area_shown") and out.get("area_path") == "/" and "Personal" in (out.get("area_text") or "") and "Settings → Areas" in (out.get("area_text") or ""), out)
        check("… and offers it with name and kind filled in", out.get("area_name") == "Made-up Test UG" and out.get("area_kind") == "company", out)
        spaces = call("GET", "/api/overview").get("spaces", {})
        check("… made, the area is there", out.get("area_made") and any(s.get("name") == "Made-up Test UG" and s.get("kind") == "company" for s in spaces.values()), spaces)
        check("a hand-off: Zetlyn answers first and offers it; on your click the draft, in the panel, still on Today", out.get("offered") and out.get("first_reply") and out.get("draft_shown") and out.get("draft_path") == "/" and out.get("draft_name"), {k: out.get(k) for k in ("offered", "first_reply", "draft_shown", "draft_path", "draft_name")})
        import re as _re
        check("a question gets an answer (the time), nothing drafted", _re.search(r"\d{1,2}[:.]\d{2}", out.get("other_text") or "") and not out.get("other_card"), out.get("other_text"))
        check("… and one about Zetlyn itself, from what it knows (your areas)", "Personal" in (out.get("areas_answer") or "") and "Made-up Test UG" in (out.get("areas_answer") or ""), out.get("areas_answer"))
        check("the panel: closed with ✕, opened with the button beside Settings", out.get("closed") and out.get("opened"), out)
        check("… over the whole page, its top bar too", out.get("over_top"), out)
        r = out.get("resized") or [0, 0, None]
        check("… its width set by dragging its edge, and kept", r[1] - r[0] > 150 and r[2] and abs(int(r[2]) - r[1]) <= 2, r)
        check("two threads at once, both in the list", any("Made-up Familie" in t for t in out.get("threads") or []) and any("Rechnungen" in t for t in out.get("threads") or []) and out.get("second_draft"), out.get("threads"))
        check("… switching keeps each one: the area offer, and the draft with what you changed", out.get("back_to_area") == "Made-up Familie" and out.get("draft_kept") == "Made-up Montagsrechnungen", {k: out.get(k) for k in ("back_to_area", "draft_kept", "threads")})
        check("… the button shows that something waits", out.get("dot"), out)
        check("the threads are compact tabs, not full rows", 0 < (out.get("chip_width") or 0) <= 220, out.get("chip_width"))
        check("a reply stays in its thread: the draft is written again (Tuesday), your two messages shown", out.get("redrafted") and out.get("reply_msgs") == 2 and out.get("same_count"), {k: out.get(k) for k in ("redrafted", "reply_msgs", "same_count")})
        check("… in the area's thread, \"Nenn ihn …\" renames it, kind kept", out.get("renamed") and out.get("renamed_kind") == "family", {k: out.get(k) for k in ("renamed", "renamed_kind")})
        check("+ New shows an empty thread", out.get("new_empty") is True)
        check("closing the open thread clears the panel", out.get("closed_empty") is True)
        check("the panel stays open on another page", out.get("stays_open"), out)
        check("a click on the page beside it closes it", out.get("click_beside"), out.get("click_beside"))
        check("no script errors", not out.get("errs"), out.get("errs"))
finally:
    if chrome:
        stop_group(chrome, 10)
    stop_group(inst, 20)
    shutil.rmtree(base, ignore_errors=True)

print(f"{sum(checks)}/{len(checks)} passed")
sys.exit(0 if all(checks) else 1)
