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
const ev = async e => (await send('Runtime.evaluate', { expression: e, awaitPromise: true })).result?.value;
const sleep = ms => new Promise(r => setTimeout(r, ms));
const until = async (e, secs = 30) => { for (let i = 0; i < secs * 2; i++) { if (await ev(e)) return true; await sleep(500); } return false; };
const tell = async t => { await ev(`(() => { if (document.getElementById('dock').hidden) document.getElementById('dockbtn').click(); const x = document.getElementById('tell'); x.value = ${JSON.stringify(t)}; document.getElementById('f').requestSubmit(); return 1; })()`); };
const draft = () => ev("document.getElementById('draft').innerText");
await send('Runtime.enable'); await send('Page.enable');
await send('Emulation.setDeviceMetricsOverride', { width: 1280, height: 860, deviceScaleFactor: 1, mobile: false });
await send('Page.navigate', { url });
out.home = await until("!!document.getElementById('dockbtn') && location.pathname === '/' && !document.getElementById('empty').hidden", 30);
await sleep(800);
// One way to tell Zetlyn: with the box on Today in view, the floating Tell button steps aside.
out.one_tell = await ev("getComputedStyle(document.querySelector('.fab')).display === 'none'");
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
await tell('Sag mir rechtzeitig, bevor eine Kündigungsfrist meiner Verträge abläuft');
out.draft_shown = await until("!!document.getElementById('handover')", 240);
out.draft_path = await ev("location.pathname");
out.draft_name = await ev("document.getElementById('dn')?.value");
await ev("document.getElementById('discard').click(); 1");
await tell('Wie spät ist es gerade?');
out.other_shown = await until("document.getElementById('draft').innerText.includes('did not take that as something to hand over') || !!document.getElementById('handover')", 240);
out.other_text = await draft();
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
        check("in the browser: with the box on Today in view, only one Tell (the floating button steps aside)", out.get("one_tell"), out)
        check("in the browser: the area sentence, typed in the box at the bottom of Today, shows what you have and where; the page stays", out.get("area_shown") and out.get("area_path") == "/" and "Personal" in (out.get("area_text") or "") and "Settings → Areas" in (out.get("area_text") or ""), out)
        check("… and offers it with name and kind filled in", out.get("area_name") == "Made-up Test UG" and out.get("area_kind") == "company", out)
        spaces = call("GET", "/api/overview").get("spaces", {})
        check("… made, the area is there", out.get("area_made") and any(s.get("name") == "Made-up Test UG" and s.get("kind") == "company" for s in spaces.values()), spaces)
        check("a hand-off: its draft in the panel, still on Today", out.get("draft_shown") and out.get("draft_path") == "/" and out.get("draft_name"), out)
        check("a question is not drafted", "did not take that" in (out.get("other_text") or ""), out.get("other_text"))
        check("no script errors", not out.get("errs"), out.get("errs"))
finally:
    if chrome:
        stop_group(chrome, 10)
    stop_group(inst, 20)
    shutil.rmtree(base, ignore_errors=True)

print(f"{sum(checks)}/{len(checks)} passed")
sys.exit(0 if all(checks) else 1)
