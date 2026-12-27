#!/usr/bin/env python3
"""End-to-end check of the connections with a secret: a mail account (IMAP, app password) and a
calendar link (iCal), against fakes on this Mac, with made-up data only. Builds nothing: run
`cargo build --release` and `./get-kernable.sh` first. Stops what it started, removes its folder.

    python3 tests/connections-e2e.py     ports 7350 (Zetlyn), 7341 (fake IMAP), 7342 (fake link)

Checks: a wrong app password refused in words; the password never shown or written in plain; the
mail's PDF becomes a document; a mail without PDFs sorted out; own mail left out; nothing entered
twice; the link's appointments ahead; only reading IMAP commands, every fetch a PEEK."""
import base64, http.server, json, os, shutil, socketserver, subprocess, sys, tempfile, threading, time, urllib.request

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..")
from zproc import BIN, spawn, stop as stop_group, commands
U = "http://127.0.0.1:7350"


def make_pdf():
    text = "BT /F1 12 Tf 50 750 Td (Rechnung Nr. 4711 - Musterladen GmbH) Tj 0 -20 Td (Gesamtbetrag: 89,00 EUR) Tj ET"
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


def mail(uid, frm, subj, pdf):
    m = "From: Shop <%s>\r\nTo: tester@example.com\r\nSubject: %s\r\nDate: %s\r\nMessage-ID: <m%d@fake>\r\nMIME-Version: 1.0\r\n" % (
        frm, subj, time.strftime("%a, %d %b %Y %H:%M:%S +0000", time.gmtime()), uid)
    if pdf:
        p = base64.b64encode(make_pdf()).decode()
        m += ('Content-Type: multipart/mixed; boundary="b"\r\n\r\n--b\r\nContent-Type: text/plain\r\n\r\nYour invoice is attached.\r\n'
              '--b\r\nContent-Type: application/pdf; name="invoice-%d.pdf"\r\nContent-Disposition: attachment; filename="invoice-%d.pdf"\r\n'
              'Content-Transfer-Encoding: base64\r\n\r\n%s\r\n--b--\r\n') % (uid, uid, p)
    else:
        m += "Content-Type: text/plain\r\n\r\nHello, just a note.\r\n"
    return m.encode()


MAILS = {101: mail(101, "billing@shop.example", "Invoice 101", True), 102: mail(102, "anna@example.org", "Hello", False),
         103: mail(103, "tester@example.com", "My own", False)}
COMMANDS = []


class Imap(socketserver.StreamRequestHandler):
    def handle(self):
        w = self.wfile.write
        w(b"* OK fake\r\n")
        for raw in self.rfile:
            line = raw.decode().rstrip("\r\n")
            tag, _, cmd = line.partition(" ")
            up = cmd.upper()
            COMMANDS.append("LOGIN ***" if up.startswith("LOGIN") else cmd)
            ok = lambda: w(("%s OK done\r\n" % tag).encode())
            if up.startswith("CAPABILITY"):
                w(b"* CAPABILITY IMAP4rev1\r\n"); ok()
            elif up.startswith("LOGIN"):
                ok() if '"app-pass"' in cmd else w(("%s NO [AUTHENTICATIONFAILED] bad\r\n" % tag).encode())
            elif up.startswith("LIST"):
                w(b'* LIST (\\HasNoChildren) "/" "INBOX"\r\n* LIST (\\Sent) "/" "Sent"\r\n'); ok()
            elif up.startswith("EXAMINE"):
                w(b"* OK [UIDVALIDITY 9] ok\r\n"); ok()
            elif up.startswith("UID SEARCH"):
                w(("* SEARCH " + " ".join(map(str, MAILS)) + "\r\n").encode()); ok()
            elif up.startswith("UID FETCH") and "HEADER.FIELDS" in up:
                for u in cmd.split()[2].split(","):
                    h = "Message-ID: <m%s@fake>\r\n\r\n" % u
                    w(("* 1 FETCH (UID %s BODY[HEADER.FIELDS (MESSAGE-ID)] {%d}\r\n%s)\r\n" % (u, len(h), h)).encode())
                ok()
            elif up.startswith("UID FETCH"):
                u = int(cmd.split()[2])
                w(("* 1 FETCH (UID %d BODY[] {%d}\r\n" % (u, len(MAILS[u]))).encode() + MAILS[u] + b")\r\n"); ok()
            elif up.startswith("LOGOUT"):
                w(b"* BYE\r\n"); ok(); return
            else:
                w(("%s BAD no\r\n" % tag).encode())


DAY = time.strftime("%Y%m%d", time.gmtime(time.time() + 86400))
ICS = ("BEGIN:VCALENDAR\r\nX-WR-CALNAME:Test family\r\nBEGIN:VEVENT\r\nUID:x\r\nSUMMARY:Made-up dentist\r\nDTSTART:%sT090000Z\r\n"
       "DTEND:%sT100000Z\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n") % (DAY, DAY)


LINK_HITS = [0]


class Link(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        if self.path != "/secret.ics":
            self.send_response(404); self.end_headers(); return
        LINK_HITS[0] += 1
        self.send_response(200); self.send_header("Content-Type", "text/calendar"); self.end_headers(); self.wfile.write(ICS.encode())

    def log_message(self, *a):
        pass


def call(m, p, b=None):
    r = urllib.request.Request(U + p, data=None if b is None else json.dumps(b).encode(), method=m, headers={"X-Zetlyn": "1", "Content-Type": "application/json"})
    try:
        return json.loads(urllib.request.urlopen(r, timeout=120).read() or b"null")
    except urllib.error.HTTPError as e:
        return {"error": e.code, "text": e.read().decode()[:300]}


if not os.path.isfile(BIN):
    sys.exit("build first: cargo build --release")
socketserver.ThreadingTCPServer.allow_reuse_address = True
http.server.ThreadingHTTPServer.allow_reuse_address = True
threading.Thread(target=socketserver.ThreadingTCPServer(("127.0.0.1", 7341), Imap).serve_forever, daemon=True).start()
threading.Thread(target=http.server.ThreadingHTTPServer(("127.0.0.1", 7342), Link).serve_forever, daemon=True).start()
here = tempfile.mkdtemp(prefix="zetlyn-conn-e2e-")
inst = spawn([BIN], cwd=here, env={**os.environ, "ZETLYN_NO_NOTIFY": "1", "ZETLYN_PORT": "7350"}, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
res = {}
try:
    for _ in range(120):
        time.sleep(0.5)
        try:
            urllib.request.urlopen(U + "/api/overview", timeout=2); break
        except Exception:
            pass
    base = {"kind": "mail", "type": "imap", "name": "Test mail", "area": "default", "on": True, "every_minutes": 1, "accounts": [], "calendars": [], "server": {"host": "127.0.0.1", "port": 7341, "user": "tester@example.com"}}
    link = {"kind": "calendar", "type": "ics", "name": "Family link", "area": "default", "on": True, "every_minutes": 0, "accounts": [], "calendars": []}
    res["wrong"] = call("POST", "/api/connections/new", {**base, "secret": "nope"})
    res["none"] = call("POST", "/api/connections/new", base)
    res["added"] = call("POST", "/api/connections/new", {**base, "secret": "app-pass"})
    cid = res["added"].get("id")
    res["listed"] = "app-pass" in json.dumps(call("GET", "/api/connections"))
    res["check"] = call("POST", "/api/connections/%s/check" % cid)
    res["link"] = call("POST", "/api/connections/new", {**link, "secret": "http://127.0.0.1:7342/secret.ics"})
    res["dead link"] = call("POST", "/api/connections/new", {**link, "name": "Bad", "secret": "http://127.0.0.1:7342/nope.ics"})
    mid = call("POST", "/api/mandates", {"name": "imap test", "kind": "ongoing", "goal": "Invoices from mail", "needs": []})["id"]
    call("POST", "/api/mandates/%s/flow/set" % mid, {"segments": [
        {"id": "mail", "input": "mail", "all_mail": True, "weekdays_only": False, "connections": [cid], "blocks": [{"id": "att", "type": "attachments", "settings": {}}]},
        {"id": "files", "input": "file", "blocks": [{"id": "keep", "type": "keep", "settings": {}}]}]})
    # How far back is the mandate's, at its mail start (2026-12-27): saved there, checked there.
    lb = call("POST", "/api/mandates", {"name": "look back", "kind": "ongoing", "goal": "Old invoices", "needs": []})["id"]
    seg = {"id": "mail", "input": "mail", "all_mail": False, "weekdays_only": False, "connections": [cid], "blocks": [{"id": "keep", "type": "keep", "settings": {}}]}
    res["lb 12"] = call("POST", "/api/mandates/%s/flow/set" % lb, {"segments": [{**seg, "look_back_months": 12, "inbox_only": True}]})
    res["lb flow"] = (call("GET", "/api/overview")["mandates"][lb]["flow"] or {}).get("segments", [{}])[0]
    res["lb 6"] = call("POST", "/api/mandates/%s/flow/set" % lb, {"segments": [{**seg, "look_back_months": 6}]})
    res["lb all"] = call("POST", "/api/mandates/%s/flow/set" % lb, {"segments": [{**seg, "all_mail": True, "look_back_months": 3}]})
    call("POST", "/api/mandates/%s/run" % mid)
    for _ in range(60):
        it = call("GET", "/api/mandates/%s/items" % mid)
        if isinstance(it, list) and len(it) >= 3 and all(i["status"] not in ("running", "waiting") for i in it):
            break
        time.sleep(1)
    res["states"] = sorted(i["status"] for i in it)
    res["documents"] = [d.get("name") for d in call("GET", "/api/mandates/%s/documents" % mid)]
    call("POST", "/api/mandates/%s/run" % mid)
    time.sleep(4)
    res["items again"] = len(call("GET", "/api/mandates/%s/items" % mid))
    res["ahead"] = "Made-up dentist" in json.dumps(call("GET", "/api/ahead"))
    # What Zetlyn did with each connection, on its page (2026-12-23).
    res["imap page"] = call("GET", "/api/connections/%s/activity" % cid)
    res["link page"] = call("GET", "/api/connections/%s/activity" % res["link"].get("id"))
    call("POST", "/api/connections/%s/remove" % cid)
    res["after remove"] = call("POST", "/api/connections/%s/check" % cid)
    plain = b""
    for dp, _, fs in os.walk(here):
        for f in fs:
            try:
                plain += open(os.path.join(dp, f), "rb").read()
            except OSError:
                pass
    res["plain"] = b"app-pass" in plain or b"secret.ics" in plain
    # Stop (Settings → About): Zetlyn ends itself cleanly, its kernel with it.
    res["stop"] = call("POST", "/api/stop")
    try:
        res["stopped"] = inst.wait(timeout=60)
    except subprocess.TimeoutExpired:
        res["stopped"] = None
    res["kernel left"] = here in commands()
    # Started again: a calendar nothing asks for is not read (2026-12-27, founder: no reading without
    # a need); the first look at Today reads it at once.
    inst = spawn([BIN], cwd=here, env={**os.environ, "ZETLYN_NO_NOTIFY": "1", "ZETLYN_PORT": "7350"}, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    for _ in range(120):
        time.sleep(0.5)
        try:
            urllib.request.urlopen(U + "/api/overview", timeout=2); break
        except Exception:
            pass
    hits = LINK_HITS[0]
    time.sleep(6)
    res["idle hits"] = LINK_HITS[0] - hits
    call("GET", "/api/situation")
    res["asked hits"] = LINK_HITS[0] - hits
finally:
    stop_group(inst)
    time.sleep(4)
    shutil.rmtree(here, ignore_errors=True)

verbs = {" ".join(c.split()[:2]).upper() if c.upper().startswith("UID") else c.split()[0].upper() for c in COMMANDS if c}
checks = [
    ("a wrong app password is refused, in words", res["wrong"].get("error") == 400 and "app password" in res["wrong"].get("text", "")),
    ("no password, no connection", res["none"].get("error") == 400),
    ("the mail account is added", res["added"].get("ok") is True),
    ("the password is never in the list", res["listed"] is False),
    ("the login can be tried again", res["check"].get("ok") is True),
    ("the calendar link is added", res["link"].get("ok") is True),
    ("a dead link is refused", res["dead link"].get("error") == 400),
    ("the mail's PDF becomes a document", res["documents"] == ["invoice-101.pdf"]),
    ("a mail without PDFs sorted out, own mail left out", res["states"] == ["done", "sorted out", "split"]),
    ("a second look enters nothing twice", res["items again"] == 3),
    ("the link's appointment is ahead", res["ahead"] is True),
    ("the mail account's page logs the mail found and the PDFs taken", (lambda w: any("found new mail" in x for x in w) and any("took a mail's PDFs" in x for x in w))([e["what"] for e in res["imap page"]["log"]["entries"]])),
    ("its page counts the logins today and the look that found nothing", res["imap page"]["live"]["today"]["requests"] >= 2 and res["imap page"]["live"]["today"]["unchanged"] >= 1 and res["imap page"]["live"]["last"]["ok"] is True),
    ("started again, a calendar link nothing asks for is not fetched; the first look at Today fetches it", res.get("idle hits") == 0 and res.get("asked hits", 0) >= 1),
    ("a mandate keeps how far back it takes mail and only the inbox, at its start", res["lb 12"].get("ok") and res["lb flow"].get("look_back_months") == 12 and res["lb flow"].get("inbox_only") is True and res["lb flow"].get("since")),
    ("6 months, or mail from before for all incoming mail, is refused", res["lb 6"].get("error") == 400 and res["lb all"].get("error") == 400),
    ("its page shows how much of the look-back time it has read, as a share", (lambda p: p.get("total", 0) >= 2 and p.get("done") == p.get("total") and "since" in p.get("what", ""))(res["imap page"]["live"].get("progress") or {})),
    ("its page says the mails sit in Zetlyn's folder, not encrypted", any("not encrypted" in w for w in res["imap page"]["where"]) and "2 mails entered" in res["imap page"]["holds"][0]),
    ("the link's page logs its first read and holds its event", any("read 1 event (first read" in e["what"] for e in res["link page"]["log"]["entries"]) and "Test family" in res["link page"]["holds"][0]),
    ("Stop ends Zetlyn cleanly, its kernel too", res["stop"].get("ok") is True and res["stopped"] == 0 and res["kernel left"] is False),
    ("removed means gone", res["after remove"].get("error") == 404),
    ("no secret in plain anywhere in the folder", res["plain"] is False),
    ("only reading IMAP commands", verbs <= {"CAPABILITY", "LOGIN", "LIST", "EXAMINE", "UID SEARCH", "UID FETCH", "LOGOUT"}),
    ("every fetch is a PEEK (nothing marked read)", not [c for c in COMMANDS if "FETCH" in c.upper() and "PEEK" not in c.upper()]),
]
for name, ok in checks:
    print(("ok   " if ok else "FAIL ") + name)
if not all(ok for _, ok in checks):
    print(json.dumps(res, indent=1, default=str))
    sys.exit(1)
print("%d/%d passed" % (len(checks), len(checks)))
