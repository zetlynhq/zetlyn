#!/usr/bin/env python3
"""My contracts with the local model (MILESTONE.md M2 2.6), made-up documents only: a throwaway Zetlyn
hands "My contracts" over with a folder of contract documents and reads them with the built-in model
(Qwen3 8B, its file linked from Ollama's store where it has it). Not in CI (it needs the model).
Builds nothing: run `cargo build --release` and `./get-kernable.sh` first. Stops what it started,
removes its folders.

    python3 tests/contracts-model-e2e.py     port 7388

Checks: a membership contract in the folder (there before the hand-over) is proposed to Your world
with its end, notice period, term and fee, waiting for your OK and linked to the mandate; a bill is
no contract; a later letter from the same provider with another end does not change the end you
confirmed: both are shown for you to decide."""
import json, os, shutil, subprocess, sys, tempfile, time, urllib.request

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "experiments", "usecases"))
from zproc import BIN, spawn, stop as stop_group
from harness import pdf

U = "http://127.0.0.1:7388"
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


def contracts():
    return [t for t in call("GET", "/api/world")["things"] if t["kind"] == "agreement"]


if not os.path.isfile(BIN):
    sys.exit("build first: cargo build --release")
here = tempfile.mkdtemp(prefix="zetlyn-contracts-model-e2e-")
docs = tempfile.mkdtemp(prefix="zetlyn-contracts-model-docs-")
inst = spawn([BIN], cwd=here, env={**os.environ, "ZETLYN_NO_NOTIFY": "1", "ZETLYN_PORT": "7388", "ZETLYN_KERNEL_UI": "7389"}, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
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
    # There before the hand-over: read too.
    open(os.path.join(docs, "fitbox-vertrag.pdf"), "wb").write(pdf(["FitBox Studio GmbH (made up)", "Mitgliedsvertrag Nr. 55021", "Beginn: 01.04.2026",
        "Mindestlaufzeit: 12 Monate, bis 31.03.2027.", "Der Vertrag verlaengert sich automatisch um jeweils 12 Monate,",
        "wenn er nicht mit einer Frist von 3 Monaten zum Laufzeitende gekuendigt wird.", "Monatsbeitrag: 29,90 EUR"]))
    open(os.path.join(docs, "stadtwerke-rechnung.pdf"), "wb").write(pdf(["Stadtwerke Musterstadt (made up)", "Rechnung Nr. 2026-4471", "Rechnungsdatum: 21.12.2026",
        "Strom, Dezember 2026", "Rechnungsbetrag: 84,20 EUR", "Zahlbar bis 04.01.2027."]))
    mid = call("POST", "/api/mandates", {"name": "My contracts", "kind": "ongoing", "goal": "No notice period passes.", "needs": ["mail"], "template": "contracts", "folder": docs, "area": "default"})["id"]
    call("POST", "/api/mandates/%s/run" % mid, {})
    t = None
    for _ in range(150):
        t = next((x for x in contracts() if "fitbox" in x["name"].lower()), None)
        if t: break
        time.sleep(2)
    check("the contract in the folder is proposed to Your world", t is not None, contracts())
    t = t or {}
    check("… with its end, notice period and term", t.get("due") == "2027-03-31" and t.get("notice") == "3 months" and t.get("every") == "every 12 months", t)
    check("… and its fee", t.get("cost", {}).get("amount") == 29.9 and t.get("cost", {}).get("per") == "month", t.get("cost"))
    check("… waiting for your OK, linked to the mandate", t.get("new") is True and "mandate:%s" % mid in t.get("links", []), t)
    time.sleep(20)
    check("a bill is no contract", not any("stadtwerke" in x["name"].lower() for x in contracts()), [x["name"] for x in contracts()])
    call("POST", "/api/world/%s/confirm" % t["id"], {})
    open(os.path.join(docs, "fitbox-brief.pdf"), "wb").write(pdf(["FitBox Studio GmbH (made up)", "Ihr Mitgliedsvertrag Nr. 55021", "Sehr geehrte Mitglieder,",
        "wir bestaetigen: Ihr Vertrag endet am 30.04.2027.", "Kuendigungsfrist: 3 Monate.", "Mit sportlichen Gruessen, Ihr FitBox Team"]))
    call("POST", "/api/mandates/%s/run" % mid, {})
    t2 = {}
    for _ in range(150):
        t2 = next((x for x in contracts() if x["id"] == t["id"]), {})
        if t2.get("conflict"): break
        time.sleep(2)
    check("a later letter with another end leaves yours, and shows both for you to decide", t2.get("due") == "2027-03-31" and "2027-04-30" in t2.get("conflict", "") and t2.get("new") is True, t2)
    check("only one contract for the provider", len([x for x in contracts() if "fitbox" in x["name"].lower()]) == 1, [x["name"] for x in contracts()])
finally:
    stop_group(inst, 20)
    shutil.rmtree(here, ignore_errors=True)
    shutil.rmtree(docs, ignore_errors=True)

print(f"{sum(checks)}/{len(checks)} passed")
sys.exit(0 if all(checks) else 1)
