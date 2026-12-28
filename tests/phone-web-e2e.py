#!/usr/bin/env python3
"""Your phone's page in a real browser (MILESTONE.md M0 0.5c): headless Chrome as a phone, with a
passkey simulated (WebAuthn's virtual authenticator), against a relay and a Zetlyn on this computer.
Made-up data only. Needs `cargo build --release`, `./get-kernable.sh`, Chrome and node. Stops what it
started, removes its folders.

    python3 tests/phone-web-e2e.py     ports 7371 (relay), 7372 (Zetlyn), 9336 (Chrome)

Checks: the pairing code opens the page, which makes a passkey and its own keys and sends its hello;
the code's secrets leave the address bar; you allow it on the computer and the page shows Today with
what needs you; a decision is confirmed with the passkey and reaches Zetlyn (the date is done);
without the passkey's yes nothing is decided; the week and Ahead read; the page runs under a strict
content policy without script errors (the relay's 403 while waiting for your yes, and after removal,
is expected); removed on the computer, the page says so."""
import json, os, shutil, subprocess, sys, tempfile, time, urllib.request

from zproc import BIN, spawn, stop as stop_group
CHROME = "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"
# ZETLYN_TEST_RELAY=https://zetlyn.com: the same against a running relay (none is started then).
R, U = os.environ.get("ZETLYN_TEST_RELAY") or "http://localhost:7371", "http://127.0.0.1:7372"

DRIVER = r"""
const [, , url, zetlyn] = process.argv;
const out = {};
const Z = async (m, p, b) => (await fetch(zetlyn + p, {method: m, headers: {'X-Zetlyn': '1', 'Content-Type': 'application/json'}, body: b ? JSON.stringify(b) : undefined})).json();
// Chrome may still be starting (a busy computer): wait for it, up to 20 s.
let list = [];
for (let i = 0; i < 40 && !list.some(t => t.type === 'page'); i++) { try { list = await (await fetch('http://127.0.0.1:9336/json/list')).json(); } catch { await new Promise(r => setTimeout(r, 500)); } }
const ws = new WebSocket(list.find(t => t.type === 'page').webSocketDebuggerUrl);
let id = 0; const wait = {}; const errs = [];
ws.onmessage = m => { const d = JSON.parse(m.data); if (wait[d.id]) { wait[d.id](d.result || d.error); delete wait[d.id]; } if (d.method === 'Runtime.exceptionThrown') errs.push(d.params.exceptionDetails.exception?.description || d.params.exceptionDetails.text); if (d.method === 'Log.entryAdded' && d.params.entry.level === 'error') errs.push(d.params.entry.text); };
await new Promise(r => ws.onopen = r);
const send = (method, params = {}) => new Promise(r => { const i = ++id; wait[i] = r; ws.send(JSON.stringify({ id: i, method, params })); });
const ev = async e => (await send('Runtime.evaluate', { expression: e, awaitPromise: true })).result?.value;
const sleep = ms => new Promise(r => setTimeout(r, ms));
const until = async (e, secs = 30) => { for (let i = 0; i < secs * 2; i++) { if (await ev(e)) return true; await sleep(500); } return false; };
const text = () => ev("document.body.innerText");
await send('Runtime.enable'); await send('Page.enable'); await send('Log.enable');
await send('Emulation.setDeviceMetricsOverride', { width: 390, height: 844, deviceScaleFactor: 3, mobile: true });
await send('WebAuthn.enable', { enableUI: false });
const auth = await send('WebAuthn.addVirtualAuthenticator', { options: { protocol: 'ctap2', transport: 'internal', hasResidentKey: true, hasUserVerification: true, isUserVerified: true, automaticPresenceSimulation: true } });
await send('Page.navigate', { url });
out.form = await until("!!document.getElementById('go')");
await ev("document.getElementById('name').value = 'Made-up Pixel'; document.getElementById('go').click(); 1");
out.waiting = await until("document.body.innerText.includes('Allow it on your computer')");
out.hash = await ev("location.hash");
out.credentials = ((await send('WebAuthn.getCredentials', { authenticatorId: auth.authenticatorId })).credentials || []).length;
let asking = [];
for (let i = 0; i < 40 && !asking.length; i++) { asking = (await Z('GET', '/api/devices')).asking; if (!asking.length) await sleep(500); }
out.asking = asking.map(a => a.name);
if (asking.length) await Z('POST', '/api/devices/' + encodeURIComponent(asking[0].key) + '/allow', { mode: 'decide' });
out.today = await until("document.body.innerText.includes('Made-up: send Anna the photos')", 45);
out.mode = await ev("document.getElementById('who').innerText");
await sleep(500);
out.shot = (await send('Page.captureScreenshot', { format: 'png' })).data;
// Without the passkey's yes: nothing is decided.
await send('WebAuthn.setUserVerified', { authenticatorId: auth.authenticatorId, isUserVerified: false });
await ev("[...document.querySelectorAll('[data-act=done]')].find(b => b.closest('.card').innerText.includes('Made-up: pay the plumber'))?.click(); 1");
out.refused = await until("document.getElementById('msg').innerText.includes('Not confirmed')", 20);
await send('WebAuthn.setUserVerified', { authenticatorId: auth.authenticatorId, isUserVerified: true });
await ev("[...document.querySelectorAll('[data-act=done]')].find(b => b.closest('.card').innerText.includes('Made-up: send Anna the photos'))?.click(); 1");
out.done = await until("document.getElementById('msg').innerText.includes('Done.')", 30);
await ev("document.querySelector('[data-tab=week]').click(); 1");
out.week = await until("document.body.innerText.includes('responsibilities reliably')", 30);
await ev("document.querySelector('[data-tab=ahead]').click(); 1");
out.ahead = await until("document.body.innerText.includes('Ahead') && !document.body.innerText.includes('Asking your Zetlyn')", 30);
const devs = (await Z('GET', '/api/devices')).devices;
if (devs.length) await Z('POST', '/api/devices/' + encodeURIComponent(devs[0].key) + '/remove', {});
await ev("document.getElementById('refresh').click(); 1");
out.removed = await until("document.body.innerText.includes('This phone was removed')", 30);
out.csp = await ev("fetch(location.href).then(r => r.headers.get('content-security-policy') || '')");
out.errs = errs;
console.log(JSON.stringify(out));
ws.close();
"""

checks = []


def check(name, ok, detail=""):
    checks.append(bool(ok))
    print(("ok   " if ok else "FAIL ") + name + ("" if ok else " " + json.dumps(detail, default=str)[:600]), flush=True)


def call(m, p, b=None):
    r = urllib.request.Request(U + p, data=None if b is None else json.dumps(b).encode(), method=m, headers={"X-Zetlyn": "1", "Content-Type": "application/json"})
    return json.loads(urllib.request.urlopen(r, timeout=60).read() or b"null")


if not os.path.isfile(BIN) or not os.path.exists(CHROME):
    sys.exit("needs cargo build --release and Chrome")
base = tempfile.mkdtemp(prefix="zetlyn-phone-web-e2e-")
zdir = os.path.join(base, "z")
os.makedirs(zdir)
relay = None if os.environ.get("ZETLYN_TEST_RELAY") else spawn([BIN, "relay", "7371", os.path.join(base, "relay")], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
inst = spawn([BIN], cwd=zdir, env={**os.environ, "ZETLYN_NO_NOTIFY": "1", "ZETLYN_PORT": "7372", "ZETLYN_KERNEL_UI": "7373", "ZETLYN_RELAY_URL": R}, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
chrome = spawn([CHROME, "--headless=new", "--remote-debugging-port=9336", "--user-data-dir=" + os.path.join(base, "chrome"), "--no-first-run", "about:blank"], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
try:
    for _ in range(120):
        time.sleep(0.5)
        try:
            urllib.request.urlopen(U + "/api/overview", timeout=2); break
        except Exception:
            pass
    today = time.strftime("%Y-%m-%d")
    tid = call("POST", "/api/world/add", {"kind": "commitment", "name": "Made-up: send Anna the photos", "due": today, "area": "default"})["id"]
    pid = call("POST", "/api/world/add", {"kind": "commitment", "name": "Made-up: pay the plumber", "due": today, "area": "default"})["id"]
    url = call("POST", "/api/devices/pair", {})["url"]
    drv = os.path.join(base, "drive.mjs")
    open(drv, "w").write(DRIVER)
    r = subprocess.run(["node", drv, url, U], capture_output=True, text=True, timeout=400)
    try:
        out = json.loads(r.stdout.strip().splitlines()[-1])
    except Exception:
        sys.exit("the browser driver failed: " + r.stdout[-400:] + r.stderr[-800:])
    shot = out.pop("shot", "")
    # ZETLYN_SHOT=<file>: the phone's Today as a picture, to look at.
    if shot and os.environ.get("ZETLYN_SHOT"):
        import base64
        open(os.environ["ZETLYN_SHOT"], "wb").write(base64.b64decode(shot))
    things = {t["id"]: t for t in call("GET", "/api/world")["things"]}
    check("the pairing code opens the page, which makes a passkey and its own keys", out["form"] and out["credentials"] == 1, out)
    check("its hello reaches Zetlyn, which asks you about it by its name", out["waiting"] and out["asking"] == ["Made-up Pixel"], out)
    check("the code's secrets leave the address bar", out["hash"] == "", out["hash"])
    check("allowed on the computer, the page shows Today with what needs you", out["today"] and "may decide" in (out["mode"] or ""), out)
    check("without the passkey's yes nothing is decided", out["refused"] and things[pid]["state"] == "open", (out["refused"], things[pid]["state"]))
    check("a decision confirmed with the passkey reaches Zetlyn: the date is done", out["done"] and things[tid]["state"] == "fulfilled", (out["done"], things[tid]["state"]))
    check("the week and Ahead read", out["week"] and out["ahead"], out)
    check("removed on the computer, the page says so", out["removed"], out)
    check("a strict content policy, and no errors on the page", "script-src 'self'" in out["csp"] and "frame-ancestors 'none'" in out["csp"] and not [e for e in out["errs"] if "status of 403" not in e], out["errs"])
finally:
    stop_group(chrome, 10)
    stop_group(inst, 20)
    if relay:
        stop_group(relay, 10)
    shutil.rmtree(base, ignore_errors=True)

print(f"{sum(checks)}/{len(checks)} passed")
sys.exit(0 if all(checks) else 1)
