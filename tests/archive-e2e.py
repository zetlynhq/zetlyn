#!/usr/bin/env python3
"""Reading the archive end to end, made-up data only: a throwaway Zetlyn (port 7400) with the
built-in model, a fake Gmail with 6 mails, 4 made-up documents added through the page's way;
everything read once; what was found, nothing read twice, nothing changed at Google.

Needs `cargo build --release` and the built-in model (Qwen3 8B; linked from Ollama if it has it),
so it runs on this computer, not in CI:   python3 tests/archive-e2e.py"""
import json, os, shutil, sys, tempfile, time, urllib.parse, urllib.request
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "experiments", "usecases"))
from harness import ACCOUNT, Zetlyn, call, mail, pdf

HERE = tempfile.mkdtemp(prefix="zetlyn-archive-e2e-")
DOCS = os.path.join(HERE, "docs")
os.makedirs(DOCS)
for name, lines in {
    "policy-2025.pdf": ["Brightline Insurance AG", "Home contents insurance - policy no. HC-88213 (made up)", "Policyholder: Anna Berg, 14 Elm Street", "Insurance period: 01.03.2025 - 01.03.2026",
                        "The contract renews automatically for one year", "unless cancelled three months before the end of the period.", "Annual premium: 312,00 EUR, due on 01.03. each year."],
    "mobile-dec.pdf": ["Brightline Mobile", "Invoice 7710 (made up)", "Invoice date: 21.12.2026", "Mobile plan, December 2026, monthly", "Amount due: 39,99 EUR", "Due on 10.01.2027"],
    "club-news.pdf": ["Riverside Rowing Club - Winter newsletter (made up)", "Our winter training starts in January.", "Photos from the summer regatta are online.", "Happy holidays to all members!"],
    "letter-landlord.pdf": ["Parkhill Properties (made up)", "Dear Ms Berg,", "please confirm by 15.01.2027 whether we may", "enter your flat on 20.01.2027 to read the heating meters.", "Kind regards, the property management"],
}.items():
    open(os.path.join(DOCS, name), "wb").write(pdf(lines))
checks = []
def check(name, ok, detail=""):
    checks.append(bool(ok)); print(("ok  " if ok else "FAIL"), name, "" if ok else detail, flush=True)

# Reads on any power and without waiting for the computer to be left alone (MILESTONE M1 1.3).
os.environ["ZETLYN_ARCHIVE_ANY_POWER"] = "1"
z = Zetlyn(os.path.join(HERE, "run"))


def sent(n, to, subject, body, when, headers=""):
    date = time.strftime("%a, %d %b %Y %H:%M:%S +0000", time.gmtime(when))
    return (f"From: Anna Berg <{ACCOUNT}>\r\nTo: {to}\r\nSubject: {subject}\r\nDate: {date}\r\nMessage-ID: <uc{n}@fake>\r\n{headers}MIME-Version: 1.0\r\n"
            "Content-Type: text/plain; charset=utf-8\r\n\r\n" + body + "\r\n").encode()


t = int(time.time())
z.g.mails = [
    {"id": "a1", "labels": ["INBOX"], "date": t - 90 * 86400, "raw": mail(1, "billing@brightline-mobile.example", "Your invoice 7710", "Please find your December invoice attached.", t - 90 * 86400, "Brightline Mobile",
        pdf=("invoice-7710.pdf", pdf(["Brightline Mobile", "Invoice 7710", "Mobile plan, December, monthly", "Amount due: 39,99 EUR", "Due on 10.01.2027"])))},
    {"id": "a2", "labels": ["INBOX"], "date": t - 400 * 86400, "raw": mail(2, "service@brightline-insurance.example", "Your home insurance renews", "Dear customer,\nyour home contents insurance HC-88213 renews on 01.03.2027 for one more year.\nThe annual premium is 312,00 EUR. You can cancel up to three months before the renewal date.\nBrightline Insurance", t - 400 * 86400, "Brightline Insurance")},
    {"id": "a3", "labels": ["INBOX"], "date": t - 10 * 86400, "raw": mail(3, "lena.park@parkdesign.example", "Quote for the office renovation?", "Hi,\ncould you send me a quote for renovating our office by next week?\nThanks, Lena", t - 10 * 86400, "Lena Park")},
    {"id": "a4", "labels": ["INBOX"], "date": t - 5 * 86400, "raw": mail(4, "no-reply@news.hardware.example", "This week's deals", "20% off tools. Unsubscribe: click here.", t - 5 * 86400, "Hardware Store", headers="List-Unsubscribe: <mailto:unsub@hardware.example>\r\n")},
    {"id": "a5", "labels": ["INBOX"], "date": t - 3 * 86400, "raw": mail(5, "tom@friends.example", "Photos", "Hey, great evening yesterday! Talk soon, Tom", t - 3 * 86400, "Tom")},
    {"id": "a6", "labels": ["INBOX"], "date": t - 60 * 86400, "raw": mail(6, "hello@fithub.example", "Your membership", "Your FitHub membership runs until 07.02.2027 and renews automatically for 12 months unless you cancel with one month's notice. Monthly fee: 34,90 EUR.", t - 60 * 86400, "FitHub")},
    # Older than two years: read after all the recent mail (MILESTONE M1 1.3).
    {"id": "a11", "labels": ["INBOX"], "date": t - 900 * 86400, "raw": mail(11, "info@oldbank.example", "Your account statement", "Your statement for the quarter is ready.", t - 900 * 86400, "Old Bank")},
    # A later letter with other terms (MILESTONE M1 1.2): the notice differs from the first.
    {"id": "a10", "labels": ["INBOX"], "date": t - 15 * 86400, "raw": mail(10, "hello@fithub.example", "New terms for your membership", "Dear member,\nfrom now on your FitHub membership can be cancelled with three months' notice before it renews on 07.02.2027.\nYour FitHub team", t - 15 * 86400, "FitHub")},
    # Your sent mail (MILESTONE M1 1.1c): a reply that answers Mia's question, a promise to Bernd.
    {"id": "a7", "labels": ["INBOX"], "date": t - 6 * 86400, "raw": mail(7, "mia@friends.example", "Saturday?", "Hi, can you tell me by Friday whether you come on Saturday? Mia", t - 6 * 86400, "Mia")},
    {"id": "a8", "labels": ["SENT"], "date": t - 5 * 86400, "raw": sent(8, "mia@friends.example", "Re: Saturday?", "Yes, I'll be there. See you!", t - 5 * 86400, "In-Reply-To: <uc7@fake>\r\nReferences: <uc7@fake>\r\n")},
    {"id": "a9", "labels": ["SENT"], "date": t - 2 * 86400, "raw": sent(9, "bernd@family.example", "Fotos", "Hallo Bernd, ich schicke dir die Fotos vom Ausflug bis Sonntag. Viele Grüße", t - 2 * 86400)},
]
z.connect_gmail("Gmail")
try:

    # Documents, as the page sends them: the file as the body, its name in X-Name.
    def add(path, name):
        r = urllib.request.Request(f"http://127.0.0.1:7400/api/archive/documents", data=open(path, "rb").read(), method="POST", headers={"X-Zetlyn": "1", "X-Name": urllib.parse.quote(name), "Content-Type": "application/octet-stream"})
        return json.loads(urllib.request.urlopen(r, timeout=60).read())
    import urllib.parse
    added = [add(os.path.join(DOCS, f), f) for f in sorted(os.listdir(DOCS))]
    check("4 documents added", all(a.get("new") for a in added), added)
    again = add(os.path.join(DOCS, "policy-2025.pdf"), "policy copy.pdf")
    check("the same document twice is kept once", again.get("new") is False, again)
    try:
        r = urllib.request.Request("http://127.0.0.1:7400/api/archive/documents", data=b"hello", method="POST", headers={"X-Zetlyn": "1", "X-Name": "notes.docx"})
        urllib.request.urlopen(r, timeout=30); refused = False
    except urllib.error.HTTPError as e:
        refused = e.code == 400
    check("a Word file is refused with a reason", refused)
    check("nothing read before you ask", call("GET", "/api/archive")["findings"] == 0)

    call("POST", "/api/archive/start")
    for _ in range(300):
        s = call("GET", "/api/archive")
        if not s["status"]["running"]: break
        time.sleep(2)
    s = call("GET", "/api/archive")
    print("status:", json.dumps(s["status"]), "· counts:", {k: s[k] for k in ("findings", "obligations", "bills", "requests", "documents", "errors")}, flush=True)
    check("you agreed, and it is through", s.get("agreed") and s.get("through"), {k: s.get(k) for k in ("agreed", "through", "held")})
    order = [x["title"] for x in f] if False else [json.loads(l)["title"] for l in open(os.path.join(HERE, "run", "z", "data", "archive", "findings.jsonl"))]
    check("the last two years first: the old statement is read last of the mail", "Your account statement" in order and all(order.index("Your account statement") > order.index(x) for x in order if x not in ("Your account statement",) and not x.endswith(".pdf")), order)
    check("all 11 mails (2 of them sent) and 4 documents read", s["findings"] == 15 and s["errors"] == 0, s)
    f = [json.loads(l) for l in open(os.path.join(HERE, "run", "z", "data", "archive", "findings.jsonl"))]
    by = {x["title"]: x for x in f}
    sig = lambda t: by.get(t, {}).get("signal")
    check("the mobile invoice is a bill with its amount", sig("Your invoice 7710") == "bill" and by["Your invoice 7710"].get("amount") == 39.99, by.get("Your invoice 7710"))
    check("the insurance renewal is an obligation with its date", sig("Your home insurance renews") == "obligation" and by["Your home insurance renews"].get("end_or_renewal_date") == "2027-03-01", by.get("Your home insurance renews"))
    check("Lena's quote request is a request", sig("Quote for the office renovation?") == "request", by.get("Quote for the office renovation?"))
    check("the newsletter and Tom's mail are nothing", sig("This week's deals") == "none" and sig("Photos") == "none", (by.get("This week's deals"), by.get("Photos")))
    check("the gym is an obligation to watch, ending 7 Feb, a month's notice", sig("Your membership") == "obligation" and by["Your membership"].get("end_or_renewal_date") == "2027-02-07" and by["Your membership"].get("handover") == "watch", by.get("Your membership"))
    check("no kind of obligation on a bill or a request", all(not x.get("obligation_kind") for x in f if x.get("signal") != "obligation"), [x["title"] for x in f if x.get("signal") != "obligation" and x.get("obligation_kind")])
    check("the PDF invoice reads 39.99, decimal comma", by.get("mobile-dec.pdf", {}).get("amount") == 39.99, by.get("mobile-dec.pdf"))
    check("the policy document is an obligation (insurance)", sig("policy-2025.pdf") == "obligation" and by["policy-2025.pdf"].get("obligation_kind") == "insurance", by.get("policy-2025.pdf"))
    check("the landlord's letter is a request with its deadline", sig("letter-landlord.pdf") == "request" and by["letter-landlord.pdf"].get("due_date") == "2027-01-15", by.get("letter-landlord.pdf"))
    check("the club newsletter is nothing", sig("club-news.pdf") == "none", by.get("club-news.pdf"))
    check("the findings file is yours only", oct(os.stat(os.path.join(HERE, "run", "z", "data", "archive", "findings.jsonl")).st_mode & 0o777) == "0o600")

    # What the findings suggest.
    sug = call("GET", "/api/archive/suggestions")
    dates = {d["title"].lower(): d for d in sug["dates"]}
    ins = next((d for k, d in dates.items() if "brightline insurance" in k), None)
    check("the insurance is one date, from the mail and the policy together", ins and ins["found_in"] == 2 and ins["documents"] == 1, sug["dates"])
    import datetime
    passed = datetime.date.today() > datetime.date(2026, 12, 1)
    check("its next renewal, the last day for notice (a year on once passed) and the notice", ins and ins["next"] == "2027-03-01" and ins["deadline"] == ("2027-12-01" if passed else "2026-12-01") and ins["notice"] == "3 months", ins)
    # Where each value comes from, and how sure (MILESTONE M1 1.2).
    src = (ins or {}).get("sources", {})
    check("the notice comes with its passage, checked by rule", (src.get("notice") or {}).get("sure") == "checked" and "three months" in (src.get("notice") or {}).get("passage", "").lower(), src.get("notice"))
    check("the renewal date with its passage, checked", (src.get("end") or {}).get("sure") == "checked" and "01.03" in (src.get("end") or {}).get("passage", ""), src.get("end"))
    whole = call("GET", "/api/archive/text?" + urllib.parse.urlencode({"key": (src.get("notice") or {}).get("key", "")}))
    check("its whole text opens, the passage in it", (src.get("notice") or {}).get("passage", "").split()[0] in whole.get("text", ""), whole.get("title"))
    gym = next((d for k, d in dates.items() if "fithub" in k), None)
    check("the gym is a date too", gym and gym["next"] == "2027-02-07", sug["dates"])
    # Two sources disagree about the gym's notice (MILESTONE M1 1.2): both shown, you pick.
    dis = (gym or {}).get("disagree", [])
    notice_opts = next((x["options"] for x in dis if x["field"] == "notice_days"), [])
    check("the two letters disagree about the notice: both shown with their sources", sorted(o["label"] for o in notice_opts) == ["1 month", "3 months"] and all(o["source"]["title"] for o in notice_opts), dis)
    needs = [n for n in call("GET", "/api/situation")["needs"] if n["kind"] == "disagree"]
    check("Needs you asks which is right", len(needs) == 1 and "FitHub" in needs[0]["title"], needs)
    three = next((o for o in notice_opts if o["label"] == "3 months"), None)
    if three:
        r = call("POST", "/api/archive/pick", {"key": gym["key"], "field": "notice_days", "value": three["value"]})
        after = next((d for d in call("GET", "/api/archive/suggestions")["dates"] if d["key"] == gym["key"]), {})
        check("your pick is kept and counts: 3 months, marked yours, no longer asked", r.get("ok") and after.get("notice") == "3 months" and after["sources"]["notice"]["sure"] == "you" and not [n for n in call("GET", "/api/situation")["needs"] if n["kind"] == "disagree"], (r, after.get("notice"), after.get("sources")))
        corr = [json.loads(l) for l in open(os.path.join(HERE, "run", "z", "data", "corrections.jsonl"))]
        check("kept as your correction for FitHub", any(c["field"] == "notice_days" and c["value"] == three["value"] and "fithub" in c["party"] for c in corr), corr)
    opened = {o["title"]: o for o in sug["open"]}
    check("still open: Lena's question and the landlord's letter", "Quote for the office renovation?" in opened and "letter-landlord.pdf" in opened, list(opened))
    check("your sent mail is read too, marked as sent", sorted(x["title"] for x in f if x.get("direction") == "sent") == ["Fotos", "Re: Saturday?"], [(x["title"], x.get("direction")) for x in f])
    check("Mia's question is not open: your reply answered it", "Saturday?" not in opened, list(opened))
    promise = next((o for o in sug["open"] if o.get("kind") == "promise"), None)
    check("your promise to Bernd is open, in the mail's language, with its date by rule", promise and "Fotos" in promise["title"] and promise["address"] == "bernd@family.example" and promise.get("by"), sug["open"])
    if promise:
        d = call("POST", "/api/archive/decide", {"key": promise["key"], "decision": "track"})["decision"]
        pt = {x["id"]: x for x in call("GET", "/api/world")["things"]}.get(d["thing"], {})
        check("kept track of: your promise in Your world, with whom and by when", pt.get("kind") == "commitment" and pt.get("name") == promise["title"] and pt.get("contact") == "bernd@family.example" and pt.get("due") == promise["by"], pt)
        call("POST", "/api/archive/undo", {"id": d["id"]})
    check("two bills are no pattern yet", not sug["offers"], sug["offers"])
    # Watch it: it goes into Your world, with its date and notice.
    d = call("POST", "/api/archive/decide", {"key": ins["key"], "decision": "watch"})["decision"]
    things = {t["id"]: t for t in call("GET", "/api/world")["things"]}
    t = things.get(d["thing"], {})
    check("watched: an agreement in Your world with its renewal, notice and how often", t.get("kind") == "agreement" and t.get("due") == ("2028-03-01" if passed else "2027-03-01") and t.get("notice") == "3 months" and t.get("every") == "every 12 months", t)
    check("watched: no longer suggested", all(x["key"] != ins["key"] for x in call("GET", "/api/archive/suggestions")["dates"]))
    call("POST", "/api/archive/undo", {"id": d["id"]})
    gone = {x["id"]: x for x in call("GET", "/api/world")["things"]}.get(d["thing"], {})
    check("undone: it leaves Your world and is suggested again", gone.get("name", "") == "" and any(x["key"] == ins["key"] for x in call("GET", "/api/archive/suggestions")["dates"]), gone)
    lena = opened["Quote for the office renovation?"]
    call("POST", "/api/archive/decide", {"key": lena["key"], "decision": "done"})
    check("done already: no longer open", all(o["key"] != lena["key"] for o in call("GET", "/api/archive/suggestions")["open"]))
    ds = call("GET", "/api/archive/decisions")
    check("the decisions list them, the undone one marked", len(ds) == 3 and any(x["undone_at"] for x in ds) and any(x["decision"] == "done" for x in ds), ds)

    # Asking about your mail: answered from it, naming the mail it came from.
    a = call("POST", "/api/archive/ask", {"question": "When does my home insurance renew?"})
    ans = (a.get("answer") or "").lower()
    check("asked when the insurance renews: from the insurance mail or policy", any(x in ans for x in ("1 march", "march 1", "2027-03-01", "01.03.2027", "1st of march", "march 2027")) and any("insurance" in (x["title"] + x.get("from", "")).lower() or "policy" in x["title"] for x in a.get("sources", [])), a)
    n = call("POST", "/api/archive/ask", {"question": "What is the name of my dentist?"})
    check("asked what the mail does not say: it says so, no invention", not any(w in (n.get("answer") or "").lower() for w in ("dr.", "doctor smith")), n)

    call("POST", "/api/archive/start")
    for _ in range(60):
        if not call("GET", "/api/archive")["status"]["running"]: break
        time.sleep(1)
    check("a second run reads nothing twice", call("GET", "/api/archive")["findings"] == 15)
    writes = [r for r in z.g.requests if r[0] in ("POST", "PUT", "DELETE", "PATCH") and "/token" not in r[1]]
    check("nothing was changed at Google", not writes, writes)

finally:
    z.stop()
    shutil.rmtree(HERE, ignore_errors=True)
print(f"{sum(checks)}/{len(checks)} passed")
sys.exit(0 if all(checks) else 1)
