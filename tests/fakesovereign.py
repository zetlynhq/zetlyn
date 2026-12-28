"""A stand-in for a verified outside model, on this computer only, for Zetlyn's own tests
(`ZETLYN_SOVEREIGN_TEST=http://127.0.0.1:<port>`): never verified, and Zetlyn says so wherever it
shows. It answers the check (or refuses it, on demand), accepts one made-up API key, and answers
chat requests with JSON that fits the schema asked for; it records every request it receives, so a
test can tell what left Zetlyn and what did not.

    from fakesovereign import Fake
    fake = Fake(7410)        # fake.fail = True: the check fails; fake.chats: the requests received
"""
import http.server, json, socketserver, threading

KEY = "made-up-test-key"


def fill(schema):
    """A value that fits a JSON schema: "outside" for text, 42 for numbers."""
    t = schema.get("type")
    if isinstance(t, list):
        t = next((x for x in t if x != "null"), "null")
    if "enum" in schema:
        return next((x for x in schema["enum"] if x is not None), None)
    if t == "object":
        return {k: fill(v) for k, v in schema.get("properties", {}).items()}
    if t == "array":
        return []
    if t in ("number", "integer"):
        return 42
    if t == "boolean":
        return False
    if t == "string":
        return "outside"
    return None


class Fake:
    def __init__(self, port):
        self.fail = False
        self.chats = []
        fake = self

        class H(http.server.BaseHTTPRequestHandler):
            def log_message(self, *a):
                pass

            def reply(self, code, body):
                b = json.dumps(body).encode()
                self.send_response(code)
                self.send_header("Content-Type", "application/json")
                self.send_header("Content-Length", str(len(b)))
                self.end_headers()
                self.wfile.write(b)

            def do_GET(self):
                if self.path == "/check":
                    return self.reply(500 if fake.fail else 200, {})
                if self.path == "/v1/models":
                    ok = self.headers.get("Authorization") == "Bearer " + KEY
                    return self.reply(200 if ok else 401, {"data": [{"id": "gpt-oss-120b"}]})
                self.reply(404, {})

            def do_POST(self):
                body = json.loads(self.rfile.read(int(self.headers.get("Content-Length", 0))) or b"{}")
                if self.path != "/v1/chat/completions":
                    return self.reply(404, {})
                if self.headers.get("Authorization") != "Bearer " + KEY:
                    return self.reply(401, {"error": {"message": "bad key"}})
                fake.chats.append(body)
                schema = body.get("response_format", {}).get("json_schema", {}).get("schema", {})
                self.reply(200, {"choices": [{"message": {"content": json.dumps(fill(schema))}}]})

        socketserver.ThreadingTCPServer.allow_reuse_address = True
        srv = socketserver.ThreadingTCPServer(("127.0.0.1", port), H)
        srv.daemon_threads = True
        threading.Thread(target=srv.serve_forever, daemon=True).start()
