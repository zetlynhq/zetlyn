#!/usr/bin/env python3
"""Shared matters in a family (MILESTONE.md M3 3.2a), end to end on this computer with made-up people
only: a relay (`zetlyn relay`), Alex's Zetlyn who makes the matter, Sam's Zetlyn who joins with the
link, and Kim without Zetlyn, whose browser this test plays exactly as the page /s/ does (changes
sealed with the link's key, signed with Kim's own Ed25519 key). Builds nothing: run `cargo build
--release` and `./get-kernable.sh` first. Stops what it started, removes its folders.

    python3 tests/shared-e2e.py     ports 7626 (relay), 7420 (Alex), 7422 (Sam)

Checks: a matter has a link with its key after # only; the relay keeps nothing readable; Kim's
browser opens it and verifies Alex's signatures; everyone may change everything and each change
shows who made it; Sam's Zetlyn joins with the link and holds the whole matter; a change whose
signature does not hold, or that is not sealed with the key, is not taken; the others' changes come
to Today for the briefing; the page is served under a strict content policy; leaving keeps the
others' copies; the maker deletes it for everyone; attacks on the relay are refused. Documents (3.2b): encrypted
before they leave, opened and checked by members, always a download in Zetlyn, a changed one refused,
removed for everyone, none over 10 MB. Reminders and invitations (3.2c): my tasks and the dates on
Today, others' tasks for the maker with a text to send, Done and Got it; a connected agent invited
through A2A joins only by its person's click."""
import base64, json, os, shutil, subprocess, sys, tempfile, time, urllib.request

from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PrivateKey, Ed25519PublicKey
from cryptography.hazmat.primitives.ciphers.aead import AESGCM
from cryptography.hazmat.primitives import serialization

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from zproc import BIN, spawn, stop as stop_group

R, A, B = "http://127.0.0.1:7626", "http://127.0.0.1:7420", "http://127.0.0.1:7422"
checks = []


def check(name, ok, detail=""):
    checks.append(bool(ok))
    print(("ok   " if ok else "FAIL ") + name + ("" if ok else " " + json.dumps(detail, default=str, ensure_ascii=False)[:900]), flush=True)


def req(base, m, p, b=None):
    r = urllib.request.Request(base + p, data=None if b is None else json.dumps(b).encode(), method=m, headers={"X-Zetlyn": "1", "Content-Type": "application/json"})
    try:
        return json.loads(urllib.request.urlopen(r, timeout=60).read() or b"null")
    except urllib.error.HTTPError as e:
        return {"status": e.code, "error": e.read().decode()[:300]}


b64 = lambda b: base64.urlsafe_b64encode(b).decode().rstrip("=")
unb64 = lambda s: base64.urlsafe_b64decode(s + "=" * (-len(s) % 4))
signed = lambda o: "zetlyn shared v1\n%s\n%s\n%s\n%s\n%s\n%s\n%s" % (o["op"], o["at"], o["by"]["name"], o["item"], o["kind"], 1 if o["del"] else 0, o["body"])


class Browser:
    """Kim's browser, as /s/ works."""
    def __init__(self, link, name):
        self.id, key = link.split("#")[1].split(".")
        self.key = unb64(key)
        self.sk = Ed25519PrivateKey.generate()
        self.pub = b64(self.sk.public_key().public_bytes(serialization.Encoding.Raw, serialization.PublicFormat.Raw))
        self.name = name

    def ops(self):
        d = req(R, "GET", "/api/sm/%s/ops?from=0" % self.id)
        out = []
        for x in d.get("ops", []):
            b = unb64(x["sealed"])
            try:
                o = json.loads(AESGCM(self.key).decrypt(b[:12], b[12:], None))
                Ed25519PublicKey.from_public_bytes(unb64(o["by"]["key"])).verify(unb64(o["sig"]), signed(o).encode())
                o["ok"] = True
            except Exception:
                o = {"ok": False}
            out.append(o)
        return out

    def change(self, item, kind, body, delete=False, sign_as=None):
        o = {"v": 1, "op": b64(os.urandom(12)), "at": int(time.time() * 1000), "by": {"name": self.name, "key": self.pub}, "item": item, "kind": kind, "del": delete, "body": json.dumps(body)}
        o["sig"] = b64((sign_as or self.sk).sign(signed(o).encode()))
        iv = os.urandom(12)
        return req(R, "POST", "/api/sm/%s/ops" % self.id, {"sealed": b64(iv + AESGCM(self.key).encrypt(iv, json.dumps(o).encode(), None))})


def things(m, kind):
    return [t for t in m.get("things", []) if t["kind"] == kind]


def relay_bytes(tmp):
    return b"".join(open(os.path.join(dp, f), "rb").read() for dp, _, fs in os.walk(os.path.join(tmp, "relay")) for f in fs)


def start(here, port, kport):
    os.makedirs(here)
    return spawn([BIN], cwd=here, env={**os.environ, "ZETLYN_NO_NOTIFY": "1", "ZETLYN_PORT": str(port), "ZETLYN_KERNEL_UI": str(kport), "ZETLYN_RELAY_URL": R}, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)


if not os.path.isfile(BIN):
    sys.exit("build first: cargo build --release")
tmp = tempfile.mkdtemp(prefix="zetlyn-shared-e2e-")
relay = spawn([BIN, "relay", "7626", os.path.join(tmp, "relay")], cwd=tmp, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
alex = start(os.path.join(tmp, "a"), 7420, 7421)
sam = start(os.path.join(tmp, "b"), 7422, 7423)
try:
    for base in (A, B):
        for _ in range(120):
            time.sleep(0.5)
            try:
                urllib.request.urlopen(base + "/api/overview", timeout=2); break
            except Exception:
                pass
    m = req(A, "POST", "/api/shared", {"title": "Made-up moving house", "name": "Alex"})
    link, mid = m.get("link", ""), m.get("id", "")
    check("made: a link with its key only after #", link.startswith(R + "/s/#") and m.get("title") == "Made-up moving house" and m.get("maker") is True, m)
    req(A, "POST", "/api/shared/%s/change" % mid, {"kind": "date", "set": {"title": "Removal van", "day": "2027-03-14", "time": "08:00"}})
    m = req(A, "POST", "/api/shared/%s/change" % mid, {"kind": "task", "set": {"title": "Pack the kitchen", "who": "Kim", "due": "2027-03-10"}})
    req(A, "POST", "/api/shared/%s/change" % mid, {"kind": "note", "set": {"text": "Keys are with the made-up neighbour"}})
    check("a date with a day is needed", req(A, "POST", "/api/shared/%s/change" % mid, {"kind": "date", "set": {"title": "x"}}).get("status") == 400)
    raw = relay_bytes(tmp)
    check("the relay keeps nothing readable: no title, date, task, name or note", raw and not any(w in raw for w in (b"moving", b"Removal", b"2027-03-14", b"Pack the kitchen", b"Alex", b"neighbour")), len(raw))
    with urllib.request.urlopen(R + "/s/") as f:
        csp, html = f.headers.get("Content-Security-Policy", ""), f.read().decode()
    check("the page: a strict content policy, and who may change it said plainly", "default-src 'none'" in csp and "Whoever has the link can read and change it" in html, csp)

    kim = Browser(link, "Kim")
    ops = kim.ops()
    check("Kim's browser opens it and verifies Alex's signatures", len(ops) == 4 and all(o["ok"] for o in ops) and {o["kind"] for o in ops} == {"title", "date", "task", "note"}, ops)
    task_id = next(o["item"] for o in ops if o["kind"] == "task")
    kim.change(task_id, "task", {"title": "Pack the kitchen", "who": "Kim", "due": "2027-03-10", "done": True})
    kim.change(b64(os.urandom(9)), "note", {"text": "I can bring boxes"})
    m = req(A, "GET", "/api/shared/" + mid)
    t = things(m, "task")[0]
    check("everyone may change everything: Kim ticked Alex's task done", t["fields"]["done"] is True and t["by"] == "Kim", t)
    check("… and each change shows who made it", any(e["by"] == "Kim" and "I can bring boxes" in e["body"] for e in m.get("log", [])), m.get("log"))

    for done in (False, True, False):
        req(A, "POST", "/api/shared/%s/change" % mid, {"item": task_id, "kind": "task", "set": {"title": "Pack the kitchen", "who": "Kim", "due": "2027-03-10", "done": done}})
    check("quick changes to the same thing keep their order: the last one wins", things(req(A, "GET", "/api/shared/" + mid), "task")[0]["fields"]["done"] is False)
    req(A, "POST", "/api/shared/%s/change" % mid, {"item": task_id, "kind": "task", "set": {"title": "Pack the kitchen", "who": "Kim", "due": "2027-03-10", "done": True}})
    j = req(B, "POST", "/api/shared/join", {"link": link, "name": "Sam"})
    check("Sam's Zetlyn joins with the link and holds the whole matter", j.get("title") == "Made-up moving house" and len(j.get("things", [])) == 4 and j.get("maker") is False, j)
    check("a link that is not one is refused", req(B, "POST", "/api/shared/join", {"link": "https://zetlyn.com/s/#nope.nope", "name": "Sam"}).get("status") == 400)
    date_id = things(j, "date")[0]["id"]
    req(B, "POST", "/api/shared/%s/change" % mid, {"item": date_id, "kind": "date", "set": {"title": "Removal van", "day": "2027-03-15", "time": "09:00"}})
    kim.change(task_id, "task", {"title": "Pack the kitchen", "who": "Kim", "done": False}, sign_as=Ed25519PrivateKey.generate())
    req(R, "POST", "/api/sm/%s/ops" % mid, {"sealed": b64(os.urandom(120))})
    m = req(A, "GET", "/api/shared/" + mid)
    check("Sam moved the date; Alex sees it", things(m, "date")[0]["fields"]["day"] == "2027-03-15" and things(m, "date")[0]["by"] == "Sam", things(m, "date"))
    check("a forged change and one not sealed with the key are not taken", things(m, "task")[0]["fields"]["done"] is True and m.get("refused") == 2, {"task": things(m, "task"), "refused": m.get("refused")})
    kim.change(b64(os.urandom(9)), "note", {"text": "Van booked"})
    req(A, "POST", "/api/shared/%s/sync" % mid, {})
    need = [n for n in req(A, "GET", "/api/needs") if n["kind"] == "shared"]
    check("the others' changes come to Today for the briefing", len(need) == 1 and "Kim" in need[0]["detail"], need)
    req(A, "GET", "/api/shared/" + mid)
    check("… until Alex looked", not [n for n in req(A, "GET", "/api/needs") if n["kind"] == "shared"])

    # Documents (3.2b).
    def upload(base, name, data):
        r = urllib.request.Request(base + "/api/shared/%s/doc" % mid, data=data, method="POST", headers={"X-Zetlyn": "1", "Content-Type": "application/pdf", "X-Name": name})
        try:
            return json.loads(urllib.request.urlopen(r, timeout=60).read())
        except urllib.error.HTTPError as e:
            return {"status": e.code, "error": e.read().decode()[:200]}
    contract = b"%PDF-1.4 made-up rental contract for the new flat " + os.urandom(2000)
    d = upload(A, "rental-contract.pdf", contract)
    check("a document added by Alex, encrypted before it leaves", any(t["kind"] == "doc" and t["fields"]["name"] == "rental-contract.pdf" for t in d.get("things", [])) and b"rental contract" not in relay_bytes(tmp), d.get("error"))
    doc_op = next(o for o in kim.ops() if o.get("kind") == "doc")
    body = json.loads(doc_op["body"])
    with urllib.request.urlopen(R + "/api/sm/%s/files/%s" % (mid, body["file"])) as f:
        sealed = f.read()
    plain = AESGCM(kim.key).decrypt(sealed[:12], sealed[12:], None)
    import hashlib
    check("Kim's browser fetches it, opens it with the link's key, and it matches", plain == contract and hashlib.sha256(plain).hexdigest() == body["sha"])
    photo = b"made-up photo of the boxes " + os.urandom(3000)
    iv = os.urandom(12)
    r = urllib.request.Request(R + "/api/sm/%s/files" % mid, data=iv + AESGCM(kim.key).encrypt(iv, photo, None), method="POST", headers={"Content-Type": "application/octet-stream"})
    fid = json.loads(urllib.request.urlopen(r).read())["file"]
    doc_id = b64(os.urandom(9))
    kim.change(doc_id, "doc", {"name": "boxes.jpg", "size": len(photo), "type": "image/jpeg", "file": fid, "sha": hashlib.sha256(photo).hexdigest()})
    req(A, "POST", "/api/shared/%s/sync" % mid, {})
    with urllib.request.urlopen(A + "/api/shared/%s/doc/%s" % (mid, doc_id)) as f:
        got, hd = f.read(), {k.lower(): v for k, v in f.headers.items()}
    check("Alex downloads Kim's document: the same bytes, always as a download", got == photo and "attachment" in hd.get("content-disposition", "") and hd.get("content-type") == "application/octet-stream" and hd.get("x-content-type-options") == "nosniff", hd)
    fpath = os.path.join(tmp, "relay", "shared", mid, "files", fid)
    bad_bytes = bytearray(open(fpath, "rb").read()); bad_bytes[40] ^= 1
    open(fpath, "wb").write(bytes(bad_bytes))
    try:
        urllib.request.urlopen(A + "/api/shared/%s/doc/%s" % (mid, doc_id)); tampered = False
    except urllib.error.HTTPError as e:
        tampered = e.code == 502
    check("a document changed at the relay is refused, not handed out", tampered)
    req(A, "POST", "/api/shared/%s/doc/%s/remove" % (mid, doc_id), {})
    check("removed for everyone: gone from the matter and from the relay", not os.path.exists(fpath) and not any(t["id"] == doc_id for t in req(A, "GET", "/api/shared/" + mid)["things"]))
    big = urllib.request.Request(R + "/api/sm/%s/files" % mid, data=os.urandom(11 * 1024 * 1024), method="POST", headers={"Content-Type": "application/octet-stream"})
    try:
        urllib.request.urlopen(big); big_ok = False
    except urllib.error.HTTPError as e:
        big_ok = e.code in (400, 413)
    except Exception:
        big_ok = True
    check("a document over 10 MB is refused", big_ok)
    # Reminders (3.2c).
    import datetime
    day = lambda n: (datetime.date.today() + datetime.timedelta(days=n)).isoformat()
    req(A, "POST", "/api/shared/%s/change" % mid, {"kind": "task", "set": {"title": "Cancel the internet", "who": "Alex", "due": day(1)}})
    req(A, "POST", "/api/shared/%s/change" % mid, {"kind": "task", "set": {"title": "Return the keys", "who": "Kim", "due": day(-1)}})
    req(A, "POST", "/api/shared/%s/change" % mid, {"kind": "date", "set": {"title": "Electrician", "day": day(1), "time": "09:00"}})
    req(A, "POST", "/api/shared/%s/change" % mid, {"kind": "task", "set": {"title": "Paint the hall", "who": "Alex", "due": day(9)}})
    due = {n["title"].split(": ", 1)[1]: n for n in req(A, "GET", "/api/situation")["needs"] if n["kind"] == "shared_due"}
    check("Today: my task close to its day, and the date tomorrow; not what is far off", "Cancel the internet" in due and "Electrician" in due and not any("Paint" in k for k in due), list(due))
    kimtask = next((n for k, n in due.items() if k.startswith("Return the keys")), {})
    check("… and for the maker, another member's task left undone, with a reminder to send", kimtask.get("refs", {}).get("theirs") is True and link in kimtask["refs"]["text"] and "Hi Kim" in kimtask["refs"]["text"], kimtask)
    mine = due["Cancel the internet"]["refs"]
    req(A, "POST", "/api/shared/%s/done" % mid, {"item": mine["item"]})
    req(A, "POST", "/api/shared/%s/reminded" % mid, {"key": due["Electrician"]["refs"]["key"]})
    left = [n["title"] for n in req(A, "GET", "/api/situation")["needs"] if n["kind"] == "shared_due"]
    check("Done ticks it for everyone; Got it: not again", not any("Cancel the internet" in t or "Electrician" in t for t in left) and any(o.get("kind") == "task" and '"done": true' in o.get("body", "").replace('":true', '": true') and "Cancel the internet" in o.get("body", "") for o in kim.ops()), left)
    s_due = [n["title"] for n in req(B, "GET", "/api/situation")["needs"] if n["kind"] == "shared_due"]
    check("Sam (not the maker) is not asked about Kim's task", not any("Return the keys" in t for t in s_due), s_due)

    # Inviting a connected agent (3.2c, A2A purpose "shared_matter").
    req(A, "POST", "/api/agents/name", {"name": "Alex-test"}); req(B, "POST", "/api/agents/name", {"name": "Sam-test"})
    sid = req(A, "POST", "/api/agents/connect", {"url": B, "relationship": "family"}).get("id")
    req(B, "POST", "/api/agents/connect", {"url": A, "relationship": "family"})
    m2 = req(A, "POST", "/api/shared", {"title": "Made-up Grandma's 80th", "name": "Alex"})
    inv = req(A, "POST", "/api/shared/%s/invite" % m2["id"], {"contact": sid})
    time.sleep(1)
    ask = next((n for n in req(B, "GET", "/api/situation")["needs"] if n["kind"] == "agent" and n["refs"].get("purpose") == "shared_matter"), None)
    check("Sam's Zetlyn shows the invitation, with the matter's link", inv.get("ok") and ask and ask["refs"]["link"] == m2["link"] and ask["refs"]["what"] == "Made-up Grandma's 80th", ask or inv)
    check("… and joins nothing by itself", not any(x["id"] == m2["id"] for x in req(B, "GET", "/api/shared")["matters"]))
    j2 = req(B, "POST", "/api/shared/join", {"link": ask["refs"]["link"], "name": "Sam"}) if ask else {}
    req(B, "POST", "/api/exchanges/%s/answer" % ask["refs"]["exchange"], {"text": "Joined."}) if ask else None
    ans = []
    for _ in range(45):  # answers to what you asked are fetched every 30 seconds
        ans = [n for n in req(A, "GET", "/api/needs") if n["kind"] == "agent_answer"]
        if ans: break
        time.sleep(1)
    check("Sam joins with his click; Alex hears it", j2.get("title") == "Made-up Grandma's 80th" and any("Joined" in n["detail"] for n in ans), {"join": j2.get("title"), "answers": ans})
    req(B, "POST", "/api/shared/%s/remove" % mid, {})
    check("Sam leaves: his copy goes, the matter stays for the others", not any(x["id"] == mid for x in req(B, "GET", "/api/shared")["matters"]) and len(kim.ops()) >= 8)
    bad = {
        "an oversized change": req(R, "POST", "/api/sm/%s/ops" % mid, {"sealed": b64(os.urandom(9000))}).get("status") in (400, 413),
        "a malformed id": req(R, "POST", "/api/sm", {"id": "../x", "token_hash": "a" * 64}).get("status") == 400,
        "a change to no matter": req(R, "POST", "/api/sm/%s/ops" % b64(os.urandom(16)), {"sealed": b64(os.urandom(80))}).get("status") == 404,
        "deleting without the maker's token": req(R, "POST", "/api/sm/%s/delete" % mid, {"token": "guess"}).get("status") == 401,
    }
    check("attacks on the relay's shared matters are refused", all(bad.values()), {k: v for k, v in bad.items() if not v})
    req(A, "POST", "/api/shared/%s/remove" % mid, {})
    check("the maker deletes it for everyone: the link shows nothing", req(R, "GET", "/api/sm/%s/ops" % mid).get("status") == 404 and not any(x["id"] == mid for x in req(A, "GET", "/api/shared")["matters"]))
finally:
    for p in (alex, sam, relay):
        stop_group(p, 20)
    shutil.rmtree(tmp, ignore_errors=True)

print(f"{sum(checks)}/{len(checks)} passed")
sys.exit(0 if all(checks) else 1)
