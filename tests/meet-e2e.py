#!/usr/bin/env python3
"""Finding a time with people who have no Zetlyn (MILESTONE.md M3 3.1), end to end on this computer
with made-up people only: a relay (`zetlyn relay`) and a throwaway Zetlyn; this test plays the
invitees' browsers exactly as the page /t/ does (the invitation opened with the key in the link's
fragment, answers sealed "web1" to the invitation's key). Builds nothing: run `cargo build --release`
and `./get-kernable.sh` first. Stops what it started, removes its folders.

    python3 tests/meet-e2e.py     ports 7622 (relay), 7416 (Zetlyn)

Checks: an invitation needs a title, your name and times; the link carries its key only after #;
the relay keeps nothing readable (no title, no time, no name, no note); the page is served under a
strict content policy; invitees open it with the link's key; answers come in, a changed answer
replaces the earlier one, a forged one is dropped; Today names the best time; only the inviter's
token takes answers; you fix the time and the page shows it, opened with the link's key; withdrawn,
the link shows nothing; attacks on the relay's invitations are refused."""
import base64, json, os, shutil, subprocess, sys, tempfile, time, urllib.request

from cryptography.hazmat.primitives.asymmetric.x25519 import X25519PrivateKey, X25519PublicKey
from cryptography.hazmat.primitives.ciphers.aead import AESGCM
from cryptography.hazmat.primitives import hashes, serialization

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from zproc import BIN, spawn, stop as stop_group

R = "http://127.0.0.1:7622"
U = "http://127.0.0.1:7416"
checks = []


def check(name, ok, detail=""):
    checks.append(bool(ok))
    print(("ok   " if ok else "FAIL ") + name + ("" if ok else " " + json.dumps(detail, default=str, ensure_ascii=False)[:900]), flush=True)


def req(base, m, p, b=None, headers=False):
    r = urllib.request.Request(base + p, data=None if b is None else json.dumps(b).encode(), method=m, headers={"X-Zetlyn": "1", "Content-Type": "application/json"})
    try:
        with urllib.request.urlopen(r, timeout=60) as f:
            body = f.read()
            return (json.loads(body or b"null"), dict(f.headers)) if headers else json.loads(body or b"null")
    except urllib.error.HTTPError as e:
        out = {"status": e.code, "error": e.read().decode()[:300]}
        return (out, {}) if headers else out


call = lambda m, p, b=None: req(U, m, p, b)
b64 = lambda b: base64.urlsafe_b64encode(b).decode().rstrip("=")
unb64 = lambda s: base64.urlsafe_b64decode(s + "=" * (-len(s) % 4))


def open_sym(key, sealed):
    b = unb64(sealed)
    return json.loads(AESGCM(key).decrypt(b[:12], b[12:], None))


def seal_web(to_b64, text):
    """As the page does: X25519 with a fresh key, SHA-256 of label ‖ shared ‖ epk ‖ to, AES-256-GCM."""
    to = unb64(to_b64)
    eph = X25519PrivateKey.generate()
    epk = eph.public_key().public_bytes(serialization.Encoding.Raw, serialization.PublicFormat.Raw)
    shared = eph.exchange(X25519PublicKey.from_public_bytes(to))
    h = hashes.Hash(hashes.SHA256())
    for part in (b"zetlyn web answer v1\0", shared, epk, to):
        h.update(part)
    iv = os.urandom(12)
    return b64(epk + iv + AESGCM(h.finalize()).encrypt(iv, text.encode(), None))


def relay_bytes(tmp):
    return b"".join(open(os.path.join(dp, f), "rb").read() for dp, _, fs in os.walk(os.path.join(tmp, "relay")) for f in fs)


if not os.path.isfile(BIN):
    sys.exit("build first: cargo build --release")
tmp = tempfile.mkdtemp(prefix="zetlyn-meet-e2e-")
os.makedirs(os.path.join(tmp, "z"))
relay = spawn([BIN, "relay", "7622", os.path.join(tmp, "relay")], cwd=tmp, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
inst = spawn([BIN], cwd=os.path.join(tmp, "z"), env={**os.environ, "ZETLYN_NO_NOTIFY": "1", "ZETLYN_PORT": "7416", "ZETLYN_KERNEL_UI": "7417", "ZETLYN_RELAY_URL": R}, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
try:
    for _ in range(120):
        time.sleep(0.5)
        try:
            urllib.request.urlopen(U + "/api/overview", timeout=2); urllib.request.urlopen(R + "/api/portraits", timeout=2); break
        except Exception:
            pass
    day = (int(time.time()) // 86400 + 3) * 86400
    slots = [{"start": day + 17 * 3600, "end": day + 19 * 3600}, {"start": day + 86400 + 17 * 3600, "end": day + 86400 + 19 * 3600}, {"start": day + 2 * 86400 + 9 * 3600, "end": day + 2 * 86400 + 11 * 3600}]
    check("an invitation needs times in the future", call("POST", "/api/meet", {"title": "Made-up dinner", "from": "Alex", "slots": [{"start": 1, "end": 2}]}).get("status") == 400)
    check("… and a title and your name", call("POST", "/api/meet", {"title": "", "from": "Alex", "slots": slots}).get("status") == 400)
    made = call("POST", "/api/meet", {"title": "Made-up dinner at Alex's", "from": "Alex", "note": "Bring nothing but yourselves", "slots": slots, "expect": 2})
    link = made.get("link", "")
    check("made: a link with its key only after #, and a text to send yourself", link.startswith(R + "/t/#") and "." in link.split("#")[1] and link in made.get("text", "") and "Alex" in made.get("text", ""), made)
    iid, key = link.split("#")[1].split(".")
    key = unb64(key)
    raw = relay_bytes(tmp)
    check("the relay keeps nothing readable: no title, name, note or time", raw and not any(w in raw for w in (b"dinner", b"Alex", b"Bring nothing", str(slots[0]["start"]).encode())), len(raw))
    with urllib.request.urlopen(R + "/t/") as f:
        csp, html = f.headers.get("Content-Security-Policy", ""), f.read().decode()
    check("the page: a strict content policy, one quiet line about Zetlyn", "default-src 'none'" in csp and "connect-src 'self'" in csp and "Organised with" in html and "zetlyn.com" in html, csp)

    inv = req(R, "GET", "/api/t/" + iid)
    opened = open_sym(key, inv["blob"])
    check("the invitee opens it with the link's key: title, name, note, the times", opened["title"] == "Made-up dinner at Alex's" and opened["from"] == "Alex" and opened["slots"] == slots and opened["answer"], opened)
    send = lambda a: req(R, "POST", "/api/t/%s/answer" % iid, {"sealed": seal_web(opened["answer"], json.dumps(a))})
    send({"v": 1, "aid": "sam-1", "name": "Made-up Sam", "yes": [0, 1], "note": "", "at": 1})
    send({"v": 1, "aid": "kim-1", "name": "Made-up Kim", "yes": [0], "note": "", "at": 2})
    send({"v": 1, "aid": "sam-1", "name": "Made-up Sam", "yes": [1], "note": "Thursday is hard after all", "at": 3})
    req(R, "POST", "/api/t/%s/answer" % iid, {"sealed": b64(os.urandom(80))})
    check("the relay holds the answers sealed: no name readable", b"Made-up Sam" not in relay_bytes(tmp) and b"Kim" not in relay_bytes(tmp))
    check("only the inviter's token takes answers", req(R, "POST", "/api/t/%s/take" % iid, {"token": "guess"}).get("status") == 401)
    r = call("POST", "/api/meet/%s/take" % iid, {})
    lst = call("GET", "/api/meet")["invitations"][0]
    names = sorted(a["name"] for a in lst["answers"])
    check("answers came in; a changed answer replaced the earlier one; the forged one was dropped", r.get("new") == 3 and names == ["Made-up Kim", "Made-up Sam"] and next(a for a in lst["answers"] if a["name"] == "Made-up Sam")["yes"] == [1], lst["answers"])
    check("taken, they left the relay", not os.listdir(os.path.join(tmp, "relay", "meet", iid, "answers")))
    card = [n for n in call("GET", "/api/situation")["needs"] if n["kind"] == "meet"]
    check("Today: everyone answered, with the best time so far", len(card) == 1 and "everyone answered" in card[0]["title"] and "1 of 2" in card[0]["detail"], card)
    call("POST", "/api/meet/%s/seen" % iid, {})
    check("seen, the card goes", not [n for n in call("GET", "/api/situation")["needs"] if n["kind"] == "meet"])
    c = call("POST", "/api/meet/%s/confirm" % iid, {"slot": 0, "note": "See you then!"})
    check("you fix the time: a text to send yourself", c.get("ok") and "settled" in c.get("text", "") and link in c["text"], c)
    o = open_sym(key, req(R, "GET", "/api/t/" + iid)["outcome"])
    check("the page shows it, opened with the link's key", o["start"] == slots[0]["start"] and o["note"] == "See you then!", o)
    check("no answer is taken once it is agreed", send({"v": 1, "aid": "late", "name": "Late", "yes": [2], "note": "", "at": 4}).get("status") == 409)
    # Attacks on the relay's invitations: all refused.
    fake_id = b64(os.urandom(16))
    att = {
        "an oversized invitation": req(R, "POST", "/api/t", {"id": fake_id, "token_hash": "a" * 64, "blob": b64(os.urandom(9000)), "days": 7}).get("status") == 400,
        "a path for an id": req(R, "GET", "/api/t/..%2F..%2Fportraits").get("status") in (400, 404),
        "a malformed id": req(R, "POST", "/api/t", {"id": "../x", "token_hash": "a" * 64, "blob": b64(os.urandom(40)), "days": 7}).get("status") == 400,
        "more than 60 days": req(R, "POST", "/api/t", {"id": fake_id, "token_hash": "a" * 64, "blob": b64(os.urandom(40)), "days": 365}).get("status") == 400,
        "an answer to no invitation": req(R, "POST", "/api/t/%s/answer" % fake_id, {"sealed": b64(os.urandom(80))}).get("status") == 404,
        "an oversized answer": req(R, "POST", "/api/t/%s/answer" % iid, {"sealed": b64(os.urandom(5000))}).get("status") in (400, 413),
        "an outcome without the token": req(R, "POST", "/api/t/%s/outcome" % iid, {"token": "guess", "blob": b64(os.urandom(40))}).get("status") == 401,
        "a withdrawal without the token": req(R, "POST", "/api/t/%s/withdraw" % iid, {"token": "guess"}).get("status") == 401,
    }
    codes = [req(R, "POST", "/api/t", {"id": b64(os.urandom(16)), "token_hash": "b" * 64, "blob": b64(os.urandom(40)), "days": 1}).get("status") for _ in range(25)]
    att["more than 20 invitations a day from one caller"] = 429 in codes
    check("attacks on the relay's invitations are refused", all(att.values()), {k: v for k, v in att.items() if not v})
    check("… and the agreed time still stands", open_sym(key, req(R, "GET", "/api/t/" + iid)["outcome"])["start"] == slots[0]["start"])
    call("POST", "/api/meet/%s/withdraw" % iid, {})
    check("withdrawn, the link shows nothing; it leaves the relay", req(R, "GET", "/api/t/" + iid).get("status") == 404 and not os.path.exists(os.path.join(tmp, "relay", "meet", iid)) and call("GET", "/api/meet")["invitations"][0]["state"] == "withdrawn")
finally:
    stop_group(inst, 20)
    stop_group(relay, 20)
    shutil.rmtree(tmp, ignore_errors=True)

print(f"{sum(checks)}/{len(checks)} passed")
sys.exit(0 if all(checks) else 1)
