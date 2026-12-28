#!/usr/bin/env python3
"""End-to-end check of your phone (MILESTONE.md M0 0.5b) on this computer, with made-up data only: a
relay (`zetlyn relay`), a Zetlyn, and a phone played by this script with the keys and sealing a
browser uses (Ed25519, X25519 + AES-256-GCM). Builds nothing: run `cargo build --release` and
`./get-kernable.sh` first. Needs Python's `cryptography`. Stops what it started, removes its folders.

    python3 tests/phone-e2e.py     ports 7366 (relay), 7367 (Zetlyn), 7368 (a push service)

Checks: no channel at the relay before a pairing starts; the QR code's address carries the channel,
the token, the secret and Zetlyn's keys in its fragment; a hello without the secret's proof is not
asked about; the phone with it asks, you allow it to watch, and it hears it is paired (sealed to it,
signed by Zetlyn); it reads Today; watching, it cannot decide; allowed to decide, it marks a date done,
which shows in Activity as decided on your phone; anything else is refused; a message signed by
another key or sent again gets no answer; messages wait as set (live or keep); a test notification
reaches the phone's push address empty; removed, the phone is refused; the relay never holds the
phone's name or anything readable."""
import base64, hashlib, hmac, http.server, json, os, shutil, subprocess, sys, tempfile, threading, time, urllib.parse, urllib.request
from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PrivateKey, Ed25519PublicKey
from cryptography.hazmat.primitives.asymmetric.x25519 import X25519PrivateKey, X25519PublicKey
from cryptography.hazmat.primitives.ciphers.aead import AESGCM
from cryptography.hazmat.primitives import serialization

from zproc import BIN, spawn, stop as stop_group
R, U, PUSH = "http://127.0.0.1:7366", "http://127.0.0.1:7367", "http://127.0.0.1:7368/"
raw = serialization.Encoding.Raw, serialization.PublicFormat.Raw
b64 = lambda b: base64.urlsafe_b64encode(b).decode().rstrip("=")
unb64 = lambda s: base64.urlsafe_b64decode(s + "=" * (-len(s) % 4))
sha = lambda b: hashlib.sha256(b if isinstance(b, bytes) else b.encode()).hexdigest()
PUSHED = []
_last = [0]


def ms():
    _last[0] = max(int(time.time() * 1000), _last[0] + 1)
    return _last[0]


class Push(http.server.BaseHTTPRequestHandler):
    def do_POST(self):
        PUSHED.append((self.path, self.rfile.read(int(self.headers.get("Content-Length") or 0))))
        self.send_response(201); self.end_headers()

    def log_message(self, *a):
        pass


def req(base, m, p, b=None):
    r = urllib.request.Request(base + p, data=None if b is None else json.dumps(b).encode(), method=m, headers={"X-Zetlyn": "1", "Content-Type": "application/json"})
    try:
        return json.loads(urllib.request.urlopen(r, timeout=60).read() or b"null")
    except urllib.error.HTTPError as e:
        try:
            return {**json.loads(e.read() or b"{}"), "status": e.code}
        except Exception:
            return {"error": e.code}


def seal_web(to_b64, plain):
    """web1: as browsers seal (X25519 + AES-256-GCM), to Zetlyn's drop key."""
    to = unb64(to_b64)
    eph = X25519PrivateKey.generate()
    epk = eph.public_key().public_bytes(*raw)
    shared = eph.exchange(X25519PublicKey.from_public_bytes(to))
    key = hashlib.sha256(b"zetlyn web answer v1\0" + shared + epk + to).digest()
    iv = os.urandom(12)
    return b64(epk + iv + AESGCM(key).encrypt(iv, plain, None))


def open_web(secret, sealed):
    b = unb64(sealed)
    epk, iv, ct = b[:32], b[32:44], b[44:]
    me = secret.public_key().public_bytes(*raw)
    shared = secret.exchange(X25519PublicKey.from_public_bytes(epk))
    return AESGCM(hashlib.sha256(b"zetlyn web answer v1\0" + shared + epk + me).digest()).decrypt(iv, ct, None)


class Phone:
    def __init__(self, qr):
        self.k, self.x = Ed25519PrivateKey.generate(), X25519PrivateKey.generate()
        self.key, self.drop = b64(self.k.public_key().public_bytes(*raw)), b64(self.x.public_key().public_bytes(*raw))
        self.qr = qr
        self.ch = qr["c"]

    def hello(self, name="Made-up phone", secret=None):
        proof = hmac.new(unb64(secret or self.qr["s"]), f"pair\n{self.key}\n{self.drop}".encode(), hashlib.sha256).hexdigest()
        sealed = seal_web(self.qr["d"], json.dumps({"key": self.key, "drop": self.drop, "name": name, "proof": proof}).encode())
        return req(R, "POST", f"/api/ch/{self.ch}/pair", {"token": self.qr["t"], "sealed": sealed})

    def signed(self, what, *extra):
        t = ms()
        return {"time": t, "signature": b64(self.k.sign("\n".join([what, self.ch, str(t), *extra]).encode()))}

    def send(self, op, args=None, signer=None, mid=None):
        mid = mid or "m-" + b64(os.urandom(9))
        msg = json.dumps({"id": mid, "op": op, "args": args or {}, "time": int(time.time())})
        sealed = seal_web(self.qr["d"], json.dumps({"msg": msg, "sig": b64((signer or self.k).sign(msg.encode()))}).encode())
        r = req(R, "POST", f"/api/ch/{self.ch}/send", {"device": self.key, "sealed": sealed, **self.signed("send", sha(sealed))})
        return mid, r, sealed

    def fetch(self):
        out = []
        for m in req(R, "POST", f"/api/ch/{self.ch}/fetch", {"device": self.key, **self.signed("fetch")}) or []:
            if not isinstance(m, dict):
                continue
            outer = json.loads(open_web(self.x, m["sealed"]))
            Ed25519PublicKey.from_public_bytes(unb64(self.qr["k"])).verify(unb64(outer["sig"]), outer["msg"].encode())  # signed by Zetlyn
            out.append(json.loads(outer["msg"]))
        return out

    def wait(self, re, secs=20):
        end = time.time() + secs
        while time.time() < end:
            for m in self.fetch():
                if m["re"] == re:
                    return m
            time.sleep(0.5)
        return None


checks = []


def check(name, ok, detail=""):
    checks.append(bool(ok))
    print(("ok   " if ok else "FAIL ") + name + ("" if ok else " " + json.dumps(detail, default=str)[:600]), flush=True)


def until(f, secs=20):
    end = time.time() + secs
    while time.time() < end:
        v = f()
        if v:
            return v
        time.sleep(0.5)
    return None


if not os.path.isfile(BIN):
    sys.exit("build first: cargo build --release")
http.server.ThreadingHTTPServer.allow_reuse_address = True
threading.Thread(target=http.server.ThreadingHTTPServer(("127.0.0.1", 7368), Push).serve_forever, daemon=True).start()
base = tempfile.mkdtemp(prefix="zetlyn-phone-e2e-")
rdir, zdir = os.path.join(base, "relay"), os.path.join(base, "z")
os.makedirs(zdir)
relay = spawn([BIN, "relay", "7366", rdir], env={**os.environ, "ZETLYN_RELAY_TEST_PUSH": PUSH}, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
inst = spawn([BIN], cwd=zdir, env={**os.environ, "ZETLYN_NO_NOTIFY": "1", "ZETLYN_PORT": "7367", "ZETLYN_KERNEL_UI": "7369", "ZETLYN_RELAY_URL": R}, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
try:
    for _ in range(120):
        time.sleep(0.5)
        try:
            urllib.request.urlopen(U + "/api/overview", timeout=2); break
        except Exception:
            pass
    tid = req(U, "POST", "/api/world/add", {"kind": "commitment", "name": "Made-up: send Anna the photos", "due": time.strftime("%Y-%m-%d"), "area": "default"})["id"]
    time.sleep(4)
    check("no phone paired, none being paired: Zetlyn has not asked the relay", not os.path.exists(os.path.join(rdir, "channels")))

    p = req(U, "POST", "/api/devices/pair", {})
    url = p.get("url", "")
    qr = dict(urllib.parse.parse_qsl(urllib.parse.urlparse(url).fragment))
    check("the QR code's address carries channel, token, secret and Zetlyn's keys, in its fragment only", url.startswith(R + "/m/#") and set(qr) == {"c", "t", "s", "k", "d"} and "<svg" in p.get("svg", ""), url[:80])
    intruder = Phone(qr)
    intruder.hello(name="Intruder", secret=b64(os.urandom(32)))
    time.sleep(5)
    check("a hello without the secret's proof is not asked about", not req(U, "GET", "/api/devices")["asking"])

    p = req(U, "POST", "/api/devices/pair", {})
    qr = dict(urllib.parse.parse_qsl(urllib.parse.urlparse(p["url"]).fragment))
    phone = Phone(qr)
    check("the phone with the QR code sends its hello", phone.hello().get("ok") is True)
    asking = until(lambda: req(U, "GET", "/api/devices")["asking"])
    check("Zetlyn asks you about it, by its name", asking and asking[0]["name"] == "Made-up phone" and asking[0]["key"] == phone.key, asking)
    req(U, "POST", "/api/devices/%s/allow" % phone.key, {"mode": "watch"})
    st = req(U, "GET", "/api/devices")
    check("allowed to watch, it is paired", [d["mode"] for d in st["devices"]] == ["watch"] and not st["asking"], st)
    paired = phone.wait("pair")
    check("the phone hears it is paired: sealed to it, signed by Zetlyn", paired and paired["body"] == {"paired": True, "mode": "watch"}, paired)

    mid, r, _ = phone.send("today")
    today = phone.wait(mid)
    needs = (today or {}).get("body", {}).get("data", {}).get("needs", [])
    check("it reads Today: what needs you", today and today["body"]["ok"] and any(n["title"] == "Made-up: send Anna the photos" and n["thing"] == tid for n in needs), today)
    mid, _, _ = phone.send("done", {"thing": tid})
    r = phone.wait(mid)
    check("watching, it cannot decide", r and r["body"]["ok"] is False and "watch, not decide" in r["body"]["error"], r)
    req(U, "POST", "/api/devices/%s/mode" % phone.key, {"mode": "decide"})
    mid, _, _ = phone.send("done", {"thing": tid})
    r = phone.wait(mid)
    thing = next((t for t in req(U, "GET", "/api/world")["things"] if t["id"] == tid), {})
    check("allowed to decide, it marks the date done", r and r["body"]["ok"] and thing.get("state") == "fulfilled", (r, thing.get("state")))
    acts = json.dumps(req(U, "GET", "/api/activity?days=1&who=you"))
    check("Activity shows it as decided on your phone", "Decided on your phone" in acts and "Made-up phone" in acts, acts[:300])
    mid, _, _ = phone.send("delete", {"thing": tid})
    r = phone.wait(mid)
    check("anything else is refused", r and r["body"]["ok"] is False, r)
    other = Ed25519PrivateKey.generate()
    mid, sent, _ = phone.send("today", signer=other)
    check("a message signed by another key gets no answer", sent.get("ok") and phone.wait(mid, 6) is None)
    mid, _, _ = phone.send("today")
    phone.wait(mid)
    _, again, _ = phone.send("today", mid=mid)
    check("the same message sent again gets no answer", again.get("ok") and phone.wait(mid, 6) is None)

    req(U, "POST", "/api/devices/keep", {"keep": "keep"})
    cfg = json.load(open(os.path.join(rdir, "channels", qr["c"], "config.json")))
    check("messages wait as set: keep (up to seven days while this computer is off)", cfg["keep"] == "keep")
    sub = req(R, "POST", f"/api/ch/{qr['c']}/subscribe", {"device": phone.key, "endpoint": PUSH + "made-up", **phone.signed("subscribe", sha(PUSH + "made-up"))})
    w = req(U, "POST", "/api/devices/wake", {})
    check("a test notification reaches the phone's push address, empty", sub.get("ok") and w.get("sent") == 1 and PUSHED and PUSHED[-1] == ("/made-up", b""), (w, PUSHED[-1:]))
    stored = "".join(open(os.path.join(dp, f), errors="ignore").read() for dp, _, fs in os.walk(rdir) for f in fs)
    check("the relay never holds the phone's name or anything readable", "Made-up phone" not in stored and "Anna" not in stored and "today" not in stored)
    req(U, "POST", "/api/devices/%s/remove" % phone.key, {})
    _, r, _ = phone.send("today")
    check("removed, the phone is refused", r.get("status") == 403 and "not paired" in r.get("error", ""), r)
finally:
    stop_group(inst, 20)
    stop_group(relay, 10)
    shutil.rmtree(base, ignore_errors=True)

print(f"{sum(checks)}/{len(checks)} passed")
sys.exit(0 if all(checks) else 1)
