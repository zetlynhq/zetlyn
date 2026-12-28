#!/usr/bin/env python3
"""Websites under control (MILESTONE.md M4 4.1a), end to end without a model or a browser: a throwaway
Zetlyn. Builds nothing: run `cargo build --release` and `./get-kernable.sh` first. Stops what it
started, removes its folder. (Real runs on a made-up portal: `websites-model-e2e.py`, locally.)

    python3 tests/websites-e2e.py     port 7436

Checks: a site is added only with an https address (plain http only on this computer), once; your
list is in data/, the browser profile is not; a try needs words and a model; handed over, it is a
mandate whose documents are read like bills; Tools lists it; the catalogue has its step; a removed
site is gone from your list."""
import json, os, shutil, subprocess, sys, tempfile, time, urllib.request

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from zproc import BIN, spawn, stop as stop_group

U = "http://127.0.0.1:7436"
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


if not os.path.isfile(BIN):
    sys.exit("build first: cargo build --release")
here = tempfile.mkdtemp(prefix="zetlyn-websites-e2e-")
inst = spawn([BIN], cwd=here, env={**os.environ, "ZETLYN_NO_NOTIFY": "1", "ZETLYN_PORT": "7436", "ZETLYN_KERNEL_UI": "7437"}, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
try:
    for _ in range(120):
        time.sleep(0.5)
        try:
            urllib.request.urlopen(U + "/api/overview", timeout=2); break
        except Exception:
            pass
    check("a plain http address elsewhere is refused", call("POST", "/api/websites", {"url": "http://portal.example-versicherung.de/"}).get("status") == 400)
    check("something that is no web address is refused", call("POST", "/api/websites", {"url": "javascript:alert(1)"}).get("status") == 400)
    s = call("POST", "/api/websites", {"name": "Made-up Versicherung", "url": "https://portal.example-versicherung.de/login"}).get("site", {})
    check("an https site is added, with its host", s.get("host") == "portal.example-versicherung.de" and s.get("name") == "Made-up Versicherung", s)
    check("… once", call("POST", "/api/websites", {"url": "https://portal.example-versicherung.de/other"}).get("status") == 400)
    check("your list is in data/, never a password in it; the browser profile is not in data/", os.path.isfile(os.path.join(here, "data", "websites", "sites.json")) and "password" not in open(os.path.join(here, "data", "websites", "sites.json")).read() and not os.path.exists(os.path.join(here, "data", "browser")))
    check("a try needs words", call("POST", "/api/websites/%s/try" % s["id"], {"goal": ""}).get("status") == 400)
    check("… and a model", "model" in call("POST", "/api/websites/%s/try" % s["id"], {"goal": "Download the newest statement"}).get("error", ""))
    h = call("POST", "/api/websites/%s/hand-over" % s["id"], {"goal": "Download the newest statement from the postbox", "days": 7})
    m = call("GET", "/api/overview")["mandates"].get(h.get("id", ""), {})
    segs = (m.get("flow") or {}).get("segments", [])
    check("handed over: a mandate every 7 days, its documents read like bills", segs and segs[0]["blocks"][0]["type"] == "web_task" and segs[0]["blocks"][0]["settings"]["site"] == s["id"] and segs[0].get("every_minutes") == 7 * 1440 and [b["type"] for b in segs[1]["blocks"]] == ["model_sort", "model_read", "keep"] and m.get("space") == "default", segs)
    tool = next((t for t in call("GET", "/api/tools") if t["id"] == "websites"), {})
    check("Tools lists it, reaching outside", tool.get("reach") == "outside" and tool.get("set_up") is True, tool)
    cat = call("GET", "/api/blocks")["catalogue"]
    check("the catalogue has the step, which reads and keeps", any(b["kind"] == "web_task" and b.get("effects") == ["reads", "keeps"] for b in cat), [b["kind"] for b in cat])
    call("POST", "/api/websites/%s/remove" % s["id"], {})
    check("removed: gone from your list", call("GET", "/api/websites")["sites"] == [])
finally:
    stop_group(inst, 20)
    shutil.rmtree(here, ignore_errors=True)

print(f"{sum(checks)}/{len(checks)} passed")
sys.exit(0 if all(checks) else 1)
