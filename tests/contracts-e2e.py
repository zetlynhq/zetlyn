#!/usr/bin/env python3
"""My contracts (MILESTONE.md M2 2.6), end to end with made-up contracts and no model: a throwaway
Zetlyn. Builds nothing: run `cargo build --release` and `./get-kernable.sh` first. Stops what it
started, removes its folders. (Reading contracts from mail and documents needs the local model: that
part is checked by `contracts-model-e2e.py`, locally only.)

    python3 tests/contracts-e2e.py     port 7386

Checks: four weeks before the last day to give notice a contract is on Today; one week before it
interrupts; "Keep it" moves it on by its term (or, without one, brings it back after it renewed);
"Later" can bring it back a week before the last day; the notice letter is drafted in German or
English and never goes out (no Gmail draft without a Google connection that may write); handing
"My contracts" over makes its flow: all new mail, and a folder of contract documents, those there
already too; a folder that is not one is refused."""
import datetime, json, os, shutil, subprocess, sys, tempfile, time, urllib.request

from zproc import BIN, spawn, stop as stop_group
U = "http://127.0.0.1:7386"
checks = []


def check(name, ok, detail=""):
    checks.append(bool(ok))
    print(("ok   " if ok else "FAIL ") + name + ("" if ok else " " + json.dumps(detail, default=str, ensure_ascii=False)[:900]), flush=True)


def call(m, p, b=None):
    r = urllib.request.Request(U + p, data=None if b is None else json.dumps(b).encode(), method=m, headers={"X-Zetlyn": "1", "Content-Type": "application/json"})
    try:
        return json.loads(urllib.request.urlopen(r, timeout=60).read() or b"null")
    except urllib.error.HTTPError as e:
        return {"status": e.code, "error": e.read().decode()[:300]}


def start(here):
    p = spawn([BIN], cwd=here, env={**os.environ, "ZETLYN_NO_NOTIFY": "1", "ZETLYN_PORT": "7386", "ZETLYN_KERNEL_UI": "7387"}, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    for _ in range(120):
        time.sleep(0.5)
        try:
            urllib.request.urlopen(U + "/api/overview", timeout=2); return p
        except Exception:
            pass
    return p


def day(n):
    return (datetime.date.today() + datetime.timedelta(days=n)).isoformat()


def thing(id_):
    return next((t for t in call("GET", "/api/world")["things"] if t["id"] == id_), None)


def need(id_):
    return next((n for n in call("GET", "/api/situation")["needs"] if n.get("kind") == "due" and n["refs"].get("thing") == id_), None)


if not os.path.isfile(BIN):
    sys.exit("build first: cargo build --release")
here = tempfile.mkdtemp(prefix="zetlyn-contracts-e2e-")
docs = tempfile.mkdtemp(prefix="zetlyn-contracts-docs-")
inst = start(here)
try:
    add = lambda name, due, notice, every="": call("POST", "/api/world/add", {"kind": "agreement", "name": name, "area": "default", "due": due, "notice": notice, "every": every})["id"]
    # Two weeks' notice: the last day is the end less 14 days.
    soon = add("Contract · Made-up FitBox Studio", day(14 + 20), "2 weeks", "every 12 months")
    week = add("Insurance · Made-up Hausrat AG", day(14 + 5), "2 weeks")
    far = add("Subscription · Made-up Streamly", day(14 + 40), "2 weeks")
    time.sleep(1)
    n = need(soon)
    check("four weeks before the last day it is on Today, not yet interrupting", n and n["level"] == "needs_you" and n["refs"]["by"] == day(20) and n["refs"]["days"] == 20, n)
    n = need(week)
    check("one week before it interrupts: said how long is left", n and n["level"] == "interrupt" and n["why"] == "5 days left to give notice.", n)
    check("further away: not on Today", need(far) is None)

    r = call("POST", "/api/world/%s/keep" % soon, {})
    t = thing(soon)
    end = datetime.date.today() + datetime.timedelta(days=34)
    one_on = end.replace(year=end.year + 1, day=28 if (end.month, end.day) == (2, 29) else end.day).isoformat()
    check("Keep it: the end moves on by its term, and it leaves Today", r.get("ok") and t["due"] == one_on, t)
    check("… and is not on Today any more", need(soon) is None)
    check("… the history says you corrected its end", any(("due %s → %s" % (end.isoformat(), one_on)) in h["what"] and h["by"] == "you" for h in t["history"]), t["history"])
    r = call("POST", "/api/world/%s/keep" % week, {})
    t = thing(week)
    check("Keep it without a known term: it comes back the day after it renewed", r.get("ok") and t["next"] == day(14 + 5 + 1) and need(week) is None, t)

    later = add("Lease · Made-up Garage Müller", day(14 + 22), "2 weeks")
    r = call("POST", "/api/world/%s/later" % later, {"next": day(22 - 7)})
    check("Later: it comes back a week before the last day", r.get("ok") and thing(later)["next"] == day(15) and need(later) is None, thing(later))

    de = call("POST", "/api/world/%s/notice" % far, {"lang": "de"})
    dd = datetime.date.fromisoformat(day(54)).strftime("%d.%m.%Y")
    check("the notice letter in German names the counterpart and the end, unsigned", de.get("subject", "").startswith("Kündigung") and "Made-up Streamly" in de["text"] and dd in de["text"] and "[Ihr Name]" in de["text"] and de["lang"] == "de", de)
    en = call("POST", "/api/world/%s/notice" % far, {"lang": "en"})
    check("… and in English", en.get("subject", "").startswith("Notice of termination") and day(54) in en["text"] and en["gmail"] == [], en)
    g = call("POST", "/api/world/%s/notice-gmail" % far, {"to": "kuendigung@streamly.example", "subject": de["subject"], "text": de["text"]})
    check("no Gmail draft without a Google connection that may write", g.get("status") in (400, 403, 404), g)
    check("a notice for something that is not a contract is refused", call("POST", "/api/world/%s/notice" % call("POST", "/api/world/add", {"kind": "waiting", "name": "Made-up parcel", "area": "default"})["id"], {}).get("status") == 404)

    bad = call("POST", "/api/mandates", {"name": "My contracts", "kind": "ongoing", "goal": "g", "needs": ["mail"], "template": "contracts", "folder": "relative/path", "area": "default"})
    check("a folder that is not a full path is refused, and nothing is made", bad.get("status") == 400 and not any(m["name"] == "My contracts" for m in call("GET", "/api/overview")["mandates"].values()), bad)
    mid = call("POST", "/api/mandates", {"name": "My contracts", "kind": "ongoing", "goal": "No notice period passes.", "needs": ["mail"], "template": "contracts", "folder": docs, "area": "default"}).get("id")
    m = call("GET", "/api/overview")["mandates"].get(mid or "", {})
    segs = (m.get("flow") or {}).get("segments", [])
    check("handed over: all new mail read for contracts", segs and segs[0]["input"] == "mail" and segs[0].get("all_mail") and [b["type"] for b in segs[0]["blocks"]] == ["contracts"], segs)
    check("… and the folder of contract documents, those there already too", len(segs) == 2 and segs[1]["input"] == "folder" and segs[1].get("folder") == docs and segs[1].get("existing") is True and [b["type"] for b in segs[1]["blocks"]] == ["contracts"], segs)
    lv = call("GET", "/api/mandates/%s/levels" % mid)
    world = next((x for x in lv.get("levels", []) if x.get("kind") == "world"), {})
    check("contracts it finds wait for your OK (level 2 for Your world)", world.get("level") == 2, lv)
finally:
    stop_group(inst, 20)
    shutil.rmtree(here, ignore_errors=True)
    shutil.rmtree(docs, ignore_errors=True)

print(f"{sum(checks)}/{len(checks)} passed")
sys.exit(0 if all(checks) else 1)
