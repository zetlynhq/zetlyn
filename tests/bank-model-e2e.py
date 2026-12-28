#!/usr/bin/env python3
"""My bank statements with the local model (MILESTONE.md M2 2.7a), a made-up PDF statement only: a
throwaway Zetlyn hands "My bank statements" over with a folder and reads the statement in it with the
built-in model (Qwen3 8B, its file linked from Ollama's store where it has it). Not in CI (it needs
the model). Builds nothing: run `cargo build --release` and `./get-kernable.sh` first. Stops what it
started, removes its folders.

    python3 tests/bank-model-e2e.py     port 7400

Checks: every booking of the statement is read, with its day, payee and sign; each is checked
against its line in the text; the balances are no bookings; the account is the statement's IBAN;
month by month adds them up; of two bills "My bills" read, the one a booking pays is paid, the
other is not paid yet after its due date and shows on Today until you say it was paid."""
import json, os, shutil, subprocess, sys, tempfile, time, urllib.request

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "experiments", "usecases"))
from zproc import BIN, spawn, stop as stop_group
from harness import pdf

U = "http://127.0.0.1:7400"
checks = []


def check(name, ok, detail=""):
    checks.append(bool(ok))
    print(("ok   " if ok else "FAIL ") + name + ("" if ok else " " + json.dumps(detail, default=str, ensure_ascii=False)[:1200]), flush=True)


def call(m, p, b=None):
    r = urllib.request.Request(U + p, data=None if b is None else json.dumps(b).encode(), method=m, headers={"X-Zetlyn": "1", "Content-Type": "application/json"})
    try:
        return json.loads(urllib.request.urlopen(r, timeout=300).read() or b"null")
    except urllib.error.HTTPError as e:
        return {"status": e.code, "error": e.read().decode()[:300]}


if not os.path.isfile(BIN):
    sys.exit("build first: cargo build --release")
here = tempfile.mkdtemp(prefix="zetlyn-bank-model-e2e-")
docs = tempfile.mkdtemp(prefix="zetlyn-bank-model-docs-")
inst = spawn([BIN], cwd=here, env={**os.environ, "ZETLYN_NO_NOTIFY": "1", "ZETLYN_PORT": "7400", "ZETLYN_KERNEL_UI": "7401"}, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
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
    open(os.path.join(docs, "kontoauszug-2027-01.pdf"), "wb").write(pdf([
        "Made-up Sparkasse Musterstadt", "Kontoauszug Nr. 1/2027", "IBAN DE02 1203 0000 0000 2020 51",
        "Zeitraum 01.11.2026 bis 30.11.2026", "Alter Kontostand 1.000,00",
        "03.11. Lastschrift Made-up FitBox Studio Beitrag November -29,90",
        "05.11. Lastschrift Made-up Stadtwerke Musterstadt Rechnung 2026-4471 -84,20",
        "10.11. Lastschrift Made-up Streamly Abo -9,99",
        "15.11. Gutschrift Made-up Shop Erstattung +15,00",
        "30.11. Gehalt Made-up Arbeitgeber AG +2.500,00",
        "Neuer Kontostand 3.390,91"]))
    # Two bills read by "My bills": one the statement pays, one it does not.
    bills = tempfile.mkdtemp(prefix="zetlyn-bank-model-bills-")
    bid = call("POST", "/api/mandates", {"name": "My bills", "kind": "ongoing", "goal": "bills", "needs": [], "area": "default"})["id"]
    blk = lambda i, t, st: {"id": i, "type": t, "settings": st}
    call("POST", "/api/mandates/%s/flow/set" % bid, {"segments": [{"id": "folder", "input": "folder", "folder": bills, "existing": True, "blocks": [
        blk("sort", "model_sort", {"labels": "invoice, reminder, receipt, credit-note, other"}),
        blk("read", "model_read", {"fields": "sender, number, amount:money, currency, date:date, due:date, iban:iban, what:note", "required": "amount", "only_labels": "invoice, reminder, receipt, credit-note"}),
        blk("keep", "keep", {})]}]})
    open(os.path.join(bills, "stadtwerke.pdf"), "wb").write(pdf(["Made-up Stadtwerke Musterstadt", "Rechnung Nr. 2026-4471", "Rechnungsdatum: 21.10.2026", "Strom, Oktober 2026",
        "Rechnungsbetrag: 84,20 EUR", "Zahlbar bis 04.11.2026.", "IBAN DE11 5001 0517 0000 0000 01"]))
    open(os.path.join(bills, "hausverwaltung.pdf"), "wb").write(pdf(["Made-up Hausverwaltung Keller", "Rechnung Nr. HV-889", "Rechnungsdatum: 27.10.2026", "Treppenhausreinigung Oktober",
        "Rechnungsbetrag: 120,00 EUR", "Zahlbar bis 10.11.2026.", "IBAN DE33 5001 0517 0000 0000 07"]))
    call("POST", "/api/mandates/%s/run" % bid, {})
    for _ in range(150):
        kept = call("GET", "/api/mandates/%s/documents" % bid)
        if isinstance(kept, list) and len([x for x in kept if x.get("read")]) >= 2: break
        time.sleep(2)
    made = call("POST", "/api/mandates", {"name": "My bank statements", "kind": "ongoing", "goal": "Read my statements.", "needs": [], "template": "bank", "folder": docs, "area": "default"})
    mid = made.get("id") or sys.exit("not handed over: %s" % made)
    call("POST", "/api/mandates/%s/run" % mid, {})
    d = {}
    for _ in range(150):
        d = call("GET", "/api/bank")
        if d.get("statements"): break
        time.sleep(2)
    s = (d.get("statements") or [{}])[0]
    full = call("GET", "/api/bank/%s" % s.get("id", "x"))
    got = sorted((b["day"], b["amount"]) for b in full.get("bookings", []))
    want = [("2026-11-03", -29.9), ("2026-11-05", -84.2), ("2026-11-10", -9.99), ("2026-11-15", 15.0), ("2026-11-30", 2500.0)]
    check("every booking read, with its day and sign; no balance as a booking", got == want, full.get("bookings"))
    check("each checked against its line in the text", full.get("bookings") and all(b["sure"] == "checked" and b["passage"] for b in full["bookings"]), full.get("bookings"))
    check("payees named", any("FitBox" in b["payee"] for b in full.get("bookings", [])) and any("Arbeitgeber" in b["payee"] for b in full.get("bookings", [])), [b["payee"] for b in full.get("bookings", [])])
    check("the account is the statement's IBAN, read as a PDF", full.get("account") == "DE02120300000000202051" and full.get("format") == "pdf", {k: full.get(k) for k in ("account", "format")})
    nov = next((m for m in d.get("months", []) if m["month"] == "2026-11"), {})
    check("month by month adds them up", nov.get("in") == 2515.0 and nov.get("out") == 124.09, nov)
    f = call("GET", "/api/bank/findings")
    by = {b["sender"]: b for b in f.get("bills", [])}
    st = next((b for k, b in by.items() if "Stadtwerke" in k), {})
    hv = next((b for k, b in by.items() if "Hausverwaltung" in k), {})
    check("a bill the statement pays is paid, and by what it was told", st.get("state") == "paid" and st["paid"]["day"] == "2026-11-05" and st["paid"]["how"] in ("its invoice number", "its sender's name"), f.get("bills"))
    check("a bill no booking pays, after its due date, is not paid yet", hv.get("state") == "open", f.get("bills"))
    un = [n for n in call("GET", "/api/situation")["needs"] if n["kind"] == "unpaid"]
    check("… and on Today", len(un) == 1 and "Hausverwaltung" in un[0]["title"], un)
    call("POST", "/api/bank/decide", {"key": hv.get("key", ""), "what": "paid"})
    check("Paid already: it goes", not [n for n in call("GET", "/api/situation")["needs"] if n["kind"] == "unpaid"])
finally:
    stop_group(inst, 20)
    shutil.rmtree(here, ignore_errors=True)
    shutil.rmtree(docs, ignore_errors=True)
    shutil.rmtree(bills, ignore_errors=True)

print(f"{sum(checks)}/{len(checks)} passed")
sys.exit(0 if all(checks) else 1)
