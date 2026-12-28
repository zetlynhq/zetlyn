#!/usr/bin/env python3
"""End-to-end check of signing in with an account (OAuth for desktop apps) against a fake Google
on this Mac (tests/fakegoogle.py), with made-up data only. Builds nothing: run
`cargo build --release` and `./get-kernable.sh` first. Stops what it started, removes its folder.

    python3 tests/oauth-e2e.py     ports 7352 (Zetlyn), 7343 (fake Google)

Checks: the sign-in asks for reading only, with PKCE; the browser's way back to Zetlyn connects
the account; a state counts once and a made-up one is refused; saying no at Google is said in
words; the lasting token is never in the folder in plain; a Google account's calendars become a
connection whose appointments Zetlyn knows; an ended access is renewed, a withdrawn one is said;
removing the connection withdraws the access at Google; Gmail read only, then read and write: a reply draft and appointments only on your press, never into a calendar you did not pick; a letter to a company and its reminder sent only after
your press (M4 4.2), nothing sent before; nothing changed or deleted."""
import base64, json, os, shutil, subprocess, sys, tempfile, time, urllib.error, urllib.parse, urllib.request

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from fakegoogle import FakeGoogle, ACCOUNT, CLIENT, WRITE_CLIENT  # noqa: E402

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..")
from zproc import BIN, spawn, stop as stop_group, commands
PORT = 7352
U = f"http://127.0.0.1:{PORT}"


def call(m, p, b=None):
    r = urllib.request.Request(U + p, data=None if b is None else json.dumps(b).encode(), method=m, headers={"X-Zetlyn": "1", "Content-Type": "application/json"})
    try:
        return json.loads(urllib.request.urlopen(r, timeout=60).read() or b"null")
    except urllib.error.HTTPError as e:
        return {"error": e.code, "text": e.read().decode()[:300]}


def make_pdf():
    text = "BT /F1 12 Tf 50 750 Td (Rechnung Nr. 4712 - Musterladen GmbH) Tj 0 -20 Td (Gesamtbetrag: 42,00 EUR) Tj ET"
    objs = ["<< /Type /Catalog /Pages 2 0 R >>", "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>",
            "<< /Length %d >>\nstream\n%s\nendstream" % (len(text), text), "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>"]
    out, offs = b"%PDF-1.4\n", []
    for i, o in enumerate(objs, 1):
        offs.append(len(out))
        out += ("%d 0 obj\n%s\nendobj\n" % (i, o)).encode()
    x = len(out)
    out += ("xref\n0 %d\n0000000000 65535 f \n" % (len(objs) + 1)).encode() + b"".join(("%010d 00000 n \n" % o).encode() for o in offs)
    return out + ("trailer\n<< /Size %d /Root 1 0 R >>\nstartxref\n%d\n%%%%EOF\n" % (len(objs) + 1, x)).encode()


def a_mail(n, frm, subj, pdf, when):
    """A made-up message as Gmail's raw gives it."""
    m = "From: Sender <%s>\r\nTo: %s\r\nSubject: %s\r\nDate: %s\r\nMessage-ID: <g%d@fake>\r\nMIME-Version: 1.0\r\n" % (
        frm, ACCOUNT, subj, time.strftime("%a, %d %b %Y %H:%M:%S +0000", time.gmtime(when)), n)
    if pdf:
        p = base64.b64encode(make_pdf()).decode()
        m += ('Content-Type: multipart/mixed; boundary="b"\r\n\r\n--b\r\nContent-Type: text/plain\r\n\r\nYour invoice is attached.\r\n'
              '--b\r\nContent-Type: application/pdf; name="invoice-%d.pdf"\r\nContent-Disposition: attachment; filename="invoice-%d.pdf"\r\n'
              'Content-Transfer-Encoding: base64\r\n\r\n%s\r\n--b--\r\n') % (n, n, p)
    else:
        m += "Content-Type: text/plain\r\n\r\nHello, just a note.\r\n"
    return m.encode()


def gc_level(cid):
    """The level of the access a connection holds at Google (read or write)."""
    return next((c.get("google", {}).get("level") for c in call("GET", "/api/connections")["connections"] if c["id"] == cid), None)


def browser(url):
    """What the person's browser does: open the address, follow the provider back to Zetlyn."""
    try:
        return urllib.request.urlopen(url, timeout=60).read().decode()
    except urllib.error.HTTPError as e:
        return e.read().decode()


if not os.path.isfile(BIN):
    sys.exit("build first: cargo build --release")
g = FakeGoogle(7343).start()
here = tempfile.mkdtemp(prefix="zetlyn-oauth-e2e-")
env = {**os.environ, "ZETLYN_NO_NOTIFY": "1", "ZETLYN_PORT": str(PORT), "ZETLYN_KERNEL_UI": "7353", "ZETLYN_GOOGLE_READONLY_CLIENT_ID": CLIENT,
       "ZETLYN_GOOGLE_READONLY_CLIENT_SECRET": "made-up-secret", "ZETLYN_GOOGLE_READWRITE_CLIENT_ID": WRITE_CLIENT,
       "ZETLYN_GOOGLE_READWRITE_CLIENT_SECRET": "made-up-write-secret", "ZETLYN_OAUTH_GOOGLE_BASE": g.base}
# An empty home: had Zetlyn looked at the Mail app for a Google connection, it would find no Mail
# folder there and say so as a problem (2026-12-27: it did, every minute).
home = tempfile.mkdtemp(prefix="zetlyn-oauth-home-")
env["HOME"] = home
inst = spawn([BIN], cwd=here, env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
checks = []


def check(name, ok, detail=""):
    checks.append(bool(ok))
    print(("ok  " if ok else "FAIL"), name, "" if ok else detail)


try:
    for _ in range(120):
        time.sleep(0.5)
        try:
            urllib.request.urlopen(U + "/api/overview", timeout=2); break
        except Exception:
            pass

    s = call("POST", "/api/oauth/start", {"provider": "google"})
    q = dict(urllib.parse.parse_qsl(urllib.parse.urlparse(s.get("url", "")).query))
    scopes = q.get("scope", "").split()
    check("the sign-in asks for reading only, with PKCE",
          s.get("ok") and q.get("code_challenge_method") == "S256" and q.get("redirect_uri") == f"http://127.0.0.1:{PORT}/"
          and scopes and all(x in ("openid", "email") or x.endswith(".readonly") for x in scopes), s)
    check("waiting until the browser is back", call("GET", "/api/oauth/" + s["id"]).get("state") == "waiting")

    # The browser at Google, then back at Zetlyn: the tab says it worked.
    seen = []
    class Keep(urllib.request.HTTPRedirectHandler):
        def redirect_request(self, req, fp, code, msg, hdrs, newurl):
            seen.append(newurl)
            return super().redirect_request(req, fp, code, msg, hdrs, newurl)
    page = urllib.request.build_opener(Keep).open(s["url"], timeout=60).read().decode()
    check("the tab says it is connected", "Connected as <b>" + ACCOUNT in page, page[:300])
    st = call("GET", "/api/oauth/" + s["id"])
    check("the sign-in is done, with the account", st.get("state") == "done" and st.get("account") == ACCOUNT, st)

    again = browser(seen[-1])
    check("the same way back a second time is refused", "unknown or has expired" in again, again[:200])
    made_up = browser(U + "/?state=made-up&code=x")
    check("a made-up state is refused", "unknown or has expired" in made_up, made_up[:200])
    n_token = sum(1 for r in g.requests if r == ("POST", "/token"))
    check("refused ways back never reach Google", n_token == 1, g.requests)

    d = call("POST", "/api/oauth/start", {"provider": "google", "hint": "deny@example.com"})
    page = browser(d["url"])
    st = call("GET", "/api/oauth/" + d["id"])
    check("saying no at Google is said in words", st.get("state") == "failed" and "did not allow" in st.get("note", "") and "did not allow" in page, st)

    # Google Calendar as a connection (step 2).
    def sign_in():
        r = call("POST", "/api/oauth/start", {"provider": "google"})
        browser(r["url"])
        return r["id"]
    sid = sign_in()
    cals = call("GET", "/api/google/calendars?sign_in=" + sid)
    check("the account's calendars are listed after signing in", cals.get("account") == ACCOUNT and len(cals.get("calendars", [])) == 2, cals)
    # Tomorrow at midnight on this computer (not in UTC: from midnight to 01:00 here they differ).
    lt = time.localtime()
    day = int(time.mktime((lt.tm_year, lt.tm_mon, lt.tm_mday, 0, 0, 0, 0, 0, -1))) + 86400
    stamp = lambda t: time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime(t))
    g.events["tester@example.com"] = [
        {"id": "dentist", "summary": "Made-up dentist", "start": {"dateTime": stamp(day + 8 * 3600)}, "end": {"dateTime": stamp(day + 9 * 3600)}},
        {"id": "holiday", "summary": "Made-up holiday", "start": {"date": time.strftime("%Y-%m-%d", time.localtime(day + 86400 + 7200))}, "end": {"date": time.strftime("%Y-%m-%d", time.localtime(day + 2 * 86400 + 7200))}},
        {"id": "declined", "summary": "Declined invitation", "attendees": [{"email": ACCOUNT, "self": True, "responseStatus": "declined"}],
         "start": {"dateTime": stamp(day + 12 * 3600)}, "end": {"dateTime": stamp(day + 13 * 3600)}},
        {"id": "cancelled", "summary": "Cancelled one", "status": "cancelled", "start": {"dateTime": stamp(day + 10 * 3600)}, "end": {"dateTime": stamp(day + 11 * 3600)}},
    ]
    conn = {"kind": "calendar", "type": "google-calendar", "name": ACCOUNT, "area": "default", "on": True, "every_minutes": 0,
            "accounts": [], "calendars": [{"id": "tester@example.com", "title": "Tester"}]}
    check("without signing in, no Google connection", call("POST", "/api/connections/new", conn).get("error") == 400)
    made = call("POST", "/api/connections/new", {**conn, "sign_in": sid})
    cid = made.get("id", "")
    mine = lambda: next((c for c in call("GET", "/api/connections").get("connections", []) if c["id"] == cid), {})
    c = mine()
    check("the connection reads the picked calendar", made.get("ok") and c.get("google", {}).get("account") == ACCOUNT and c["google"].get("events") == 2 and c.get("ok") is True, (made, c))
    again = call("POST", "/api/connections/new", {**conn, "name": "Again", "calendars": [{"id": "family-made-up@group.calendar.google.com", "title": "Family (made up)"}], "sign_in": sid})
    check("a sign-in is taken once", again.get("error") == 400 and "expired" in again.get("text", ""), again)
    other = call("POST", "/api/connections/new", {**conn, "name": "Twice", "sign_in": sign_in()})
    check("a calendar sits in one connection only", "already read" in other.get("text", ""), other)
    check("a refused connection leaves nothing behind", len([x for x in call("GET", "/api/connections")["connections"] if x["kind"] == "calendar"]) == 1)
    sit = call("GET", "/api/situation")
    check("the appointments reach what Zetlyn knows of your days (cancelled and declined ones not)", sit.get("ahead", {}).get("week") == 2, sit.get("ahead"))

    tool = next((t for t in call("GET", "/api/tools") if t.get("id") == "calendar"), {})
    check("the calendar tool is called Calendars and reads from outside with a Google account", tool.get("name") == "Calendars" and tool.get("reach") == "outside", tool)

    # What Zetlyn does with it, on its page (2026-12-23, founder: maximum transparency).
    act = lambda: call("GET", "/api/connections/" + cid + "/activity")
    whats = lambda p: [e["what"] for e in p.get("log", {}).get("entries", [])]
    p1 = act()
    check("its page logs the sign-in, the first read and the use for Ahead",
          any("signed in at Google as " + ACCOUNT in w for w in whats(p1)) and any("read 2 appointments (first read" in w for w in whats(p1))
          and any("for Ahead" in w for w in whats(p1)) and p1["live"]["last"]["ok"] is True and p1["holds"][0].startswith("2 appointments"), p1)
    check("its page says where the appointments sit and whom Zetlyn asks", any("in memory only" in w for w in p1["where"]) and "googleapis.com" in p1["outside"]
          and p1["live"]["today"]["requests"] >= 1 and p1["live"]["next"], p1)
    g.events["tester@example.com"] = [
        {"id": "dentist", "summary": "Made-up dentist", "start": {"dateTime": stamp(day + 9 * 3600)}, "end": {"dateTime": stamp(day + 10 * 3600)}},
        {"id": "lunch", "summary": "Made-up lunch", "start": {"dateTime": stamp(day + 12 * 3600)}, "end": {"dateTime": stamp(day + 13 * 3600)}},
    ]
    call("POST", "/api/connections/" + cid, conn)
    p2 = act()
    top = p2["log"]["entries"][0]
    check("a read that changed something is an entry with what changed", top["what"] == "read: 1 new, 1 changed, 1 gone"
          and [i[:2] for i in top["items"]] == ["~ ", "+ ", "− "] and "Made-up lunch" in top["items"][1] and "Made-up holiday" in top["items"][2], top)
    n_log = p2["log"]["total"]
    call("POST", "/api/connections/" + cid, conn)
    p3 = act()
    check("a read that changed nothing is only counted for the day", p3["log"]["total"] == n_log and p3["live"]["today"]["unchanged"] >= 1, p3["live"])
    check("a later read asks Google only what changed (its sync token)", g.sync_reads >= 2, g.sync_reads)
    g.sync_expired, n_sync = True, g.sync_reads
    call("POST", "/api/connections/" + cid, conn)
    c = mine()
    check("Google no longer knows the sync token: the calendar is read whole again, nothing lost", c.get("ok") is True and c.get("google", {}).get("events") == 2 and g.sync_reads == n_sync, c)
    g.sync_expired = False
    n_before = sum(1 for r in g.requests if r == ("POST", "/token"))
    g.access.clear()   # Google ends the access token early
    call("POST", "/api/connections/" + cid, conn)
    c = mine()
    check("an ended access is renewed by itself", c.get("ok") is True and sum(1 for r in g.requests if r == ("POST", "/token")) > n_before, c)
    check("its page counts the renewal", act()["live"]["today"]["renewals"] >= 1, act()["live"])
    g.withdraw_all()   # you remove Zetlyn in your Google account
    call("POST", "/api/connections/" + cid, conn)
    c = mine()
    check("a withdrawn access shows, in words, and the connection says it is signed out", c.get("ok") is False and "sign in again" in json.dumps(c.get("problems")) and "sign in again" in (c.get("google", {}).get("signed_out") or ""), c)
    # The minute's check makes it a problem: on Today and Problems, with "Sign in again".
    prob = {}
    for _ in range(40):
        prob = next((p for p in call("GET", "/api/problems") if p.get("kind") == "signin" and p.get("subject") == cid), {})
        if prob: break
        time.sleep(2)
    need = next((n for n in call("GET", "/api/needs") if (n.get("refs") or {}).get("kind") == "signin"), {}) if prob else {}
    check("a signed-out Google connection is a problem, on Today too, naming the connection", "signed out at Google" in prob.get("title", "") and (need.get("refs") or {}).get("subject") == cid, (prob, need))
    check("only Google connections: the Mail app is never looked at", not [x for x in call("GET", "/api/problems") if x.get("kind") == "mail"], call("GET", "/api/problems"))
    p4 = act()
    check("a failed read is an entry, and its page says it", p4["live"]["last"]["ok"] is False and "sign in again" in p4["log"]["entries"][0]["what"], p4["live"])
    # Signing in again, as the connection's page does (2026-12-27: it stayed "signed out").
    back = call("POST", "/api/connections/" + cid, {**conn, "sign_in": sign_in()})
    c = mine()
    check("signed in again: the connection reads again and no longer says it is signed out",
          back.get("ok") and c.get("ok") is True and not c.get("google", {}).get("signed_out"), (back, c))

    def readable(path):
        # Windows locks the files the running kernel holds open; macOS and Linux read them all.
        try:
            return open(path, "rb").read()
        except OSError:
            return b""
    leaked = [t for t in g.refresh if any(t.encode() in readable(os.path.join(dp, f))
                                         for dp, _, fs in os.walk(here) for f in fs if os.path.isfile(os.path.join(dp, f)))]
    check("the lasting token is not in the folder in plain", not leaked)
    n_revoked = len(g.revoked)
    gone = call("POST", "/api/connections/" + cid + "/remove")
    check("removing it withdraws the access at Google", gone.get("ok") and len(g.revoked) > n_revoked and not any(x["id"] == cid for x in call("GET", "/api/connections")["connections"]), (gone, g.revoked))

    # Two connections of one account (a family calendar in a private account, 2026-12-23).
    fam = {**conn, "name": "Family", "calendars": [{"id": "family-made-up@group.calendar.google.com", "title": "Family (made up)"}]}
    a = call("POST", "/api/connections/new", {**conn, "sign_in": sign_in()}).get("id", "")
    b = call("POST", "/api/connections/new", {**fam, "sign_in": sign_in()}).get("id", "")
    by = lambda i: next((c for c in call("GET", "/api/connections").get("connections", []) if c["id"] == i), {})
    check("one account in two connections, each with its calendar", a and b and by(a).get("ok") is True and by(b).get("ok") is True, (by(a), by(b)))
    g.gone.add("missing-made-up@group.calendar.google.com")
    call("POST", "/api/connections/" + a, {**conn, "calendars": conn["calendars"] + [{"id": "missing-made-up@group.calendar.google.com", "title": "Missing (made up)"}]})
    x = by(a)
    check("a calendar that is gone does not stop the others", x.get("ok") is False and x.get("google", {}).get("events") == 2
          and "Missing (made up): this calendar is no longer there" in json.dumps(x.get("problems")), x)
    call("POST", "/api/connections/" + a, conn)
    check("without it, the connection is fine again", by(a).get("ok") is True, by(a))
    call("POST", "/api/tools/calendar/switch", {"on": False})
    n = len(g.requests)
    call("POST", "/api/connections/" + a, conn)
    listed = call("GET", "/api/google/calendars?connection=" + a)
    check("calendar access switched off: Google is not asked", len(g.requests) == n and listed.get("error") == 409 and "is off" in listed.get("text", ""), (g.requests[n:], listed))
    call("POST", "/api/tools/calendar/switch", {"on": True})
    g.rotate = True
    for _ in range(2):
        g.access.clear()
        call("POST", "/api/connections/" + a, conn)
    check("a lasting token the provider renews is kept", by(a).get("ok") is True, by(a))
    g.rotate = False
    n_revoked = len(g.revoked)
    call("POST", "/api/connections/" + a + "/remove")
    g.access.clear()
    call("POST", "/api/connections/" + b, fam)
    check("removing one of them leaves the other reading", len(g.revoked) == n_revoked and by(b).get("ok") is True, (g.revoked, by(b)))
    call("POST", "/api/connections/" + b + "/remove")
    check("removing the last one withdraws the access at Google", len(g.revoked) == n_revoked + 1, g.revoked)

    # Gmail through the Google account (2026-12-24): reading only, its own sign-in.
    m = call("POST", "/api/oauth/start", {"provider": "google", "purpose": "mail"})
    mq = dict(urllib.parse.parse_qsl(urllib.parse.urlparse(m.get("url", "")).query))
    check("signing in for mail asks for reading mail only (gmail.readonly), never the scope that sends and deletes",
          mq.get("scope", "").split() == ["openid", "email", "https://www.googleapis.com/auth/gmail.readonly"], mq.get("scope"))
    browser(m["url"])
    t = int(time.time())
    g.mails = [
        {"id": "g1", "labels": ["INBOX", "UNREAD"], "date": t - 3600, "raw": a_mail(1, "billing@shop.example", "Made-up invoice 4712", True, t - 3600)},
        {"id": "g2", "labels": ["INBOX"], "date": t - 1800, "raw": a_mail(2, "anna@example.org", "Made-up hello", False, t - 1800)},
        {"id": "g3", "labels": ["SENT"], "date": t - 900, "raw": a_mail(3, ACCOUNT, "Made-up sent one", False, t - 900)},
        {"id": "g4", "labels": ["SPAM"], "date": t - 600, "raw": a_mail(4, "spam@example.net", "Made-up spam", True, t - 600)},
    ]
    gm = {"kind": "mail", "type": "gmail", "name": ACCOUNT, "area": "default", "on": True, "every_minutes": 1, "accounts": [], "calendars": []}
    wrong = call("POST", "/api/connections/new", {**gm, "sign_in": sign_in()})
    check("a sign-in for calendars cannot become a Gmail connection", wrong.get("error") == 400 and "not your mail" in wrong.get("text", ""), wrong)
    check("without signing in, no Gmail connection", call("POST", "/api/connections/new", gm).get("error") == 400)
    made = call("POST", "/api/connections/new", {**gm, "sign_in": m["id"]})
    gid = made.get("id", "")
    check("the Gmail connection is added", made.get("ok") is True and gid, made)
    m2 = call("POST", "/api/oauth/start", {"provider": "google", "purpose": "mail"}); browser(m2["url"])
    twice = call("POST", "/api/connections/new", {**gm, "name": "Twice", "sign_in": m2["id"]})
    check("one Google account, one Gmail connection", twice.get("error") == 409 and "already read" in twice.get("text", ""), twice)
    mid = call("POST", "/api/mandates", {"name": "gmail test", "kind": "ongoing", "goal": "Invoices from Gmail", "needs": []})["id"]
    call("POST", "/api/mandates/%s/flow/set" % mid, {"segments": [
        {"id": "mail", "input": "mail", "all_mail": True, "weekdays_only": False, "connections": [gid], "blocks": [{"id": "att", "type": "attachments", "settings": {}}]},
        {"id": "files", "input": "file", "blocks": [{"id": "keep", "type": "keep", "settings": {}}]}]})
    call("POST", "/api/mandates/%s/run" % mid)
    for _ in range(60):
        it = call("GET", "/api/mandates/%s/items" % mid)
        if isinstance(it, list) and len(it) >= 3 and all(i["status"] not in ("running", "waiting") for i in it):
            break
        time.sleep(1)
    docs = [d.get("name") for d in call("GET", "/api/mandates/%s/documents" % mid)]
    subjects = sorted(i["data"].get("subject", "") for i in it if i["kind"] == "mail")
    check("Gmail's invoice PDF becomes a document; sent mail and spam are never read", docs == ["invoice-1.pdf"] and subjects == ["Made-up hello", "Made-up invoice 4712"], (docs, subjects))
    # One reader per connection (2026-12-27): many mandates on one Gmail account, all at once: Google
    # sees one request after the other, never two at the same time.
    many = []
    for k in range(6):
        x = call("POST", "/api/mandates", {"name": f"reader {k}", "kind": "ongoing", "goal": "All mail", "needs": []})["id"]
        call("POST", "/api/mandates/%s/flow/set" % x, {"segments": [{"id": "mail", "input": "mail", "all_mail": True, "weekdays_only": False, "connections": [gid], "blocks": [{"id": "keep", "type": "keep", "settings": {}}]}]})
        many.append(x)
    g.delay, g.most_at_once = 0.05, 0
    import threading as _th
    ts = [_th.Thread(target=call, args=("POST", "/api/mandates/%s/run" % x)) for x in many]
    [t.start() for t in ts]; [t.join() for t in ts]
    time.sleep(2)
    g.delay = 0.0
    check("six mandates read one Gmail account at once: never two requests at the same time", g.most_at_once == 1, g.most_at_once)
    # Google asks to wait: Zetlyn waits, and says so, instead of asking again and again.
    g.busy = 2
    call("POST", "/api/mandates/%s/run" % mid); time.sleep(2)
    n429 = sum(1 for r in g.requests if r[0] == "429")
    before = len([r for r in g.requests if r[1].startswith("/gmail/")])
    for _ in range(3):
        call("POST", "/api/mandates/%s/run" % mid); time.sleep(1)
    after = len([r for r in g.requests if r[1].startswith("/gmail/")])
    page = call("GET", "/api/connections/%s/activity" % gid)
    check("too many requests: it waits instead of asking again, and its page says until when", n429 == 1 and after == before and "tries again at" in json.dumps(page.get("live", {})), (n429, before, after, page.get("live")))
    g.busy = 0
    # The rest of the test as before: the six readers gone, the refused request out of the record,
    # and Google no longer asking to wait (its pause ends with the next answer that goes through).
    for x in many:
        call("POST", "/api/mandates/%s/delete" % x)
    g.requests[:] = [r for r in g.requests if r[0] != "429"]
    time.sleep(62)  # the minute Google asked for is over: the next read goes through and ends the waiting
    call("POST", "/api/mandates/%s/run" % mid); time.sleep(3)  # a full look for this mandate alone: where Gmail stands is kept for it
    n_get = sum(1 for r in g.requests if r[1].startswith("/gmail/v1/users/me/messages/"))
    n_q, n_hist = len(g.queries), sum(1 for r in g.requests if r[1] == "/gmail/v1/users/me/history")
    call("POST", "/api/mandates/%s/run" % mid); time.sleep(4)
    check("a second look enters nothing twice and fetches nothing again",
          len(call("GET", "/api/mandates/%s/items" % mid)) == len(it) and sum(1 for r in g.requests if r[1].startswith("/gmail/v1/users/me/messages/")) == n_get, g.requests[-4:])
    check("a second look asks Gmail only what changed (its history), no listing again",
          len(g.queries) == n_q and sum(1 for r in g.requests if r[1] == "/gmail/v1/users/me/history") > n_hist, (g.queries[n_q:], g.requests[-4:]))
    def subjects_of(m):
        return [i["data"].get("subject", "") for i in call("GET", "/api/mandates/%s/items" % m) if i["kind"] == "mail"]
    def wait_for(m, subject):
        for _ in range(20):
            if subject in subjects_of(m): return True
            time.sleep(1)
        return False
    t = int(time.time())
    g.mails += [{"id": "g5", "labels": ["INBOX"], "date": t, "raw": a_mail(5, "bob@example.org", "Made-up news", False, t)},
                {"id": "g6", "labels": ["SENT"], "date": t, "raw": a_mail(6, ACCOUNT, "Made-up sent later", False, t)}]
    call("POST", "/api/mandates/%s/run" % mid)
    came = wait_for(mid, "Made-up news")
    fetched = [r[1] for r in g.requests if r[1].startswith("/gmail/v1/users/me/messages/")][n_get:]
    check("new mail comes from what changed: only it fetched and entered, sent mail not even fetched",
          came and fetched == ["/gmail/v1/users/me/messages/g5"] and len(g.queries) == n_q and "Made-up sent later" not in subjects_of(mid), (fetched, g.queries[n_q:]))
    g.history_floor = g.hist + 1   # Google forgot where Zetlyn stood (it keeps that about a week)
    g.mails.append({"id": "g7", "labels": ["INBOX"], "date": t, "raw": a_mail(7, "carla@example.org", "Made-up after a while", False, t)})
    call("POST", "/api/mandates/%s/run" % mid)
    came = wait_for(mid, "Made-up after a while")
    check("Google no longer knows where it stood: one full listing, and the new mail still comes", came and len(g.queries) == n_q + 1, g.queries[n_q:])
    g.history_floor = 0
    check("every Gmail search leaves out sent, drafts, spam and trash", g.queries and all(all(x in q for x in ("-in:sent", "-in:drafts", "-in:spam", "-in:trash")) for q in g.queries), g.queries)
    pg = call("GET", "/api/connections/" + gid + "/activity")
    whats = [e["what"] for e in pg["log"]["entries"]]
    check("its page logs the sign-in, the mail found and the PDF taken, and counts the requests to Google",
          any("may read your mail, read only (gmail.readonly)" in w for w in whats) and any("found new mail" in w for w in whats) and any("took a mail's PDFs" in w for w in whats)
          and pg["live"]["today"]["requests"] >= 3 and "gmail.googleapis.com" in pg["outside"] and any("not encrypted" in w for w in pg["where"]), (whats, pg["live"]))
    cal_with_mail = call("GET", "/api/google/calendars?connection=" + gid)
    check("the Gmail access cannot read calendars", cal_with_mail.get("error") == 502, cal_with_mail)
    mail_tool = next((t for t in call("GET", "/api/tools") if t.get("id") == "mail"), {})
    check("the mail tool is called Mail and reads from outside with a Google account", mail_tool.get("name") == "Mail" and mail_tool.get("reach") == "outside", mail_tool)
    # Read and write (2026-12-24): a reply draft into Gmail, only on your press, never sent.
    rid = call("POST", "/api/mandates", {"name": "gmail results", "kind": "ongoing", "goal": "Keep mail", "needs": []})["id"]
    call("POST", "/api/mandates/%s/flow/set" % rid, {"segments": [{"id": "mail", "input": "mail", "all_mail": True, "weekdays_only": False, "connections": [gid], "blocks": [{"id": "keep", "type": "keep", "settings": {}}]}]})
    call("POST", "/api/mandates/%s/run" % rid)
    res = []
    for _ in range(40):
        res = call("GET", "/api/mandates/%s/results" % rid)
        if isinstance(res, list) and len(res) >= 2: break
        time.sleep(1)
    anna = next((r for r in res if r["data"].get("sender") == "anna@example.org"), {})
    check("a mandate added later still gets the mail from before it was set up (a full look, not only what changed)", bool(anna), [r["data"].get("subject") for r in res])
    reply = {"result": anna.get("id", ""), "text": "Hallo Anna, gern am Freitag. (made up)"}
    refused = call("POST", "/api/google/draft", reply)
    check("a read-only Gmail connection writes no draft", refused.get("error") == 403 and "only reads" in refused.get("text", "") and not g.drafts, refused)
    w = call("POST", "/api/oauth/start", {"provider": "google", "purpose": "mail", "level": "write"})
    wqs = dict(urllib.parse.parse_qsl(urllib.parse.urlparse(w.get("url", "")).query))
    wq = wqs.get("scope", "").split()
    check("two apps at Google: reading signs in with the read app, reading and writing with the other",
          mq.get("client_id") == CLIENT and wqs.get("client_id") == WRITE_CLIENT, (mq.get("client_id"), wqs.get("client_id")))
    check("read and write asks for drafts (gmail.compose), never gmail.modify or the whole mailbox",
          "https://www.googleapis.com/auth/gmail.compose" in wq and "https://www.googleapis.com/auth/gmail.readonly" in wq and not any(x.endswith("gmail.modify") or "mail.google.com" in x for x in wq), wq)
    browser(w["url"])
    sneak = call("POST", "/api/connections/" + gid, {**gm, "sign_in": w["id"]})
    check("a read-only connection never takes a sign-in of the app that may write", sneak.get("error") == 400 and "only reads" in sneak.get("text", "") and gc_level(gid) == "read", sneak)
    w = call("POST", "/api/oauth/start", {"provider": "google", "purpose": "mail", "level": "write"}); browser(w["url"])
    kept_level = call("POST", "/api/connections/" + gid, {**gm, "access": "write", "sign_in": w["id"]})
    check("a connection keeps its level: read only never becomes read and write", kept_level.get("error") in (400, 409) and "add a new connection" in kept_level.get("text", ""), kept_level)
    # Read and write is a connection of its own (one Google account, one Gmail connection: the read one goes).
    keeper = call("POST", "/api/connections/new", {**conn, "name": "Keeper", "sign_in": sign_in()}).get("id", "")
    call("POST", "/api/connections/" + gid + "/remove")
    made_w = call("POST", "/api/connections/new", {**gm, "name": "Gmail write", "access": "write", "sign_in": w["id"]})
    gwid = made_w.get("id", "")
    gc = next((c for c in call("GET", "/api/connections")["connections"] if c["id"] == gwid), {})
    check("the address says what a connection is: its kind, and readwrite when it may write",
          cid.startswith("calendar-") and gid.startswith("mail-") and not gid.endswith("-readwrite") and gwid.startswith("mail-") and gwid.endswith("-readwrite"), (cid, gid, gwid))
    check("a read and write Gmail connection, signed in through the write app", made_w.get("ok") and gc.get("access") == "write" and gc.get("google", {}).get("level") == "write", (made_w, gc))
    wid = call("POST", "/api/mandates", {"name": "gmail write results", "kind": "ongoing", "goal": "Keep mail", "needs": []})["id"]
    call("POST", "/api/mandates/%s/flow/set" % wid, {"segments": [{"id": "mail", "input": "mail", "all_mail": True, "weekdays_only": False, "connections": [gwid], "blocks": [{"id": "keep", "type": "keep", "settings": {}}]}]})
    call("POST", "/api/mandates/%s/run" % wid)
    res = []
    for _ in range(40):
        res = call("GET", "/api/mandates/%s/results" % wid)
        if isinstance(res, list) and len(res) >= 2: break
        time.sleep(1)
    anna = next((r for r in res if r["data"].get("sender") == "anna@example.org"), {})
    reply = {"result": anna.get("id", ""), "text": "Hallo Anna, gern am Freitag. (made up)"}
    check("a Gmail result opens in Gmail: its thread, in its account", anna.get("data", {}).get("gmail_link") == "https://mail.google.com/mail/?authuser=" + ACCOUNT + "#all/t-g2", anna.get("data", {}).get("gmail_link"))
    n_drafts_req = sum(1 for r in g.requests if r == ("POST", "/gmail/v1/users/me/drafts"))
    made_draft = call("POST", "/api/google/draft", reply)
    raw = base64.urlsafe_b64decode(g.drafts[-1]["message"]["raw"] + "==").decode() if g.drafts else ""
    head = raw.split("\r\n\r\n")[0]
    check("the reply draft goes into Gmail's drafts, in the mail's thread, to the sender, nothing sent",
          made_draft.get("ok") and len(g.drafts) == 1 and "To: anna@example.org" in head and "Subject: Re: Made-up hello" in head and "In-Reply-To: <g2@fake>" in head
          and g.drafts[-1]["message"].get("threadId") == "t-g2" and sum(1 for r in g.requests if r == ("POST", "/gmail/v1/users/me/drafts")) == n_drafts_req + 1, (made_draft, head, g.drafts[-1:]))
    pg = call("GET", "/api/connections/" + gwid + "/activity")
    prog = pg["live"].get("progress") or {}
    check("its page says it may write, logs the draft, and shows how much it has read", any("put a reply draft into your Gmail drafts (not sent)" in e["what"] for e in pg["log"]["entries"])
          and any("read and write" in h for h in pg["holds"]) and prog.get("total") and prog.get("done") == prog.get("total") and "since" in prog.get("what", ""), (pg["holds"], prog))
    # A letter to a company (M4 4.2): prepared, nothing sent; sent on your press only.
    case = call("POST", "/api/cases", {"kind": "enquiry", "company": "Made-up Stadtwerke", "to": "kunden@stadtwerke.example", "words": "When does my made-up electricity contract 4711 end?"}).get("case", {})
    check("a letter to a company is prepared; nothing is sent", case.get("state") == "prepared" and g.sent == [], (case, g.sent))
    sent = call("POST", "/api/cases/%s/send" % case.get("id"), {"to": "kunden@stadtwerke.example", "subject": "Anfrage: Vertrag 4711", "text": "Sehr geehrte Damen und Herren, wann endet mein Vertrag 4711? [Ihr Name]", "wait_days": 14})
    sraw = base64.urlsafe_b64decode(g.sent[-1]["raw"] + "==").decode() if g.sent else ""
    check("on your press it is sent, to the company, as you saw it", sent.get("case", {}).get("state") == "sent" and len(g.sent) == 1 and "To: kunden@stadtwerke.example" in sraw and "Subject: Anfrage: Vertrag 4711" in sraw, (sent, sraw[:300]))
    waiting = next((t for t in call("GET", "/api/world")["things"] if t["id"] == sent.get("case", {}).get("thing")), {})
    check("… and Your world waits for the answer, with the company's address", waiting.get("kind") == "waiting" and waiting.get("contact") == "kunden@stadtwerke.example" and waiting.get("wait_days") == 14, waiting)
    check("sent once only", call("POST", "/api/cases/%s/send" % case.get("id"), {"to": "kunden@stadtwerke.example", "subject": "x", "text": "y"}).get("error") == 400 and len(g.sent) == 1)
    n_revoked = len(g.revoked)
    call("POST", "/api/connections/" + gwid + "/remove")
    check("removing it withdraws the write app's access at Google", len(g.revoked) == n_revoked + 1, g.revoked)
    g.access.clear()   # the next read needs a fresh access: only the read app's lasting one still works
    call("POST", "/api/connections/" + keeper, {**conn, "name": "Keeper"})
    kc = next((c for c in call("GET", "/api/connections")["connections"] if c["id"] == keeper), {})
    kp = (call("GET", "/api/connections/" + keeper + "/activity")["live"].get("progress") or {})
    check("withdrawing the write app's access leaves a reading connection of the same account reading", kc.get("ok") is True and kc.get("google", {}).get("events") is not None, kc)
    check("a calendar's page shows the calendars read, as a share", kp.get("done") == 1 and kp.get("total") == 1 and "appointment" in kp.get("what", ""), kp)
    call("POST", "/api/connections/" + keeper + "/remove")
    check("removed means gone", not any(c["id"] in (gid, gwid) for c in call("GET", "/api/connections")["connections"]))

    # Read and write for calendars: an appointment, only on your press, only into a calendar you picked.
    cw = call("POST", "/api/oauth/start", {"provider": "google", "purpose": "calendar", "level": "write"}); browser(cw["url"])
    cal_w = {**conn, "name": "Calendar write", "access": "write"}
    cid2 = call("POST", "/api/connections/new", {**cal_w, "sign_in": cw["id"]}).get("id", "")
    cc = next((c for c in call("GET", "/api/connections")["connections"] if c["id"] == cid2), {})
    check("a calendar connection that may write", cc.get("access") == "write" and cc.get("google", {}).get("level") == "write", cc)
    ev = {"connection": cid2, "calendar": "tester@example.com", "title": "Made-up dentist follow-up", "day": time.strftime("%Y-%m-%d", time.localtime(day + 7200 + 2 * 86400)), "start": "10:00", "end": "10:30", "location": "Made-up street 1"}
    added = call("POST", "/api/google/event", ev)
    got = [e for e in g.events.get("tester@example.com", []) if e.get("summary") == ev["title"]]
    cc = next((c for c in call("GET", "/api/connections")["connections"] if c["id"] == cid2), {})
    check("the appointment is added to the picked calendar, with its time, and Zetlyn reads it back",
          added.get("ok") and len(got) == 1 and "dateTime" in got[0]["start"] and got[0]["location"] == "Made-up street 1" and cc.get("google", {}).get("events") == 3, (added, got, cc.get("google")))
    # Summer time: 10:00 on a July day is 10:00 there, whatever the offset is today.
    july = time.strftime("%Y", time.localtime(time.time() + 365 * 86400)) + "-07-15"
    call("POST", "/api/google/event", {**ev, "title": "Made-up summer visit", "day": july, "start": "10:00", "end": "11:00"})
    sv = next((e for e in g.events["tester@example.com"] if e.get("summary") == "Made-up summer visit"), {})
    want = time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime(time.mktime(time.strptime(july + " 10:00", "%Y-%m-%d %H:%M"))))
    check("an appointment in summer gets summer time", sv.get("start", {}).get("dateTime") == want, (sv.get("start"), want))
    whole = call("POST", "/api/google/event", {**ev, "title": "Made-up holiday trip", "start": "", "end": ""})
    check("a whole-day appointment", whole.get("ok") and any(e.get("summary") == "Made-up holiday trip" and "date" in e["start"] for e in g.events["tester@example.com"]), whole)
    check("never into a calendar you did not pick", call("POST", "/api/google/event", {**ev, "calendar": "family-made-up@group.calendar.google.com"}).get("error") == 400)
    check("half a time is refused", call("POST", "/api/google/event", {**ev, "end": ""}).get("error") == 400)
    pg = call("GET", "/api/connections/" + cid2 + "/activity")
    check("its page logs the appointment added", any(e["what"] == "added an appointment to Google Calendar" and "Made-up dentist follow-up" in " ".join(e["items"]) for e in pg["log"]["entries"]), [e["what"] for e in pg["log"]["entries"]])
    g.untick = True
    cu = call("POST", "/api/oauth/start", {"provider": "google", "purpose": "calendar", "level": "write"}); browser(cu["url"])
    fam_w = call("POST", "/api/connections/new", {**fam, "name": "Family write", "access": "write", "sign_in": cu["id"]})
    check("writing unticked at Google: no read and write connection is made, and it says why",
          fam_w.get("error") == 400 and "granted reading only" in fam_w.get("text", "") and not any(c["name"] == "Family write" for c in call("GET", "/api/connections")["connections"]), fam_w)
    g.untick = False
    for x in (cid2,):
        call("POST", "/api/connections/" + x + "/remove")

    allowed = {("GET", "/auth"), ("POST", "/token"), ("GET", "/userinfo"), ("POST", "/revoke"), ("GET", "/calendar/v3/users/me/calendarList"), ("GET", "/gmail/v1/users/me/messages"), ("GET", "/gmail/v1/users/me/profile"), ("GET", "/gmail/v1/users/me/history"),
               ("POST", "/gmail/v1/users/me/drafts"), ("POST", "/gmail/v1/users/me/messages/send"), ("POST", "/calendar/v3/calendars/tester%40example.com/events")}
    check("nothing changed or deleted at Google; sent only the one mail you pressed Send for", not any(r[0] in ("DELETE", "PUT", "PATCH") for r in g.requests) and sum(1 for r in g.requests if "/send" in r[1]) == 1 == len(g.sent), [r for r in g.requests if r[0] != "GET"])
    check("only signing in, reading, and the draft, mail and appointments you pressed for reached Google", all(r in allowed or (r[0] == "GET" and (r[1].startswith("/calendar/v3/calendars/") and r[1].endswith("/events") or r[1].startswith("/gmail/v1/users/me/messages/"))) for r in g.requests), g.requests)
    check("an unknown provider is refused", call("POST", "/api/oauth/start", {"provider": "nobody"}).get("error") == 400)
finally:
    stop_group(inst, 20)
    shutil.rmtree(here, ignore_errors=True)
    shutil.rmtree(home, ignore_errors=True)
    g.server.shutdown()

print(f"{sum(checks)}/{len(checks)} passed")
sys.exit(0 if all(checks) else 1)
