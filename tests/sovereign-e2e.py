#!/usr/bin/env python3
"""The verified outside model (sovereign inference, decided 2026-12-28), end to end without a model:
a throwaway Zetlyn and a test provider on this computer (`fakesovereign.py`, never verified, and said
so). Builds nothing: run `cargo build --release` and `./get-kernable.sh` first. Stops what it
started, removes its folder. (Steps really sent: `sovereign-model-e2e.py`, locally.)

    python3 tests/sovereign-e2e.py     ports 7406 (Zetlyn), 7408 (test provider)

Checks: off by default; the check before sending, passed and failed; a key is kept only once the
provider accepted it, and never shown; an area can be switched on only with a key, an unknown area
or model is refused; a model step can be marked and unmarked, other steps not; Tools lists it; a
failed check of a step comes to Today until a check passes; forgetting the key switches it off
everywhere."""
import json, os, shutil, subprocess, sys, tempfile, time, urllib.request

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from zproc import BIN, spawn, stop as stop_group
from fakesovereign import Fake, KEY

U = "http://127.0.0.1:7406"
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
fake = Fake(7408)
here = tempfile.mkdtemp(prefix="zetlyn-sovereign-e2e-")
inst = spawn([BIN], cwd=here, env={**os.environ, "ZETLYN_NO_NOTIFY": "1", "ZETLYN_PORT": "7406", "ZETLYN_KERNEL_UI": "7407", "ZETLYN_SOVEREIGN_TEST": "http://127.0.0.1:7408"}, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
try:
    for _ in range(120):
        time.sleep(0.5)
        try:
            urllib.request.urlopen(U + "/api/overview", timeout=2); break
        except Exception:
            pass
    d = call("GET", "/api/sovereign")
    check("off by default: no key, no area, said to be a test provider", d.get("has_key") is False and d.get("areas") == [] and d.get("test") is True and d.get("model") == "gpt-oss-120b", d)
    check("an area cannot be switched on without a key", call("POST", "/api/sovereign/settings", {"areas": ["default"]}).get("status") == 400)
    c = call("POST", "/api/sovereign/check")
    check("the check before sending passes", c.get("ok") is True and "not verified" in c.get("code_repo", ""), c)
    check("a key the provider does not accept is not kept", call("POST", "/api/sovereign/key", {"key": "wrong-key-123"}).get("status") == 400 and call("GET", "/api/sovereign")["has_key"] is False)
    fake.fail = True
    r = call("POST", "/api/sovereign/key", {"key": KEY})
    check("with a failed check the key is not even tried", r.get("status") == 400 and "check failed" in r.get("error", ""), r)
    fake.fail = False
    check("an accepted key is kept", call("POST", "/api/sovereign/key", {"key": KEY}).get("ok") and call("GET", "/api/sovereign")["has_key"] is True)
    check("… and never shown again", KEY not in json.dumps(call("GET", "/api/sovereign")) and KEY not in json.dumps(call("GET", "/api/tools")))
    check("an unknown area or model is refused", call("POST", "/api/sovereign/settings", {"areas": ["nowhere"]}).get("status") == 400 and call("POST", "/api/sovereign/settings", {"areas": [], "model": "any"}).get("status") == 400)
    d = call("POST", "/api/sovereign/settings", {"areas": ["default"], "model": "llama3-3-70b"})
    check("switched on for an area, with a model", d.get("areas") == ["default"] and d.get("model") == "llama3-3-70b", d)
    tools = call("GET", "/api/tools")
    tool = next((t for t in tools if t["id"] == "sovereign"), {})
    check("Tools lists it as sending out, set up", tool.get("reach") == "sends" and tool.get("set_up") is True, tool)

    mid = call("POST", "/api/mandates", {"name": "My mail", "kind": "ongoing", "goal": "Sort my mail.", "needs": ["mail"], "template": "inbox", "area": "default"})["id"]
    steps = [b for s in call("GET", "/api/overview")["mandates"][mid]["flow"]["segments"] for b in s["blocks"]]
    # Ready-made mandates are made of skills (2027-01-01): the sorting step uses "sort-mail".
    runs = lambda b: {"sort-mail": "model_sort", "summarize-mail": "model_write", "draft-reply": "model_write"}.get(b["settings"].get("skill"), b["type"]) if b["type"] == "skill" else b["type"]
    sort = next(b["id"] for b in steps if runs(b) == "model_sort")
    other = next(b["id"] for b in steps if runs(b) not in ("model_sort", "model_read", "model_write"))
    check("a model step can be marked", call("POST", "/api/mandates/%s/steps/%s/outside" % (mid, sort), {"on": True}).get("ok"))
    desc = call("GET", "/api/mandates/%s/description" % mid)
    check("… and the description says so", any(l.get("outside") for l in desc.get("lines", []) if l["id"] == "step:" + sort), desc.get("lines"))
    check("another kind of step cannot", call("POST", "/api/mandates/%s/steps/%s/outside" % (mid, other), {"on": True}).get("status") == 400)
    call("POST", "/api/mandates/%s/steps/%s/outside" % (mid, sort), {"on": False})
    check("unmarked again", not any(l.get("outside") for l in call("GET", "/api/mandates/%s/description" % mid)["lines"]))

    # A step whose check failed: recorded by Zetlyn (as a model step would), shown on Today.
    uses = os.path.join(here, "data", "sovereign", "uses.jsonl")
    with open(uses, "a") as f:
        f.write(json.dumps({"at": int(time.time()) + 5, "area": "default", "mandate": mid, "step": sort, "why": "marked", "model": "gpt-oss-120b", "code": "", "chars": 10, "ok": False, "error": "the check failed: test"}) + "\n")
    card = [n for n in call("GET", "/api/situation")["needs"] if n["kind"] == "sovereign_failed"]
    check("a failed check comes to Today: nothing was sent", len(card) == 1 and "Nothing was sent" in card[0]["detail"] and card[0]["level"] == "needs_you", card)
    time.sleep(6)
    call("POST", "/api/sovereign/check")
    check("… until a check passes", not [n for n in call("GET", "/api/situation")["needs"] if n["kind"] == "sovereign_failed"])
    call("POST", "/api/sovereign/forget")
    d = call("GET", "/api/sovereign")
    check("forgetting the key switches it off everywhere", d.get("has_key") is False and d.get("areas") == [], d)
    check("nothing was ever sent to the provider in all this", fake.chats == [], fake.chats)
finally:
    stop_group(inst, 20)
    shutil.rmtree(here, ignore_errors=True)

print(f"{sum(checks)}/{len(checks)} passed")
sys.exit(0 if all(checks) else 1)
