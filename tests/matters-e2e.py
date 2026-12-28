#!/usr/bin/env python3
"""End-to-end check of open matters to the end (MILESTONE.md M1 1.1a), with made-up data only and no
model (the follow-up's plain text). Days pass with the test clock. Builds nothing: run
`cargo build --release` and `./get-kernable.sh` first. Stops what it started, removes its folder.

    python3 tests/matters-e2e.py     port 7376 (Zetlyn)

Checks: something you wait for, a day past its expected date, gets a follow-up prepared (its text names
it; no Gmail that may write: no draft), shown on Today instead of "due"; nothing more while it is not
sent; after "I sent it" Zetlyn waits again; the waiting time later the second follow-up; after two sent
ones and the waiting time Today asks what now, and no third comes by itself; "once more" prepares a
third; "It came" closes it with you as its evidence, and nothing more is shown; an open request from
your archive kept track of becomes a promise "Reply to …" with the sender's address."""
import json, os, shutil, subprocess, sys, tempfile, time, urllib.request

from zproc import BIN, spawn, stop as stop_group
U = "http://127.0.0.1:7376"


def call(m, p, b=None):
    r = urllib.request.Request(U + p, data=None if b is None else json.dumps(b).encode(), method=m, headers={"X-Zetlyn": "1", "Content-Type": "application/json"})
    try:
        return json.loads(urllib.request.urlopen(r, timeout=120).read() or b"null")
    except urllib.error.HTTPError as e:
        return {"status": e.code, "error": e.read().decode()[:300]}


checks = []


def check(name, ok, detail=""):
    checks.append(bool(ok))
    print(("ok   " if ok else "FAIL ") + name + ("" if ok else " " + json.dumps(detail, default=str)[:700]), flush=True)


def start(folder, days=0):
    env = {**os.environ, "ZETLYN_NO_NOTIFY": "1", "ZETLYN_PORT": "7376", "ZETLYN_KERNEL_UI": "7377"}
    if days:
        env["ZETLYN_TEST_CLOCK_DAYS"] = str(days)
    p = spawn([BIN], cwd=folder, env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    for _ in range(120):
        time.sleep(0.5)
        try:
            urllib.request.urlopen(U + "/api/overview", timeout=2); return p
        except Exception:
            pass
    return p


def needs(kind):
    return [n for n in call("GET", "/api/situation").get("needs", []) if n["kind"] == kind]


def thing(tid):
    return next((t for t in call("GET", "/api/world")["things"] if t["id"] == tid), {})


if not os.path.isfile(BIN):
    sys.exit("build first: cargo build --release")
here = tempfile.mkdtemp(prefix="zetlyn-matters-e2e-")
inst = start(here)
try:
    expected = time.strftime("%Y-%m-%d", time.localtime(time.time() - 2 * 86400))
    tid = call("POST", "/api/world/add", {"kind": "waiting", "name": "Made-up refund from the shop for the returned shoes", "due": expected, "area": "default"})["id"]
    call("POST", "/api/world/%s/matter" % tid, {"contact": "orders@shop.example", "wait_days": 7})
    r = call("POST", "/api/matters/check", {})
    fu = needs("follow_up")
    check("a day past its expected date, a follow-up is prepared", r.get("prepared") == 1 and len(fu) == 1 and fu[0]["refs"]["thing"] == tid, (r, fu))
    check("its text names what you wait for; no Gmail that may write: no draft", fu and "returned shoes" in fu[0]["refs"]["text"] and fu[0]["refs"]["draft"] == "" and fu[0]["refs"]["to"] == "orders@shop.example", fu)
    check("Today shows the follow-up, not the date as due, nor again as close at hand", not [n for n in needs("due") if n["refs"].get("thing") == tid] and not [c for c in call("GET", "/api/situation").get("close", []) if c["go"] == "/world/" + tid])
    check("nothing more while it is not sent", call("POST", "/api/matters/check", {}).get("prepared") == 0 and len(thing(tid)["follow_ups"]) == 1)
    call("POST", "/api/world/%s/sent" % tid, {})
    check("after 'I sent it' Zetlyn waits again", not needs("follow_up") and call("POST", "/api/matters/check", {}).get("prepared") == 0 and thing(tid)["follow_ups"][0]["sent_at"] > 0)
    stop_group(inst, 20)

    inst = start(here, days=8)
    r = call("POST", "/api/matters/check", {})
    fu = needs("follow_up")
    check("the waiting time later, the second follow-up", r.get("prepared") == 1 and fu and "already asked" in fu[0]["refs"]["text"], (r, fu))
    call("POST", "/api/world/%s/sent" % tid, {})
    stop_group(inst, 20)

    inst = start(here, days=16)
    r = call("POST", "/api/matters/check", {})
    st = needs("stuck")
    check("after two sent and the waiting time, Today asks what now", st and st[0]["refs"]["thing"] == tid, st)
    check("and no third follow-up comes by itself", r.get("prepared") == 0 and not needs("follow_up"))
    again = call("POST", "/api/matters/%s/again" % tid, {})
    check("'once more' prepares a third", again.get("text") and len(thing(tid)["follow_ups"]) == 3 and needs("follow_up"), again)
    call("POST", "/api/world/%s/state" % tid, {"state": "arrived"})
    t = thing(tid)
    check("'It came' closes it, with you as its evidence", t["state"] == "arrived" and t["evidence"] and t["evidence"][-1]["kind"] == "you", t.get("evidence"))
    check("and nothing more is shown for it", not needs("follow_up") and not needs("stuck"))

    # An open request from your archive, kept track of.
    os.makedirs(os.path.join(here, "data", "archive"), exist_ok=True)
    with open(os.path.join(here, "data", "archive", "findings.jsonl"), "a") as f:
        f.write(json.dumps({"key": "m-made-up-1", "source": "mail", "kind": "mail", "at": int(time.time()) + 16 * 86400 - 3 * 86400, "from": "anna@example.org", "from_name": "Anna (made up)",
                            "title": "Made-up: the photos from the trip?", "signal": "request", "due_date": ""}) + "\n")
    sug = call("GET", "/api/archive/suggestions")
    key = next((o["key"] for o in sug.get("open", []) if o["title"] == "Made-up: the photos from the trip?"), "")
    d = call("POST", "/api/archive/decide", {"key": key, "decision": "track"})
    promise = thing(d.get("decision", {}).get("thing", ""))
    check("an open request kept track of becomes a promise 'Reply to …' with the sender's address", key and promise.get("kind") == "commitment" and promise.get("name") == "Reply to Anna (made up): Made-up: the photos from the trip?" and promise.get("contact") == "anna@example.org", (d, promise))
finally:
    stop_group(inst, 20)
    shutil.rmtree(here, ignore_errors=True)

print(f"{sum(checks)}/{len(checks)} passed")
sys.exit(0 if all(checks) else 1)
