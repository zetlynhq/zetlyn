#!/usr/bin/env python3
"""Dealing with companies (MILESTONE.md M4 4.2), end to end without a model or Google: a throwaway
Zetlyn, made-up contracts and companies. Builds nothing: run `cargo build --release` and
`./get-kernable.sh` first. Stops what it started, removes its folder. (Sending through Google after
your OK is checked in `oauth-e2e.py` against the fake Google.)

    python3 tests/cases-e2e.py     port 7440

Checks: a cancellation is prepared from a contract in Your world, to its address, nothing sent; a
complaint from your words, numbers it adds pointed out (none here); the letter as a PDF to print,
with its text; without a Google connection that may send, sending is refused, and nothing goes out;
"I posted it": Your world waits for the answer; 15 days later a reminder is ready, to the company,
for your OK; a case goes out once only."""
import json, os, shutil, subprocess, sys, tempfile, time, urllib.request

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from zproc import BIN, spawn, stop as stop_group

U = "http://127.0.0.1:7440"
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


def start(here, days=0):
    env = {**os.environ, "ZETLYN_NO_NOTIFY": "1", "ZETLYN_PORT": "7440", "ZETLYN_KERNEL_UI": "7441"}
    if days:
        env["ZETLYN_TEST_CLOCK_DAYS"] = str(days)
    p = spawn([BIN], cwd=here, env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    for _ in range(120):
        time.sleep(0.5)
        try:
            urllib.request.urlopen(U + "/api/overview", timeout=2); return p
        except Exception:
            pass
    return p


if not os.path.isfile(BIN):
    sys.exit("build first: cargo build --release")
here = tempfile.mkdtemp(prefix="zetlyn-cases-e2e-")
inst = start(here)
try:
    cid = call("POST", "/api/world/add", {"kind": "agreement", "name": "Vertrag · Made-up FitBox Studio", "note": "Mitgliedsvertrag", "area": "default", "due": "2027-03-31", "notice": "1 month"})["id"]
    call("POST", "/api/world/%s/matter" % cid, {"contact": "kuendigung@fitbox.example", "wait_days": 0})
    r = call("POST", "/api/cases", {"kind": "cancel", "contract": cid})
    c = r.get("case", {})
    check("a cancellation from a contract in Your world, to its address, nothing sent", c.get("state") == "prepared" and c.get("subject", "").startswith("Kündigung") and "31.03.2027" in c.get("text", "") and c.get("to") == "kuendigung@fitbox.example" and c.get("company") == "Made-up FitBox Studio", c)
    r2 = call("POST", "/api/cases", {"kind": "claim", "company": "Made-up Shop GmbH", "words": "Ich habe Bestellung 1234 am 02.12.2026 zurückgeschickt; die Erstattung von 49,90 € fehlt noch."})
    c2 = r2.get("case", {})
    check("a complaint from your words, in their language; nothing added that you did not say", c2.get("state") == "prepared" and "1234" in c2.get("text", "") and "49,90" in c2.get("text", "") and r2.get("not_in_your_words") == [], r2)
    check("a case needs what it is about", call("POST", "/api/cases", {"kind": "claim", "company": "", "words": "x"}).get("status") == 400 and call("POST", "/api/cases", {"kind": "pay", "company": "x", "words": "something long enough"}).get("status") == 400)
    with urllib.request.urlopen(U + "/api/cases/%s/letter.pdf" % c["id"]) as f:
        pdf, ctype = f.read(), f.headers.get("Content-Type")
    check("the letter as a PDF to print and sign by hand", pdf.startswith(b"%PDF-1.4") and ctype == "application/pdf" and b"FitBox" in pdf and b"[Your name]" in pdf, (ctype, pdf[:20]))
    s = call("POST", "/api/cases/%s/send" % c["id"], {"to": "kuendigung@fitbox.example", "subject": c["subject"], "text": c["text"]})
    check("without a Google connection that may send, sending is refused", s.get("status") == 400 and "Google connection" in s.get("error", "") and call("GET", "/api/cases")["can_send"] is False, s)
    p = call("POST", "/api/cases/%s/posted" % c["id"], {"wait_days": 14})
    case = p.get("case", {})
    waiting = next((t for t in call("GET", "/api/world")["things"] if t["id"] == case.get("thing")), {})
    check("“I posted it”: Your world waits for the company's answer", case.get("state") == "posted" and waiting.get("kind") == "waiting" and "FitBox" in waiting.get("name", "") and waiting.get("contact") == "kuendigung@fitbox.example" and waiting.get("wait_days") == 14, (case, waiting))
    check("a case goes out once only", call("POST", "/api/cases/%s/yourself" % c["id"], {}).get("status") == 400)
    stop_group(inst, 20)
    inst = start(here, days=15)
    call("POST", "/api/matters/check", {})
    fu = [n for n in call("GET", "/api/situation")["needs"] if n["kind"] == "follow_up" and n["refs"]["thing"] == case.get("thing")]
    check("15 days later a reminder is ready, to the company, for your OK", len(fu) == 1 and fu[0]["refs"]["to"] == "kuendigung@fitbox.example" and fu[0]["refs"]["text"], fu)
    check("… sending it needs a connection that may send; nothing goes out by itself", call("POST", "/api/world/%s/send-reminder" % case.get("thing"), {}).get("status") == 400)
finally:
    stop_group(inst, 20)
    shutil.rmtree(here, ignore_errors=True)

print(f"{sum(checks)}/{len(checks)} passed")
sys.exit(0 if all(checks) else 1)
