"""The public agent via the relay (PRODUCT.md §7.4), end to end on this Mac with made-up data only;
no model needed. Builds nothing: run `cargo build --release` first.

A relay on 7620, Alex's Zetlyn (A, 7380) publishes a public profile there, Sam's Zetlyn (B, 7384)
connects to Alex's agent by the profile's card and asks a question. Checked: publishing (another
key cannot take the address, a changed or older copy is refused); the card is Alex's own agent
(same key) with the relay as its address; while A is off the request waits on the relay, sealed;
when A is back it fetches it, and the question waits for Alex (someone not connected: a stranger,
a question only); nothing goes back before Alex answers; the answer reaches B, sealed on the way;
the relay never holds a question, an answer or anything private readable; a forged answer, an
unsigned request and someone else's task are refused; a message left on the page reaches Alex;
withdrawing removes the profile and its tasks."""
import json, os, shutil, subprocess, sys, tempfile, time, urllib.request

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..")
from zproc import BIN, spawn, stop as stop_group, commands
SRV, A, B = "http://127.0.0.1:7620", "http://127.0.0.1:7380", "http://127.0.0.1:7384"
PRIVATE = ["DE89370400440532013000", "DE89 3704", "7.200", "Gehalt", "diabetes", "Metformin"]
QUESTION = "Would you give a talk about Zetlyn in March?"
ANSWER = "Gladly: write me the date and the place."


def call(base, m, p, b=None, t=120, headers=None):
    h = {"X-Zetlyn": "1", "Content-Type": "application/json", **(headers or {})}
    r = urllib.request.Request(base + p, data=None if b is None else (b if isinstance(b, bytes) else json.dumps(b).encode()), method=m, headers=h)
    try:
        return json.loads(urllib.request.urlopen(r, timeout=t).read() or b"null")
    except urllib.error.HTTPError as e:
        body = e.read().decode(errors="replace")
        try:
            return {"status": e.code, "body": json.loads(body)}
        except Exception:
            return {"status": e.code, "body": body}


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


def start(name, port, tmp):
    return spawn([BIN], cwd=os.path.join(tmp, name), env={**os.environ, "ZETLYN_NO_NOTIFY": "1", "ZETLYN_PORT": str(port), "ZETLYN_PORTRAIT_SERVER": SRV}, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)


def stop(p):
    stop_group(p, 30)


if not os.path.isfile(BIN):
    sys.exit("build first: cargo build --release")
tmp = tempfile.mkdtemp(prefix="zetlyn-relay-e2e-")
os.makedirs(os.path.join(tmp, "a")); os.makedirs(os.path.join(tmp, "b"))
relay = spawn([BIN, "relay", "7620", os.path.join(tmp, "relay")], cwd=tmp, env={**os.environ, "ZETLYN_RELAY_TEST_HTTP": "1"}, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
# Alex's own website (M5): serves the file that proves the profile is Alex's.
import http.server, socketserver, threading
SITE = {"txt": ""}
class Site(http.server.BaseHTTPRequestHandler):
    def log_message(self, *a): pass
    def do_GET(self):
        ok = self.path == "/.well-known/zetlyn-agent.txt"
        b = SITE["txt"].encode() if ok else b""
        self.send_response(200 if ok else 404); self.send_header("Content-Length", str(len(b))); self.end_headers(); self.wfile.write(b)
socketserver.ThreadingTCPServer.allow_reuse_address = True
threading.Thread(target=socketserver.ThreadingTCPServer(("127.0.0.1", 7626 + 30), Site).serve_forever, daemon=True).start()
pa, pb = start("a", 7380, tmp), start("b", 7384, tmp)
res = {}
try:
    assert up(SRV) and up(A) and up(B), "did not start"
    call(A, "POST", "/api/agents/name", {"name": "Alex Example"})
    call(B, "POST", "/api/agents/name", {"name": "Sam"})
    zet = call(A, "POST", "/api/world/add", {"kind": "project", "name": "Zetlyn", "note": "I build Zetlyn, a personal agent that runs on your own Mac.", "area": "default"})["id"]
    bank = call(A, "POST", "/api/world/add", {"kind": "asset", "name": "Salary account", "note": "Gehalt 7.200 EUR netto auf DE89 3704 0044 0532 0130 00. Takes Metformin for diabetes.", "area": "default"})["id"]
    base = {"name": "Alex Example", "handle": "alex-example", "audience": "public", "intro": "I build Zetlyn. Ask me about talks and collaborations.", "server": SRV, "released": [{"kind": "thing", "id": zet}], "at": 0}
    pid = call(A, "POST", "/api/portraits/new", base).get("id")
    res["findings (private)"] = sorted({f["what"] for f in call(A, "POST", f"/api/portraits/{call(A, 'POST', '/api/portraits/new', {**base, 'handle': 'alex-private', 'released': [{'kind': 'thing', 'id': bank}]}).get('id')}/check")["findings"]})
    res["published"] = call(A, "POST", f"/api/portraits/{pid}/publish")
    # Another key cannot take the address; a changed or older copy is refused.
    pidb = call(B, "POST", "/api/portraits/new", {**base, "name": "Impostor", "released": []}).get("id")
    res["impostor"] = call(B, "POST", f"/api/portraits/{pidb}/publish")
    stored = json.load(open(os.path.join(tmp, "relay", "portraits", "alex-example.json")))
    changed = json.loads(json.dumps(stored)); changed["snapshot"]["intro"] += " I live at Hauptstr. 1."; changed["snapshot"]["published_at"] += 10
    res["changed copy"] = call(SRV, "POST", "/api/portraits", changed)
    res["older copy"] = call(SRV, "POST", "/api/portraits", stored)
    res["directory"] = [p["handle"] for p in call(SRV, "GET", "/api/portraits?q=talks")]
    # The card: Alex's own agent (the same key), reachable at the relay.
    res["card"] = call(B, "POST", "/api/agents/preview", {"url": SRV + "/p/alex-example"})
    res["alex fingerprint"] = call(A, "GET", "/api/agents")["me"]["fingerprint"]
    cid = call(B, "POST", "/api/agents/connect", {"url": SRV + "/p/alex-example", "relationship": "other"}).get("id")
    # Alex's Mac is off: Sam asks; the request waits on the relay, sealed.
    stop(pa)
    ask = call(B, "POST", f"/api/agents/{cid}/ask", {"purpose": "question", "text": QUESTION})
    res["asked while off"] = ask
    xb = ask.get("exchange")
    res["waits on the relay, sealed"] = len(os.listdir(os.path.join(tmp, "relay", "tasks", "alex-example"))) == 1 and QUESTION.encode() not in relay_bytes(tmp)
    # Alex's Mac is back: it fetches the request; it waits for Alex.
    pa = start("a", 7380, tmp)
    assert up(A), "A did not start again"
    res["fetched"] = call(A, "POST", "/api/portraits/fetch")
    ag = call(A, "GET", "/api/agents")
    xa = next((x for x in ag["exchanges"] if x["direction"] == "in"), {})
    res["at alex"] = {"state": xa.get("state"), "text": xa.get("text"), "contact": next((c["relationship"] for c in ag["contacts"] if c["id"] == xa.get("contact")), None)}
    res["the request has left the relay"] = QUESTION.encode() not in relay_bytes(tmp) and b'"sealed"' not in relay_bytes(tmp)
    # Nothing goes back before Alex answers.
    time.sleep(35)
    res["sam before alex answers"] = next((x["state"] for x in call(B, "GET", "/api/agents")["exchanges"] if x["id"] == xb), None)
    # Alex answers; the answer goes to the relay sealed, and reaches Sam.
    res["answer"] = call(A, "POST", f"/api/exchanges/{xa.get('id')}/answer", {"text": ANSWER})
    res["delivered"] = call(A, "POST", "/api/portraits/fetch")
    res["answer sealed on the relay"] = ANSWER.encode() not in relay_bytes(tmp)
    got = {}
    for _ in range(9):
        time.sleep(10)
        got = next((x for x in call(B, "GET", "/api/agents")["exchanges"] if x["id"] == xb), {})
        if got.get("state") == "answered":
            break
    res["sam got"] = {"state": got.get("state"), "answer": got.get("answer")}
    res["the answer has left the relay"] = ANSWER.encode() not in relay_bytes(tmp) and all(json.load(open(os.path.join(dp, f))).get("result") in ("", None) for dp, _, fs in os.walk(os.path.join(tmp, "relay", "tasks")) for f in fs)
    # Refused: an answer not signed by Alex, a request without a signature, someone else's task.
    task_id = os.listdir(os.path.join(tmp, "relay", "tasks", "alex-example"))[0][:-5]
    res["forged answer"] = call(SRV, "POST", "/api/portraits/alex-example/tasks/answer", {"id": task_id, "state": "TASK_STATE_COMPLETED", "sealed": "x", "time": int(time.time() * 1000), "signature": "AAAA"})
    res["unsigned request"] = call(SRV, "POST", "/p/alex-example/a2a", {"jsonrpc": "2.0", "id": 1, "method": "SendMessage", "params": {"message": {"role": "ROLE_USER", "messageId": "m1", "parts": [{"text": "hi"}]}}})
    res["someone else's task"] = call(SRV, "POST", "/p/alex-example/a2a", {"jsonrpc": "2.0", "id": 2, "method": "GetTask", "params": {"id": task_id}}, headers={"X-Zetlyn-Agent-Key": "AAAA", "X-Zetlyn-Agent-Time": str(int(time.time())), "X-Zetlyn-Agent-Signature": "AAAA"})
    # A message on the page reaches Alex (sealed on the way).
    res["message"] = call(SRV, "POST", "/p/alex-example/message", {"from": "Martin (made up)", "text": "Can we meet for coffee?"})
    res["message sealed"] = b"coffee" not in relay_bytes(tmp)
    call(A, "POST", "/api/portraits/fetch")
    res["message at alex"] = "portrait_message" in json.dumps(call(A, "GET", "/api/situation"))
    res["private on the relay"] = [p for p in PRIVATE if p.encode() in relay_bytes(tmp)]
    res["page shows the released fact"] = b"I build Zetlyn, a personal agent" in urllib.request.urlopen(SRV + "/p/alex-example").read()
    # A domain that proves who this is (M5): only when its file names the agent's key.
    key = call(A, "GET", "/api/portraits")["key"]
    SITE["txt"] = "someone-else-key\n"
    call(A, "POST", f"/api/portraits/{pid}", {**base, "domain": "127.0.0.1:7656"})
    res["domain unproved"] = call(A, "POST", f"/api/portraits/{pid}/publish").get("domain_proved")
    res["no badge"] = next((p.get("verified") for p in call(SRV, "GET", "/api/portraits?q=talks") if p["handle"] == "alex-example"), "missing")
    SITE["txt"] = "zetlyn-agent: " + key + "\n"
    time.sleep(1.1)
    res["domain proved"] = call(A, "POST", f"/api/portraits/{pid}/publish").get("domain_proved")
    res["badge"] = next((p.get("verified") for p in call(SRV, "GET", "/api/portraits?q=talks") if p["handle"] == "alex-example"), {})
    res["badge on the page"] = "✓ 127.0.0.1:7656" in urllib.request.urlopen(SRV + "/agents").read().decode()
    res["withdraw"] = call(A, "POST", f"/api/portraits/{pid}/withdraw")
    res["after withdraw"] = {"page": call(SRV, "GET", "/p/alex-example/.well-known/agent-card.json").get("status"), "tasks": os.path.exists(os.path.join(tmp, "relay", "tasks", "alex-example"))}
finally:
    for p in (relay, pa, pb):
        stop(p)

checks = [
    ("a private draft's check names what looks private", {"an account number (IBAN)", "health"} <= set(res.get("findings (private)", []))),
    ("the profile is published", res["published"].get("ok") is True),
    ("another key cannot take the address", res["impostor"].get("status") == 409),
    ("a changed copy is refused", res["changed copy"].get("status") == 400),
    ("an older copy is refused", res["older copy"].get("status") == 409),
    ("found in the directory", "alex-example" in res["directory"]),
    ("the card is Alex's own agent at the relay", res["card"].get("fingerprint") == res["alex fingerprint"] and res["card"].get("endpoint", "").endswith("/p/alex-example/a2a")),
    ("Sam can ask while Alex's Mac is off", res["asked while off"].get("ok") is True),
    ("the request waits on the relay, sealed", res["waits on the relay, sealed"] is True),
    ("Alex's Mac fetches it when it is back", (res["fetched"].get("new") or 0) >= 1),
    ("it waits for Alex: a stranger's question", res["at alex"] == {"state": "asks_you", "text": QUESTION, "contact": "stranger"}),
    ("the request has left the relay", res["the request has left the relay"] is True),
    ("nothing goes back before Alex answers", res["sam before alex answers"] == "waiting"),
    ("Alex's answer is handed over", res["answer"].get("ok") is True and (res["delivered"].get("answers_sent") or 0) >= 1),
    ("the answer is sealed on the relay", res["answer sealed on the relay"] is True),
    ("Sam gets the answer", res["sam got"] == {"state": "answered", "answer": ANSWER}),
    ("the answer has left the relay once fetched", res["the answer has left the relay"] is True),
    ("a forged answer is refused", res["forged answer"].get("status") == 401),
    ("an unsigned request is refused", "error" in res["unsigned request"]),
    ("someone else's task is refused", "error" in res["someone else's task"]),
    ("a message on the page is taken, sealed", res["message"].get("ok") is True and res["message sealed"] is True),
    ("it reaches Alex", res["message at alex"] is True),
    ("nothing private ever lies on the relay", res["private on the relay"] == []),
    ("the page shows what Alex released, as text", res["page shows the released fact"] is True),
    ("a domain whose file does not name the key proves nothing", res["domain unproved"] is False and res["no badge"] is None),
    ("a domain whose file names the agent's key proves it: ✓ in the directory", res["domain proved"] is True and (res["badge"] or {}).get("domain") == "127.0.0.1:7656" and res["badge on the page"] is True),
    ("withdrawn means gone, tasks too", res["withdraw"].get("ok") is True and res["after withdraw"] == {"page": 404, "tasks": False}),
]
failed = 0
for name, ok in checks:
    print(("ok   " if ok else "FAIL ") + name)
    failed += not ok
if failed:
    print(json.dumps(res, indent=1, ensure_ascii=False, default=str)[:6000])
shutil.rmtree(tmp, ignore_errors=True)
print(f"{len(checks) - failed}/{len(checks)} passed")
sys.exit(1 if failed else 0)
