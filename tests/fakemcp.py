"""A made-up MCP server on the internet with its own sign-in service, for Zetlyn's tests: MCP's
HTTP transport (session id, answers as JSON or as an event stream that stays open) behind OAuth
as MCP's authorization describes it (protected resource metadata, authorization server metadata,
self-registration, PKCE S256, `resource`, refresh tokens that are spent on use, revocation).
Made-up data only; records every request so a test can check what Zetlyn sent."""
import base64, hashlib, http.server, json, secrets, threading, time, urllib.parse


class FakeMcp:
    def __init__(self, port):
        self.port = port
        self.base = f"http://127.0.0.1:{port}"
        self.registered = []      # registration bodies
        self.authorized = []      # authorize queries
        self.token_forms = []     # token request forms
        self.revoked = []         # revocation forms
        self.calls = []           # (method, name) of MCP requests that got through
        self.deleted = []         # session ids ended
        self.codes = {}           # code -> (challenge, resource, redirect)
        self.refresh = {}         # refresh token -> True while valid
        self.access = {}          # access token -> until
        self.sessions = set()
        self.access_secs = 30     # under a minute: Zetlyn renews before every session
        self.deny = False         # the person says no at the service
        self.tools = None         # a test's own tools (one page) in place of the made-up broker's
        self.answers = {}         # a tool's answer text by its name
        fake = self

        class H(http.server.BaseHTTPRequestHandler):
            protocol_version = "HTTP/1.0"

            def log_message(self, *a):
                pass

            def send_json(self, code, body, headers=None):
                data = json.dumps(body).encode()
                self.send_response(code)
                self.send_header("Content-Type", "application/json")
                for k, v in (headers or {}).items():
                    self.send_header(k, v)
                self.send_header("Content-Length", str(len(data)))
                self.end_headers()
                self.wfile.write(data)

            def form(self):
                n = int(self.headers.get("Content-Length") or 0)
                return dict(urllib.parse.parse_qsl(self.rfile.read(n).decode()))

            def do_GET(self):
                u = urllib.parse.urlparse(self.path)
                if u.path == "/.well-known/oauth-protected-resource/mcp":
                    # As Scalable's: the server names no scopes; its service does.
                    return self.send_json(200, {"resource": fake.base + "/mcp", "authorization_servers": [fake.base + "/auth"], "resource_name": "Made-up broker"})
                if u.path == "/.well-known/oauth-authorization-server/auth":
                    return self.send_json(200, {"issuer": fake.base + "/auth", "authorization_endpoint": fake.base + "/auth/authorize", "token_endpoint": fake.base + "/auth/token",
                                                "registration_endpoint": fake.base + "/auth/register", "revocation_endpoint": fake.base + "/auth/revoke", "code_challenge_methods_supported": ["S256"],
                                                "token_endpoint_auth_methods_supported": ["none"], "scopes_supported": ["openid", "profile", "offline_access"]})
                if u.path == "/auth/authorize":
                    q = dict(urllib.parse.parse_qsl(u.query))
                    fake.authorized.append(q)
                    back = q.get("redirect_uri", "")
                    if fake.deny:
                        loc = back + "?" + urllib.parse.urlencode({"error": "access_denied", "state": q.get("state", "")})
                    else:
                        code = secrets.token_urlsafe(16)
                        fake.codes[code] = (q.get("code_challenge"), q.get("resource"), back)
                        loc = back + "?" + urllib.parse.urlencode({"code": code, "state": q.get("state", "")})
                    self.send_response(302); self.send_header("Location", loc); self.send_header("Content-Length", "0"); self.end_headers()
                    return
                self.send_json(404, {})

            def do_DELETE(self):
                fake.deleted.append(self.headers.get("Mcp-Session-Id"))
                fake.sessions.discard(self.headers.get("Mcp-Session-Id"))
                self.send_response(204); self.send_header("Content-Length", "0"); self.end_headers()

            def issue(self):
                a, r = "acc-" + secrets.token_urlsafe(12), "ref-" + secrets.token_urlsafe(12)
                fake.access[a] = time.time() + fake.access_secs
                fake.refresh[r] = True
                return {"access_token": a, "token_type": "Bearer", "expires_in": fake.access_secs, "refresh_token": r}

            def do_POST(self):
                u = urllib.parse.urlparse(self.path)
                if u.path == "/auth/register":
                    body = json.loads(self.rfile.read(int(self.headers.get("Content-Length") or 0)))
                    fake.registered.append(body)
                    # As Scalable's service: a scope that is not text is invalid metadata.
                    if "scope" in body and not isinstance(body["scope"], str):
                        return self.send_json(400, {"error": "invalid_client_metadata", "error_description": "Registration metadata is invalid."})
                    return self.send_json(201, {"client_id": "made-up-client", "redirect_uris": body.get("redirect_uris"), "token_endpoint_auth_method": "none"})
                if u.path == "/auth/token":
                    f = self.form()
                    fake.token_forms.append(f)
                    if f.get("client_id") != "made-up-client" or f.get("resource") != fake.base + "/mcp":
                        return self.send_json(400, {"error": "invalid_client"})
                    if f.get("grant_type") == "authorization_code":
                        c = fake.codes.pop(f.get("code", ""), None)
                        ok = c and base64.urlsafe_b64encode(hashlib.sha256(f.get("code_verifier", "").encode()).digest()).rstrip(b"=").decode() == c[0] and c[2] == f.get("redirect_uri")
                        return self.send_json(200, self.issue()) if ok else self.send_json(400, {"error": "invalid_grant"})
                    if f.get("grant_type") == "refresh_token":
                        if not fake.refresh.pop(f.get("refresh_token", ""), None):
                            return self.send_json(400, {"error": "invalid_grant"})
                        return self.send_json(200, self.issue())
                    return self.send_json(400, {"error": "unsupported_grant_type"})
                if u.path == "/auth/revoke":
                    f = self.form()
                    fake.revoked.append(f)
                    fake.refresh.pop(f.get("token", ""), None)
                    self.send_response(200); self.send_header("Content-Length", "0"); self.end_headers()
                    return
                if u.path != "/mcp":
                    return self.send_json(404, {})
                auth = self.headers.get("Authorization", "")
                tok = auth[7:] if auth.startswith("Bearer ") else ""
                msg = json.loads(self.rfile.read(int(self.headers.get("Content-Length") or 0)))
                if fake.access.get(tok, 0) < time.time():
                    return self.send_json(401, {"error": "unauthorized"}, {"WWW-Authenticate": f'Bearer resource_metadata="{fake.base}/.well-known/oauth-protected-resource/mcp"'})
                method = msg.get("method")
                if method == "initialize":
                    sid = secrets.token_hex(8)
                    fake.sessions.add(sid)
                    fake.calls.append((method, ""))
                    return self.stream([{"jsonrpc": "2.0", "id": msg["id"], "result": {"protocolVersion": "2025-06-18", "capabilities": {"tools": {}}, "serverInfo": {"name": "made-up broker", "version": "1"}}}], {"Mcp-Session-Id": sid}, hold=0)
                if self.headers.get("Mcp-Session-Id") not in fake.sessions:
                    return self.send_json(400, {"error": "no session"})
                if "id" not in msg:
                    self.send_response(202); self.send_header("Content-Length", "0"); self.end_headers()
                    return
                if method == "tools/list" and fake.tools is not None:
                    fake.calls.append((method, ""))
                    return self.send_json(200, {"jsonrpc": "2.0", "id": msg["id"], "result": {"tools": fake.tools}})
                if method == "tools/list":
                    fake.calls.append((method, ""))
                    page2 = (msg.get("params") or {}).get("cursor") == "p2"
                    # Like Scalable's: mostly reading tools, some marked, one that changes (marked destructive).
                    tools = ([{"name": "trade_buy", "description": "Buys a security.", "inputSchema": {"type": "object"}, "annotations": {"destructiveHint": True}},
                              {"name": "get_security_news", "description": "Return a localized summary and source list for one ISIN.", "inputSchema": {"type": "object"}},
                              {"name": "list_portfolio_transactions", "description": "List broker transactions for one portfolio.", "inputSchema": {"type": "object"}}] if page2 else
                             [{"name": "holdings", "description": "Your holdings.", "inputSchema": {"type": "object"}, "annotations": {"readOnlyHint": True}},
                              {"name": "get_portfolio_overview", "description": "Return a compact overview of one broker portfolio.", "inputSchema": {"type": "object"}},
                              {"name": "get_security_quote", "description": "Return the latest quote for one security.", "inputSchema": {"type": "object", "required": ["isin", "portfolioId"], "properties": {"isin": {"type": "string", "pattern": "^[A-Z]{2}[A-Z0-9]{10}$", "description": "The security."}, "portfolioId": {"type": "string"}, "timeframe": {"type": "string", "enum": ["1D", "1W", "1M", "1Y"]}}}},
                              {"name": "ping", "description": "Basic sanity check.", "inputSchema": {"type": "object"}}])
                    result = {"tools": tools} if page2 else {"tools": tools, "nextCursor": "p2"}
                    return self.send_json(200, {"jsonrpc": "2.0", "id": msg["id"], "result": result})
                if method == "tools/call":
                    name = msg["params"]["name"]
                    fake.calls.append((method, name))
                    text = fake.answers.get(name) or json.dumps({"positions": [{"isin": "XX0000000001", "name": "Made-up Fund", "quantity": 12}]})
                    # A progress note first, then the answer; the stream stays open a while after it.
                    return self.stream([{"jsonrpc": "2.0", "method": "notifications/progress", "params": {"progress": 1}},
                                        {"jsonrpc": "2.0", "id": msg["id"], "result": {"content": [{"type": "text", "text": text}], "isError": False}}], {}, hold=8)
                return self.send_json(200, {"jsonrpc": "2.0", "id": msg.get("id"), "error": {"code": -32601, "message": "unknown"}})

            def stream(self, msgs, headers, hold):
                self.send_response(200)
                self.send_header("Content-Type", "text/event-stream")
                for k, v in headers.items():
                    self.send_header(k, v)
                self.end_headers()
                for m in msgs:
                    self.wfile.write(("event: message\r\ndata: " + json.dumps(m) + "\r\n\r\n").encode())
                    self.wfile.flush()
                time.sleep(hold)

        self.server = http.server.ThreadingHTTPServer(("127.0.0.1", port), H)
        self.server.daemon_threads = True
        threading.Thread(target=self.server.serve_forever, daemon=True).start()

    def end_all(self):
        """The service withdraws every access (as when you switch it off at the service)."""
        self.refresh.clear()
        self.access.clear()

    def stop(self):
        self.server.shutdown()
