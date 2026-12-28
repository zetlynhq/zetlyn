#!/usr/bin/env python3
"""End-to-end check of always on (MILESTONE.md M0 0.3), with made-up data only. Builds nothing: run
`cargo build --release` and `./get-kernable.sh` first. Stops what it started, removes its folder.

    python3 tests/alwayson-e2e.py     port 7364 (Zetlyn)

Checks: Zetlyn started again a day later (the test clock) says on Today that it was not running, from
when to when, and what it checked late: the daily scheduled run that was due and the date that came;
"Got it" puts the note away; a start right after a stop says nothing; "Keep this computer awake" is off
by default, switched on it holds the computer awake while Zetlyn runs (macOS: caffeinate tied to
Zetlyn's process) and switched off it lets go."""
import json, os, shutil, subprocess, sys, tempfile, time, urllib.request

from zproc import BIN, spawn, stop as stop_group
U = "http://127.0.0.1:7364"


def call(m, p, b=None):
    r = urllib.request.Request(U + p, data=None if b is None else json.dumps(b).encode(), method=m, headers={"X-Zetlyn": "1", "Content-Type": "application/json"})
    try:
        return json.loads(urllib.request.urlopen(r, timeout=120).read() or b"null")
    except urllib.error.HTTPError as e:
        return {"error": e.code, "text": e.read().decode()[:300]}


checks = []


def check(name, ok, detail=""):
    checks.append(bool(ok))
    print(("ok   " if ok else "FAIL ") + name + ("" if ok else " " + json.dumps(detail, default=str)[:700]), flush=True)


def start(folder, days=0):
    env = {**os.environ, "ZETLYN_NO_NOTIFY": "1", "ZETLYN_PORT": "7364", "ZETLYN_KERNEL_UI": "7365"}
    if days:
        env["ZETLYN_TEST_CLOCK_DAYS"] = str(days)
    p = spawn([BIN], cwd=folder, env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    for _ in range(120):
        time.sleep(0.5)
        try:
            urllib.request.urlopen(U + "/api/overview", timeout=2); break
        except Exception:
            pass
    return p


def was_off():
    for _ in range(20):
        w = call("GET", "/api/situation").get("was_off")
        if w:
            return w
        time.sleep(0.5)
    return None


if not os.path.isfile(BIN):
    sys.exit("build first: cargo build --release")
here = tempfile.mkdtemp(prefix="zetlyn-alwayson-e2e-")
inst = start(here)
try:
    mid = call("POST", "/api/mandates", {"name": "Made-up morning report", "kind": "ongoing", "goal": "A report every morning", "needs": []})["id"]
    call("POST", "/api/mandates/%s/flow/set" % mid, {"segments": [{"id": "t", "input": "tick", "at": "08:00", "weekdays_only": False, "blocks": [{"id": "keep", "type": "keep", "settings": {}}]}]})
    call("POST", "/api/world/add", {"kind": "commitment", "name": "Made-up: send Anna the photos", "due": time.strftime("%Y-%m-%d", time.localtime(time.time() + 86400)), "area": "default"})
    time.sleep(2)
    check("running: no note that Zetlyn was off", call("GET", "/api/situation").get("was_off") is None)
    a = call("GET", "/api/awake")
    check("Keep this computer awake is off by default", a.get("on") is False and a.get("holding") is False, a)
    on = call("POST", "/api/awake", {"on": True})
    held = sys.platform != "darwin" or "caffeinate -is -w %d" % inst.pid in subprocess.run(["ps", "-A", "-o", "command="], capture_output=True, text=True).stdout
    check("switched on, it holds the computer awake while Zetlyn runs", on.get("on") is True and held and (sys.platform != "darwin" or on.get("holding") is True), on)
    off = call("POST", "/api/awake", {"on": False})
    time.sleep(0.5)
    gone = sys.platform != "darwin" or "caffeinate -is -w %d" % inst.pid not in subprocess.run(["ps", "-A", "-o", "command="], capture_output=True, text=True).stdout
    check("switched off, it lets go", off.get("on") is False and off.get("holding") is False and gone, off)
    stop_group(inst, 30)

    inst = start(here)
    time.sleep(3)
    check("a start right after a stop says nothing", call("GET", "/api/situation").get("was_off") is None)
    stop_group(inst, 30)

    # A day later (the test clock): Zetlyn was not running meanwhile.
    inst = start(here, days=1)
    w = was_off()
    check("started a day later, Today says Zetlyn was not running, from when to when", w and w.get("kind") == "off" and 23 * 3600 <= w["to"] - w["from"] <= 25 * 3600, w)
    check("what it checked late: the daily run that was due", w and "Made-up morning report" in w.get("runs", []), w)
    check("and the date that came", w and any("Made-up: send Anna the photos" in d for d in w.get("dates", [])), w)
    call("POST", "/api/off/seen", {})
    check("Got it puts the note away", call("GET", "/api/situation").get("was_off") is None)
finally:
    stop_group(inst, 30)
    shutil.rmtree(here, ignore_errors=True)

print(f"{sum(checks)}/{len(checks)} passed")
sys.exit(0 if all(checks) else 1)
