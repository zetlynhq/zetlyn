#!/usr/bin/env python3
"""End-to-end check of signing in with an account (OAuth for desktop apps) against a fake Google
on this Mac (tests/fakegoogle.py), with made-up data only. Builds nothing: run
`cargo build --release` and `./get-kernable.sh` first. Stops what it started, removes its folder.

    python3 tests/oauth-e2e.py     ports 7352 (Zetlyn), 7343 (fake Google)

Checks: the sign-in asks for reading only, with PKCE; the browser's way back to Zetlyn connects
the account; a state counts once and a made-up one is refused; saying no at Google is said in
words; the lasting token is never in the folder in plain; only sign-in requests reach Google."""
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
    checks.append(ok)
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
          s.get("ok") and q.get("code_challenge_method") == "S256" and q.get("redirect_uri") == f"http://127.0.0.1:{PORT}/oauth/callback"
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
    made_up = browser(U + "/oauth/callback?state=made-up&code=x")
    check("a made-up state is refused", "unknown or has expired" in made_up, made_up[:200])
    n_token = sum(1 for r in g.requests if r == ("POST", "/token"))
    check("refused ways back never reach Google", n_token == 1, g.requests)

    d = call("POST", "/api/oauth/start", {"provider": "google", "hint": "deny@example.com"})
    page = browser(d["url"])
    st = call("GET", "/api/oauth/" + d["id"])
    check("saying no at Google is said in words", st.get("state") == "failed" and "did not allow" in st.get("note", "") and "did not allow" in page, st)

    leaked = [t for t in g.refresh if any(t.encode() in open(os.path.join(dp, f), "rb").read()
                                         for dp, _, fs in os.walk(here) for f in fs if os.path.isfile(os.path.join(dp, f)))]
    check("the lasting token is not in the folder in plain", not leaked)
    check("only sign-in requests reached Google", set(g.requests) <= {("GET", "/auth"), ("POST", "/token"), ("GET", "/userinfo")}, g.requests)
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
