#!/usr/bin/env python3
"""My bank statements (MILESTONE.md M2 2.7a), end to end with made-up CSV exports and no model: a
throwaway Zetlyn. Builds nothing: run `cargo build --release` and `./get-kernable.sh` first. Stops what
it started, removes its folder. (PDF statements need the local model: `bank-model-e2e.py`, locally.)

    python3 tests/bank-e2e.py     port 7398

Checks: a statement tried is read and nothing is kept; adding one needs "My bank statements" handed
over, which is kept in Personal; a Sparkasse-style and a DKB-style export (Latin-1, lines before the
header) are read by rule with their accounts; month by month counts a booking in two overlapping
statements once and a double charge twice; the same file twice is read once; a file that is no
statement says so; a PDF without a model says it needs one; recurring payments not in Your world
(the one you know left out), unusual debits (a new direct debit, a double charge, a payment that
rose) on Today, the recurring ones for the briefing, "That's right" and "Watch it"; delete one, then all."""
import json, os, shutil, subprocess, sys, tempfile, time, urllib.parse, urllib.request

from zproc import BIN, spawn, stop as stop_group
U = "http://127.0.0.1:7398"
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


def send(path, name, data):
    r = urllib.request.Request(U + path, data=data, method="POST", headers={"X-Zetlyn": "1", "Content-Type": "application/octet-stream", "X-Name": urllib.parse.quote(name)})
    try:
        return json.loads(urllib.request.urlopen(r, timeout=120).read() or b"null")
    except urllib.error.HTTPError as e:
        return {"status": e.code, "error": e.read().decode()[:300]}


def statements(n):
    for _ in range(60):
        d = call("GET", "/api/bank")
        if len(d.get("statements", [])) >= n:
            return d
        time.sleep(1)
    return d


SPARKASSE = ('"Auftragskonto";"Buchungstag";"Valutadatum";"Buchungstext";"Verwendungszweck";"Beguenstigter/Zahlungspflichtiger";"Kontonummer/IBAN";"BIC (SWIFT-Code)";"Betrag";"Waehrung";"Info"\n'
             '"DE02120300000000202051";"03.01.27";"03.01.27";"FOLGELASTSCHRIFT";"Beitrag Januar Mitglied 55021";"Made-up FitBox Studio GmbH";"DE89370400440532013000";"COBADEFFXXX";"-29,90";"EUR";"Umsatz gebucht"\n'
             '"DE02120300000000202051";"10.01.27";"10.01.27";"LASTSCHRIFT";"Streamly Abo";"Made-up Streamly";"DE11500105170000000002";"";"-9,99";"EUR";"Umsatz gebucht"\n'
             '"DE02120300000000202051";"10.01.27";"10.01.27";"LASTSCHRIFT";"Streamly Abo";"Made-up Streamly";"DE11500105170000000002";"";"-9,99";"EUR";"Umsatz gebucht"\n'
             '"DE02120300000000202051";"31.12.26";"31.12.26";"GUTSCHR. UEBERWEISUNG";"Gehalt Dezember";"Made-up Arbeitgeber AG";"DE44500105175407324931";"";"2.500,00";"EUR";"Umsatz gebucht"\n').encode()
DKB = ('"Girokonto";"DE02 1203 0000 0000 2020 51"\n"Kontostand vom 31.01.2027:";"1.000,00 €"\n\n'
       '"Buchungsdatum";"Wertstellung";"Status";"Zahlungspflichtige*r";"Zahlungsempfänger*in";"Verwendungszweck";"Umsatztyp";"IBAN";"Betrag (€)"\n'
       '"10.01.27";"10.01.27";"Gebucht";"Ich";"Made-up Streamly";"Streamly Abo";"Ausgang";"DE11500105170000000002";"-9,99"\n'
       '"15.01.27";"15.01.27";"Gebucht";"Ich";"Made-up Stadtwerke Musterstadt";"Abschlag Strom";"Ausgang";"DE11500105170000000001";"-84,20"\n'
       '"01.02.27";"01.02.27";"Gebucht";"Made-up Arbeitgeber AG";"Ich";"Gehalt Januar";"Eingang";"DE44500105175407324931";"2.500,00"\n').encode("cp1252")

if not os.path.isfile(BIN):
    sys.exit("build first: cargo build --release")
here = tempfile.mkdtemp(prefix="zetlyn-bank-e2e-")
inst = spawn([BIN], cwd=here, env={**os.environ, "ZETLYN_NO_NOTIFY": "1", "ZETLYN_PORT": "7398", "ZETLYN_KERNEL_UI": "7399"}, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
try:
    for _ in range(120):
        time.sleep(0.5)
        try:
            urllib.request.urlopen(U + "/api/overview", timeout=2); break
        except Exception:
            pass
    t = send("/api/bank/try", "Umsaetze Januar.csv", SPARKASSE)
    check("a statement tried is read by rule", t.get("ok") and t["format"] == "csv" and t["count"] == 4 and t["account"] == "DE02120300000000202051" and t["from"] == "2026-12-31" and t["to"] == "2027-01-10" and t["unsure"] == 0, t)
    check("… with payee and sign", t["bookings"][0]["payee"] == "Made-up FitBox Studio GmbH" and t["bookings"][0]["amount"] == -29.9, t["bookings"][:1])
    check("… and nothing is kept", call("GET", "/api/bank")["statements"] == [])
    check("adding one needs My bank statements handed over", send("/api/bank/drop", "x.csv", SPARKASSE).get("status") == 409)
    mid = call("POST", "/api/mandates", {"name": "My bank statements", "kind": "ongoing", "goal": "Read my statements.", "needs": [], "template": "bank", "area": "default"}).get("id")
    m = call("GET", "/api/overview")["mandates"].get(mid or "", {})
    seg = ((m.get("flow") or {}).get("segments") or [{}])[0]
    check("handed over, in Personal: it reads the statements you add", m.get("space") == "default" and seg.get("input") == "file" and [b["type"] for b in seg.get("blocks", [])] == ["bank_statement"], m)

    check("a statement added", send("/api/bank/drop", "Umsaetze Januar.csv", SPARKASSE).get("ok"))
    d = statements(1)
    s1 = (d.get("statements") or [{}])[0]
    check("… is read and kept, with its account and period", s1.get("bookings") == 4 and s1.get("account") == "DE02120300000000202051" and s1.get("from") == "2026-12-31", d)
    check("the same file again is read once", send("/api/bank/drop", "copy.csv", SPARKASSE).get("known") is True)
    check("a DKB-style export in Latin-1 with lines before its header", send("/api/bank/drop", "dkb.csv", DKB).get("ok"))
    d = statements(2)
    dkb = next((x for x in d["statements"] if x["name"] == "dkb.csv"), {})
    check("… is read with its account", dkb.get("bookings") == 3 and dkb.get("account") == "DE02120300000000202051", dkb)
    full = call("GET", "/api/bank/%s" % dkb.get("id"))
    check("… money in names who paid", any(b["amount"] == 2500.0 and b["payee"] == "Made-up Arbeitgeber AG" for b in full.get("bookings", [])), full.get("bookings"))
    months = {x["month"]: x for x in d["months"]}
    jan = months.get("2027-01", {})
    check("month by month: the overlap once, the double charge twice", jan.get("out") == round(29.9 + 9.99 * 2 + 84.2, 2) and jan.get("bookings") == 4, jan)
    check("… money in per month, most money out by payee", months.get("2027-02", {}).get("in") == 2500.0 and months.get("2026-12", {}).get("in") == 2500.0 and jan["payees"][0]["payee"] == "Made-up Stadtwerke Musterstadt", d["months"])
    no = send("/api/bank/try", "notes.txt", b"Shopping list\nmilk;bread;eggs;butter\n")
    check("a file that is no statement says so", no.get("ok") is False and "date" in no.get("note", ""), no)
    pdf = send("/api/bank/try", "auszug.pdf", b"%PDF-1.4\n1 0 obj<<>>endobj\ntrailer<<>>\n%%EOF")
    check("a PDF without text or model says what is missing", pdf.get("ok") is False and pdf.get("note"), pdf)
    check("deleting one statement", call("POST", "/api/bank/%s/delete" % dkb["id"]).get("ok") and len(call("GET", "/api/bank")["statements"]) == 1)
    r = call("POST", "/api/bank/delete-all", {"confirm": True})
    check("deleting all", r.get("deleted") == 1 and call("GET", "/api/bank")["statements"] == [] and call("GET", "/api/bank")["months"] == [], r)
    # What the bookings say (2.7b): four months of a made-up account.
    rows = []
    for m in ("09", "10", "11", "12"):
        rows.append(("03.%s.26" % m, "LASTSCHRIFT", "Beitrag", "Made-up FitBox Studio GmbH", "DE89370400440532013000", "-29,90"))
        rows.append(("10.%s.26" % m, "LASTSCHRIFT", "Streamly Abo", "Made-up Streamly", "DE11500105170000000002", "-12,99" if m == "12" else "-9,99"))
    rows += [("05.09.26", "KARTENZAHLUNG", "Einkauf", "Made-up Bakery", "", "-4,20"),
             ("14.12.26", "LASTSCHRIFT", "Mitgliedschaft", "Made-up Lotto Club", "DE22500105170000000099", "-49,00"),
             ("20.12.26", "KARTENZAHLUNG", "Parken", "Made-up Parking", "", "-6,50"), ("20.12.26", "KARTENZAHLUNG", "Parken", "Made-up Parking", "", "-6,50")]
    four = ('"Buchungstag";"Buchungstext";"Verwendungszweck";"Beguenstigter/Zahlungspflichtiger";"Kontonummer/IBAN";"Betrag"\n' + "".join('"%s";"%s";"%s";"%s";"%s";"%s"\n' % r for r in rows)).encode()
    call("POST", "/api/world/add", {"kind": "agreement", "name": "Contract · Made-up FitBox Studio", "area": "default", "due": "2027-09-30", "notice": "3 months"})
    send("/api/bank/drop", "four-months.csv", four)
    statements(1)
    f = call("GET", "/api/bank/findings")
    check("recurring payments not in Your world: the one you know is left out", [r["payee"] for r in f.get("recurring", [])] == ["Made-up Streamly"] and f["recurring"][0]["period"] == "monthly" and f["recurring"][0]["amount"] == 12.99, f.get("recurring"))
    kinds = sorted(u["kind"] for u in f.get("unusual", []))
    check("unusual: a new direct debit, a double charge, a payment that rose", kinds == ["new_payee", "rose", "twice"], f.get("unusual"))
    needs = [n for n in call("GET", "/api/situation")["needs"] if n["kind"] in ("unusual", "recurring")]
    check("on Today: each unusual debit, in Personal", sorted(n["kind"] for n in needs) == ["unusual", "unusual", "unusual"] and all(n["area"] == "default" and n["level"] == "needs_you" for n in needs), needs)
    rec = [n for n in call("GET", "/api/needs") if n["kind"] == "recurring"]
    check("… the recurring ones as one card for the next briefing, nothing waits on it", len(rec) == 1 and rec[0]["refs"]["count"] == 1, rec)
    twice = next(u for u in f["unusual"] if u["kind"] == "twice")
    call("POST", "/api/bank/decide", {"key": twice["key"], "what": "fine"})
    check("That's right: it does not come back", not any(u["key"] == twice["key"] for u in call("GET", "/api/bank/findings")["unusual"]))
    w = call("POST", "/api/bank/watch", {"key": f["recurring"][0]["key"]})
    t = next((x for x in call("GET", "/api/world")["things"] if x["id"] == w.get("thing")), {})
    check("Watch it: a contract in Your world with its fee and term, for you to complete", t.get("kind") == "agreement" and t.get("cost", {}).get("amount") == 12.99 and t.get("every") == "every month" and not t.get("new") and call("GET", "/api/bank/findings")["recurring"] == [], t)
    check("a decision that is no decision is refused", call("POST", "/api/bank/decide", {"key": "x", "what": "pay"}).get("status") == 400)
    check("deleted, nothing is said any more", call("POST", "/api/bank/delete-all", {"confirm": True}).get("deleted") == 1 and not [n for n in call("GET", "/api/situation")["needs"] if n["kind"] in ("unusual", "recurring", "unpaid")])
finally:
    stop_group(inst, 20)
    shutil.rmtree(here, ignore_errors=True)

print(f"{sum(checks)}/{len(checks)} passed")
sys.exit(0 if all(checks) else 1)
