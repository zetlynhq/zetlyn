#!/usr/bin/env python3
"""End-to-end check that Today never hides anything (MILESTONE.md M0 0.4), with made-up data only.
Builds nothing: run `cargo build --release` and `./get-kernable.sh` first. Stops what it started,
removes its folder.

    python3 tests/today-e2e.py     port 7354 (Zetlyn)

Checks: a promise due tomorrow has its card, and is not shown twice; put off with "Later" (three
days: after its date) it still shows on Today, close at hand, with when in words; the next date after
it is named, so Today can say nothing else is due before it; a date further away is not close at hand."""
import json, os, shutil, subprocess, sys, tempfile, time, urllib.request

from zproc import BIN, spawn, stop as stop_group
U = "http://127.0.0.1:7354"


def call(m, p, b=None):
    r = urllib.request.Request(U + p, data=None if b is None else json.dumps(b).encode(), method=m, headers={"X-Zetlyn": "1", "Content-Type": "application/json"})
    try:
        return json.loads(urllib.request.urlopen(r, timeout=120).read() or b"null")
    except urllib.error.HTTPError as e:
        return {"error": e.code, "text": e.read().decode()[:300]}


checks = []


def check(name, ok, detail=""):
    checks.append(bool(ok))
    print(("ok   " if ok else "FAIL ") + name + ("" if ok else " " + json.dumps(detail, default=str)[:600]))


if not os.path.isfile(BIN):
    sys.exit("build first: cargo build --release")
here = tempfile.mkdtemp(prefix="zetlyn-today-e2e-")
inst = spawn([BIN], cwd=here, env={**os.environ, "ZETLYN_NO_NOTIFY": "1", "ZETLYN_PORT": "7354"}, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
try:
    for _ in range(120):
        time.sleep(0.5)
        try:
            urllib.request.urlopen(U + "/api/overview", timeout=2); break
        except Exception:
            pass
    day = lambda n: time.strftime("%Y-%m-%d", time.localtime(time.time() + n * 86400))
    tomorrow = call("POST", "/api/world/add", {"kind": "commitment", "name": "Made-up: send Anna the photos", "due": day(1), "area": "default"})["id"]
    call("POST", "/api/world/add", {"kind": "waiting", "name": "Made-up: refund from the shop", "due": day(6), "area": "default"})
    call("POST", "/api/world/add", {"kind": "commitment", "name": "Made-up: tax papers", "due": day(20), "area": "default"})
    def look():
        s = call("GET", "/api/situation")
        return s, [c["title"] for c in s.get("close", [])], [n["title"] for n in s.get("needs", []) if n.get("kind") == "due"]
    s, close, carded = look()
    check("a promise due tomorrow has its card, and is not shown twice", "Made-up: send Anna the photos" in carded and not close, (close, carded))
    call("POST", "/api/world/%s/later" % tomorrow, {})
    s, close, carded = look()
    check("put off with Later (after its date), it still shows on Today, close at hand", close == ["Made-up: send Anna the photos"] and "Made-up: send Anna the photos" not in carded, (close, carded))
    c = (s.get("close") or [{}])[0]
    check("it says when, in words, and where to look", c.get("day") == "tomorrow" and c.get("go") == "/world/" + tomorrow and c.get("overdue") is False, c)
    check("the next date after it is named, so nothing else is due before it", (s.get("next_date") or {}).get("title") == "Made-up: refund from the shop", s.get("next_date"))
    check("a date three weeks away is not close at hand", "Made-up: tax papers" not in close)
finally:
    stop_group(inst, 20)
    shutil.rmtree(here, ignore_errors=True)

print(f"{sum(checks)}/{len(checks)} passed")
sys.exit(0 if all(checks) else 1)
