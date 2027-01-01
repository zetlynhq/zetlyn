#!/usr/bin/env python3
"""Open matters from mail with the local model (MILESTONE.md M1 1.1b): made-up mails in a fake IMAP
account, read by the ready mandate "Open matters" with the built-in model (Qwen3 8B, its file linked
from Ollama's store where it has it). Not in CI (it needs the model). Builds nothing: run
`cargo build --release` and `./get-kernable.sh` first. Stops what it started, removes its folder.

    python3 tests/matters-model-e2e.py     ports 7378 (Zetlyn), 7379 (fake IMAP)

Checks: a refund confirmation from the shop closes what you wait for from it, with the mail as evidence;
a request to you becomes "Reply to …" with the sender's address and the date from the text ("bis
Freitag", counted from the mail's day, by rule); a promise in your sent mail becomes a promise to its
recipient, with its date; the names in the mail's language; your mail to one person closes nothing you
owe another."""
import json, os, shutil, socketserver, subprocess, sys, tempfile, threading, time, urllib.request

from zproc import BIN, spawn, stop as stop_group
U = "http://127.0.0.1:7378"


def mail(frm, to, subj, mid, extra=""):
    return ("From: %s\r\nTo: %s\r\nSubject: %s\r\nDate: %s\r\nMessage-ID: <%s>\r\n%sMIME-Version: 1.0\r\nContent-Type: text/plain\r\n\r\nMade up.\r\n" % (
        frm, to, subj, time.strftime("%a, %d %b %Y %H:%M:%S +0000", time.gmtime()), mid, extra)).encode()


BOXES = {
    "INBOX": {
        1: mail("Schuhladen Service <service@schuhladen.example>", "tester@example.com", "Ihre Rückerstattung", "s1@shop", "") .replace(b"Made up.", "Guten Tag, wir haben die Rückerstattung über 49,90 EUR für Ihre zurückgeschickten Schuhe heute veranlasst. Der Betrag ist in 2-3 Tagen auf Ihrem Konto.".encode()),
        2: mail("Anna <anna@example.org>", "tester@example.com", "Unterlagen für die Steuer", "q2@anna", "").replace(b"Made up.", "Hallo, kannst du mir bitte bis Freitag die Unterlagen für die Steuererklärung schicken? Danke, Anna".encode()),
        5: mail("Clara <clara@example.com>", "tester@example.com", "Samstag", "q5@clara", "").replace(b"Made up.", "Hi, kommst du am Samstag zum Grillen? Sag mir bitte kurz Bescheid. Clara".encode()),
    },
    "Sent": {
        3: mail("Tester <tester@example.com>", "bernd@example.net", "Fotos", "r3@tester", "").replace(b"Made up.", "Hallo Bernd, ich schicke dir die Fotos vom Ausflug bis Sonntag. Viele Grüße".encode()),
        # Your reply to Clara (M2 2.2): compared with Zetlyn's draft for her mail.
        6: mail("Tester <tester@example.com>", "clara@example.com", "Re: Samstag", "r6@tester", "In-Reply-To: <q5@clara>\r\nReferences: <q5@clara>\r\n").replace(b"Made up.", "Hallo Clara, ja, ich komme gern am Samstag. Bis dann!".encode()),
    },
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
    call("POST", "/api/model/pull", {"model": "builtin/qwen3-8b"})
    for _ in range(60):
        if call("GET", "/api/model").get("pull", {}).get("done"): break
        time.sleep(2)
    print("model", call("POST", "/api/model/use", {"model": "builtin/qwen3-8b"}).get("ok"))
    wid = call("POST", "/api/world/add", {"kind": "waiting", "name": "Rückerstattung vom Schuhladen für die zurückgeschickten Schuhe", "area": "default"})["id"]
    call("POST", "/api/world/%s/matter" % wid, {"contact": "service@schuhladen.example"})
    # A mandate that drafts replies, first: its drafts are compared with your sent replies (M2 2.2).
    rid = call("POST", "/api/mandates", {"name": "Made-up replies", "kind": "ongoing", "goal": "Draft replies to my mail", "needs": [], "area": "default"})["id"]
    call("POST", "/api/mandates/%s/flow/set" % rid, {"segments": [{"id": "mail", "input": "mail", "all_mail": True, "inbox_only": True, "weekdays_only": False, "blocks": [{"id": "w", "type": "model_write", "settings": {"write": "reply"}}]}]})
    call("POST", "/api/mandates/%s/run" % rid, {})
    for _ in range(120):
        its = call("GET", "/api/mandates/%s/items" % rid)
        if isinstance(its, list) and len(its) >= 3 and all(i["status"] not in ("running", "waiting", "new") for i in its): break
        time.sleep(3)
    oid = call("POST", "/api/mandates", {"name": "Open matters", "kind": "ongoing", "goal": "x", "needs": ["mail"], "template": "open", "area": "default"}).get("id")
    call("POST", "/api/mandates/%s/run" % oid, {})
    for _ in range(120):
        its = call("GET", "/api/mandates/%s/items" % oid)
        if its and all(i["status"] not in ("running", "waiting", "new") for i in its) and len(its) >= 5: break
        time.sleep(3)
    things = call("GET", "/api/world")["things"]
    by = lambda f: next((t for t in things if f(t)), {})
    refund = by(lambda t: t["id"] == wid)
    anna = by(lambda t: t["kind"] == "commitment" and t.get("contact") == "anna@example.org")
    bernd = by(lambda t: t["kind"] == "commitment" and t.get("contact") == "bernd@example.net")
    # "bis Freitag" is the next Friday, a week on when the mail is from a Friday (as the rule says;
    # found on Friday 2027-01-01).
    friday = time.strftime("%Y-%m-%d", time.localtime(time.time() + ((4 - time.localtime().tm_wday) % 7 or 7) * 86400))
    check("a refund confirmation from the shop closes what you wait for, with the mail as evidence", refund.get("state") == "arrived" and "Ihre Rückerstattung" in json.dumps(refund.get("evidence"), ensure_ascii=False), refund)
    check("a request to you becomes 'Reply to …' with the sender's address", anna.get("name", "").startswith("Reply to Anna") and anna.get("state") == "open", anna)
    check("its date from the text, by rule: 'bis Freitag' from the mail's day", anna.get("due") == friday, (anna.get("due"), friday))
    check("a promise in your sent mail becomes a promise to its recipient, with its date", bernd.get("state") == "open" and bernd.get("due"), bernd)
    check("the names in the mail's language", "Unterlagen" in anna.get("name", "") and "Fotos" in bernd.get("name", ""), (anna.get("name"), bernd.get("name")))
    check("your mail to one person closes nothing you owe another", not anna.get("evidence"), anna.get("evidence"))
    drafted = call("GET", "/api/outcomes?mandate=" + rid).get(rid, {}).get("drafts", {})
    check("your sent reply to Clara is compared with the draft for her mail (only the score kept)", drafted.get("made", 0) >= 1 and drafted.get("sent_as_drafted", 0) + drafted.get("edited", 0) + drafted.get("rewritten", 0) == 1, drafted)
    check("nothing twice: no new matter repeating the refund", len([t for t in things if "Rückerstattung" in t["name"]]) == 1, [t["name"] for t in things])
finally:
    stop_group(inst, 20)
    shutil.rmtree(here, ignore_errors=True)

print(f"{sum(checks)}/{len(checks)} passed")
sys.exit(0 if all(checks) else 1)
