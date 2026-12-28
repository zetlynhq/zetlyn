#!/usr/bin/env python3
"""End-to-end check of backups and restoring (MILESTONE.md M0 0.1), with made-up data only. Builds
nothing: run `cargo build --release` and `./get-kernable.sh` first. Stops what it started, removes
its folders.

    python3 tests/backup-e2e.py     ports 7358 (Zetlyn), 7359 (its kernel's page), 7360 (a calendar link)

Checks: backups need a folder that exists; setting up shows a recovery key once, and Zetlyn keeps
only its public half; "Back up now" writes one encrypted file (no made-up name readable in it); a
restore refuses a folder with files, a wrong key and a changed file; with the key, an empty folder on
"another computer" gets everything back: what you told Zetlyn about your world, a mandate, a document
(the kernel's data store and Zetlyn's own files), and a calendar link whose sealed secret still opens
and reads; the restored Zetlyn starts, runs as before and backs up to the same recovery key. Backup
and export are one thing: every backup holds a readable copy (contracts and mandates in Markdown, all
of it as JSON, documents as their original files, no secret), opened with the key in the app and by
`zetlyn open` with no Zetlyn running; a backup once into another folder; restoring in the app into a
new Zetlyn as it starts again (one that holds things refuses), what it held kept aside."""
import http.server, json, os, shutil, subprocess, sys, tempfile, threading, time, urllib.request

from zproc import BIN, spawn, stop as stop_group
U = "http://127.0.0.1:7358"
ICS = "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nBEGIN:VEVENT\r\nUID:bk1\r\nDTSTART:%s\r\nDTEND:%s\r\nSUMMARY:Made-up backup dinner\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n" % (
    time.strftime("%Y%m%dT190000Z", time.gmtime(time.time() + 86400)), time.strftime("%Y%m%dT210000Z", time.gmtime(time.time() + 86400)))
HITS = [0]


class Link(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        if self.path != "/made-up-secret.ics":
            self.send_response(404); self.end_headers(); return
        HITS[0] += 1
        self.send_response(200); self.send_header("Content-Type", "text/calendar"); self.end_headers(); self.wfile.write(ICS.encode())

    def log_message(self, *a):
        pass


def call(m, p, b=None, raw=None, headers=None):
    h = {"X-Zetlyn": "1", "Content-Type": "application/json", **(headers or {})}
    r = urllib.request.Request(U + p, data=raw if raw is not None else (None if b is None else json.dumps(b).encode()), method=m, headers=h)
    try:
        return json.loads(urllib.request.urlopen(r, timeout=120).read() or b"null")
    except urllib.error.HTTPError as e:
        return {"error": e.code, "text": e.read().decode()[:300]}


def make_pdf():
    text = "BT /F1 12 Tf 50 750 Td (Made-up policy 4711) Tj ET"
    objs = ["<< /Type /Catalog /Pages 2 0 R >>", "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>",
            "<< /Length %d >>\nstream\n%s\nendstream" % (len(text), text), "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>"]
    out, offs = b"%PDF-1.4\n", []
    for i, o in enumerate(objs, 1):
        offs.append(len(out)); out += ("%d 0 obj\n%s\nendobj\n" % (i, o)).encode()
    x = len(out)
    out += ("xref\n0 %d\n0000000000 65535 f \n" % (len(objs) + 1)).encode() + b"".join(("%010d 00000 n \n" % o).encode() for o in offs)
    return out + ("trailer\n<< /Size %d /Root 1 0 R >>\nstartxref\n%d\n%%%%EOF\n" % (len(objs) + 1, x)).encode()


checks = []


def check(name, ok, detail=""):
    checks.append(bool(ok))
    print(("ok   " if ok else "FAIL ") + name + ("" if ok else " " + json.dumps(detail, default=str)[:600]), flush=True)


def start(folder):
    p = spawn([BIN], cwd=folder, env={**os.environ, "ZETLYN_NO_NOTIFY": "1", "ZETLYN_PORT": "7358", "ZETLYN_KERNEL_UI": "7359"}, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    for _ in range(120):
        time.sleep(0.5)
        try:
            urllib.request.urlopen(U + "/api/overview", timeout=2); return p
        except Exception:
            pass
    return p


def wrong_key(key):
    k = list(key.replace("-", ""))
    k[5] = "A" if k[5] != "A" else "B"
    return "".join(k)


def restore(folder, backup, key):
    return subprocess.run([BIN, "restore", backup], cwd=folder, env={**os.environ, "ZETLYN_RECOVERY_KEY": key}, capture_output=True, text=True, timeout=300)


if not os.path.isfile(BIN):
    sys.exit("build first: cargo build --release")
http.server.ThreadingHTTPServer.allow_reuse_address = True
threading.Thread(target=http.server.ThreadingHTTPServer(("127.0.0.1", 7360), Link).serve_forever, daemon=True).start()
base = tempfile.mkdtemp(prefix="zetlyn-backup-e2e-")
here, dest, other = (os.path.join(base, x) for x in ("here", "backups", "other"))
for d in (here, dest, other):
    os.makedirs(d)
inst = start(here)
try:
    # Made-up life to back up.
    day = time.strftime("%Y-%m-%d", time.localtime(time.time() + 20 * 86400))
    tid = call("POST", "/api/world/add", {"kind": "agreement", "name": "Made-up gym Brightline", "due": day, "notice": "1 month", "area": "default"})["id"]
    mid = call("POST", "/api/mandates", {"name": "Made-up invoices", "kind": "ongoing", "goal": "Keep my invoices", "needs": []})["id"]
    doc = call("POST", "/api/archive/documents", raw=make_pdf(), headers={"X-Name": "made-up-policy.pdf", "Content-Type": "application/octet-stream"})
    link = call("POST", "/api/connections/new", {"kind": "calendar", "type": "ics", "name": "Made-up family link", "area": "default", "on": True, "every_minutes": 0, "accounts": [], "calendars": [], "secret": "http://127.0.0.1:7360/made-up-secret.ics"})
    check("made-up data in place", tid and mid and doc.get("new") and link.get("ok"), (doc, link))
    docs_before = call("GET", "/api/archive").get("documents")

    check("not set up: no backup", call("POST", "/api/backup/run").get("error") == 400 and call("GET", "/api/backup").get("set_up") is False)
    check("a folder that is not there is refused", call("POST", "/api/backup/setup", {"folder": os.path.join(base, "nope")}).get("error") == 400)
    check("a folder without its whole path is refused", "whole path" in call("POST", "/api/backup/setup", {"folder": "backups"}).get("text", ""))
    made = call("POST", "/api/backup/setup", {"folder": dest})
    key = made.get("recovery_key", "")
    check("setting up shows a recovery key once (55 characters in groups)", made.get("ok") and len(key.replace("-", "")) == 55 and made.get("fingerprint"), made)
    kept = open(os.path.join(here, "data", "backup.json")).read()
    check("Zetlyn keeps only the key's public half", key.replace("-", "") not in kept.replace("-", "") and "recipient" in kept and "recovery_key" not in kept, kept[:200])
    check("the answer never shows the key again", "recovery_key" not in json.dumps(call("GET", "/api/backup")))

    call("POST", "/api/backup/run")
    st = {}
    for _ in range(120):
        st = call("GET", "/api/backup")
        if not st.get("running") and st.get("last"):
            break
        time.sleep(0.5)
    files = sorted(f for f in os.listdir(dest) if f.endswith(".zbk"))
    check("Back up now writes one backup into the folder", st.get("last", {}).get("ok") is True and len(files) == 1 and len(st.get("backups", [])) == 1, (st, os.listdir(dest)))
    backup = os.path.join(dest, files[0]) if files else ""
    body = open(backup, "rb").read() if backup else b""
    check("it is encrypted: nothing of it can be read", body[:4] == b"ZBK1" and not any(w in body for w in (b"Brightline", b"made-up-secret", b"Made-up invoices", b"Made-up policy", b"%PDF")), len(body))
    check("no work files are left behind", not os.path.exists(os.path.join(here, ".backup-tmp")) and not any(f.endswith(".part") for f in os.listdir(dest)))
    # Once into another folder (a USB stick): the same complete backup.
    usb = os.path.join(base, "usb")
    os.makedirs(usb)
    once = call("POST", "/api/backup/run", {"folder": usb})
    check("Back up now into another folder: the same backup there, the daily folder unchanged", once.get("ok") and os.listdir(usb) == [once.get("file")] and len([f for f in os.listdir(dest) if f.endswith(".zbk")]) == 1, (once, os.listdir(usb)))
    check("an instance that holds things refuses a restore in the app", "holds things of yours" in call("POST", "/api/backup/restore", {"file": backup, "key": key}).get("text", ""))

    # The readable copy inside the backup: opened with the key, in the app and without Zetlyn.
    via_app = os.path.join(base, "opened-in-app")
    op = call("POST", "/api/backup/open", {"file": backup, "key": key, "folder": via_app})
    check("Open a backup in the app: its readable copy into a new folder", op.get("ok") and os.path.isfile(os.path.join(via_app, "README.md")), op)
    check("opening with another key is refused", call("POST", "/api/backup/open", {"file": backup, "key": wrong_key(key), "folder": os.path.join(base, "x")}).get("error") == 400)
    check("opening into a folder with files is refused", "empty folder" in call("POST", "/api/backup/open", {"file": backup, "key": key, "folder": via_app}).get("text", ""))
    stop_group(inst, 30)

    # The readable copy without any Zetlyn running: zetlyn open.
    root = os.path.join(base, "opened")
    r = subprocess.run([BIN, "open", backup, root], env={**os.environ, "ZETLYN_RECOVERY_KEY": key}, capture_output=True, text=True, timeout=300)
    read = lambda *p: open(os.path.join(root, *p), encoding="utf-8").read() if os.path.isfile(os.path.join(root, *p)) else ""
    check("zetlyn open, with no Zetlyn running, unpacks the readable copy", r.returncode == 0 and "readable copy from a Zetlyn backup" in read("README.md"), (r.stdout, r.stderr))
    check("your contracts in Markdown, with their dates", "## Made-up gym Brightline" in read("world", "contracts.md") and "Notice: 1 month" in read("world", "contracts.md"), read("world", "contracts.md")[:300])
    check("mandates in Markdown", "## Made-up invoices" in read("mandates.md"))
    j = json.loads(read("zetlyn.json") or "{}")
    check("all of it as JSON", any(t.get("name") == "Made-up gym Brightline" for t in j.get("world", [])) and "Made-up invoices" in json.dumps(j.get("mandates")), list(j))
    pdf = os.path.join(root, "documents", "Added by you", "made-up-policy.pdf")
    check("your documents as their original files", os.path.isfile(pdf) and open(pdf, "rb").read() == make_pdf(), os.listdir(root))
    check("the readable copy holds no secret, and no other part of the backup", "made-up-secret" not in json.dumps(j) and not os.path.exists(os.path.join(root, "kernel.export")) and not os.path.exists(os.path.join(root, ".keys")) and not any("made-up-secret" in open(os.path.join(dp, f), errors="ignore").read() for dp, _, fs in os.walk(root) for f in fs if f.endswith((".md", ".json"))))

    # Restoring, on "another computer": an empty folder.
    open(os.path.join(other, "stray.txt"), "w").write("x")
    r = restore(other, backup, key)
    check("a folder with files in it is refused", r.returncode != 0 and "empty folder" in r.stderr, r.stderr)
    os.remove(os.path.join(other, "stray.txt"))
    r = restore(other, backup, wrong_key(key))
    check("a recovery key with a typo is refused", r.returncode != 0 and "typo" in r.stderr, r.stderr)
    changed = os.path.join(base, "changed.zbk")
    b2 = bytearray(body); b2[len(b2) // 2] ^= 1
    open(changed, "wb").write(bytes(b2))
    r = restore(other, changed, key)
    check("a changed backup is refused, and nothing half restored stays", r.returncode != 0 and os.listdir(other) == [], (r.stderr, os.listdir(other)))
    r = restore(other, backup, key)
    check("with its key it restores into the empty folder", r.returncode == 0 and os.path.isfile(os.path.join(other, ".keys", "instance.key")), (r.stdout, r.stderr))
    inst = start(other)
    things = {t["id"]: t for t in call("GET", "/api/world").get("things", [])}
    check("what you told Zetlyn about your world is back", things.get(tid, {}).get("name") == "Made-up gym Brightline" and things[tid].get("notice") == "1 month", list(things.values())[:3])
    ms = call("GET", "/api/overview").get("mandates", {})
    check("the mandate is back", ms.get(mid, {}).get("name") == "Made-up invoices", list(ms)[:5])
    check("the document is back (the data store and Zetlyn's own files)", call("GET", "/api/archive").get("documents") == docs_before and docs_before, (docs_before, call("GET", "/api/archive")))
    n = HITS[0]
    conns = call("GET", "/api/connections").get("connections", [])
    cid = next((c["id"] for c in conns if c.get("name") == "Made-up family link"), "")
    chk = call("POST", "/api/connections/%s/check" % cid) if cid else {}
    check("the calendar link is back, its sealed secret opens and it reads", cid and HITS[0] > n, (cid, chk, HITS[0], n))
    bs = call("GET", "/api/backup")
    check("the restored Zetlyn backs up to the same recovery key", bs.get("set_up") is True and bs.get("fingerprint") == made.get("fingerprint"), bs)
    stop_group(inst, 30)

    # Restoring in the app: a new Zetlyn takes the backup as it starts again.
    fresh = os.path.join(base, "fresh")
    os.makedirs(fresh)
    inst = start(fresh)
    check("a restore with a typo in the key is refused in the app", "typo" in call("POST", "/api/backup/restore", {"file": backup, "key": wrong_key(key)}).get("text", ""))
    rs = call("POST", "/api/backup/restore", {"file": backup, "key": key})
    check("a new Zetlyn checks the backup and stops to take it (not installed: you start it again)", rs.get("ok") and rs.get("restarts") is False, rs)
    inst.wait(30)
    inst = start(fresh)
    things = {t["id"]: t for t in call("GET", "/api/world").get("things", [])}
    ms = call("GET", "/api/overview").get("mandates", {})
    check("started again, it holds everything from the backup", things.get(tid, {}).get("name") == "Made-up gym Brightline" and ms.get(mid, {}).get("name") == "Made-up invoices", (list(things)[:3], list(ms)[:3]))
    aside = [d for d in os.listdir(fresh) if d.startswith(".before-restore-")]
    check("what the new Zetlyn held is kept aside, not deleted", len(aside) == 1 and os.path.isfile(os.path.join(fresh, aside[0], ".keys", "instance.key")) and not os.path.exists(os.path.join(fresh, ".restore-pending")), os.listdir(fresh))
finally:
    stop_group(inst, 30)
    shutil.rmtree(base, ignore_errors=True)

print(f"{sum(checks)}/{len(checks)} passed")
sys.exit(0 if all(checks) else 1)
