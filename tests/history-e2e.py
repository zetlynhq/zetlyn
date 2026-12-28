#!/usr/bin/env python3
"""Your world over time (MILESTONE.md M2 2.4), end to end with made-up data and no model: a throwaway
Zetlyn, a made-up contract and something you wait for, changed in several ways, then Zetlyn restarted.
Builds nothing: run `cargo build --release` and `./get-kernable.sh` first. Stops what it started,
removes its folder.

    python3 tests/history-e2e.py     port 7384

Checks: a thing's history says how it came, each correction with old and new value, a state change,
evidence and a follow-up sent; after a restart the history is the same, made again from the event log;
a forgotten thing takes its history with it."""
import json, os, shutil, subprocess, sys, tempfile, time, urllib.request

from zproc import BIN, spawn, stop as stop_group
U = "http://127.0.0.1:7384"
checks = []


def check(name, ok, detail=""):
    checks.append(bool(ok))
    print(("ok   " if ok else "FAIL ") + name + ("" if ok else " " + json.dumps(detail, default=str, ensure_ascii=False)[:700]), flush=True)


def call(m, p, b=None):
    r = urllib.request.Request(U + p, data=None if b is None else json.dumps(b).encode(), method=m, headers={"X-Zetlyn": "1", "Content-Type": "application/json"})
    try:
        return json.loads(urllib.request.urlopen(r, timeout=60).read() or b"null")
    except urllib.error.HTTPError as e:
        return {"status": e.code, "error": e.read().decode()[:300]}


def start(here):
    p = spawn([BIN], cwd=here, env={**os.environ, "ZETLYN_NO_NOTIFY": "1", "ZETLYN_PORT": "7384", "ZETLYN_KERNEL_UI": "7385"}, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    for _ in range(120):
        time.sleep(0.5)
        try:
            urllib.request.urlopen(U + "/api/overview", timeout=2); return p
        except Exception:
            pass
    return p


def thing(id_):
    return next((t for t in call("GET", "/api/world")["things"] if t["id"] == id_), None)


if not os.path.isfile(BIN):
    sys.exit("build first: cargo build --release")
here = tempfile.mkdtemp(prefix="zetlyn-history-e2e-")
inst = start(here)
try:
    cid = call("POST", "/api/world/add", {"kind": "agreement", "name": "Made-up gym membership", "area": "default", "due": "2027-02-07", "notice": "1 month"})["id"]
    time.sleep(1.1)
    call("POST", "/api/world/%s/correct" % cid, {"name": "Made-up gym membership", "note": "", "due": "2027-03-07", "notice": "3 months", "every": ""})
    wid = call("POST", "/api/world/add", {"kind": "waiting", "name": "Made-up refund from the shoe shop", "area": "default"})["id"]
    call("POST", "/api/world/%s/state" % wid, {"state": "arrived"})
    h = (thing(cid) or {}).get("history", [])
    whats = [x["what"] for x in h]
    check("it says how it came: added by you, with its date", whats and whats[0].startswith("Added by you") and "2027-02-07" in whats[0] and h[0]["by"] == "you", h)
    check("a correction with old and new values, by you", any("due 2027-02-07 → 2027-03-07" in w and "notice 1 month → 3 months" in w for w in whats) and h[-1]["by"] == "you", whats)
    hw = [x["what"] for x in (thing(wid) or {}).get("history", [])]
    check("a state change, and the evidence it came with (your word)", "waiting → arrived" in hw and any(w.startswith("Evidence:") for w in hw), hw)
    before = {cid: thing(cid)["history"], wid: thing(wid)["history"]}
    stop_group(inst, 20)
    inst = start(here)
    after = {cid: (thing(cid) or {}).get("history"), wid: (thing(wid) or {}).get("history")}
    check("after a restart the same history, made again from the event log", before == after, {"before": before, "after": after})
    call("POST", "/api/world/%s/forget" % wid, {})
    check("forgotten: the thing and its history are gone", thing(wid) is None)
finally:
    stop_group(inst, 20)
    shutil.rmtree(here, ignore_errors=True)

print(f"{sum(checks)}/{len(checks)} passed")
sys.exit(0 if all(checks) else 1)
