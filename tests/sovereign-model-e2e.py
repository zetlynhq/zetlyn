#!/usr/bin/env python3
"""The verified outside model with the local model beside it (sovereign inference), made-up bills only:
a throwaway Zetlyn with the built-in model (Qwen3 8B) and a test provider on this computer
(`fakesovereign.py`, never verified, and said so) that records every request it receives. Not in CI
(it needs the model). Builds nothing: run `cargo build --release` and `./get-kernable.sh` first.
Stops what it started, removes its folders.

    python3 tests/sovereign-model-e2e.py     ports 7410 (Zetlyn), 7412 (test provider)

Checks: a marked step in an area switched on goes to the outside model after its check, the step
before it (unmarked, the local model fine) does not; the use is recorded without content and shown
on Today and in Tools; a bill about health never leaves, it is read here; when the check fails,
nothing is sent, the step is read here, and Today says so."""
import json, os, shutil, subprocess, sys, tempfile, time, urllib.request

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "experiments", "usecases"))
from zproc import BIN, spawn, stop as stop_group
from fakesovereign import Fake, KEY
from harness import pdf

U = "http://127.0.0.1:7410"
checks = []


def check(name, ok, detail=""):
    checks.append(bool(ok))
    print(("ok   " if ok else "FAIL ") + name + ("" if ok else " " + json.dumps(detail, default=str, ensure_ascii=False)[:900]), flush=True)


def call(m, p, b=None):
    r = urllib.request.Request(U + p, data=None if b is None else json.dumps(b).encode(), method=m, headers={"X-Zetlyn": "1", "Content-Type": "application/json"})
    try:
        return json.loads(urllib.request.urlopen(r, timeout=300).read() or b"null")
    except urllib.error.HTTPError as e:
        return {"status": e.code, "error": e.read().decode()[:300]}


def read(mid, n):
    docs = []
    for _ in range(150):
        docs = call("GET", "/api/mandates/%s/documents" % mid)
        if isinstance(docs, list) and len([d for d in docs if d.get("read")]) >= n:
            return docs
        time.sleep(2)
    return docs


def fields_of(docs, name):
    d = next((x for x in docs if x.get("name") == name), {})
    return ((d.get("read") or {}).get("fields")) or {}


if not os.path.isfile(BIN):
    sys.exit("build first: cargo build --release")
fake = Fake(7412)
here = tempfile.mkdtemp(prefix="zetlyn-sovereign-model-e2e-")
bills = tempfile.mkdtemp(prefix="zetlyn-sovereign-bills-")
inst = spawn([BIN], cwd=here, env={**os.environ, "ZETLYN_NO_NOTIFY": "1", "ZETLYN_PORT": "7410", "ZETLYN_KERNEL_UI": "7411", "ZETLYN_SOVEREIGN_TEST": "http://127.0.0.1:7412"}, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
try:
    for _ in range(120):
        time.sleep(0.5)
        try:
            urllib.request.urlopen(U + "/api/overview", timeout=2); break
        except Exception:
            pass
    call("POST", "/api/model/pull", {"model": "builtin/qwen3-8b"})
    for _ in range(60):
        if call("GET", "/api/model").get("pull", {}).get("done"): break
        time.sleep(2)
    call("POST", "/api/model/use", {"model": "builtin/qwen3-8b"})
    call("POST", "/api/sovereign/key", {"key": KEY})
    call("POST", "/api/sovereign/settings", {"areas": ["default"]})
    mid = call("POST", "/api/mandates", {"name": "My bills", "kind": "ongoing", "goal": "bills", "needs": [], "area": "default"})["id"]
    blk = lambda i, t, st: {"id": i, "type": t, "settings": st}
    call("POST", "/api/mandates/%s/flow/set" % mid, {"segments": [{"id": "folder", "input": "folder", "folder": bills, "existing": False, "blocks": [
        blk("sort", "model_sort", {"labels": "invoice, other"}),
        blk("read", "model_read", {"fields": "sender, amount:money", "required": "amount", "only_labels": "invoice", "outside": True}),
        blk("keep", "keep", {})]}]})
    time.sleep(3)
    open(os.path.join(bills, "stadtwerke.pdf"), "wb").write(pdf(["Made-up Stadtwerke Musterstadt", "Rechnung Nr. 2026-4471", "Rechnungsdatum: 21.12.2026", "Strom, Dezember 2026", "Rechnungsbetrag: 84,20 EUR"]))
    call("POST", "/api/mandates/%s/run" % mid, {})
    f = fields_of(read(mid, 1), "stadtwerke.pdf")
    # The test provider answers 42 and "outside": 42 is kept (and checked as unsure against the text),
    # "outside" is not in the bill and is dropped by Zetlyn's own checks, as any answer would be.
    check("the marked step went to the outside model after its check", f.get("amount") == 42 and len(fake.chats) == 1, {"fields": f, "chats": len(fake.chats)})
    check("… and its answer was checked against the bill like any other", "sender" not in f or f.get("sender") != "outside", f)
    check("… the unmarked step before it stayed here", fake.chats and all(c["messages"][0]["content"].startswith("You copy fields") for c in fake.chats), [c["messages"][0]["content"][:60] for c in fake.chats])
    s = call("GET", "/api/sovereign")
    u = s["uses"][0] if s.get("uses") else {}
    check("recorded: which step and why, never its content", u.get("ok") and u.get("step") == "read" and u.get("why") == "marked" and "Stadtwerke" not in json.dumps(s), u)
    check("on Today", call("GET", "/api/situation").get("sovereign", {}).get("sent") == 1)
    tool = next((t for t in call("GET", "/api/tools") if t["id"] == "sovereign"), {})
    check("and in Tools", "verified outside model" in json.dumps(tool).lower() and tool.get("set_up"), tool.get("last"))

    open(os.path.join(bills, "arzt.pdf"), "wb").write(pdf(["Praxis Dr. Muster (made up)", "Arztrechnung Nr. 77", "Rechnungsdatum: 22.12.2026", "Behandlung beim Arzt", "Rechnungsbetrag: 60,00 EUR"]))
    call("POST", "/api/mandates/%s/run" % mid, {})
    f = fields_of(read(mid, 2), "arzt.pdf")
    check("a bill about health never leaves: read here", f.get("amount") == 60.0 and len(fake.chats) == 1, {"fields": f, "chats": len(fake.chats)})

    fake.fail = True
    open(os.path.join(bills, "streamly.pdf"), "wb").write(pdf(["Made-up Streamly GmbH", "Rechnung Nr. S-1", "Rechnungsdatum: 23.12.2026", "Abo Dezember", "Rechnungsbetrag: 9,99 EUR"]))
    call("POST", "/api/mandates/%s/run" % mid, {})
    f = fields_of(read(mid, 3), "streamly.pdf")
    check("the check failed: nothing sent, the step read here", f.get("amount") == 9.99 and len(fake.chats) == 1, {"fields": f, "chats": len(fake.chats)})
    card = [n for n in call("GET", "/api/situation")["needs"] if n["kind"] == "sovereign_failed"]
    check("… and Today says so", len(card) == 1, card)
finally:
    stop_group(inst, 20)
    shutil.rmtree(here, ignore_errors=True)
    shutil.rmtree(bills, ignore_errors=True)

print(f"{sum(checks)}/{len(checks)} passed")
sys.exit(0 if all(checks) else 1)
