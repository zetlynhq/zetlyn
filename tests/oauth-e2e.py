#!/usr/bin/env python3
"""End-to-end check of signing in with an account (OAuth for desktop apps) against a fake Google
on this Mac (tests/fakegoogle.py), with made-up data only. Builds nothing: run
`cargo build --release` and `./get-kernable.sh` first. Stops what it started, removes its folder.

    python3 tests/oauth-e2e.py     ports 7352 (Zetlyn), 7343 (fake Google)

Checks: the sign-in asks for reading only, with PKCE; the browser's way back to Zetlyn connects
the account; a state counts once and a made-up one is refused; saying no at Google is said in
words; the lasting token is never in the folder in plain; a Google account's calendars become a
connection whose appointments Zetlyn knows; an ended access is renewed, a withdrawn one is said;
removing the connection withdraws the access at Google; only signing in and reading reach Google."""
import json, os, shutil, subprocess, sys, tempfile, time, urllib.error, urllib.parse, urllib.request

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from fakegoogle import FakeGoogle, ACCOUNT, CLIENT  # noqa: E402

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..")
BIN = os.path.join(ROOT, "target", "release", "zetlyn")
PORT = 7352
U = f"http://127.0.0.1:{PORT}"


def call(m, p, b=None):
    r = urllib.request.Request(U + p, data=None if b is None else json.dumps(b).encode(), method=m, headers={"X-Zetlyn": "1", "Content-Type": "application/json"})
    try:
        return json.loads(urllib.request.urlopen(r, timeout=60).read() or b"null")
    except urllib.error.HTTPError as e:
        return {"error": e.code, "text": e.read().decode()[:300]}


def browser(url):
    """What the person's browser does: open the address, follow the provider back to Zetlyn."""
    try:
        return urllib.request.urlopen(url, timeout=60).read().decode()
    except urllib.error.HTTPError as e:
        return e.read().decode()


if not os.access(BIN, os.X_OK):
    sys.exit("build first: cargo build --release")
g = FakeGoogle(7343).start()
here = tempfile.mkdtemp(prefix="zetlyn-oauth-e2e-")
env = {**os.environ, "ZETLYN_PORT": str(PORT), "ZETLYN_KERNEL_UI": "7353", "ZETLYN_GOOGLE_CLIENT_ID": CLIENT,
       "ZETLYN_GOOGLE_CLIENT_SECRET": "made-up-secret", "ZETLYN_OAUTH_GOOGLE_BASE": g.base}
inst = subprocess.Popen([BIN], cwd=here, env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, start_new_session=True)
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
    day = int(time.time()) // 86400 * 86400 + 86400
    stamp = lambda t: time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime(t))
    g.events["tester@example.com"] = [
        {"id": "dentist", "summary": "Made-up dentist", "start": {"dateTime": stamp(day + 8 * 3600)}, "end": {"dateTime": stamp(day + 9 * 3600)}},
        {"id": "holiday", "summary": "Made-up holiday", "start": {"date": time.strftime("%Y-%m-%d", time.gmtime(day + 86400))}, "end": {"date": time.strftime("%Y-%m-%d", time.gmtime(day + 2 * 86400))}},
        {"id": "declined", "summary": "Declined invitation", "attendees": [{"email": ACCOUNT, "self": True, "responseStatus": "declined"}],
         "start": {"dateTime": stamp(day + 12 * 3600)}, "end": {"dateTime": stamp(day + 13 * 3600)}},
        {"id": "cancelled", "summary": "Cancelled one", "status": "cancelled", "start": {"dateTime": stamp(day + 10 * 3600)}, "end": {"dateTime": stamp(day + 11 * 3600)}},
    ]
    conn = {"kind": "calendar", "type": "google-calendar", "name": ACCOUNT, "area": "default", "on": True, "every_minutes": 0, "look_back_months": 0,
            "mailboxes": "", "accounts": [], "calendars": [{"id": "tester@example.com", "title": "Tester"}]}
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
    n_before = sum(1 for r in g.requests if r == ("POST", "/token"))
    g.access.clear()   # Google ends the access token early
    call("POST", "/api/connections/" + cid, conn)
    c = mine()
    check("an ended access is renewed by itself", c.get("ok") is True and sum(1 for r in g.requests if r == ("POST", "/token")) > n_before, c)
    check("its page counts the renewal", act()["live"]["today"]["renewals"] >= 1, act()["live"])
    g.withdraw_all()   # you remove Zetlyn in your Google account
    call("POST", "/api/connections/" + cid, conn)
    c = mine()
    check("a withdrawn access shows, in words", c.get("ok") is False and "sign in again" in json.dumps(c.get("problems")), c)
    p4 = act()
    check("a failed read is an entry, and its page says it", p4["live"]["last"]["ok"] is False and "sign in again" in p4["log"]["entries"][0]["what"], p4["live"])

    leaked = [t for t in g.refresh if any(t.encode() in open(os.path.join(dp, f), "rb").read()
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

    allowed = {("GET", "/auth"), ("POST", "/token"), ("GET", "/userinfo"), ("POST", "/revoke"), ("GET", "/calendar/v3/users/me/calendarList")}
    check("only signing in and reading reached Google", all(r in allowed or (r[0] == "GET" and r[1].startswith("/calendar/v3/calendars/") and r[1].endswith("/events")) for r in g.requests), g.requests)
    check("an unknown provider is refused", call("POST", "/api/oauth/start", {"provider": "nobody"}).get("error") == 400)
finally:
    os.killpg(inst.pid, 15)
    try:
        inst.wait(timeout=20)
    except subprocess.TimeoutExpired:
        os.killpg(inst.pid, 9)
    shutil.rmtree(here, ignore_errors=True)
    g.server.shutdown()

print(f"{sum(checks)}/{len(checks)} passed")
sys.exit(0 if all(checks) else 1)
