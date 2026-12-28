#!/usr/bin/env python3
"""Ready starts and block apps to find on zetlyn.com (MILESTONE.md M5), end to end on this computer with
made-up data: a relay (`zetlyn relay`, with a made-up review token), Alex's Zetlyn who publishes, and
Sam's Zetlyn who finds and adds. Builds nothing: run `cargo build --release` and `./get-kernable.sh`
first. Stops what it started, removes its folders.

    python3 tests/catalog-e2e.py     ports 7630 (relay), 7442 (Alex), 7444 (Sam)

Checks: a published ready start waits for review and is not listed; review needs the token; approved,
it is listed and found; Sam's Zetlyn adds it after checking its signature, like a start from a file
(its limits only narrow); an entry whose content was changed after signing, or a forged one, is
refused; a block app is published from its package, approved, and on adding waits for Sam's approval
(it does not run); a package that names a path outside itself is refused; refused entries are gone."""
import base64, hashlib, json, os, shutil, subprocess, sys, tempfile, time, urllib.request

from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PrivateKey
from cryptography.hazmat.primitives import serialization

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from zproc import BIN, spawn, stop as stop_group

R, A, B = "http://127.0.0.1:7630", "http://127.0.0.1:7442", "http://127.0.0.1:7444"
TOKEN = "made-up-review-token"
checks = []


def check(name, ok, detail=""):
    checks.append(bool(ok))
    print(("ok   " if ok else "FAIL ") + name + ("" if ok else " " + json.dumps(detail, default=str, ensure_ascii=False)[:900]), flush=True)


def req(base, m, p, b=None, headers=None):
    h = {"X-Zetlyn": "1", "Content-Type": "application/json", **(headers or {})}
    r = urllib.request.Request(base + p, data=None if b is None else json.dumps(b).encode(), method=m, headers=h)
    try:
        return json.loads(urllib.request.urlopen(r, timeout=60).read() or b"null")
    except urllib.error.HTTPError as e:
        return {"status": e.code, "error": e.read().decode()[:300]}


admin = {"X-Zetlyn-Admin": TOKEN}
b64 = lambda b: base64.urlsafe_b64encode(b).decode().rstrip("=")
canon = lambda v: json.dumps(v, sort_keys=True, separators=(",", ":"), ensure_ascii=False)


def start(here, port, kport):
    os.makedirs(here)
    return spawn([BIN], cwd=here, env={**os.environ, "ZETLYN_NO_NOTIFY": "1", "ZETLYN_PORT": str(port), "ZETLYN_KERNEL_UI": str(kport), "ZETLYN_RELAY_URL": R}, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)


if not os.path.isfile(BIN):
    sys.exit("build first: cargo build --release")
tmp = tempfile.mkdtemp(prefix="zetlyn-catalog-e2e-")
relay = spawn([BIN, "relay", "7630", os.path.join(tmp, "relay")], cwd=tmp, env={**os.environ, "ZETLYN_RELAY_ADMIN_SHA256": hashlib.sha256(TOKEN.encode()).hexdigest()}, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
alex, sam = start(os.path.join(tmp, "a"), 7442, 7443), start(os.path.join(tmp, "b"), 7444, 7445)
try:
    for base in (A, B):
        for _ in range(120):
            time.sleep(0.5)
            try:
                urllib.request.urlopen(base + "/api/overview", timeout=2); break
            except Exception:
                pass
    req(A, "POST", "/api/agents/name", {"name": "Alex-test"})
    mid = req(A, "POST", "/api/mandates", {"name": "My contracts", "kind": "ongoing", "goal": "No notice period passes.", "needs": ["mail"], "template": "contracts", "area": "default"})["id"]
    req(A, "POST", "/api/mandates/%s/levels" % mid, {"kind": "world", "level": 4})
    st = req(A, "POST", "/api/mandates/%s/save-start" % mid)["start"]
    pub = req(A, "POST", "/api/starts/%s/publish" % st["id"], {"about": "Keeps your contracts' notice dates"})
    check("a published ready start waits for review, not listed", pub.get("state") == "waiting for review" and req(R, "GET", "/api/catalog")["entries"] == [], pub)
    check("review needs the token", req(R, "GET", "/api/catalog/pending").get("status") == 403 and req(R, "POST", "/api/catalog/%s/approve" % pub["id"], {}).get("status") == 403)
    pend = req(R, "GET", "/api/catalog/pending", headers=admin)["entries"]
    check("… with it, the founder sees what waits, its content too", len(pend) == 1 and pend[0]["summary"]["author"]["name"] == "Alex-test" and pend[0]["content"]["zetlyn"] == "zetlyn ready start", pend)
    req(R, "POST", "/api/catalog/%s/approve" % pub["id"], {}, headers=admin)
    found = req(B, "GET", "/api/catalog?q=contracts")["entries"]
    check("approved, it is listed and found", [e["name"] for e in found] == ["My contracts"], found)
    added = req(B, "POST", "/api/catalog/%s/add" % pub["id"])
    check("Sam's Zetlyn adds it after checking its signature, like a start from a file", added.get("kind") == "start" and added["start"]["origin"] == "file" and "Alex-test" in added.get("by", ""), added)
    used = req(B, "POST", "/api/starts/%s/use" % added["start"]["id"], {})
    check("… its limits only narrow: more on its own is left out", used.get("left_out") == ["world"], used)

    # Changed after signing, or forged: refused.
    k = Ed25519PrivateKey.generate()
    pub_key = b64(k.public_key().public_bytes(serialization.Encoding.Raw, serialization.PublicFormat.Raw))
    entry = {"v": 1, "kind": "start", "name": "Made-up trick", "about": "x", "author": {"name": "Mallory", "key": pub_key}, "content": {"zetlyn": "zetlyn ready start"}, "published_at": 1}
    sig = b64(k.sign(canon(entry).encode()))
    tampered = {**entry, "content": {"zetlyn": "something else"}}
    check("an entry changed after signing is refused", req(R, "POST", "/api/catalog", {"entry": tampered, "signature": sig}).get("status") == 400)
    check("one signed by another key is refused", req(R, "POST", "/api/catalog", {"entry": {**entry, "author": {"name": "Alex-test", "key": req(A, "GET", "/api/portraits")["key"]}}, "signature": sig}).get("status") == 400)

    # A block app from its package: approved, then on adding it waits for Sam's approval.
    pkg = os.path.join(tmp, "pkg")
    os.makedirs(pkg)
    json.dump({"kind": "made_up_echo", "name": "Made-up echo", "does": "Passes each item on unchanged (a test block)", "version": "1", "input": "any", "output": "same", "timeout": "1m", "reaches": {"network": [], "files": False, "paths": []}, "settings": {}, "language": "python", "start": ["python3", "block.py"]}, open(os.path.join(pkg, "block.json"), "w"))
    open(os.path.join(pkg, "block.py"), "w").write("print('made up')\n")
    bp = req(A, "POST", "/api/blocks/publish", {"path": pkg})
    req(R, "POST", "/api/catalog/%s/approve" % bp.get("id"), {}, headers=admin)
    ab = req(B, "POST", "/api/catalog/%s/add" % bp.get("id"))
    apps = req(B, "GET", "/api/blocks").get("apps", [])
    app = next((x["app"] for x in apps if x["app"].get("kind") == "made_up_echo"), {})
    check("a block app published and approved, on adding waits for Sam's approval (it does not run)", ab.get("kind") == "block" and app and not app.get("approved") and app.get("proposed"), {"add": ab, "app": app})
    evil = {"v": 1, "kind": "block", "name": "Made-up evil", "about": "x", "author": {"name": "Mallory", "key": pub_key}, "content": {"files": {"block.json": b64(b"{}"), "../outside.txt": b64(b"x")}}, "published_at": 2}
    ev = req(R, "POST", "/api/catalog", {"entry": evil, "signature": b64(k.sign(canon(evil).encode()))})
    req(R, "POST", "/api/catalog/%s/approve" % ev.get("id"), {}, headers=admin)
    out = req(B, "POST", "/api/catalog/%s/add" % ev.get("id"))
    check("a package that names a path outside itself is refused, nothing written", out.get("status") == 400 and "outside" in out.get("error", "") and not os.path.exists(os.path.join(tempfile.gettempdir(), "outside.txt")), out)
    trick = req(R, "POST", "/api/catalog", {"entry": entry, "signature": sig})
    req(R, "POST", "/api/catalog/%s/refuse" % trick.get("id"), {}, headers=admin)
    check("refused entries are gone", not any(e["name"] == "Made-up trick" for e in req(R, "GET", "/api/catalog")["entries"]) and req(R, "GET", "/api/catalog/pending", headers=admin)["entries"] == [])
finally:
    for p in (alex, sam, relay):
        stop_group(p, 20)
    shutil.rmtree(tmp, ignore_errors=True)

print(f"{sum(checks)}/{len(checks)} passed")
sys.exit(0 if all(checks) else 1)
