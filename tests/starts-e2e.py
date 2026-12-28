#!/usr/bin/env python3
"""Ready starts (MILESTONE.md M2 2.6b), end to end with made-up data and no model: a throwaway Zetlyn.
Builds nothing: run `cargo build --release` and `./get-kernable.sh` first. Stops what it started,
removes its folders.

    python3 tests/starts-e2e.py     port 7394

Checks: a mandate saved as a ready start keeps its steps, goal and limits, never its folder or
answers; the file to give someone says nothing about where it was kept; using your own start makes
the same mandate with your folder and your limits; a start that reads a folder asks for one; a file
someone gave you is checked (not JSON, another kind, another version refused), and its limits only
narrow: a level above the usual one is left out and said; building blocks Zetlyn lacks are named;
removing a start leaves the mandates made from it."""
import json, os, shutil, subprocess, sys, tempfile, time, urllib.request

from zproc import BIN, spawn, stop as stop_group
U = "http://127.0.0.1:7394"
checks = []


def check(name, ok, detail=""):
    checks.append(bool(ok))
    print(("ok   " if ok else "FAIL ") + name + ("" if ok else " " + json.dumps(detail, default=str, ensure_ascii=False)[:900]), flush=True)


def call(m, p, b=None, raw=None):
    data = raw.encode() if raw is not None else (None if b is None else json.dumps(b).encode())
    r = urllib.request.Request(U + p, data=data, method=m, headers={"X-Zetlyn": "1", "Content-Type": "text/plain" if raw is not None else "application/json"})
    try:
        return json.loads(urllib.request.urlopen(r, timeout=60).read() or b"null")
    except urllib.error.HTTPError as e:
        return {"status": e.code, "error": e.read().decode()[:300]}


def level(mid, kind):
    return next((x["level"] for x in call("GET", "/api/mandates/%s/levels" % mid)["levels"] if x["kind"] == kind), None)


if not os.path.isfile(BIN):
    sys.exit("build first: cargo build --release")
here = tempfile.mkdtemp(prefix="zetlyn-starts-e2e-")
docs = tempfile.mkdtemp(prefix="zetlyn-starts-docs-")
mine = tempfile.mkdtemp(prefix="zetlyn-starts-mine-")
inst = spawn([BIN], cwd=here, env={**os.environ, "ZETLYN_NO_NOTIFY": "1", "ZETLYN_PORT": "7394", "ZETLYN_KERNEL_UI": "7395"}, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
try:
    for _ in range(120):
        time.sleep(0.5)
        try:
            urllib.request.urlopen(U + "/api/overview", timeout=2); break
        except Exception:
            pass
    mid = call("POST", "/api/mandates", {"name": "My contracts", "kind": "ongoing", "goal": "No notice period passes.", "needs": ["mail"], "template": "contracts", "folder": docs, "area": "default"})["id"]
    call("POST", "/api/mandates/%s/levels" % mid, {"kind": "world", "level": 4})
    call("POST", "/api/mandates/%s/keep-runs" % mid, {"days": 7})
    r = call("POST", "/api/mandates/%s/save-start" % mid)
    s = r.get("start", {})
    check("saved as a ready start: steps, goal and limits", s.get("goal") == "No notice period passes." and s.get("levels") == {"world": 4} and s.get("keep_runs_days") == 7 and [b["type"] for b in s["flow"]["segments"][0]["blocks"]] == ["contracts"], s)
    check("… never its folder: whoever uses it names one", docs not in json.dumps(s) and s.get("needs_folder") is True and s.get("origin") == "here", s)
    req = urllib.request.Request(U + "/api/starts/%s/file" % s["id"])
    with urllib.request.urlopen(req) as f:
        disp, text = f.headers.get("Content-Disposition", ""), f.read().decode()
    fv = json.loads(text)
    check("the file to give someone: downloaded, without where it was kept", "attachment" in disp and ".zetlyn-start.json" in disp and not {"id", "origin", "saved_at"} & set(fv) and fv["zetlyn"] == "zetlyn ready start" and docs not in text, (disp, list(fv)))

    check("a start that reads a folder asks for one", call("POST", "/api/starts/%s/use" % s["id"], {}).get("status") == 400)
    u = call("POST", "/api/starts/%s/use" % s["id"], {"folder": mine, "name": "My contracts again"})
    m2 = call("GET", "/api/overview")["mandates"].get(u.get("id", ""), {})
    segs = (m2.get("flow") or {}).get("segments", [])
    check("used again: the same steps, with your folder", m2.get("name") == "My contracts again" and len(segs) == 2 and segs[1]["folder"] == mine and [b["type"] for b in segs[1]["blocks"]] == ["contracts"], m2)
    check("… and your limits, as you saved them", level(u["id"], "world") == 4 and m2.get("keep_runs_days") == 7 and u.get("left_out") == [], (u, m2.get("keep_runs_days")))

    check("not JSON is refused", call("POST", "/api/starts/file", raw="hello").get("status") == 400)
    check("another kind of file is refused", call("POST", "/api/starts/file", raw=json.dumps({**fv, "zetlyn": "something"})).get("status") == 400)
    check("another version is refused", "version 2" in call("POST", "/api/starts/file", raw=json.dumps({**fv, "version": 2})).get("error", ""))
    theirs = {**fv, "name": "Shared contracts", "levels": {"world": 5, "drafts": 1}}
    theirs["flow"]["segments"][0]["blocks"].append({"id": "extra", "type": "made_up_block", "settings": {}})
    a = call("POST", "/api/starts/file", raw=json.dumps(theirs)).get("start", {})
    check("a file someone gave you is kept, marked as from a file", a.get("origin") == "file" and a.get("name") == "Shared contracts", a)
    shown = call("GET", "/api/starts/%s" % a["id"])
    check("… shown in words before it is used, missing blocks named", shown.get("lines") and shown.get("missing") == ["made_up_block"], shown)
    u3 = call("POST", "/api/starts/%s/use" % a["id"], {"folder": mine})
    check("its limits only narrow: more on its own is left out and said", level(u3["id"], "world") == 2 and u3.get("left_out") == ["world"] and u3.get("missing") == ["made_up_block"], u3)

    call("POST", "/api/starts/%s/remove" % s["id"])
    check("removed: gone from the list, the mandates made from it stay", not any(x["id"] == s["id"] for x in call("GET", "/api/starts")) and u["id"] in call("GET", "/api/overview")["mandates"])
finally:
    stop_group(inst, 20)
    for d in (here, docs, mine):
        shutil.rmtree(d, ignore_errors=True)

print(f"{sum(checks)}/{len(checks)} passed")
sys.exit(0 if all(checks) else 1)
