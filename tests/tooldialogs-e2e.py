#!/usr/bin/env python3
"""Adding a tool in a dialog in steps, and tabs with their own addresses (2026-12-30), in headless
Chrome against a fresh Zetlyn with made-up tools: a block app from a folder (it waits, Not now leaves
it waiting), a program (folder, its script, approve: it is active), the dialogs' addresses (a direct
link opens one, Back closes it, Esc closes it), Build a block opens without building anything, and
Connections' tabs at /settings/connections/<tab> (old ?tab= links lead there). The pickers' buttons
are not clicked: they open the system's own dialog. Needs Chrome and node. Builds nothing: run
`cargo build --release` and `./get-kernable.sh` first. Stops what it started, removes its folders.

    python3 tests/tooldialogs-e2e.py     ports 7452, 7453 (kernel UI), 9341 (Chrome)"""
import json, os, shutil, subprocess, sys, tempfile, time, urllib.request

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from zproc import BIN, spawn, stop as stop_group

Z = "http://127.0.0.1:7452"
CHROME = "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"
checks = []


def check(name, ok, detail=""):
    checks.append(bool(ok))
    print(("ok   " if ok else "FAIL ") + name + ("" if ok else " " + json.dumps(detail, default=str, ensure_ascii=False)[:900]), flush=True)


def call(m, p, b=None):
    r = urllib.request.Request(Z + p, data=None if b is None else json.dumps(b).encode(), method=m, headers={"X-Zetlyn": "1", "Content-Type": "application/json"})
    try:
        return json.loads(urllib.request.urlopen(r, timeout=60).read() or b"null")
    except urllib.error.HTTPError as e:
        return {"status": e.code, "error": e.read().decode()[:300]}


DRIVER = r"""
const [, , url, pkg, folder, shotPath] = process.argv;
let list = [];
for (let i = 0; i < 40 && !list.some(t => t.type === 'page'); i++) { try { list = await (await fetch('http://127.0.0.1:9341/json/list')).json(); } catch { await new Promise(r => setTimeout(r, 500)); } }
const ws = new WebSocket(list.find(t => t.type === 'page').webSocketDebuggerUrl);
let id = 0; const wait = {}; const errs = [];
const MODEL = Buffer.from(JSON.stringify({ space: { model: 'builtin/made-up' }, models: [], running: false })).toString('base64');
ws.onmessage = m => { const d = JSON.parse(m.data); if (wait[d.id]) { wait[d.id](d.result || d.error); delete wait[d.id]; } if (d.method === 'Runtime.exceptionThrown') errs.push(d.params.exceptionDetails.exception?.description || d.params.exceptionDetails.text);
  if (d.method === 'Fetch.requestPaused') ws.send(JSON.stringify({ id: ++id, method: 'Fetch.fulfillRequest', params: { requestId: d.params.requestId, responseCode: 200, responseHeaders: [{ name: 'Content-Type', value: 'application/json' }], body: MODEL } })); };
await new Promise(r => ws.onopen = r);
const send = (method, params = {}) => new Promise(r => { const i = ++id; wait[i] = r; ws.send(JSON.stringify({ id: i, method, params })); });
const ev = async e => (await send('Runtime.evaluate', { expression: e, awaitPromise: true, returnByValue: true })).result?.value;
const sleep = ms => new Promise(r => setTimeout(r, ms));
const until = async (e, secs = 20) => { for (let i = 0; i < secs * 2; i++) { if (await ev(e)) return true; await sleep(500); } return false; };
const out = {};
await send('Runtime.enable'); await send('Page.enable');
await send('Emulation.setDeviceMetricsOverride', { width: 1280, height: 900, deviceScaleFactor: 1, mobile: false });
await send('Fetch.enable', { patterns: [{ urlPattern: '*/api/model', requestStage: 'Request' }] });
const open = "!!document.getElementById('addlg') && document.getElementById('addlg').open";
const step = "[...document.querySelectorAll('#addlg .ad-steps li')].findIndex(l => l.classList.contains('on'))";

// A block app: the tile opens the dialog at its address; the folder; what it is; Not now: it waits.
await send('Page.navigate', { url: url + '/settings/tools/available' });
await until("!!document.querySelector('[data-tladd=\"block-app\"]')");
out.availTab = await ev("document.querySelector('#tltabs [aria-selected=true]')?.innerText");
await ev("document.querySelector('[data-tladd=\"block-app\"]').click()");
await until(open);
out.bPath = await ev('location.pathname');
out.bSteps = await ev("document.querySelector('#addlg .ad-steps').innerText.replace(/\\s+/g, ' ')");
out.bChoose = await ev("document.querySelector('#addlg [data-adpick]')?.innerText");
await ev(`(() => { document.getElementById('adpath').value = ${JSON.stringify(pkg)}; document.getElementById('adnext').click(); return 1; })()`);
await until(`${step} === 1`);
const s1 = (await send('Page.captureScreenshot', { format: 'png' })).data;
out.bCheck = await ev("document.querySelector('#addlg .ad-body').innerText.replace(/\\s+/g, ' ')");
await ev("document.getElementById('adnext').click()");
await until(`${step} === 2`);
out.bApprove = await ev("document.querySelector('#addlg .ad-body').innerText.replace(/\\s+/g, ' ')");
await ev("[...document.querySelectorAll('#addlg [data-adx]')].find(b => b.innerText === 'Not now').click()");
await until(`!(${open})`);
await until("location.pathname === '/settings/tools/waiting' && !!document.querySelector('#toolsbody [data-tool=\"app:made_up_note\"]')");
out.bAfter = await ev("location.pathname + ' ' + !!document.querySelector('#toolsbody [data-tool=\"app:made_up_note\"]') + ' ' + document.querySelector('#tltabs [aria-selected=true]')?.innerText");

// A program: a direct link opens its dialog; the folder, its script (as if chosen), Add, Approve.
await send('Page.navigate', { url: url + '/settings/tools/available/program' });
await until(open);
out.pDirect = await ev(`${step} === 0 && document.getElementById('adtitle').innerText`);
await ev(`(() => { document.getElementById('adfolder').value = ${JSON.stringify(folder)}; document.getElementById('adnext').click(); return 1; })()`);
await until(`${step} === 1`);
await ev(`(() => { const f = document.getElementById('adfile'); f.value = ${JSON.stringify(folder + '/make_report.py')}; f.dispatchEvent(new Event('input', { bubbles: true })); return 1; })()`);
out.pFilled = await ev("document.getElementById('adcmd').value + ' | ' + document.getElementById('adname').value + ' | ' + document.getElementById('adtitl').value");
await ev("document.getElementById('adnext').click()");
await until(`${step} === 2`);
out.pApprove = await ev("document.querySelector('#addlg .ad-body').innerText.replace(/\\s+/g, ' ')");
const s2 = (await send('Page.captureScreenshot', { format: 'png' })).data;
await ev("document.getElementById('adnext').click()");
await until(`!(${open})`);
await until("location.pathname === '/settings/tools/active' && !!document.querySelector('#toolsbody [data-tool=\"program:make-report\"]')");
out.pAfter = await ev("location.pathname + ' ' + !!document.querySelector('#toolsbody [data-tool=\"program:make-report\"]')");

// Back closes a dialog the tile opened; Esc closes one too.
await send('Page.navigate', { url: url + '/settings/tools/available' });
await until("!!document.querySelector('[data-tladd=mcp]')");
await ev("document.querySelector('[data-tladd=mcp]').click()");
await until(open);
await ev('history.back()');
await until(`!(${open}) && location.pathname === '/settings/tools/available'`, 10);
out.back = await ev(`location.pathname + ' ' + (${open})`);
await ev("document.querySelector('[data-tladd=program]').click()");
await until(open);
await send('Input.dispatchKeyEvent', { type: 'keyDown', key: 'Escape', code: 'Escape', windowsVirtualKeyCode: 27 });
await send('Input.dispatchKeyEvent', { type: 'keyUp', key: 'Escape', code: 'Escape', windowsVirtualKeyCode: 27 });
await until(`!(${open}) && location.pathname === '/settings/tools/available'`, 10);
out.esc = await ev(`location.pathname + ' ' + (${open})`);

// Build a block: it opens on Describe; nothing is built here.
await ev("document.querySelector('[data-tladd=build]').click()");
await until(open);
await until("/Describe/.test(document.querySelector('#addlg .ad-steps')?.innerText || '')");
out.buildState = await ev("location.pathname + ' open=' + document.getElementById('addlg').open + ' ' + document.getElementById('addlg').innerText.slice(0, 200)");
out.build = await ev("location.pathname + ' | ' + document.querySelector('#addlg .ad-steps').innerText.replace(/\\s+/g, ' ') + ' | ' + document.querySelector('#addlg .ad-body').innerText.replace(/\\s+/g, ' ').slice(0, 200)");
await ev("document.querySelector('#addlg [data-adx]').click()");

// Connections: tabs at their own addresses.
await send('Page.navigate', { url: url + '/settings/connections?tab=calendar' });
await until("location.pathname === '/settings/connections/calendar' && !!document.querySelector('[data-conntab=calendar][aria-selected=true]')");
out.cOld = await ev("location.pathname + ' ' + !!document.querySelector('[data-conntab=calendar][aria-selected=true]')");
await ev("document.querySelector('[data-conntab=agents]').click()");
await until("location.pathname === '/settings/connections/agents' && !!document.querySelector('[data-conntab=agents][aria-selected=true]')");
out.cTab = await ev("location.pathname + ' ' + !!document.querySelector('[data-conntab=agents][aria-selected=true]')");
await ev("document.querySelector('[data-conntab=mail]').click()");
await until("location.pathname === '/settings/connections' && !!document.querySelector('[data-conntab=mail][aria-selected=true]')");
out.cMail = await ev("location.pathname + ' ' + !!document.querySelector('[data-conntab=mail][aria-selected=true]')");
await send('Page.navigate', { url: url + '/settings/tools/waiting' });
await until("!!document.querySelector('#tltabs [aria-selected=true]')");
out.wTab = await ev("location.pathname + ' ' + document.querySelector('#tltabs [aria-selected=true]').innerText");
out.errs = errs;
const fs = await import('node:fs');
fs.writeFileSync(shotPath + '-check.png', Buffer.from(s1, 'base64'));
fs.writeFileSync(shotPath + '-program.png', Buffer.from(s2, 'base64'));
console.log(JSON.stringify(out));
ws.close();
"""

if not os.path.isfile(BIN):
    sys.exit("build first: cargo build --release")
if not (os.path.exists(CHROME) and shutil.which("node")):
    print("skip  needs Chrome and node")
    sys.exit(0)
tmp = tempfile.mkdtemp(prefix="zetlyn-tooldialogs-e2e-")
z = chrome = None
try:
    pkg = os.path.join(tmp, "made-up-note")
    os.makedirs(pkg)
    json.dump({"kind": "made_up_note", "name": "Made-up note", "does": "Writes a made-up note", "version": "1", "language": "python", "input": "record", "output": "record",
               "start": ["uv", "run", "block.py"], "test": ["uv", "run", "block.py", "--test"], "reaches": {"network": ["example.org"], "files": False, "paths": []}, "settings": {}}, open(os.path.join(pkg, "block.json"), "w"))
    open(os.path.join(pkg, "block.py"), "w").write("print('made up')\n")
    folder = os.path.join(tmp, "Make Report")
    os.makedirs(folder)
    open(os.path.join(folder, "make_report.py"), "w").write("print('a made-up report')\n")
    here = os.path.join(tmp, "z")
    os.makedirs(here)
    z = spawn([BIN], cwd=here, env={**os.environ, "ZETLYN_NO_NOTIFY": "1", "ZETLYN_PORT": "7452", "ZETLYN_KERNEL_UI": "7453"}, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    for _ in range(120):
        time.sleep(0.5)
        try:
            urllib.request.urlopen(Z + "/api/overview", timeout=2); break
        except Exception:
            pass
    drv = os.path.join(tmp, "drv.mjs")
    open(drv, "w").write(DRIVER)
    chrome = spawn([CHROME, "--headless=new", "--remote-debugging-port=9341", "--user-data-dir=" + os.path.join(tmp, "chrome"), "--no-first-run", "about:blank"], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    shots = os.environ.get("ZETLYN_SHOTS", os.path.join(tmp, "shot"))
    r = subprocess.run(["node", drv, Z, pkg, folder, shots], capture_output=True, text=True, timeout=240)
    res = json.loads(r.stdout.strip().splitlines()[-1]) if r.stdout.strip() else {"err": r.stderr[-600:]}
    check("the Available tab is at /settings/tools/available", res.get("availTab", "").lower().startswith("available"), res)
    check("A block app opens a dialog at /settings/tools/available/block-app, in steps, with Choose folder…", res.get("bPath") == "/settings/tools/available/block-app" and res.get("bSteps") == "1 Choose 2 Check 3 Approve" and res.get("bChoose") == "Choose folder…", {k: res.get(k) for k in ("bPath", "bSteps", "bChoose")})
    check("its folder given: what it is, what it reaches, its tests to run", all(w in (res.get("bCheck") or "") for w in ("Made-up note", "Writes a made-up note", "the internet: example.org", "Run its tests")), res.get("bCheck"))
    check("then yes or no; Not now: it waits under Waiting for you, at /settings/tools/waiting", "Approve Made-up note?" in (res.get("bApprove") or "") and (res.get("bAfter") or "").startswith("/settings/tools/waiting true"), {k: res.get(k) for k in ("bApprove", "bAfter")})
    app = next((a["app"] for a in call("GET", "/api/blocks").get("apps", []) if a["app"]["kind"] == "made_up_note"), {})
    check("… and it is not approved", app.get("proposed") and not app.get("approved"), app)
    check("a direct link opens a dialog: /settings/tools/available/program", res.get("pDirect") == "A program", res.get("pDirect"))
    check("a program: the script chosen fills in the command, its name and title from the folder and file", res.get("pFilled") == "python3 make_report.py | make-report | Make Report", res.get("pFilled"))
    check("added, then yes or no, saying what may run where", "Approve Make Report?" in (res.get("pApprove") or "") and "python3 make_report.py" in (res.get("pApprove") or ""), res.get("pApprove"))
    progs = call("GET", "/api/programs")
    check("approved, it is active, at /settings/tools/active", res.get("pAfter") == "/settings/tools/active true" and any(p.get("name") == "make-report" and p.get("approved") for p in progs), [res.get("pAfter"), progs])
    check("Back closes a dialog the tile opened; Esc closes one", res.get("back") == "/settings/tools/available false" and res.get("esc") == "/settings/tools/available false", {k: res.get(k) for k in ("back", "esc")})
    check("Build a block opens on Describe (nothing built here)", (res.get("build") or "").startswith("/settings/tools/available/build | 1 Describe 2 Build 3 Check 4 Approve | Say what the block should do"), [res.get("build"), res.get("buildState")])
    check("Connections' tabs have their addresses: ?tab=calendar leads to /settings/connections/calendar, the tabs go to theirs, Mail is /settings/connections", res.get("cOld") == "/settings/connections/calendar true" and res.get("cTab") == "/settings/connections/agents true" and res.get("cMail") == "/settings/connections true", {k: res.get(k) for k in ("cOld", "cTab", "cMail")})
    check("/settings/tools/waiting opens on that tab", (res.get("wTab") or "").lower().startswith("/settings/tools/waiting waiting"), res.get("wTab"))
    check("no script errors on the page", res.get("errs") == [], res.get("errs") or res.get("err"))
finally:
    if chrome:
        stop_group(chrome, 10)
    if z:
        stop_group(z)
    if not os.environ.get("ZETLYN_SHOTS"):
        shutil.rmtree(tmp, ignore_errors=True)
print(f"{sum(checks)}/{len(checks)} checks passed")
sys.exit(0 if checks and all(checks) else 1)
