#!/usr/bin/env python3
"""Outlook and Microsoft 365 mail (MILESTONE.md M2 2.5a), end to end against a fake Microsoft on this
computer, with made-up data only and no model. Builds nothing: run `cargo build --release` and
`./get-kernable.sh` first. Stops what it started, removes its folder.

    python3 tests/outlook-e2e.py     ports 7386 (Zetlyn), 7388 (fake Microsoft)

Checks: the sign-in asks for reading mail only, with PKCE, and sends no client secret (a public app);
the account's address comes from Graph; a mail connection reads the inbox and other folders of
incoming mail, never drafts, junk or deleted items, sent items only for a mandate that wants them;
each mail kept whole (its MIME) and handed to the mandate; a second Outlook connection to the same
account is refused; the Outlook calendar (2.5b): a calendar sign-in reads calendars only, the account's
calendars listed, appointments in Ahead without cancelled or declined ones, times asked in UTC;
removing the connection forgets the access and says to withdraw it at Microsoft; only reading
requests reach Microsoft."""
import json, os, shutil, subprocess, sys, tempfile, time, urllib.parse, urllib.request

from zproc import BIN, spawn, stop as stop_group
from fakemicrosoft import ACCOUNT, CLIENT, FakeMicrosoft

U = "http://127.0.0.1:7386"
checks = []


def check(name, ok, detail=""):
    checks.append(bool(ok))
    print(("ok   " if ok else "FAIL ") + name + ("" if ok else " " + json.dumps(detail, default=str, ensure_ascii=False)[:700]), flush=True)


def call(m, p, b=None):
    r = urllib.request.Request(U + p, data=None if b is None else json.dumps(b).encode(), method=m, headers={"X-Zetlyn": "1", "Content-Type": "application/json"})
    try:
        return json.loads(urllib.request.urlopen(r, timeout=60).read() or b"null")
    except urllib.error.HTTPError as e:
        return {"status": e.code, "error": e.read().decode()[:300]}


def browser(url):
    try:
        return urllib.request.urlopen(url, timeout=60).read().decode()
    except urllib.error.HTTPError as e:
        return e.read().decode()


def mail(n, frm, to, subj, when, extra=""):
    date = time.strftime("%a, %d %b %Y %H:%M:%S +0000", time.gmtime(when))
    return (f"From: {frm}\r\nTo: {to}\r\nSubject: {subj}\r\nDate: {date}\r\nMessage-ID: <ms{n}@fake>\r\n{extra}MIME-Version: 1.0\r\nContent-Type: text/plain; charset=utf-8\r\n\r\nMade up.\r\n").encode()


if not os.path.isfile(BIN):
    sys.exit("build first: cargo build --release")
ms = FakeMicrosoft(7388).start()
t = int(time.time())
ms.mails = [
    {"id": "m-inbox", "folder": "inbox", "date": t - 3600, "raw": mail(1, "Anna <anna@example.org>", ACCOUNT, "Made-up: in the inbox", t - 3600)},
    {"id": "m-archive", "folder": "archive", "date": t - 3000, "raw": mail(2, "Shop <shop@example.com>", ACCOUNT, "Made-up: in the archive folder", t - 3000)},
    {"id": "m-draft", "folder": "drafts", "date": t - 2000, "raw": mail(3, ACCOUNT, "x@example.org", "Made-up: a draft", t - 2000)},
    {"id": "m-junk", "folder": "junkemail", "date": t - 1900, "raw": mail(4, "Spam <spam@example.net>", ACCOUNT, "Made-up: junk", t - 1900)},
    {"id": "m-deleted", "folder": "deleteditems", "date": t - 1800, "raw": mail(5, "Old <old@example.org>", ACCOUNT, "Made-up: deleted", t - 1800)},
    {"id": "m-sent", "folder": "sentitems", "date": t - 1700, "raw": mail(6, f"Tester <{ACCOUNT}>", "anna@example.org", "Re: Made-up: in the inbox", t - 1700, "In-Reply-To: <ms1@fake>\r\n")},
]
here = tempfile.mkdtemp(prefix="zetlyn-outlook-e2e-")
env = {**os.environ, "ZETLYN_NO_NOTIFY": "1", "ZETLYN_PORT": "7386", "ZETLYN_KERNEL_UI": "7389", "ZETLYN_OAUTH_MICROSOFT_BASE": ms.base, "ZETLYN_MICROSOFT_CLIENT_ID": CLIENT}
inst = spawn([BIN], cwd=here, env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
try:
    for _ in range(120):
        time.sleep(0.5)
        try:
            urllib.request.urlopen(U + "/api/overview", timeout=2); break
        except Exception:
            pass
    s = call("POST", "/api/oauth/start", {"provider": "microsoft", "purpose": "mail"})
    q = dict(urllib.parse.parse_qsl(urllib.parse.urlparse(s.get("url", "")).query))
    scopes = q.get("scope", "").split()
    check("the sign-in asks for reading mail only, with PKCE", s.get("ok") and q.get("code_challenge_method") == "S256" and "Mail.Read" in scopes
          and not any(x in scopes for x in ("Mail.ReadWrite", "Mail.Send", "Calendars.ReadWrite")) and "offline_access" in scopes, scopes)
    page = browser(s["url"])
    st = call("GET", "/api/oauth/" + s["id"])
    check("signed in, the address from Graph, no client secret sent", st.get("state") == "done" and st.get("account") == ACCOUNT and not ms.secret_sent, (st, page[:200]))
    check("no sign-in with write rights is offered for Microsoft", call("POST", "/api/oauth/start", {"provider": "microsoft", "purpose": "mail", "level": "write"}).get("status") == 400)

    conn = call("POST", "/api/connections/new", {"kind": "mail", "type": "outlook", "name": ACCOUNT, "area": "default", "on": True, "every_minutes": 60, "accounts": [], "calendars": [], "sign_in": s["id"]})
    check("the Outlook connection is added", conn.get("ok"), conn)
    s2 = call("POST", "/api/oauth/start", {"provider": "microsoft", "purpose": "mail"}); browser(s2["url"])
    twice = call("POST", "/api/connections/new", {"kind": "mail", "type": "outlook", "name": "again", "area": "default", "on": True, "every_minutes": 60, "accounts": [], "calendars": [], "sign_in": s2["id"]})
    check("the same account twice is refused", twice.get("status") == 409, twice)

    plain = call("POST", "/api/mandates", {"name": "Made-up mail", "kind": "ongoing", "goal": "keep my mail", "needs": [], "area": "default"})["id"]
    call("POST", "/api/mandates/%s/flow/set" % plain, {"segments": [{"id": "mail", "input": "mail", "all_mail": True, "weekdays_only": False, "blocks": [{"id": "keep", "type": "keep", "settings": {}}]}]})
    withsent = call("POST", "/api/mandates", {"name": "Made-up with sent", "kind": "ongoing", "goal": "open matters", "needs": [], "area": "default"})["id"]
    call("POST", "/api/mandates/%s/flow/set" % withsent, {"segments": [{"id": "mail", "input": "mail", "all_mail": True, "sent": True, "weekdays_only": False, "blocks": [{"id": "keep", "type": "keep", "settings": {}}]}]})
    for m in (plain, withsent):
        call("POST", "/api/mandates/%s/run" % m, {})
    subj = lambda m: sorted(i["data"].get("subject", "") for i in call("GET", "/api/mandates/%s/items" % m) if i["kind"] == "mail")
    for _ in range(60):
        if len(subj(plain)) >= 2 and len(subj(withsent)) >= 3: break
        time.sleep(1)
    check("incoming mail from the inbox and other folders; never drafts, junk or deleted", subj(plain) == ["Made-up: in the archive folder", "Made-up: in the inbox"], subj(plain))
    items = call("GET", "/api/mandates/%s/items" % withsent)
    sent = [i for i in items if i["data"].get("direction") == "sent"]
    check("sent items only for the mandate that wants them, marked as sent", len(sent) == 1 and sent[0]["data"]["subject"].startswith("Re:"), subj(withsent))
    check("where it opens in Outlook on the web", any((i["data"].get("gmail_link") or "").startswith("https://outlook.example/mail/") for i in items), [i["data"].get("gmail_link") for i in items])
    check("each mail fetched whole (its MIME)", ("GET", "/v1.0/me/messages/m-inbox/$value") in ms.requests and ("GET", "/v1.0/me/messages/m-draft/$value") not in ms.requests, sorted(set(p for _, p in ms.requests))[:20])

    # The Outlook calendar (M2 2.5b): signed in for calendars, the calendars picked, appointments read.
    day = int(time.time()) // 86400 * 86400 + 86400
    stamp = lambda x: time.strftime("%Y-%m-%dT%H:%M:%S.0000000", time.gmtime(x))
    ms.events["CAL-MAIN"] = [
        {"id": "e1", "iCalUId": "u1", "subject": "Made-up dentist", "start": {"dateTime": stamp(day + 8 * 3600)}, "end": {"dateTime": stamp(day + 9 * 3600)}, "location": {"displayName": "Main St"}},
        {"id": "e2", "subject": "Made-up cancelled", "isCancelled": True, "start": {"dateTime": stamp(day + 10 * 3600)}, "end": {"dateTime": stamp(day + 11 * 3600)}},
        {"id": "e3", "subject": "Made-up declined", "responseStatus": {"response": "declined"}, "start": {"dateTime": stamp(day + 12 * 3600)}, "end": {"dateTime": stamp(day + 13 * 3600)}},
    ]
    c1 = call("POST", "/api/oauth/start", {"provider": "microsoft", "purpose": "calendar"})
    cq = dict(urllib.parse.parse_qsl(urllib.parse.urlparse(c1.get("url", "")).query))
    check("the calendar sign-in asks for reading calendars only", "Calendars.Read" in cq.get("scope", "").split() and "Mail.Read" not in cq.get("scope", "") and "ReadWrite" not in cq.get("scope", ""), cq.get("scope"))
    browser(c1["url"])
    cals = call("GET", "/api/microsoft/calendars?sign_in=" + c1["id"])
    check("the account's calendars are listed after signing in", cals.get("account") == ACCOUNT and [x["title"] for x in cals.get("calendars", [])] == ["Calendar", "Family (made up)"], cals)
    cconn = call("POST", "/api/connections/new", {"kind": "calendar", "type": "outlook-calendar", "name": ACCOUNT, "area": "default", "on": True, "every_minutes": 0, "accounts": [], "calendars": [{"id": "CAL-MAIN", "title": "Calendar"}], "sign_in": c1["id"]})
    check("the Outlook calendar connection is added", cconn.get("ok"), cconn)
    ahead = []
    for _ in range(20):
        ahead = call("GET", "/api/ahead")
        if "Made-up dentist" in json.dumps(ahead): break
        time.sleep(1)
    text = json.dumps(ahead)
    check("its appointments show in Ahead; cancelled and declined ones not", "Made-up dentist" in text and "Made-up cancelled" not in text and "Made-up declined" not in text, text[:400])
    check("times asked in UTC", any('outlook.timezone="UTC"' in p for p in ms.prefer), ms.prefer)

    gone = call("POST", "/api/connections/%s/remove" % conn["id"], {})
    check("removing the mail connection while the calendar reads the same account: no word to withdraw it", gone.get("ok") and not gone.get("note"), gone)
    last = call("POST", "/api/connections/%s/remove" % cconn["id"], {})
    check("removing the last one forgets the access and says to withdraw it at Microsoft", "Microsoft account" in json.dumps(last), last)
    check("only reading requests reached Microsoft (GET, and the sign-in's token)", all(m == "GET" or p == "/token" for m, p in ms.requests), sorted(set(ms.requests)))
finally:
    stop_group(inst, 20)
    shutil.rmtree(here, ignore_errors=True)

print(f"{sum(checks)}/{len(checks)} passed")
sys.exit(0 if all(checks) else 1)
