"""A stand-in for Microsoft's sign-in and Microsoft Graph's mail, on this computer, with made-up data
only (MILESTONE.md M2 2.5). Zetlyn is pointed at it with ZETLYN_OAUTH_MICROSOFT_BASE. It checks what
Microsoft checks for a public desktop app (client, return address, the PKCE proof, one use per code,
and no client secret at all) and records every request, so a test can say that Zetlyn only signed in
and read. Renewals hand out a new lasting token, as Microsoft does. Mail lies in folders (inbox,
sentitems, drafts, junkemail, deleteditems, archive); `$value` gives a message's MIME.

    from fakemicrosoft import FakeMicrosoft
    m = FakeMicrosoft(7387).start()   # m.base, m.requests, m.mails
"""
import base64, hashlib, http.server, json, secrets, threading, urllib.parse

CLIENT = "test-ms-client"
ACCOUNT = "tester@outlook.example"
FOLDERS = {"inbox": "F-INBOX", "sentitems": "F-SENT", "drafts": "F-DRAFTS", "junkemail": "F-JUNK", "deleteditems": "F-DELETED", "archive": "F-ARCHIVE"}


class FakeMicrosoft:
    def __init__(self, port):
        self.port = port
        self.base = f"http://127.0.0.1:{port}"
        self.requests = []      # (method, path)
        self.codes = {}         # code -> (challenge, redirect_uri, scopes, used)
        self.refresh = {}       # refresh token -> valid?
        self.access = {}        # access token -> scopes
        self.mails = []         # {"id", "folder" (well-known name), "date" (unix), "raw" (bytes)}
        self.calendars = [{"id": "CAL-MAIN", "name": "Calendar", "owner": {"address": ACCOUNT}}, {"id": "CAL-FAMILY", "name": "Family (made up)", "owner": {"address": "family@example.org"}}]
        self.events = {}        # calendar id -> [Graph events, times in UTC]
        self.prefer = []        # Prefer headers Zetlyn sent with calendar reads
        self.secret_sent = False
        self.lock = threading.Lock()

    def start(self):
        fake = self

        class H(http.server.BaseHTTPRequestHandler):
            def log_message(self, *a):
                pass

            def send(self, code, body, ctype="application/json", headers=None):
                data = body if isinstance(body, bytes) else json.dumps(body).encode()
                self.send_response(code)
                self.send_header("Content-Type", ctype)
                for k, v in (headers or {}).items():
                    self.send_header(k, v)
                self.send_header("Content-Length", str(len(data)))
                self.end_headers()
                self.wfile.write(data)

            def token_scopes(self):
                auth = self.headers.get("Authorization", "")
                return fake.access.get(auth[7:]) if auth.startswith("Bearer ") else None

            def do_GET(self):
                u = urllib.parse.urlparse(self.path)
                q = dict(urllib.parse.parse_qsl(u.query))
                fake.requests.append(("GET", u.path))
                if u.path == "/auth":
                    if q.get("client_id") != CLIENT or q.get("code_challenge_method") != "S256" or q.get("response_type") != "code":
                        return self.send(400, {"error": "invalid_request"})
                    if q.get("login_hint") == "deny@example.com":
                        loc = q["redirect_uri"] + "?" + urllib.parse.urlencode({"error": "access_denied", "state": q["state"]})
                        return self.send(302, b"", headers={"Location": loc})
                    code = secrets.token_urlsafe(12)
                    fake.codes[code] = (q["code_challenge"], q["redirect_uri"], q.get("scope", "").split(), False)
                    loc = q["redirect_uri"] + "?" + urllib.parse.urlencode({"code": code, "state": q["state"]})
                    return self.send(302, b"", headers={"Location": loc})
                scopes = self.token_scopes()
                if scopes is None:
                    return self.send(401, {"error": {"code": "InvalidAuthenticationToken"}})
                if u.path == "/v1.0/me":
                    return self.send(200, {"mail": ACCOUNT, "userPrincipalName": ACCOUNT, "displayName": "Tester"})
                if u.path == "/v1.0/me/calendars" or u.path.startswith("/v1.0/me/calendars/"):
                    if "Calendars.Read" not in scopes:
                        return self.send(403, {"error": {"code": "ErrorAccessDenied"}})
                    if u.path == "/v1.0/me/calendars":
                        return self.send(200, {"value": fake.calendars})
                    cal = u.path.split("/")[4]
                    fake.prefer.append(self.headers.get("Prefer", ""))
                    if not any(c["id"] == cal for c in fake.calendars):
                        return self.send(404, {"error": {"code": "ErrorItemNotFound"}})
                    return self.send(200, {"value": fake.events.get(cal, [])})
                if "Mail.Read" not in scopes:
                    return self.send(403, {"error": {"code": "ErrorAccessDenied"}})
                if u.path.startswith("/v1.0/me/mailFolders/") and u.path.count("/") == 4:
                    name = u.path.rsplit("/", 1)[1]
                    return self.send(200, {"id": FOLDERS[name]}) if name in FOLDERS else self.send(404, {"error": {"code": "ErrorItemNotFound"}})
                if u.path.endswith("/$value"):
                    mid = u.path.split("/")[-2]
                    m = next((m for m in fake.mails if m["id"] == mid), None)
                    return self.send(200, m["raw"], "message/rfc822") if m else self.send(404, {"error": {"code": "ErrorItemNotFound"}})
                folder = None
                if u.path.startswith("/v1.0/me/mailFolders/") and u.path.endswith("/messages"):
                    folder = u.path.split("/")[4]
                elif u.path != "/v1.0/me/messages":
                    return self.send(404, {"error": {"code": "NotFound"}})
                since = 0
                f = q.get("$filter", "")
                if f.startswith("receivedDateTime ge "):
                    import calendar, time
                    since = calendar.timegm(time.strptime(f[len("receivedDateTime ge "):], "%Y-%m-%dT%H:%M:%SZ"))
                hits = sorted([m for m in fake.mails if m["date"] >= since and (folder is None or m["folder"] == folder)], key=lambda m: -m["date"])
                return self.send(200, {"value": [{"id": m["id"], "parentFolderId": FOLDERS[m["folder"]], "webLink": f"https://outlook.example/mail/{m['id']}"} for m in hits]})

            def do_POST(self):
                u = urllib.parse.urlparse(self.path)
                fake.requests.append(("POST", u.path))
                body = dict(urllib.parse.parse_qsl(self.rfile.read(int(self.headers.get("Content-Length", "0"))).decode()))
                if u.path != "/token":
                    return self.send(405, {"error": "not allowed"})
                if "client_secret" in body:
                    # A public client must present no secret (AADSTS700025).
                    fake.secret_sent = True
                    return self.send(400, {"error": "invalid_client"})
                if body.get("client_id") != CLIENT:
                    return self.send(400, {"error": "invalid_client"})
                if body.get("grant_type") == "authorization_code":
                    c = fake.codes.get(body.get("code", ""))
                    if not c or c[3] or c[1] != body.get("redirect_uri"):
                        return self.send(400, {"error": "invalid_grant"})
                    proof = base64.urlsafe_b64encode(hashlib.sha256(body.get("code_verifier", "").encode()).digest()).rstrip(b"=").decode()
                    if proof != c[0]:
                        return self.send(400, {"error": "invalid_grant"})
                    fake.codes[body["code"]] = (c[0], c[1], c[2], True)
                    scopes = c[2]
                elif body.get("grant_type") == "refresh_token":
                    r = body.get("refresh_token", "")
                    if not fake.refresh.get(r):
                        return self.send(400, {"error": "invalid_grant"})
                    fake.refresh[r] = False  # a new lasting token each time, as at Microsoft
                    scopes = fake.refresh_scopes[r]
                else:
                    return self.send(400, {"error": "unsupported_grant_type"})
                access, refresh = secrets.token_urlsafe(16), secrets.token_urlsafe(16)
                fake.access[access] = scopes
                fake.refresh[refresh] = True
                fake.refresh_scopes[refresh] = scopes
                return self.send(200, {"access_token": access, "refresh_token": refresh, "expires_in": 3600, "scope": " ".join(scopes), "token_type": "Bearer"})

        self.refresh_scopes = {}
        self.server = http.server.ThreadingHTTPServer(("127.0.0.1", self.port), H)
        threading.Thread(target=self.server.serve_forever, daemon=True).start()
        return self
