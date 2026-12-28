#!/usr/bin/env python3
"""How much a mandate does on its own (MILESTONE.md M2 2.1), end to end with made-up data and no model:
a throwaway Zetlyn, a mandate whose steps ask you and keep a made-up thing for Your world. Builds
nothing: run `cargo build --release` and `./get-kernable.sh` first. Stops what it started, removes
its folder.

    python3 tests/levels-e2e.py     port 7382

Checks: the levels start as the mandate behaved before (it asks, it proposes); sending, paying,
signing and deleting cannot go past "After your OK"; "On its own" for decisions takes the step and
says so; "On its own" for Your world takes the thing in, confirmed; "Suggest" proposes nothing; what
came of it (M2 2.2): decisions taken as suggested or on its own, things kept or not wanted; trust
(M2 2.3): a good record (ten made-up things, all kept) makes Zetlyn suggest more room, its trust shows,
"Not now" holds."""
import json, os, shutil, subprocess, sys, tempfile, time, urllib.request

from zproc import BIN, spawn, stop as stop_group
U = "http://127.0.0.1:7382"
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


def run_and_wait(mid, n):
    call("POST", "/api/mandates/%s/run" % mid, {})
    for _ in range(60):
        items = call("GET", "/api/mandates/%s/items" % mid)
        if isinstance(items, list) and len(items) >= n and items[0]["status"] not in ("new", "running"):
            return items
        time.sleep(0.5)
    return call("GET", "/api/mandates/%s/items" % mid)


def thing(name):
    return next((t for t in call("GET", "/api/world")["things"] if t["name"] == name), None)


if not os.path.isfile(BIN):
    sys.exit("build first: cargo build --release")
here = tempfile.mkdtemp(prefix="zetlyn-levels-e2e-")
inst = spawn([BIN], cwd=here, env={**os.environ, "ZETLYN_NO_NOTIFY": "1", "ZETLYN_PORT": "7382", "ZETLYN_KERNEL_UI": "7383"}, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
try:
    for _ in range(120):
        time.sleep(0.5)
        try:
            urllib.request.urlopen(U + "/api/overview", timeout=2); break
        except Exception:
            pass
    mid = call("POST", "/api/mandates", {"name": "Made-up levels", "kind": "ongoing", "goal": "test the levels", "needs": [], "area": "default"})["id"]

    def flow(name):
        return {"segments": [{"id": "t", "input": "tick", "every_minutes": 100000, "weekdays_only": False, "blocks": [
            {"id": "ask", "type": "ask_you", "settings": {"question": "Keep it?"}},
            {"id": "keep", "type": "keep", "settings": {"open_thing": "commitment", "thing_name": name}}]}]}

    call("POST", "/api/mandates/%s/flow/set" % mid, flow("Made-up first thing"))
    lv = {l["kind"]: l for l in call("GET", "/api/mandates/%s/levels" % mid)["levels"]}
    check("its kinds of action, as it behaved before: it asks, it proposes", lv.get("decide", {}).get("level") == 3 and lv.get("world", {}).get("level") == 2 and lv.get("keep", {}).get("level") == 4 and not lv["decide"]["yours"], lv)
    bad = [call("POST", "/api/mandates/%s/levels" % mid, {"kind": k, "level": 4}) for k in ("send", "pay_sign_delete")]
    check("sending, paying, signing and deleting cannot go past After your OK", all(b.get("status") == 409 for b in bad), bad)
    check("a draft cannot be raised into a send", call("POST", "/api/mandates/%s/levels" % mid, {"kind": "drafts", "level": 3}).get("status") == 409)
    items = run_and_wait(mid, 1)
    check("at After your OK the step asks you", items[0]["status"] == "waiting", [(i["status"], i.get("note")) for i in items])
    # You take it as suggested: the thing is proposed; you do not want it (what came of it, M2 2.2).
    call("POST", "/api/items/%s/answer" % items[0]["id"], {"take": True, "always": False})
    for _ in range(40):
        if thing("Made-up first thing"): break
        time.sleep(0.5)
    first = thing("Made-up first thing")
    check("taken as suggested, the thing is proposed for your OK", first is not None and first.get("new"), first)
    if first:
        call("POST", "/api/world/%s/forget" % first["id"], {})

    # On its own: the decision is taken, the thing taken into Your world.
    call("POST", "/api/mandates/%s/levels" % mid, {"kind": "decide", "level": 4})
    r = call("POST", "/api/mandates/%s/levels" % mid, {"kind": "world", "level": 4})
    check("your levels are kept and shown as yours", {l["kind"]: (l["level"], l["yours"]) for l in r["levels"]}.get("decide") == (4, True), r)
    call("POST", "/api/mandates/%s/flow/set" % mid, flow("Made-up second thing"))
    # A changed flow keeps your levels.
    items = run_and_wait(mid, 2)
    newest = items[0]
    notes = [h.get("note", "") for h in newest.get("history", [])]
    check("On its own: the step is taken and says so", newest["status"] == "done" and any("on its own" in n for n in notes), (newest["status"], notes))
    t2 = thing("Made-up second thing")
    check("On its own: the thing is in Your world, confirmed", t2 is not None and not t2.get("new"), t2)

    # Suggest: nothing goes into Your world.
    call("POST", "/api/mandates/%s/levels" % mid, {"kind": "world", "level": 1})
    call("POST", "/api/mandates/%s/flow/set" % mid, flow("Made-up third thing"))
    items = run_and_wait(mid, 3)
    out = call("GET", "/api/outcomes?mandate=" + mid).get(mid, {})
    # Deciding stays on its own for the third run (only Your world went back to Suggest).
    check("what came of it: one decision taken as suggested, two on their own", out.get("decide", {}).get("accepted") == 1 and out["decide"]["alone"] == 2, out.get("decide"))
    check("what came of it: one thing kept, one you did not want", out.get("world", {}).get("kept") == 1 and out["world"]["not_wanted"] == 1, out.get("world"))
    check("Suggest: nothing proposed, only said", thing("Made-up third thing") is None and items[0]["status"] == "done", [h.get("note") for h in items[0].get("history", [])])

    # Trust per kind (M2 2.3): ten made-up things proposed, all kept → Zetlyn suggests more room.
    tid = call("POST", "/api/mandates", {"name": "Made-up trust", "kind": "ongoing", "goal": "test trust", "needs": [], "area": "default"})["id"]
    names = ["alpha", "bravo", "charlie", "delta", "echo", "foxtrot", "golf", "hotel", "india", "juliet"]
    call("POST", "/api/mandates/%s/flow/set" % tid, {"segments": [
        {"id": "t", "input": "tick", "every_minutes": 100000, "weekdays_only": False, "blocks": [{"id": "each", "type": "for_each", "settings": {"name": "who", "values": ", ".join(names)}}]},
        {"id": "per", "input": "each", "blocks": [{"id": "keep", "type": "keep", "settings": {"open_thing": "commitment", "thing_name": "Made-up call {who}"}}]}]})
    call("POST", "/api/mandates/%s/run" % tid, {})
    for _ in range(80):
        found = [thing("Made-up call " + n) for n in names]
        if all(found): break
        time.sleep(0.5)
    check("ten made-up things proposed for your OK", all(f and f.get("new") for f in found), [bool(f) for f in found])
    raise_needs = lambda: [n for n in call("GET", "/api/situation")["needs"] if n["kind"] == "raise" and n["mandate"] == tid]
    check("no suggestion before the record", not raise_needs())
    for f in found:
        if f: call("POST", "/api/world/%s/confirm" % f["id"], {})
    r = raise_needs()
    check("all ten kept: Zetlyn suggests taking them in on its own", len(r) == 1 and r[0]["refs"] == {"kind": "world", "level": 4} and "10 of 10 kept" in r[0]["detail"], r)
    lv = {l["kind"]: l for l in call("GET", "/api/mandates/%s/levels" % tid)["levels"]}
    check("its trust shows: 100%, 10 of 10 kept", (lv.get("world", {}).get("trust") or {}).get("share") == 1.0 and lv["world"]["trust"]["of"] == 10 and lv["world"]["level"] == 2, lv.get("world"))
    call("POST", "/api/mandates/%s/raise/later" % tid, {"kind": "world"})
    check("Not now: no suggestion for a month", not raise_needs())
finally:
    stop_group(inst, 20)
    shutil.rmtree(here, ignore_errors=True)

print(f"{sum(checks)}/{len(checks)} passed")
sys.exit(0 if all(checks) else 1)
