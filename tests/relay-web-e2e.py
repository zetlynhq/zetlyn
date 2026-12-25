"""A visitor without an agent asks on a public profile page, in a real browser (headless Chrome), and
gets the answer there (PRODUCT.md §7.4, step 4). Made-up data only; no model needed. Needs
`cargo build --release`, Chrome and node.

A relay on 7610, Alex's Zetlyn (7370) publishes a profile. Chrome opens the page, asks a question;
the browser signs it with its own keys and leaves it at the relay. Checked: the question is sealed
on the relay; Alex's Mac fetches it and it waits for Alex (a stranger's question); nothing comes
back before Alex answers; the answer appears on the page, sealed on the way (only that browser
opens it); after a reload it is still there; the relay holds neither question nor answer."""
import json, os, shutil, subprocess, sys, tempfile, time, urllib.request

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..")
BIN = os.path.join(ROOT, "target", "release", "zetlyn")
CHROME = "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"
SRV, A = "http://127.0.0.1:7610", "http://127.0.0.1:7370"
QUESTION = "Would you give a talk about Zetlyn in March?"
ANSWER = "Gladly: write me the date and the place."

DRIVER = r"""
const [, , cmd, url, arg] = process.argv;
const list = await (await fetch('http://127.0.0.1:9334/json')).json();
const ws = new WebSocket(list.find(t => t.type === 'page').webSocketDebuggerUrl);
let id = 0; const wait = {}; const errs = [];
ws.onmessage = m => { const d = JSON.parse(m.data); if (wait[d.id]) { wait[d.id](d.result); delete wait[d.id]; } if (d.method === 'Runtime.exceptionThrown') errs.push(d.params.exceptionDetails.exception?.description || d.params.exceptionDetails.text); };
await new Promise(r => ws.onopen = r);
const send = (method, params = {}) => new Promise(r => { const i = ++id; wait[i] = r; ws.send(JSON.stringify({ id: i, method, params })); });
const ev = async e => (await send('Runtime.evaluate', { expression: e, awaitPromise: true })).result.value;
await send('Runtime.enable'); await send('Page.enable');
if (cmd === 'ask') {
  await send('Page.navigate', { url }); await new Promise(r => setTimeout(r, 2000));
  await ev(`document.getElementById('qfrom').value = 'Martin (made up)'; document.getElementById('q').value = ${JSON.stringify(arg)}; document.getElementById('qgo').click(); 1`);
  await new Promise(r => setTimeout(r, 3000));
}
if (cmd === 'reload') { await send('Page.navigate', { url }); await new Promise(r => setTimeout(r, 2500)); }
if (cmd === 'wait') { for (let i = 0; i < 9 && !(await ev(`document.getElementById('asked').innerText.includes(${JSON.stringify(arg)})`)); i++) await new Promise(r => setTimeout(r, 5000)); }
console.log(JSON.stringify({ msg: await ev("document.getElementById('qmsg')?.innerText || ''"), asked: await ev("document.getElementById('asked')?.innerText || ''"), form: await ev("!document.getElementById('askform').hidden"), errs }));
ws.close();
"""


def call(base, m, p, b=None, t=120):
    r = urllib.request.Request(base + p, data=None if b is None else json.dumps(b).encode(), method=m, headers={"X-Zetlyn": "1", "Content-Type": "application/json"})
    try:
        return json.loads(urllib.request.urlopen(r, timeout=t).read() or b"null")
    except urllib.error.HTTPError as e:
        return {"status": e.code, "body": e.read().decode(errors="replace")[:300]}


def up(base):
    for _ in range(120):
        time.sleep(0.5)
        try:
            urllib.request.urlopen(base + "/", timeout=2)
            return True
        except urllib.error.HTTPError:
            return True
        except Exception:
            pass
    return False


def relay_bytes(tmp):
    return b"".join(open(os.path.join(dp, f), "rb").read() for dp, _, fs in os.walk(os.path.join(tmp, "relay")) for f in fs)


if not os.access(BIN, os.X_OK) or not os.path.exists(CHROME):
    sys.exit("needs target/release/zetlyn and Google Chrome")
tmp = tempfile.mkdtemp(prefix="zetlyn-relay-web-e2e-")
os.makedirs(os.path.join(tmp, "a"))
driver = os.path.join(tmp, "driver.mjs")
open(driver, "w").write(DRIVER)
procs = [
    subprocess.Popen([BIN, "relay", "7610", os.path.join(tmp, "relay")], cwd=tmp, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, start_new_session=True),
    subprocess.Popen([BIN], cwd=os.path.join(tmp, "a"), env={**os.environ, "ZETLYN_NO_NOTIFY": "1", "ZETLYN_PORT": "7370", "ZETLYN_PORTRAIT_SERVER": SRV}, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, start_new_session=True),
    subprocess.Popen([CHROME, "--headless=new", "--remote-debugging-port=9334", "--user-data-dir=" + os.path.join(tmp, "chrome"), "--no-first-run", "about:blank"], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, start_new_session=True),
]
browser = lambda *a: json.loads(subprocess.run(["node", driver, *a], capture_output=True, text=True, timeout=120).stdout.strip().splitlines()[-1])
res = {}
try:
    # Chrome too: its debugging port can take several seconds (Chrome 159).
    assert up(SRV) and up(A) and up("http://127.0.0.1:9334/json/version"), "did not start"
    time.sleep(2)
    call(A, "POST", "/api/agents/name", {"name": "Alex Example"})
    pid = call(A, "POST", "/api/portraits/new", {"name": "Alex Example", "handle": "alex-example", "audience": "public", "intro": "Ask me about talks.", "server": SRV, "released": [], "at": 0})["id"]
    res["published"] = call(A, "POST", f"/api/portraits/{pid}/publish")
    page = SRV + "/p/alex-example"
    res["asked"] = browser("ask", page, QUESTION)
    res["sealed on the relay"] = QUESTION.encode() not in relay_bytes(tmp) and len(os.listdir(os.path.join(tmp, "relay", "tasks", "alex-example"))) == 1
    res["fetched"] = call(A, "POST", "/api/portraits/fetch")
    xa = next((x for x in call(A, "GET", "/api/agents")["exchanges"] if x["direction"] == "in"), {})
    contact = next((c for c in call(A, "GET", "/api/agents")["contacts"] if c["id"] == xa.get("contact")), {})
    res["at alex"] = {"state": xa.get("state"), "question": QUESTION in (xa.get("text") or ""), "from": "Martin (made up)" in (xa.get("text") or ""), "contact": contact.get("relationship")}
    res["before the answer"] = browser("reload", page)
    res["answer"] = call(A, "POST", f"/api/exchanges/{xa.get('id')}/answer", {"text": ANSWER})
    res["delivered"] = call(A, "POST", "/api/portraits/fetch")
    res["answer sealed on the relay"] = ANSWER.encode() not in relay_bytes(tmp)
    res["page"] = browser("wait", page, ANSWER)
    res["after reload"] = browser("reload", page)
    res["relay holds nothing readable"] = QUESTION.encode() not in relay_bytes(tmp) and ANSWER.encode() not in relay_bytes(tmp)
finally:
    for p in procs:
        p.terminate()
    for p in procs:
        try:
            p.wait(30)
        except Exception:
            p.kill()

checks = [
    ("the profile is published", res["published"].get("ok") is True),
    ("the page offers the question form (WebCrypto works)", res["asked"]["form"] is True),
    ("the browser sent the question", "Sent, sealed" in res["asked"]["msg"] and QUESTION in res["asked"]["asked"]),
    ("no script errors", not res["asked"]["errs"] and not res["page"]["errs"]),
    ("it waits on the relay, sealed", res["sealed on the relay"] is True),
    ("Alex's Mac fetches it", (res["fetched"].get("new") or 0) >= 1),
    ("it waits for Alex: a stranger's question, with the visitor's name", res["at alex"] == {"state": "asks_you", "question": True, "from": True, "contact": "stranger"}),
    ("nothing comes back before Alex answers", "Waiting for Alex Example" in res["before the answer"]["asked"]),
    ("Alex's answer is handed over", res["answer"].get("ok") is True and (res["delivered"].get("answers_sent") or 0) >= 1),
    ("the answer is sealed on the relay", res["answer sealed on the relay"] is True),
    ("the answer appears on the page", ANSWER in res["page"]["asked"]),
    ("it is still there after a reload", ANSWER in res["after reload"]["asked"]),
    ("the relay holds neither question nor answer", res["relay holds nothing readable"] is True),
]
failed = 0
for name, ok in checks:
    print(("ok   " if ok else "FAIL ") + name)
    failed += not ok
if failed:
    print(json.dumps(res, indent=1, ensure_ascii=False, default=str)[:5000])
shutil.rmtree(tmp, ignore_errors=True)
print(f"{len(checks) - failed}/{len(checks)} passed")
sys.exit(1 if failed else 0)
