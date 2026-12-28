#!/usr/bin/env python3
"""Findings you can rely on, with the local model (MILESTONE.md M1 1.2), made-up bills only: a throwaway
Zetlyn reads bills from a folder with the built-in model (Qwen3 8B, its file linked from Ollama's store
where it has it). Not in CI (it needs the model). Builds nothing: run `cargo build --release` and
`./get-kernable.sh` first. Stops what it started, removes its folders.

    python3 tests/findings-e2e.py     port 7378

Checks: each value carries its passage and checked or unsure; a due date the model miscounts is
unsure, its source the payment term; the whole text opens with the values; you correct a value, it
is yours and kept for the sender; the next bill from that sender with another account number is
unsure ("differs from your correction"), not taken as read."""
import json, os, shutil, subprocess, sys, tempfile, time, urllib.request

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "experiments", "usecases"))
from zproc import BIN, spawn, stop as stop_group
from harness import pdf

U = "http://127.0.0.1:7378"
checks = []


def check(name, ok, detail=""):
    checks.append(bool(ok))
    print(("ok   " if ok else "FAIL ") + name + ("" if ok else " " + json.dumps(detail, default=str, ensure_ascii=False)[:700]), flush=True)


def call(m, p, b=None):
    r = urllib.request.Request(U + p, data=None if b is None else json.dumps(b).encode(), method=m, headers={"X-Zetlyn": "1", "Content-Type": "application/json"})
    try:
        return json.loads(urllib.request.urlopen(r, timeout=300).read() or b"null")
    except urllib.error.HTTPError as e:
        return {"status": e.code, "error": e.read().decode()[:300]}


def bill(name, number, iban):
    return pdf(["Stadtwerke Musterstadt (made up)", "Rechnung Nr. " + number, "Rechnungsdatum: 21.12.2026", "Strom, Dezember 2026",
                "Rechnungsbetrag: 84,20 EUR", "Zahlbar innerhalb von 14 Tagen ohne Abzug.", "IBAN " + iban])


def read(mid, n):
    for _ in range(150):
        docs = call("GET", "/api/mandates/%s/documents" % mid)
        if isinstance(docs, list) and len([d for d in docs if d.get("read")]) >= n:
            return docs
        time.sleep(2)
    return docs


if not os.path.isfile(BIN):
    sys.exit("build first: cargo build --release")
here = tempfile.mkdtemp(prefix="zetlyn-findings-e2e-")
# The bills in a folder of their own: Zetlyn's working folder starts empty.
bills = tempfile.mkdtemp(prefix="zetlyn-findings-bills-")
inst = spawn([BIN], cwd=here, env={**os.environ, "ZETLYN_NO_NOTIFY": "1", "ZETLYN_PORT": "7378", "ZETLYN_KERNEL_UI": "7380"}, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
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
    mid = call("POST", "/api/mandates", {"name": "My bills", "kind": "ongoing", "goal": "bills", "needs": [], "area": "default"})["id"]
    blk = lambda i, t, st: {"id": i, "type": t, "settings": st}
    call("POST", "/api/mandates/%s/flow/set" % mid, {"segments": [{"id": "folder", "input": "folder", "folder": bills, "existing": False, "blocks": [
        blk("sort", "model_sort", {"labels": "invoice, reminder, receipt, credit-note, other"}),
        blk("read", "model_read", {"fields": "sender, number, amount:money, currency, date:date, due:date, iban:iban, what:note", "required": "amount", "only_labels": "invoice, reminder, receipt, credit-note"}),
        blk("keep", "keep", {})]}]})
    time.sleep(3)
    open(os.path.join(bills, "bill-1.pdf"), "wb").write(bill("bill-1", "2026-4471", "DE89 3704 0044 0532 0130 00"))
    d = read(mid, 1)[0]
    r = d["read"]
    src = r.get("sources", {})
    check("the amount with its passage, checked", src.get("amount", {}).get("sure") == "checked" and "84,20" in src.get("amount", {}).get("passage", ""), src.get("amount"))
    check("the date with its passage, checked", src.get("date", {}).get("sure") == "checked" and "21.12.2026" in src.get("date", {}).get("passage", ""), src.get("date"))
    due = src.get("due", {})
    check("the due date's source is the payment term (checked if right, unsure with why if miscounted)", "14 Tagen" in due.get("passage", "") and (due.get("sure") == "checked" or "miscounted" in due.get("why", "")), due)
    whole = call("GET", "/api/documents/%s/text" % d["sha256"])
    check("the whole text opens, with the values and their sources", "Rechnungsbetrag" in whole.get("text", "") and whole.get("sources", {}).get("amount") and whole.get("fields", {}).get("amount") == 84.2, {k: whole.get(k) for k in ("title", "fields")})
    # You correct the account number: yours, kept for the sender.
    fixed = call("POST", "/api/documents/%s/correct" % d["sha256"], {"field": "iban", "value": "DE02 1203 0000 0000 2020 51"})
    check("corrected: yours", fixed.get("ok") and fixed["sources"]["iban"]["sure"] == "you" and fixed["fields"]["iban"] == "DE02 1203 0000 0000 2020 51", fixed)
    corr = [json.loads(l) for l in open(os.path.join(here, "data", "corrections.jsonl"))]
    check("kept for the sender", len(corr) == 1 and corr[0]["field"] == "iban" and "stadtwerke musterstadt" in corr[0]["party"], corr)
    check("a wrong value is refused", call("POST", "/api/documents/%s/correct" % d["sha256"], {"field": "amount", "value": "abc"}).get("status") == 400)
    # The next bill from the same sender names the old account: unsure, not taken as read.
    open(os.path.join(bills, "bill-2.pdf"), "wb").write(bill("bill-2", "2026-4472", "DE89 3704 0044 0532 0130 00"))
    call("POST", "/api/mandates/%s/run" % mid, {})  # the folder is looked at every 5 minutes; now at once
    docs = read(mid, 2)
    d2 = next((x for x in docs if x["sha256"] != d["sha256"]), {})
    s2 = ((d2.get("read") or {}).get("sources") or {}).get("iban", {})
    check("the next bill's other account number is unsure: differs from your correction", s2.get("sure") == "unsure" and "your correction" in s2.get("why", ""), (d2.get("read") or {}).get("sources"))
    check("and it says so among the doubts", any("your correction" in x for x in (d2.get("read") or {}).get("doubts", [])), (d2.get("read") or {}).get("doubts"))
finally:
    stop_group(inst, 20)
    shutil.rmtree(here, ignore_errors=True)
    shutil.rmtree(bills, ignore_errors=True)

print(f"{sum(checks)}/{len(checks)} passed")
sys.exit(0 if all(checks) else 1)
