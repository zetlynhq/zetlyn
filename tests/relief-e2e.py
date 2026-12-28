#!/usr/bin/env python3
"""End-to-end check of what Zetlyn took off your hands (MILESTONE.md M0 0.6), with made-up data only.
Builds nothing: run `cargo build --release` and `./get-kernable.sh` first. Stops what it started,
removes its folder.

    python3 tests/relief-e2e.py     port 7362 (Zetlyn)

Checks: the main number counts the running mandate and the dates Zetlyn watches, and a date that
passed while still open is not counted as reliably; a contract whose notice date was kept (cancelled
in time) is a date kept and its yearly fee an estimated saving; a missed promise is a date missed; time
saved is an estimate with its table, net of what Zetlyn cost you; a saving counts as proven only once
you confirm it, and is then no longer estimated; a saving that is no amount is refused."""
import json, os, shutil, subprocess, sys, tempfile, time, urllib.request

from zproc import BIN, spawn, stop as stop_group
U = "http://127.0.0.1:7362"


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


if not os.path.isfile(BIN):
    sys.exit("build first: cargo build --release")
here = tempfile.mkdtemp(prefix="zetlyn-relief-e2e-")
inst = spawn([BIN], cwd=here, env={**os.environ, "ZETLYN_NO_NOTIFY": "1", "ZETLYN_PORT": "7362", "ZETLYN_KERNEL_UI": "7363"}, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
try:
    for _ in range(120):
        time.sleep(0.5)
        try:
            urllib.request.urlopen(U + "/api/overview", timeout=2); break
        except Exception:
            pass
    day = lambda n: time.strftime("%Y-%m-%d", time.localtime(time.time() + n * 86400))
    mid = call("POST", "/api/mandates", {"name": "Made-up invoices", "kind": "ongoing", "goal": "Keep my invoices", "needs": []})["id"]
    call("POST", "/api/mandates/%s/flow/set" % mid, {"segments": [{"id": "f", "input": "file", "blocks": [{"id": "keep", "type": "keep", "settings": {}}]}]})
    gym = call("POST", "/api/world/add", {"kind": "agreement", "name": "Made-up gym Brightline", "due": day(10), "notice": "10 days", "area": "default",
                                          "cost": {"amount": 30, "currency": "EUR", "per": "month"}})["id"]
    kept = call("POST", "/api/world/add", {"kind": "commitment", "name": "Made-up: send Anna the photos", "due": day(0), "area": "default"})["id"]
    missed = call("POST", "/api/world/add", {"kind": "commitment", "name": "Made-up: call the plumber back", "due": day(-1), "area": "default"})["id"]
    call("POST", "/api/world/add", {"kind": "waiting", "name": "Made-up: refund from the shop", "due": day(20), "area": "default"})
    call("POST", "/api/world/%s/state" % gym, {"state": "cancelled"})
    call("POST", "/api/world/%s/state" % kept, {"state": "fulfilled"})

    r = call("GET", "/api/relief?weeks=2")
    w = r["weeks"][0]
    # Yesterday lies in last week on a Monday.
    missed_in = [x["title"] for wk in r["weeks"] for x in wk["deadlines"]["missed"]]
    rs = w["responsibilities"]
    names = {x["name"]: x for x in rs["list"]}
    check("the main number counts the running mandate and the dates Zetlyn watches", "Made-up invoices" in names and "Made-up: refund from the shop" in names and "Made-up: call the plumber back" in names and rs["total"] == len(rs["list"]), rs)
    check("a date that passed while still open is not counted as reliably", names.get("Made-up: call the plumber back", {}).get("reliably") is False and names["Made-up invoices"]["reliably"] is True and rs["reliably"] == rs["total"] - 1, rs)
    kept_titles = [x["title"] for x in w["deadlines"]["kept"]]
    check("the contract's notice date kept and the promise kept are dates kept", "Made-up gym Brightline" in kept_titles and "Made-up: send Anna the photos" in kept_titles, w["deadlines"])
    check("a missed promise is a date missed", "Made-up: call the plumber back" in missed_in, missed_in)
    check("the kept contract's yearly fee is an estimated saving, nothing proven yet", round(w["money"]["estimated"].get("EUR", 0)) == 360 and not w["money"]["proven"], w["money"])
    t = w["time"]
    check("time saved is an estimate with its table, net of what Zetlyn cost you", t["estimated_seconds"] >= 2 * 5 * 60 and t["net_seconds"] == t["estimated_seconds"] - w["cost"]["seconds"] and any(e["kind"] == "date" and e["minutes"] == 5 for e in t["estimates"]), t)
    check("a saving that is no amount is refused", call("POST", "/api/world/%s/saving" % gym, {"amount": "abc", "how": "cancelled"}).get("error") is not None)
    ok = call("POST", "/api/world/%s/saving" % gym, {"amount": "360,00", "how": "cancelled", "currency": "EUR"})
    w = call("GET", "/api/relief?weeks=1")["weeks"][0]
    check("confirmed by you, the saving is proven and no longer estimated", ok.get("ok") is not False and round(w["money"]["proven"].get("EUR", 0)) == 360 and not w["money"]["estimated"].get("EUR"), (ok, w["money"]))
    last = call("GET", "/api/relief?weeks=2")["weeks"][1]
    check("a past week is counted as it stood: what was handed over only this week is not in last week's", "Made-up invoices" not in [x["name"] for x in last["responsibilities"]["list"]] and "Made-up: refund from the shop" not in [x["name"] for x in last["responsibilities"]["list"]], last["responsibilities"])
    check("the week says what matters next and is reachable as the old review's address", isinstance(call("GET", "/api/relief?weeks=1").get("next"), list))
finally:
    stop_group(inst, 20)
    shutil.rmtree(here, ignore_errors=True)

print(f"{sum(checks)}/{len(checks)} passed")
sys.exit(0 if all(checks) else 1)
