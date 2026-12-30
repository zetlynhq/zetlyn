#!/usr/bin/env python3
"""End-to-end check of an MCP server on the internet with a sign-in (2026-12-29, founder: Scalable's
MCP), against a made-up server and sign-in service on this Mac (tests/fakemcp.py). Made-up data
only. Builds nothing: run `cargo build --release` first. Stops what it started, removes its folder.

    python3 tests/mcp-e2e.py     ports 7346 (Zetlyn), 7347 (its kernel), 7348 (the made-up server)

Checks: the server's 401 leads Zetlyn to its sign-in service, where it registers itself; the sign-in
asks with PKCE (S256), a state and the server as resource; the browser's way back signs Zetlyn in, a
state counts once; the lasting token is never in the folder in plain; the server's tools are listed
over two pages; after your approval a mandate's step calls one tool and is done although the server
keeps its stream open; spent refresh tokens are renewed; an access the service withdrew ends the
step at once with "sign in again", and signing in again makes it work; saying no at the service is
said; removing the server withdraws its access at the service; no other tool is ever called."""
import json, os, shutil, subprocess, sys, tempfile, time, urllib.error, urllib.request

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from fakemcp import FakeMcp  # noqa: E402
from zproc import BIN, spawn, stop as stop_group  # noqa: E402

PORT = 7346
CHROME = "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"
# The settings page in headless Chrome (where Chrome and node are, not in CI): name and address, Add
# (a real click: a browser opens a tab only on one), the service's page in that tab, back, listed.
DRIVER = r"""
const [, , url] = process.argv;
let list = [];
for (let i = 0; i < 40 && !list.some(t => t.type === 'page'); i++) { try { list = await (await fetch('http://127.0.0.1:9339/json/list')).json(); } catch { await new Promise(r => setTimeout(r, 500)); } }
const ws = new WebSocket(list.find(t => t.type === 'page').webSocketDebuggerUrl);
let id = 0; const wait = {}; const errs = [];
const MODEL = Buffer.from(JSON.stringify({ space: { model: 'builtin/made-up' }, models: [], running: false })).toString('base64');
ws.onmessage = m => { const d = JSON.parse(m.data); if (wait[d.id]) { wait[d.id](d.result || d.error); delete wait[d.id]; } if (d.method === 'Runtime.exceptionThrown') errs.push(d.params.exceptionDetails.exception?.description || d.params.exceptionDetails.text);
  if (d.method === 'Fetch.requestPaused') ws.send(JSON.stringify({ id: ++id, method: 'Fetch.fulfillRequest', params: { requestId: d.params.requestId, responseCode: 200, responseHeaders: [{ name: 'Content-Type', value: 'application/json' }], body: MODEL } })); };
await new Promise(r => ws.onopen = r);
const send = (method, params = {}) => new Promise(r => { const i = ++id; wait[i] = r; ws.send(JSON.stringify({ id: i, method, params })); });
const ev = async e => (await send('Runtime.evaluate', { expression: e, awaitPromise: true, returnByValue: true })).result?.value;
const sleep = ms => new Promise(r => setTimeout(r, ms));
const until = async (e, secs = 30) => { for (let i = 0; i < secs * 2; i++) { if (await ev(e)) return true; await sleep(500); } return false; };
await send('Runtime.enable'); await send('Page.enable');
// This instance has no model (setup would come first); the tools page needs none: the page is told
// a made-up one is set up.
await send('Fetch.enable', { patterns: [{ urlPattern: '*/api/model', requestStage: 'Request' }] });
await send('Page.navigate', { url: url + '/settings/tools?tab=available' });
await until("!!document.querySelector('[data-tladd=mcp]')");
const tabPath = await ev('location.pathname');
// Add a tool is a dialog in steps (2026-12-30): where it is, its name, then its tools and approve.
await ev("(() => { document.querySelector('[data-tladd=mcp]').click(); return 1; })()");
if (!(await until("!!document.getElementById('adurl') && document.getElementById('addlg').open", 15))) { console.log(JSON.stringify({ added: false, msg: 'no dialog', where: await ev('location.pathname'), page: await ev("document.body.innerText.slice(0, 300)"), errs })); process.exit(0); }
const dialogPath = await ev('location.pathname');
await ev(`(() => { document.getElementById('adurl').value = ${JSON.stringify(process.argv[3])}; document.getElementById('adnext').click(); return 1; })()`);
await until("!!document.getElementById('admname')", 10);
const suggested = await ev("document.getElementById('admname').value");
await ev("(() => { document.getElementById('admname').value = 'browser-broker'; return 1; })()");
const r = await ev("(() => { document.getElementById('adnext').scrollIntoView({ block: 'center' }); const b = document.getElementById('adnext').getBoundingClientRect(); return [b.x + b.width / 2, b.y + b.height / 2]; })()");
await send('Input.dispatchMouseEvent', { type: 'mousePressed', x: r[0], y: r[1], button: 'left', clickCount: 1 });
await send('Input.dispatchMouseEvent', { type: 'mouseReleased', x: r[0], y: r[1], button: 'left', clickCount: 1 });
const seen = [];
let added = false, offer = '';
for (let i = 0; i < 80; i++) {
  await sleep(500);
  const m = await ev("document.getElementById('admsg')?.textContent || ''");
  if (m && seen[seen.length - 1] !== m) seen.push(m);
  // Added: what its tools do, and approving it right there; here "Not now" (it then waits for you).
  if (await ev("!!document.querySelector('#addlg [data-offer=later]')")) { offer = await ev("document.querySelector('#addlg .mcp-sum').innerText"); await ev("(() => { document.querySelector('#addlg [data-offer=later]').click(); return 1; })()"); }
  if (offer && await ev("!document.getElementById('addlg').open")) { added = true; break; }
  if (/^Not |took too long|refused|could not/.test(m)) break;
}
const msg = seen.join(' → ');
// Added, it waits for you: the Waiting tab shows it (founder, 2026-12-29: tabs Active, Waiting, Available).
await until("/Waiting for you · [1-9]/i.test(document.getElementById('tltabs').innerText) && !!document.querySelector('#toolsbody [data-tool=\"mcp:browser-broker\"]')", 15);
await send('Emulation.setDeviceMetricsOverride', { width: 1280, height: 900, deviceScaleFactor: 1, mobile: false });
await sleep(400);
const shotTabs = (await send('Page.captureScreenshot', { format: 'png' })).data;
const tabs = await ev("document.getElementById('tltabs').innerText.replace(/\\s+/g, ' ')");
const inWaiting = await ev("!!document.querySelector('#toolsbody [data-tool=\"mcp:browser-broker\"]') && /Waiting for you/i.test(document.querySelector('#tltabs [aria-selected=true]').innerText) && document.getElementById('tlavail').hidden && location.pathname === '/settings/tools/waiting'");
// The same from the chat (2026-12-29: "Kannst du für mich ein MCP Tool mit https://… hinzufügen"
// offered to connect a mailbox): the card to add it, a real click, signed in, added.
await ev(`(() => { if (document.getElementById('dock').hidden) document.getElementById('chatbtn').click(); const x = document.getElementById('tell'); x.value = ${JSON.stringify('Kannst du für mich ein MCP Tool mit ' + process.argv[3] + ' hinzufügen')}; document.getElementById('f').requestSubmit(); return 1; })()`);
const card = await until("!!document.getElementById('mtgo')", 30);
const chatReply = await ev("[...document.querySelectorAll('#dsaid .msg:not(.mine) .body')].map(b => b.innerText).join(' | ')");
await ev("(() => { document.getElementById('mtname').value = 'chat-broker'; document.getElementById('mtgo').scrollIntoView({ block: 'center' }); return 1; })()");
const c = await ev("(() => { const b = document.getElementById('mtgo').getBoundingClientRect(); return [b.x + b.width / 2, b.y + b.height / 2]; })()");
if (c) { await send('Input.dispatchMouseEvent', { type: 'mousePressed', x: c[0], y: c[1], button: 'left', clickCount: 1 }); await send('Input.dispatchMouseEvent', { type: 'mouseReleased', x: c[0], y: c[1], button: 'left', clickCount: 1 }); }
// After the sign-in: what its tools do, and Approve right there: yes or no, no dialog.
const chatOffer = await until("!!document.querySelector('#draft [data-offer=ok]')", 40);
const chatOfferText = await ev("document.querySelector('#draft .mcp-sum')?.innerText || ''");
await ev("(() => { document.querySelector('#draft [data-offer=ok]').click(); return 1; })()");
const chatAdded = await until("/added, signed in and approved/.test(document.getElementById('draft').innerText)", 20);
const chatDone = await ev("document.getElementById('draft').innerText + ' ' + (document.getElementById('mtmsg')?.textContent || '')");
// The server's page, for a look (a screenshot in the temporary folder).
await send('Emulation.setDeviceMetricsOverride', { width: 1280, height: 900, deviceScaleFactor: 1, mobile: false });
await send('Page.navigate', { url: url + '/settings/tools/mcp/chat-broker' });
await until("!!document.querySelector('#tooldetail h2')", 20);
await sleep(800);
const shot = (await send('Page.captureScreenshot', { format: 'png', captureBeyondViewport: true })).data;
const pageName = await ev("document.querySelector('#tooldetail h2')?.innerText || ''");
// Try a reading tool on its page: only the structure (names, types, lengths), no values.
const tryStart = await ev("(() => { try { const d = [...document.querySelectorAll('.mcp-col.rd details')].find(x => x.querySelector('code').textContent === 'holdings'); d.open = true; d.querySelector('[data-trytool][data-shape]').click(); return 'ok'; } catch (e) { return 'ERR ' + e.message + ' · ' + document.querySelectorAll('.mcp-col.rd details').length + ' · ' + location.pathname; } })()");
await until("/positions: list of 1/.test(document.querySelector('[data-tryout=holdings]')?.textContent || '')", 20);
const tryShape = tryStart + ' ' + await ev("document.querySelector('[data-tryout=holdings]')?.textContent");
const tryNoChange = await ev("!document.querySelector('.mcp-col.ch [data-trytool]')");
const argsShown = await ev("(() => { const d = [...document.querySelectorAll('.mcp-col.rd details')].find(x => x.querySelector('code').textContent === 'get_security_quote'); return d.querySelector('.mcp-args').textContent.replace(/\\s+/g, ' ') + ' | ' + d.querySelector('[data-tryargs]').value; })()");
await send('Page.navigate', { url: url + '/settings/tools/mcp%3Achat-broker' });
await until("!!document.querySelector('#tooldetail h2')", 20);
const oldPath = await ev("location.pathname + ' ' + (document.querySelector('#tooldetail h2')?.innerText || '')");
console.log(JSON.stringify({ added, msg, tabPath, dialogPath, suggested, tryShape, tryNoChange, argsShown, offer, chatOfferText, pageName, oldPath, tabs, inWaiting, shotTabs, card, chatReply, chatAdded, chatDone, errs, shot }));
ws.close();
"""
U = f"http://127.0.0.1:{PORT}"
results = []


def check(name, ok, detail=""):
    results.append(bool(ok))
    print(("ok  " if ok else "FAIL") + "  " + name + ("" if ok else f"\n      {str(detail)[:600]}"))


def call(m, p, b=None, t=60):
    r = urllib.request.Request(U + p, data=None if b is None else json.dumps(b).encode(), method=m, headers={"X-Zetlyn": "1", "Content-Type": "application/json"})
    try:
        return json.loads(urllib.request.urlopen(r, timeout=t).read() or b"null")
    except urllib.error.HTTPError as e:
        return {"status": e.code, "error": e.read().decode()[:300]}


def browser(url):
    """What the person's browser does: open the service's page, follow it back to Zetlyn."""
    try:
        return urllib.request.urlopen(url, timeout=60).read().decode()
    except urllib.error.HTTPError as e:
        return e.read().decode()


def sign_in(name, url):
    s = call("POST", "/api/mcp/signin", {"name": name, "url": url})
    if not s.get("needed"):
        return s, None, None
    page = browser(s["url"])
    st = call("GET", "/api/mcp/signin/" + s["id"])
    return s, page, st


def run_and_wait(mid, n):
    call("POST", "/api/mandates/%s/run" % mid, {})
    for _ in range(120):
        items = call("GET", "/api/mandates/%s/items" % mid)
        if isinstance(items, list) and len(items) >= n and items[0]["status"] not in ("new", "running"):
            return items
        time.sleep(0.25)
    return call("GET", "/api/mandates/%s/items" % mid)


def notes(item):
    return " | ".join(h.get("note", "") for h in item.get("history", []))


if not os.path.isfile(BIN):
    sys.exit("build first: cargo build --release")
fake = FakeMcp(7348)
URL = fake.base + "/mcp"
here = tempfile.mkdtemp(prefix="zetlyn-mcp-e2e-")
inst = spawn([BIN], cwd=here, env={**os.environ, "ZETLYN_NO_NOTIFY": "1", "ZETLYN_PORT": str(PORT), "ZETLYN_KERNEL_UI": str(PORT + 1)}, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
try:
    for _ in range(120):
        time.sleep(0.5)
        try:
            urllib.request.urlopen(U + "/api/overview", timeout=2); break
        except Exception:
            pass

    # Without a sign-in the server is not added.
    r = call("POST", "/api/mcp", {"name": "broker", "command": [URL]})
    check("without a sign-in the server is not added: it says to sign in", r.get("status") and "sign in" in r.get("error", ""), r)

    s, page, st = sign_in("broker", URL)
    reg = fake.registered[-1] if fake.registered else {}
    check("the server's 401 leads to its sign-in service, where Zetlyn registers itself (no secret, its way back on this Mac, valid metadata as Scalable wants it)",
          s.get("needed") and isinstance(reg.get("scope"), str) and reg.get("redirect_uris") == [f"http://127.0.0.1:{PORT}/"] and reg.get("token_endpoint_auth_method") == "none" and reg.get("client_name") == "Zetlyn", (s, reg))
    q = fake.authorized[-1] if fake.authorized else {}
    check("the sign-in asks with PKCE (S256), a state, the server as resource and, as the server names none, its service's scopes",
          q.get("code_challenge_method") == "S256" and len(q.get("code_challenge", "")) >= 43 and len(q.get("state", "")) >= 24 and q.get("resource") == URL and q.get("scope") == "openid profile offline_access" and q.get("client_id") == "made-up-client", q)
    check("the browser's way back signs Zetlyn in", page and "Signed in" in page and st == {"state": "done"}, (page, st))
    again = urllib.request.urlopen(f"{U}/?code=x&state={q.get('state')}", timeout=30).read().decode()
    check("the same state a second time is refused", "Not" in again, again[:300])
    plain = []
    for root, _, files in os.walk(here):
        for f in files:
            try:
                data = open(os.path.join(root, f), "rb").read()
            except OSError:
                continue
            if any(t.encode() in data for t in list(fake.refresh) + list(fake.access)):
                plain.append(f)
    check("no token is in Zetlyn's folder in plain", fake.refresh and not plain, plain)

    r = call("POST", "/api/mcp", {"name": "broker", "command": [URL]})
    names = [t["name"] for t in r.get("tools", [])]
    check("its tools are listed, over two pages, with what the server says about them", names[0] == "holdings" and "trade_buy" in names and len(names) == 7 and r["tools"][0].get("annotations") == {"readOnlyHint": True}, r)
    tool = next((t for t in call("GET", "/api/tools") if t["id"] == "mcp:broker"), {})
    check("Tools shows it on the internet, signed in, waiting for your approval", tool.get("remote") == {"url": URL, "signed_in": True} and tool.get("approval") == "waits for your approval", tool)
    call("POST", "/api/mcp/broker/approve", {"effects": ["reads"]})

    mid = call("POST", "/api/mandates", {"name": "Made-up holdings", "kind": "ongoing", "goal": "read made-up holdings", "needs": [], "area": "default"})["id"]
    call("POST", "/api/mandates/%s/flow/set" % mid, {"segments": [{"id": "t", "input": "tick", "every_minutes": 100000, "weekdays_only": False, "blocks": [
        {"id": "h", "type": "mcp_tool", "settings": {"server": "broker", "tool": "holdings", "arguments": {}}}]}]})
    t0 = time.time()
    items = run_and_wait(mid, 1)
    took = time.time() - t0
    check("a mandate's step calls the tool and is done, without waiting for the open stream to end",
          items[0]["status"] == "done" and "broker.holdings" in notes(items[0]) and took < 7, (items[0]["status"], notes(items[0]), round(took, 1)))
    check("… its session is ended at the server", len(fake.deleted) >= 1, fake.deleted)
    refreshed = [f for f in fake.token_forms if f.get("grant_type") == "refresh_token"]
    items = run_and_wait(mid, 2)
    refreshed2 = [f for f in fake.token_forms if f.get("grant_type") == "refresh_token"]
    check("a short access is renewed with the lasting token, which the service replaces each time", items[0]["status"] == "done" and len(refreshed2) > len(refreshed) >= 1, (items[0]["status"], len(refreshed), len(refreshed2)))

    # A step that names a tool which changes things is refused: only reading tools are called.
    call("POST", "/api/mandates/%s/flow/set" % mid, {"segments": [{"id": "t", "input": "tick", "every_minutes": 100000, "weekdays_only": False, "blocks": [
        {"id": "h", "type": "mcp_tool", "settings": {"server": "broker", "tool": "trade_buy", "arguments": {}}}]}]})
    items = run_and_wait(mid, 3)
    check("a step that names a tool which changes things is refused; the server never gets the call", items[0]["status"] == "failed" and "only the tools that read" in notes(items[0]) and ("tools/call", "trade_buy") not in fake.calls, (items[0]["status"], notes(items[0])))
    call("POST", "/api/mandates/%s/flow/set" % mid, {"segments": [{"id": "t", "input": "tick", "every_minutes": 100000, "weekdays_only": False, "blocks": [
        {"id": "h", "type": "mcp_tool", "settings": {"server": "broker", "tool": "holdings", "arguments": {}}}]}]})

    t = call("POST", "/api/mcp/broker/try", {"tool": "get_security_quote", "arguments": {"isin": "XX0000000001"}})
    bad = call("POST", "/api/mcp/broker/try", {"tool": "trade_buy", "arguments": {}})
    check("trying: a reading tool answers; one that changes things is refused before the server gets it", "positions" in t.get("text", "") and bad.get("status") == 409 and ("tools/call", "trade_buy") not in fake.calls, (t, bad))

    fake.end_all()
    items = run_and_wait(mid, 4)
    check("an access the service withdrew ends the step at once, saying to sign in again", items[0]["status"] == "failed" and "sign in" in notes(items[0]), (items[0]["status"], notes(items[0])))
    tool = next((t for t in call("GET", "/api/tools") if t["id"] == "mcp:broker"), {})
    s, page, st = sign_in("broker", URL)
    items = run_and_wait(mid, 5)
    check("signing in again (Tools) makes it work again", st == {"state": "done"} and items[0]["status"] == "done", (st, items[0]["status"], notes(items[0])))

    fake.deny = True
    s, page, st = sign_in("other", URL)
    check("saying no at the service is said in words", page and "did not allow" in page and st.get("state") == "failed", (page, st))
    fake.deny = False

    import shutil as _sh
    if os.path.exists(CHROME) and _sh.which("node"):
        drv = os.path.join(here, "drv.mjs")
        open(drv, "w").write(DRIVER)
        chrome = spawn([CHROME, "--headless=new", "--remote-debugging-port=9339", "--user-data-dir=" + os.path.join(here, "chrome"), "--no-first-run", "about:blank"], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        try:
            out = subprocess.run(["node", drv, U, URL], capture_output=True, text=True, timeout=120)
            res = json.loads(out.stdout.strip().splitlines()[-1]) if out.stdout.strip() else {"err": out.stderr[-400:]}
        finally:
            stop_group(chrome, 10)
        srv = next((x for x in call("GET", "/api/tools") if x["id"] == "mcp:browser-broker"), {})
        check("in the browser: the dialog (address, name, Add), the service's page in a new tab, back, listed and signed in",
              srv.get("remote", {}).get("signed_in") and not res.get("errs"), (res, srv.get("remote")))
        check("added in Settings: what its tools do is shown at once, with Approve and Not now", "7 tools: 6 only read; 1 changes things there: trade buy" in (res.get("offer") or "").replace("\n", " "), res.get("offer"))
        check("Tools in tabs: Not now, it shows under Waiting for you (the add forms only under Available)", res.get("inWaiting"), {k: res.get(k) for k in ("tabs", "inWaiting")})
        check("tabs and dialogs have their own addresses: ?tab=available became /settings/tools/available, the dialog /settings/tools/available/mcp, its name suggested from the address", res.get("tabPath") == "/settings/tools/available" and res.get("dialogPath") == "/settings/tools/available/mcp" and res.get("suggested") == "local", {k: res.get(k) for k in ("tabPath", "dialogPath", "suggested")})
        call("POST", "/api/mcp/browser-broker/remove", {})
        if res.get("shotTabs"):
            import base64 as _b64
            open(os.path.join(tempfile.gettempdir(), "zetlyn-mcp-tabs.png"), "wb").write(_b64.b64decode(res.pop("shotTabs")))
        if res.get("shot"):
            import base64 as _b64
            open(os.path.join(tempfile.gettempdir(), "zetlyn-mcp-page.png"), "wb").write(_b64.b64decode(res.pop("shot")))
        chat = next((x for x in call("GET", "/api/tools") if x["id"] == "mcp:chat-broker"), {})
        check("from the chat: \"ein MCP Tool mit https://… hinzufügen\" shows the card to add it (no mailbox), a click signs in and adds it, Approve right there approves it",
              res.get("card") and "7 tools: 6 only read; 1 changes things there" in (res.get("chatOfferText") or "").replace("\n", " ") and "Postfach" not in res.get("chatReply", "") and "MCP-Server" in res.get("chatReply", "") and res.get("chatAdded") and chat.get("remote", {}).get("signed_in") and chat.get("approval") == "approved",
              {**{k: res.get(k) for k in ("card", "chatReply", "chatOfferText", "chatAdded", "chatDone")}, "approval": chat.get("approval")})
        check("on its page a reading tool can be tried, shown as structure only (names, types, lengths; no values); tools that change things cannot", "positions: list of 1" in (res.get("tryShape") or "") and "Made-up Fund" not in (res.get("tryShape") or "") and res.get("tryNoChange"), res.get("tryShape"))
        check("each tool says what it takes: names, required, allowed values, pattern; the try field starts with the required ones", all(w in (res.get("argsShown") or "") for w in ("isin required", "pattern ^[A-Z]{2}", "timeframe one of \"1D\", \"1W\", \"1M\", \"1Y\"", '{"isin":"US0378331005","portfolioId":""}')), res.get("argsShown"))
        check("its page is at /settings/tools/mcp/<name>; the older address leads there", res.get("pageName") == "chat-broker" and res.get("oldPath") == "/settings/tools/mcp/chat-broker chat-broker", {k: res.get(k) for k in ("pageName", "oldPath")})
        call("POST", "/api/mcp/chat-broker/remove", {})
    else:
        print("skip  the settings page in a browser (needs Chrome and node)")

    last_refresh = [k for k in fake.refresh]
    call("POST", "/api/mcp/broker/remove", {})
    check("removing the server withdraws its access at the service", fake.revoked and fake.revoked[-1].get("token") in last_refresh, (fake.revoked, last_refresh))
    check("no tool that changes things was ever called", all(n in ("", "holdings", "get_security_quote") for _, n in fake.calls) and ("tools/call", "holdings") in fake.calls, fake.calls)
finally:
    stop_group(inst)
    fake.stop()
    shutil.rmtree(here, ignore_errors=True)

print(f"{sum(results)}/{len(results)} passed")
sys.exit(0 if all(results) else 1)
