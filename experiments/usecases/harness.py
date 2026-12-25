"""The use cases, played through the way a person uses Zetlyn: say in words what you hand over,
check the draft, hand it over, let Zetlyn propose its flow in the conversation and apply it, then
feed it made-up mail, appointments and feeds and look at what it did. Made-up data only.

A fresh Zetlyn on 7400 (its kernel 7401) in ./run/z, the built-in model (Qwen3 8B, its file linked
from Ollama's store where it has it, read only), a fake Google on 7443 (calendar and Gmail, read
only, records every request), a feed server on 7444. Everything is stopped at the end.
"""
import base64, http.server, json, os, shutil, subprocess, sys, threading, time, urllib.error, urllib.parse, urllib.request

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.normpath(os.path.join(HERE, "..", ".."))
sys.path.insert(0, os.path.join(ROOT, "tests"))
from fakegoogle import FakeGoogle, ACCOUNT, CLIENT, WRITE_CLIENT  # noqa: E402

BIN = os.path.join(ROOT, "target", "release", "zetlyn")
PORT = 7400
U = f"http://127.0.0.1:{PORT}"
MODEL = os.environ.get("ZETLYN_EVAL_MODEL", "builtin/qwen3-8b")


def call(m, p, b=None, t=600):
    if b is None and m == "POST":
        b = {}
    # Mandate ids carry the name's letters (ü, ß): encoded as the app does.
    p = urllib.parse.quote(p, safe="/?=&:%+,")
    r = urllib.request.Request(U + p, data=None if b is None else json.dumps(b).encode(), method=m, headers={"X-Zetlyn": "1", "Content-Type": "application/json"})
    try:
        return json.loads(urllib.request.urlopen(r, timeout=t).read() or b"null")
    except urllib.error.HTTPError as e:
        return {"error": e.code, "text": e.read().decode()[:500]}
    except Exception as e:  # noqa: BLE001
        return {"error": "unreachable", "text": str(e)[:300]}


def mail(n, frm, subject, body, when, name="Sender", pdf=None, headers=""):
    """A made-up message as Gmail's raw gives it; `pdf`: (filename, bytes)."""
    date = time.strftime("%a, %d %b %Y %H:%M:%S +0000", time.gmtime(when))
    head = f"From: {name} <{frm}>\r\nTo: {ACCOUNT}\r\nSubject: {subject}\r\nDate: {date}\r\nMessage-ID: <uc{n}@fake>\r\nMIME-Version: 1.0\r\n{headers}"
    if pdf:
        fn, data = pdf
        return (head + 'Content-Type: multipart/mixed; boundary="b"\r\n\r\n--b\r\nContent-Type: text/plain; charset=utf-8\r\n\r\n' + body +
                f'\r\n--b\r\nContent-Type: application/pdf; name="{fn}"\r\nContent-Disposition: attachment; filename="{fn}"\r\nContent-Transfer-Encoding: base64\r\n\r\n' +
                base64.b64encode(data).decode() + "\r\n--b--\r\n").encode()
    return (head + "Content-Type: text/plain; charset=utf-8\r\n\r\n" + body + "\r\n").encode()


def pdf(lines):
    """A one-page PDF with these lines of text (Helvetica; ASCII and Latin-1)."""
    esc = lambda s: s.replace("\\", "\\\\").replace("(", "\\(").replace(")", "\\)")
    text = "BT /F1 11 Tf 50 780 Td 14 TL " + " ".join(f"({esc(l)}) '" for l in lines) + " ET"
    objs = ["<< /Type /Catalog /Pages 2 0 R >>", "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>",
            "<< /Length %d >>\nstream\n%s\nendstream" % (len(text.encode("latin-1")), text), "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>"]
    out, offs = b"%PDF-1.4\n", []
    for i, o in enumerate(objs, 1):
        offs.append(len(out))
        out += ("%d 0 obj\n%s\nendobj\n" % (i, o)).encode("latin-1")
    x = len(out)
    out += ("xref\n0 %d\n0000000000 65535 f \n" % (len(objs) + 1)).encode() + b"".join(("%010d 00000 n \n" % o).encode() for o in offs)
    return out + ("trailer\n<< /Size %d /Root 1 0 R >>\nstartxref\n%d\n%%%%EOF\n" % (len(objs) + 1, x)).encode()


class Feed:
    """Serves made-up RSS feeds at /<name>.xml."""
    def __init__(self, port=7444):
        self.port, self.feeds, self.requests = port, {}, []
        feed = self

        class H(http.server.BaseHTTPRequestHandler):
            def log_message(self, *a):
                pass

            def do_GET(self):
                feed.requests.append(self.path)
                body = feed.feeds.get(self.path.lstrip("/").removesuffix(".xml"))
                if body is None:
                    self.send_response(404); self.end_headers(); return
                data = body.encode()
                self.send_response(200); self.send_header("Content-Type", "application/rss+xml"); self.send_header("Content-Length", str(len(data))); self.end_headers(); self.wfile.write(data)

        http.server.ThreadingHTTPServer.allow_reuse_address = True
        self.server = http.server.ThreadingHTTPServer(("127.0.0.1", port), H)
        threading.Thread(target=self.server.serve_forever, daemon=True).start()

    def rss(self, name, title, items):
        """items: (title, link, description, pubDate unix)."""
        x = "".join(f"<item><title>{t}</title><link>{l}</link><description>{d}</description><pubDate>{time.strftime('%a, %d %b %Y %H:%M:%S +0000', time.gmtime(p))}</pubDate><guid>{l}</guid></item>" for t, l, d, p in items)
        self.feeds[name] = f'<?xml version="1.0" encoding="UTF-8"?><rss version="2.0"><channel><title>{title}</title><link>http://127.0.0.1:{self.port}/</link><description>{title}</description>{x}</channel></rss>'
        return f"http://127.0.0.1:{self.port}/{name}.xml"


class Zetlyn:
    """A fresh Zetlyn with a fake Google and a feed server."""
    def __init__(self, folder):
        self.folder = folder
        shutil.rmtree(folder, ignore_errors=True)
        os.makedirs(os.path.join(folder, "z"))
        self.g = FakeGoogle(7443).start()
        self.feed = Feed(7444)
        self.start()

    def start(self):
        folder = self.folder
        env = {**os.environ, "ZETLYN_NO_NOTIFY": "1", "ZETLYN_PORT": str(PORT), "ZETLYN_KERNEL_UI": str(PORT + 1), "ZETLYN_GOOGLE_READONLY_CLIENT_ID": CLIENT, "ZETLYN_GOOGLE_READONLY_CLIENT_SECRET": "made-up",
               "ZETLYN_GOOGLE_READWRITE_CLIENT_ID": WRITE_CLIENT, "ZETLYN_GOOGLE_READWRITE_CLIENT_SECRET": "made-up", "ZETLYN_OAUTH_GOOGLE_BASE": self.g.base}
        env.update(getattr(self, "extra_env", {}))
        self.log = open(os.path.join(folder, "zetlyn.log"), "a")
        self.p = subprocess.Popen([BIN], cwd=os.path.join(folder, "z"), env=env, stdout=self.log, stderr=subprocess.STDOUT, start_new_session=True)
        for _ in range(120):
            time.sleep(0.5)
            o = call("GET", "/api/overview")
            if isinstance(o, dict) and not o.get("error"):
                break
        call("POST", "/api/model/pull", {"model": MODEL})
        for _ in range(60):
            if call("GET", "/api/model").get("pull", {}).get("done"):
                break
            time.sleep(2)
        r = call("POST", "/api/model/use", {"model": MODEL})
        if not r.get("ok"):
            raise RuntimeError(f"model {MODEL}: {r}")

    def halt(self):
        """Stops Zetlyn (the fakes keep running)."""
        try:
            call("POST", "/api/stop")
            self.p.wait(timeout=60)
        except Exception:  # noqa: BLE001
            try:
                os.killpg(self.p.pid, 15)
                self.p.wait(timeout=30)
            except Exception:  # noqa: BLE001
                pass

    def restart(self, **env):
        """Stops Zetlyn and starts it again on the same folder: what it knew must still be there.
        `env`: settings for the new start (e.g. ZETLYN_TEST_CLOCK_DAYS="120")."""
        self.extra_env = env
        self.halt()
        time.sleep(2)
        self.start()

    def stop(self):
        self.halt()
        self.g.server.shutdown()
        self.g.server.server_close()
        self.feed.server.shutdown()
        self.feed.server.server_close()

    def sign_in(self, purpose, level="read"):
        r = call("POST", "/api/oauth/start", {"provider": "google", "purpose": purpose, "level": level})
        urllib.request.urlopen(r["url"], timeout=60).read()
        return r["id"]

    def connect_gmail(self, name="Gmail", area="default", look_back_months=3):
        return call("POST", "/api/connections/new", {"kind": "mail", "type": "gmail", "name": name, "area": area, "on": True, "every_minutes": 1, "look_back_months": look_back_months,
                                                       "mailboxes": "all", "accounts": [], "calendars": [], "sign_in": self.sign_in("mail")})

    def connect_calendar(self, calendars, name="Calendar", area="default"):
        return call("POST", "/api/connections/new", {"kind": "calendar", "type": "google-calendar", "name": name, "area": area, "on": True, "every_minutes": 0, "look_back_months": 0,
                                                       "mailboxes": "", "accounts": [], "calendars": calendars, "sign_in": self.sign_in("calendar")})


def hand_over(words, area="default"):
    """What a person does on Mandates: say it, take the draft as it is, hand it over; then, as the UI
    does, ask the new mandate to set up its flow and apply what it proposes. Returns a record."""
    rec = {"words": words}
    t0 = time.time()
    d = call("POST", "/api/mandates/draft", {"text": words})
    rec["draft_seconds"] = round(time.time() - t0, 1)
    rec["draft"] = d
    if d.get("error"):
        return rec
    m = call("POST", "/api/mandates", {"name": d.get("name", ""), "goal": d.get("goal", ""), "kind": d.get("kind", "ongoing"), "area": area, "needs": d.get("needs", []), "template": d.get("template"), "feed": d.get("feed")})
    rec["id"] = m.get("id")
    if not rec["id"]:
        rec["error"] = m
        return rec
    rec["flow_before"] = call("GET", f"/api/mandates/{rec['id']}/flow")
    if not d.get("template"):
        rec.update(set_up_flow(rec["id"], "Set up the flow for this mandate."))
    rec["flow"] = call("GET", f"/api/mandates/{rec['id']}/flow")
    return rec


def set_up_flow(mandate, text):
    """Asks the mandate in its conversation and applies the flow it proposes (the first one)."""
    out = {}
    t0 = time.time()
    a = call("POST", f"/api/mandates/{mandate}/ask", {"text": text}, t=900)
    out["ask_seconds"] = round(time.time() - t0, 1)
    out["answer"] = a.get("answer") if isinstance(a, dict) else a
    cid = a.get("conversation") if isinstance(a, dict) else None
    out["proposals"] = []
    if cid:
        c = call("GET", f"/api/conversations/{cid}")
        for i, msg in enumerate(c.get("messages", [])):
            p = msg.get("proposal")
            if p:
                out["proposals"].append({"message": i, "kind": p.get("kind"), "summary": p.get("summary"), "flow": p.get("flow")})
        flow = next((p for p in out["proposals"] if p["kind"] == "flow"), None)
        if flow:
            out["applied"] = call("POST", f"/api/conversations/{cid}/proposals/{flow['message']}/apply")
        out["conversation"] = cid
    return out


def run_and_wait(mandate, kind=None, n=1, timeout=900):
    """Starts a run now and waits until `n` items (of `kind`) are no longer running or waiting."""
    call("POST", f"/api/mandates/{mandate}/run")
    t0, items = time.time(), []
    while time.time() - t0 < timeout:
        items = [i for i in call("GET", f"/api/mandates/{mandate}/items") or [] if isinstance(i, dict) and (kind is None or i.get("kind") == kind)]
        if len(items) >= n and all(i["status"] not in ("running", "waiting") for i in items):
            break
        time.sleep(5)
    return items


def outward(g, feed=None):
    """Everything that left for Google that is not reading: must stay empty for read-only connections."""
    return [r for r in g.requests if r[0] != "GET" and r[1] not in ("/token", "/revoke")]


class Peer:
    """Another person's Zetlyn, for the agent-to-agent cases: a fresh one on 7410 (kernel 7411),
    without a model (it only asks and answers by hand). Stopped by `stop()`."""

    def __init__(self, folder, port=7410):
        self.base = f"http://127.0.0.1:{port}"
        shutil.rmtree(folder, ignore_errors=True)
        os.makedirs(os.path.join(folder, "z"))
        self.log = open(os.path.join(folder, "peer.log"), "w")
        env = {**os.environ, "ZETLYN_NO_NOTIFY": "1", "ZETLYN_PORT": str(port), "ZETLYN_KERNEL_UI": str(port + 1)}
        self.p = subprocess.Popen([BIN], cwd=os.path.join(folder, "z"), env=env, stdout=self.log, stderr=subprocess.STDOUT, start_new_session=True)
        for _ in range(120):
            time.sleep(0.5)
            o = self.call("GET", "/api/overview")
            if isinstance(o, dict) and not o.get("error"):
                break

    def call(self, m, p, b=None, t=120):
        if b is None and m == "POST":
            b = {}
        r = urllib.request.Request(self.base + urllib.parse.quote(p, safe="/?=&:%+,"), data=None if b is None else json.dumps(b).encode(), method=m,
                                   headers={"X-Zetlyn": "1", "Content-Type": "application/json"})
        try:
            return json.loads(urllib.request.urlopen(r, timeout=t).read() or b"null")
        except urllib.error.HTTPError as e:
            return {"error": e.code, "text": e.read().decode()[:500]}
        except Exception as e:  # noqa: BLE001
            return {"error": "unreachable", "text": str(e)[:300]}

    def stop(self):
        try:
            self.call("POST", "/api/stop")
            self.p.wait(timeout=60)
        except Exception:  # noqa: BLE001
            try:
                os.killpg(self.p.pid, 15)
            except Exception:  # noqa: BLE001
                pass


def befriend(peer, mine="Anna (made-up)", theirs="Ben (made-up)"):
    """Both agents named and connected as friends; returns (peer's id on my side, my id on theirs)."""
    call("POST", "/api/agents/name", {"name": mine})
    peer.call("POST", "/api/agents/name", {"name": theirs})
    pid = call("POST", "/api/agents/connect", {"url": peer.base, "relationship": "friend"}).get("id")
    mid = peer.call("POST", "/api/agents/connect", {"url": U, "relationship": "friend"}).get("id")
    return pid, mid


def exchanges(get=call, purpose=None, direction=None):
    a = get("GET", "/api/agents")
    xs = a.get("exchanges", []) if isinstance(a, dict) else []
    return [x for x in xs if (purpose is None or x.get("purpose") == purpose) and (direction is None or x.get("direction") == direction)]
