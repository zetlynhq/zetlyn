#!/usr/bin/env python3
"""End-to-end check of open matters from mail (MILESTONE.md M1 1.1b), with made-up data only and no
model (what is checked here works without one): a fake IMAP account on this computer with an inbox and
a sent folder. Builds nothing: run `cargo build --release` and `./get-kernable.sh` first. Stops what it
started, removes its folder.

    python3 tests/matters-mail-e2e.py     ports 7378 (Zetlyn), 7379 (fake IMAP)

Checks: the ready mandate "Open matters" reads new mail and your sent mail (its sent folder looked
into); your reply closes the request it answers ("Reply to …", by its Message-ID), with the reply kept
as evidence; Today says so once ("Closed by a mail"), and "Right" puts it away; a mandate that does not
ask for sent mail never gets it; only reading commands reach the account."""
import json, os, shutil, socketserver, subprocess, sys, tempfile, threading, time, urllib.request

from zproc import BIN, spawn, stop as stop_group
U = "http://127.0.0.1:7378"


def mail(frm, to, subj, mid, extra=""):
    return ("From: %s\r\nTo: %s\r\nSubject: %s\r\nDate: %s\r\nMessage-ID: <%s>\r\n%sMIME-Version: 1.0\r\nContent-Type: text/plain\r\n\r\nMade up.\r\n" % (
        frm, to, subj, time.strftime("%a, %d %b %Y %H:%M:%S +0000", time.gmtime()), mid, extra)).encode()


BOXES = {
    "INBOX": {1: mail("Anna <anna@example.org>", "tester@example.com", "Made-up: the photos from the trip?", "q1@anna")},
    "Sent": {2: mail("Tester <tester@example.com>", "anna@example.org", "Re: Made-up: the photos from the trip?", "r1@tester", "In-Reply-To: <q1@anna>\r\nReferences: <q1@anna>\r\n")},
}
COMMANDS = []


class Imap(socketserver.StreamRequestHandler):
    def handle(self):
        w = self.wfile.write
        w(b"* OK fake\r\n")
        box = "INBOX"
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
                w(b'* LIST (\\HasNoChildren) "/" "INBOX"\r\n* LIST (\\HasNoChildren \\Sent) "/" "Sent"\r\n* LIST (\\HasNoChildren \\Trash) "/" "Trash"\r\n'); ok()
            elif up.startswith("EXAMINE"):
                box = cmd.split(" ", 1)[1].strip('"')
                w(b"* OK [UIDVALIDITY 9] ok\r\n"); ok()
            elif up.startswith("UID SEARCH"):
                w(("* SEARCH " + " ".join(map(str, BOXES.get(box, {}))) + "\r\n").encode()); ok()
            elif up.startswith("UID FETCH") and "HEADER.FIELDS" in up:
                for u in cmd.split()[2].split(","):
                    body = BOXES.get(box, {}).get(int(u), b"")
                    mid = next((l for l in body.decode().split("\r\n") if l.startswith("Message-ID:")), "Message-ID: <x>")
                    h = mid + "\r\n\r\n"
                    w(("* 1 FETCH (UID %s BODY[HEADER.FIELDS (MESSAGE-ID)] {%d}\r\n%s)\r\n" % (u, len(h), h)).encode())
                ok()
            elif up.startswith("UID FETCH"):
                u = int(cmd.split()[2])
                body = BOXES.get(box, {}).get(u, b"")
                w(("* 1 FETCH (UID %d BODY[] {%d}\r\n" % (u, len(body))).encode() + body + b")\r\n"); ok()
            elif up.startswith("LOGOUT"):
                w(b"* BYE\r\n"); ok(); return
            else:
                w(("%s BAD no\r\n" % tag).encode())


def call(m, p, b=None):
    r = urllib.request.Request(U + p, data=None if b is None else json.dumps(b).encode(), method=m, headers={"X-Zetlyn": "1", "Content-Type": "application/json"})
    try:
        return json.loads(urllib.request.urlopen(r, timeout=120).read() or b"null")
    except urllib.error.HTTPError as e:
        return {"status": e.code, "error": e.read().decode()[:300]}


checks = []


def check(name, ok, detail=""):
    checks.append(bool(ok))
    print(("ok   " if ok else "FAIL ") + name + ("" if ok else " " + json.dumps(detail, default=str)[:700]), flush=True)


if not os.path.isfile(BIN):
    sys.exit("build first: cargo build --release")
socketserver.ThreadingTCPServer.allow_reuse_address = True
threading.Thread(target=socketserver.ThreadingTCPServer(("127.0.0.1", 7379), Imap).serve_forever, daemon=True).start()
here = tempfile.mkdtemp(prefix="zetlyn-matters-mail-e2e-")
inst = spawn([BIN], cwd=here, env={**os.environ, "ZETLYN_NO_NOTIFY": "1", "ZETLYN_PORT": "7378", "ZETLYN_KERNEL_UI": "7380"}, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
try:
    for _ in range(120):
        time.sleep(0.5)
        try:
            urllib.request.urlopen(U + "/api/overview", timeout=2); break
        except Exception:
            pass
    conn = call("POST", "/api/connections/new", {"kind": "mail", "type": "imap", "name": "Made-up mail", "area": "default", "on": True, "every_minutes": 60, "accounts": [], "calendars": [],
                                                  "server": {"host": "127.0.0.1", "port": 7379, "user": "tester@example.com"}, "secret": "app-pass"})
    # A request you keep track of (as from your archive): "Reply to Anna", with the request's Message-ID.
    tid = call("POST", "/api/world/add", {"kind": "commitment", "name": "Reply to Anna (made up): the photos from the trip?", "area": "default"})["id"]
    call("POST", "/api/world/%s/matter" % tid, {"contact": "anna@example.org", "mail_ref": "q1@anna"})
    oid = call("POST", "/api/mandates", {"name": "Open matters", "kind": "ongoing", "goal": "What is open is followed until it is done.", "needs": ["mail"], "template": "open", "area": "default"}).get("id")
    flow = call("GET", "/api/overview")["mandates"].get(oid, {}).get("flow", {})
    check("the ready mandate reads new mail and your sent mail, for open matters", conn.get("ok") and flow.get("segments", [{}])[0].get("sent") is True and [b["type"] if b["type"] != "skill" else b["settings"].get("skill") for b in flow["segments"][0]["blocks"]] in (["matters"], ["find-open-matters"]), flow)
    plain = call("POST", "/api/mandates", {"name": "Made-up plain mail", "kind": "ongoing", "goal": "Keep my mail", "needs": []})["id"]
    call("POST", "/api/mandates/%s/flow/set" % plain, {"segments": [{"id": "mail", "input": "mail", "all_mail": True, "weekdays_only": False, "blocks": [{"id": "keep", "type": "keep", "settings": {}}]}]})
    call("POST", "/api/mandates/%s/run" % oid, {})
    call("POST", "/api/mandates/%s/run" % plain, {})
    t = {}
    for _ in range(60):
        t = next((x for x in call("GET", "/api/world")["things"] if x["id"] == tid), {})
        if t.get("state") == "fulfilled":
            break
        time.sleep(1)
    check("your reply closes the request it answers", t.get("state") == "fulfilled", (t.get("state"), [(i["data"].get("direction"), i["status"], i.get("note"), i.get("steps")) for i in call("GET", "/api/mandates/%s/items" % oid)]))
    ev = (t.get("evidence") or [{}])[-1]
    check("with your reply kept as its evidence", ev.get("kind") == "mail" and "your reply" in ev.get("what", ""), t.get("evidence"))
    closed = [n for n in call("GET", "/api/situation")["needs"] if n["kind"] == "closed"]
    check("Today says so once: closed by a mail", len(closed) == 1 and closed[0]["refs"]["thing"] == tid, closed)
    call("POST", "/api/world/%s/seen" % tid, {})
    check("'Right' puts it away", not [n for n in call("GET", "/api/situation")["needs"] if n["kind"] == "closed"])
    time.sleep(2)
    items_open = call("GET", "/api/mandates/%s/items" % oid)
    items_plain = call("GET", "/api/mandates/%s/items" % plain)
    dirs = sorted(i["data"].get("direction", "") for i in items_open if i["kind"] == "mail")
    check("the ready mandate got the sent mail, marked as sent", dirs == ["in", "sent"], dirs)
    check("a mandate that does not ask for sent mail never gets it", [i["data"].get("direction") for i in items_plain if i["kind"] == "mail"] == ["in"], [i["data"].get("subject") for i in items_plain])
    check("the sent folder was looked into, the trash not", any('EXAMINE "Sent"' in c for c in COMMANDS) and not any("Trash" in c for c in COMMANDS if c.startswith("EXAMINE")), [c for c in COMMANDS if c.startswith("EXAMINE")])
    check("only reading commands reached the account", all(c.split()[0].upper() in ("CAPABILITY", "LOGIN", "LIST", "EXAMINE", "UID", "LOGOUT") and "STORE" not in c.upper() and "PEEK" in c.upper() if c.upper().startswith("UID FETCH") else c.split()[0].upper() in ("CAPABILITY", "LOGIN", "LIST", "EXAMINE", "UID", "LOGOUT") for c in COMMANDS if c), sorted(set(c.split()[0] for c in COMMANDS if c)))
finally:
    stop_group(inst, 20)
    shutil.rmtree(here, ignore_errors=True)

print(f"{sum(checks)}/{len(checks)} passed")
sys.exit(0 if all(checks) else 1)
