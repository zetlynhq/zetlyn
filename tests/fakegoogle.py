"""A stand-in for Google's sign-in and calendar addresses, on this Mac, with made-up data only.
Zetlyn is pointed at it with ZETLYN_OAUTH_GOOGLE_BASE. It checks what Google checks (client,
return address, the PKCE proof, one use per code) and records every request, so a test can say
that Zetlyn only signed in and read. Withdrawing one token ends the account's whole access to
that app (not the other one), as at Google; `rotate` makes renewals hand out new lasting tokens, as Microsoft does.
Each token carries the scopes it was signed in with: calendars answer only a calendar token, Gmail
(`mails`: made-up messages with labels and a date) only a `gmail.readonly` one.
Only what changed, as at Google: Gmail's history (each mail gets a history position when it first
shows up; a start before `history_floor` is no longer known: 404) and calendar sync tokens (what
changed since the token's read, deleted ones as cancelled; `sync_expired`: 410; a token with a window
is refused, as Google refuses it).

    from fakegoogle import FakeGoogle
    g = FakeGoogle(7343).start()   # g.base, g.requests, g.revoked
"""
import base64, hashlib, http.server, json, secrets, threading, time, urllib.parse

CLIENT = "test-client"              # Zetlyn's app that reads
WRITE_CLIENT = "test-write-client"  # Zetlyn's app that reads and writes (an access is withdrawn per app)
ACCOUNT = "tester@example.com"
# Made-up calendars and events (step 2 reads them).
CALENDARS = [
    {"id": "tester@example.com", "summary": "Tester", "primary": True, "accessRole": "owner"},
    {"id": "family-made-up@group.calendar.google.com", "summary": "Family (made up)", "accessRole": "reader"},
]


class FakeGoogle:
    def __init__(self, port):
        self.port = port
        self.base = f"http://127.0.0.1:{port}"
        self.requests = []      # (method, path)
        self.codes = {}         # code -> (challenge, redirect_uri, used)
        self.refresh = {}       # refresh token -> revoked?
        self.access = set()
        self.revoked = []
        self.events = {}        # calendar id -> [event]
        self.gone = set()       # calendar ids that are no longer there (404)
        self.rotate = False     # a renewal hands out a new lasting token and ends the old one
        self.scopes = {}        # access or refresh token -> scopes it was signed in with
        self.client_of = {}     # code, access or refresh token -> the app it belongs to
        self.mails = []         # Gmail: {"id", "labels", "date" (unix), "raw" (bytes)}
        self.queries = []       # Gmail searches Zetlyn sent
        self.drafts = []        # Gmail drafts Zetlyn put in (the JSON it sent)
        self.sent = []          # mails Zetlyn sent after your OK (M4 4.2)
        self.untick = False     # the person unticks the writing permissions at Google (granular consent)
        self.busy = 0           # the next so many API requests are answered 429 (too many requests)
        self.delay = 0.0        # each API request is held this long, so requests at once would overlap
        self.at_once = 0        # API requests being answered now, and the most there ever were
        self.most_at_once = 0
        self.lock = threading.Lock()
        self.hist = 0           # Gmail: the mailbox's history position now
        self.history_floor = 0  # history positions before this are no longer known (404)
        self.syncs = {}         # calendar sync token -> {event id: event} as that read gave them
        self.sync_expired = False
        self.sync_reads = 0     # calendar reads that asked only what changed

    def stamp_mails(self):
        with self.lock:
            for m in self.mails:
                if "h" not in m:
                    self.hist += 1
                    m["h"] = self.hist

    def start(self):
        fake = self

        class H(http.server.BaseHTTPRequestHandler):
            def log_message(self, *a):
                pass

            def send(self, code, body=None, headers=()):
                self.send_response(code)
                for k, v in headers:
                    self.send_header(k, v)
                data = b"" if body is None else json.dumps(body).encode()
                if body is not None:
                    self.send_header("Content-Type", "application/json")
                self.send_header("Content-Length", str(len(data)))
                self.end_headers()
                self.wfile.write(data)

            def form(self):
                n = int(self.headers.get("Content-Length") or 0)
                return {k: v[0] for k, v in urllib.parse.parse_qs(self.rfile.read(n).decode()).items()}

            def bearer_ok(self, scope=None):
                t = self.headers.get("Authorization", "").removeprefix("Bearer ")
                return t in fake.access and (scope is None or any(s.endswith(scope) for s in fake.scopes.get(t, [])))

            def api(self, handle):
                # Gmail and Calendar requests: counted at once, held a moment, or refused while busy.
                api = self.path.startswith("/gmail/") or self.path.startswith("/calendar/")
                if not api:
                    return handle()
                with fake.lock:
                    fake.at_once += 1
                    fake.most_at_once = max(fake.most_at_once, fake.at_once)
                    busy = fake.busy > 0
                    if busy:
                        fake.busy -= 1
                try:
                    if fake.delay:
                        time.sleep(fake.delay)
                    if busy:
                        fake.requests.append(("429", urllib.parse.urlparse(self.path).path))
                        return self.send(429, {"error": {"code": 429, "status": "RESOURCE_EXHAUSTED", "message": "Too Many Requests"}})
                    return handle()
                finally:
                    with fake.lock:
                        fake.at_once -= 1

            def do_GET(self):
                return self.api(self.get)

            def get(self):
                u = urllib.parse.urlparse(self.path)
                q = {k: v[0] for k, v in urllib.parse.parse_qs(u.query).items()}
                fake.requests.append(("GET", u.path))
                if u.path == "/auth":
                    # The person signs in and allows it at once (or not: login_hint deny@…).
                    if q.get("client_id") not in (CLIENT, WRITE_CLIENT) or q.get("code_challenge_method") != "S256":
                        return self.send(400, {"error": "invalid_request"})
                    back = q["redirect_uri"]
                    if q.get("login_hint") == "deny@example.com":
                        to = back + "?" + urllib.parse.urlencode({"error": "access_denied", "state": q["state"]})
                    else:
                        code = secrets.token_urlsafe(12)
                        fake.codes[code] = (q["code_challenge"], back, False)
                        fake.client_of[code] = q["client_id"]
                        asked = q.get("scope", "").split()
                        # Unticked: the permissions that write are not granted, the rest is.
                        fake.scopes[code] = [x for x in asked if not (fake.untick and (x.endswith("gmail.compose") or x.endswith("calendar.events")))]
                        to = back + "?" + urllib.parse.urlencode({"code": code, "state": q["state"]})
                    return self.send(302, headers=[("Location", to)])
                if u.path == "/userinfo":
                    return self.send(200, {"email": ACCOUNT}) if self.bearer_ok() else self.send(401, {"error": "invalid_token"})
                if u.path.startswith("/calendar/") and self.bearer_ok() and not (self.bearer_ok("calendar.events.readonly") or self.bearer_ok("calendar.events")):
                    return self.send(403, {"error": {"code": 403, "errors": [{"reason": "insufficientPermissions"}]}})
                if u.path == "/calendar/v3/users/me/calendarList":
                    return self.send(200, {"items": CALENDARS}) if self.bearer_ok() else self.send(401, {"error": {"code": 401}})
                if u.path.startswith("/gmail/"):
                    if not self.bearer_ok():
                        return self.send(401, {"error": {"code": 401}})
                    if not self.bearer_ok("gmail.readonly"):
                        return self.send(403, {"error": {"code": 403, "errors": [{"reason": "insufficientPermissions"}]}})
                    if u.path == "/gmail/v1/users/me/profile":
                        fake.stamp_mails()
                        return self.send(200, {"emailAddress": ACCOUNT, "historyId": str(fake.hist)})
                    if u.path == "/gmail/v1/users/me/history":
                        fake.stamp_mails()
                        start = int(q.get("startHistoryId", "0"))
                        if start < fake.history_floor:
                            return self.send(404, {"error": {"code": 404, "message": "Requested entity was not found."}})
                        added = sorted([m for m in fake.mails if m["h"] > start], key=lambda m: m["h"])
                        return self.send(200, {"history": [{"id": str(m["h"]), "messagesAdded": [{"message": {"id": m["id"], "threadId": m["id"], "labelIds": m["labels"]}}]} for m in added],
                                               "historyId": str(fake.hist)})
                    if u.path == "/gmail/v1/users/me/messages":
                        fake.queries.append(q.get("q", ""))
                        terms = q.get("q", "").split()
                        after = next((int(t[6:]) for t in terms if t.startswith("after:")), 0)
                        def fits(m):
                            if m["date"] < after: return False
                            if "in:inbox" in terms and "INBOX" not in m["labels"]: return False
                            return not any(t.startswith("-in:") and t[4:].upper() in m["labels"] for t in terms)
                        hits = sorted([m for m in fake.mails if fits(m)], key=lambda m: -m["date"])
                        return self.send(200, {"messages": [{"id": m["id"], "threadId": m["id"]} for m in hits], "resultSizeEstimate": len(hits)})
                    if u.path.startswith("/gmail/v1/users/me/messages/"):
                        m = next((m for m in fake.mails if m["id"] == u.path.rsplit("/", 1)[1]), None)
                        if not m or q.get("format") != "raw":
                            return self.send(404, {"error": {"code": 404}})
                        return self.send(200, {"id": m["id"], "threadId": "t-" + m["id"], "labelIds": m["labels"], "raw": base64.urlsafe_b64encode(m["raw"]).decode()})
                    return self.send(404, {"error": {"code": 404}})
                if u.path.startswith("/calendar/v3/calendars/") and u.path.endswith("/events"):
                    if not self.bearer_ok():
                        return self.send(401, {"error": {"code": 401}})
                    cal = urllib.parse.unquote(u.path.split("/")[4])
                    if cal in fake.gone:
                        return self.send(404, {"error": {"code": 404, "message": "Not Found"}})
                    items = fake.events.get(cal, [])
                    if "syncToken" in q:
                        if any(k in q for k in ("timeMin", "timeMax", "orderBy", "q", "updatedMin", "iCalUID")):
                            return self.send(400, {"error": {"code": 400, "message": "a sync token takes no window"}})
                        before = fake.syncs.get(q["syncToken"])
                        if before is None or fake.sync_expired:
                            return self.send(410, {"error": {"code": 410, "errors": [{"reason": "fullSyncRequired"}]}})
                        now = {e["id"]: e for e in items}
                        fake.sync_reads += 1
                        answer = [e for i, e in now.items() if before.get(i) != e] + [{"id": i, "status": "cancelled"} for i in before if i not in now]
                    else:
                        answer = items
                    token = "sync-%d" % (len(fake.syncs) + 1)
                    fake.syncs[token] = json.loads(json.dumps({e["id"]: e for e in items}))
                    return self.send(200, {"items": answer, "nextSyncToken": token})
                self.send(404, {"error": "not_found"})

            def refuse(self):
                # Nothing Zetlyn may do: recorded, so a test sees it, and refused.
                fake.requests.append((self.command, urllib.parse.urlparse(self.path).path))
                self.send(405, {"error": "not allowed"})

            do_DELETE = do_PUT = do_PATCH = refuse

            def do_POST(self):
                return self.api(self.post)

            def post(self):
                u = urllib.parse.urlparse(self.path)
                fake.requests.append(("POST", u.path))
                # Writing (read and write connections only): a Gmail draft, a calendar event.
                if u.path == "/gmail/v1/users/me/messages/send":
                    body = json.loads(self.rfile.read(int(self.headers.get("Content-Length") or 0)) or b"{}")
                    if not self.bearer_ok("gmail.compose"):
                        return self.send(403, {"error": {"code": 403, "errors": [{"reason": "insufficientPermissions"}]}})
                    fake.sent.append(body)
                    return self.send(200, {"id": "sent-%d" % len(fake.sent), "threadId": "t-sent"})
                if u.path == "/gmail/v1/users/me/drafts" or (u.path.startswith("/calendar/v3/calendars/") and u.path.endswith("/events")):
                    body = json.loads(self.rfile.read(int(self.headers.get("Content-Length") or 0)) or b"{}")
                    if not self.bearer_ok():
                        return self.send(401, {"error": {"code": 401}})
                    if u.path.startswith("/gmail/"):
                        if not self.bearer_ok("gmail.compose"):
                            return self.send(403, {"error": {"code": 403, "errors": [{"reason": "insufficientPermissions"}]}})
                        fake.drafts.append(body)
                        return self.send(200, {"id": "draft-%d" % len(fake.drafts), "message": {"id": "m", "threadId": body.get("message", {}).get("threadId", "")}})
                    if not self.bearer_ok("calendar.events"):
                        return self.send(403, {"error": {"code": 403, "errors": [{"reason": "insufficientPermissions"}]}})
                    cal = urllib.parse.unquote(u.path.split("/")[4])
                    ev = {**body, "id": "ev-%d" % (sum(len(v) for v in fake.events.values()) + 1)}
                    fake.events.setdefault(cal, []).append(ev)
                    return self.send(200, ev)
                f = self.form()
                if u.path == "/token":
                    if f.get("client_id") not in (CLIENT, WRITE_CLIENT):
                        return self.send(401, {"error": "invalid_client"})
                    if f.get("grant_type") == "authorization_code":
                        c = fake.codes.get(f.get("code", ""))
                        proof = base64.urlsafe_b64encode(hashlib.sha256(f.get("code_verifier", "").encode()).digest()).rstrip(b"=").decode()
                        if not c or c[2] or c[0] != proof or c[1] != f.get("redirect_uri") or fake.client_of.get(f.get("code")) != f.get("client_id"):
                            return self.send(400, {"error": "invalid_grant"})
                        fake.codes[f["code"]] = (c[0], c[1], True)
                        r, a = secrets.token_urlsafe(24), secrets.token_urlsafe(16)
                        fake.refresh[r] = False
                        fake.access.add(a)
                        fake.scopes[r] = fake.scopes[a] = fake.scopes.get(f["code"], [])
                        fake.client_of[r] = fake.client_of[a] = f["client_id"]
                        return self.send(200, {"access_token": a, "expires_in": 3599, "refresh_token": r, "token_type": "Bearer", "scope": " ".join(fake.scopes[a])})
                    if f.get("grant_type") == "refresh_token":
                        r = f.get("refresh_token", "")
                        if r not in fake.refresh or fake.refresh[r] or fake.client_of.get(r) != f.get("client_id"):
                            return self.send(400, {"error": "invalid_grant"})
                        a = secrets.token_urlsafe(16)
                        fake.access.add(a)
                        fake.scopes[a] = fake.scopes.get(r, [])
                        fake.client_of[a] = fake.client_of.get(r)
                        out = {"access_token": a, "expires_in": 3599, "token_type": "Bearer"}
                        if fake.rotate:
                            fake.refresh[r] = True
                            out["refresh_token"] = secrets.token_urlsafe(24)
                            fake.refresh[out["refresh_token"]] = False
                            fake.scopes[out["refresh_token"]] = fake.scopes.get(r, [])
                            fake.client_of[out["refresh_token"]] = fake.client_of.get(r)
                        return self.send(200, out)
                    return self.send(400, {"error": "unsupported_grant_type"})
                if u.path == "/revoke":
                    t = f.get("token", "")
                    if t in fake.refresh:
                        # As Google does: the account's whole access to that app ends (one account here),
                        # the other app's stays.
                        app = fake.client_of.get(t)
                        for x in fake.refresh:
                            if fake.client_of.get(x) == app:
                                fake.refresh[x] = True
                        fake.revoked.append(t)
                        fake.access = {a for a in fake.access if fake.client_of.get(a) != app}
                        return self.send(200, {})
                    return self.send(400, {"error": "invalid_token"})
                self.send(404, {"error": "not_found"})

        http.server.ThreadingHTTPServer.allow_reuse_address = True
        self.server = http.server.ThreadingHTTPServer(("127.0.0.1", self.port), H)
        threading.Thread(target=self.server.serve_forever, daemon=True).start()
        return self

    def withdraw_all(self):
        """The person removes Zetlyn's access in their Google account."""
        for r in self.refresh:
            self.refresh[r] = True
        self.access.clear()
