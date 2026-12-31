#!/usr/bin/env python3
"""A new version of an approved block app runs (found 2026-12-31: version 2 of a block hung at its
step, its log saying "listener is registered with another key"): a throwaway Zetlyn installs and
approves version 1 of a made-up block, runs it in a flow, then installs and approves version 2 (other
code), runs again, removes it and installs version 1 again. Needs Rust (it packs both versions).
Builds nothing of Zetlyn: run `cargo build --release` and `./get-kernable.sh` first. Stops what it
started, removes its folders. The harness approves only its own made-up block in its own instance.

    python3 tests/blockversions-e2e.py     port 7450

Checks: version 1 runs; version 2's key takes over and runs its own code; after a removal, a new
approval runs too."""
import json, os, shutil, subprocess, sys, tempfile, time, urllib.request

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from zproc import BIN, spawn, stop as stop_group

PORT = 7450
Z = f"http://127.0.0.1:{PORT}"
HELPER = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "assets", "zetlyn_block.rs")
checks = []


def check(name, ok, detail=""):
    checks.append(bool(ok))
    print(("ok   " if ok else "FAIL ") + name + ("" if ok else " " + json.dumps(detail, default=str)[:1200]), flush=True)


def req(m, p, b=None, timeout=120):
    r = urllib.request.Request(Z + p, data=None if b is None else json.dumps(b).encode(), method=m, headers={"X-Zetlyn": "1", "Content-Type": "application/json"})
    try:
        return json.loads(urllib.request.urlopen(r, timeout=timeout).read() or b"null")
    except urllib.error.HTTPError as e:
        return {"status": e.code, "error": e.read().decode()[:300]}


CARGO = """[package]
name = "made-up-times"
version = "1.0.0"
edition = "2024"
publish = false

[dependencies]
kernable = { package = "kernable-sdk", version = "=0.7.0" }
tokio = { version = "1", features = ["rt-multi-thread", "macros"] }
serde = { version = "1", features = ["derive"] }
serde_json = "1"
"""
MAIN = """mod zetlyn_block;
use zetlyn_block::{Out, Request};

async fn handle(_req: Request) -> Out {
    Out::passed(serde_json::json!({ "version": VERSION }), format!("made-up times, version {VERSION}"))
}

const VERSION: i64 = %d;

#[tokio::main]
async fn main() {
    zetlyn_block::run(handle).await;
}
"""


def package(tmp, v):
    d = os.path.join(tmp, f"src{v}")
    os.makedirs(os.path.join(d, "src"))
    open(os.path.join(d, "Cargo.toml"), "w").write(CARGO)
    open(os.path.join(d, "src", "main.rs"), "w").write(MAIN % v)
    json.dump({"kind": "made_up_times", "name": "Made-up times", "does": "Says its version", "version": str(v), "input": "record", "output": "record", "timeout": "1m",
               "reaches": {"network": [], "files": False, "paths": []}, "settings": {}}, open(os.path.join(d, "block.json"), "w"))
    json.dump([{"request": {"data": {}}, "expect": {"outcome": "passed", "data_has": ["version"]}}], open(os.path.join(d, "tests.json"), "w"))
    out = os.path.join(tmp, f"pkg{v}")
    r = subprocess.run([BIN, "block", "pack", d, out], capture_output=True, text=True, timeout=1500)
    if r.returncode != 0:
        sys.exit("pack failed: " + r.stdout[-500:] + r.stderr[-500:])
    return out


def install_and_approve(pkg):
    p = req("POST", "/api/blocks/install", {"path": pkg})
    sha = (p.get("proposed") or p).get("code_sha256") if isinstance(p, dict) else None
    if not sha:
        app = next((x["app"] for x in req("GET", "/api/blocks").get("apps", []) if x["app"].get("kind") == "made_up_times"), {})
        sha = (app.get("proposed") or {}).get("code_sha256")
    r = req("POST", "/api/blocks/made_up_times/approve", {"code_sha256": sha, "effects": []})
    # A new listener starts at the newest event (kernable): run only once the app is up and listening.
    for _ in range(120):
        app = next((x for x in req("GET", "/api/blocks").get("apps", []) if x["app"].get("kind") == "made_up_times"), {})
        if (app.get("running") or {}).get("state") == "running":
            break
        time.sleep(0.25)
    time.sleep(3)
    return r


def run(mid, n):
    req("POST", f"/api/mandates/{mid}/run", {})
    for _ in range(240):
        items = req("GET", f"/api/mandates/{mid}/items")
        if isinstance(items, list) and len(items) >= n and items[0]["status"] not in ("new", "running"):
            return items[0]
        time.sleep(0.25)
    return req("GET", f"/api/mandates/{mid}/items")[0]


if not os.path.isfile(BIN):
    sys.exit("build first: cargo build --release")
if shutil.which("cargo") is None:
    sys.exit("needs Rust: cargo")
tmp = tempfile.mkdtemp(prefix="zetlyn-blockversions-e2e-")
inst = None
try:
    p1, p2 = package(tmp, 1), package(tmp, 2)
    here = os.path.join(tmp, "z")
    os.makedirs(here)
    inst = spawn([BIN], cwd=here, env={**os.environ, "ZETLYN_NO_NOTIFY": "1", "ZETLYN_PORT": str(PORT), "ZETLYN_KERNEL_UI": str(PORT + 1)}, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    for _ in range(120):
        time.sleep(0.5)
        try:
            urllib.request.urlopen(Z + "/api/overview", timeout=2); break
        except Exception:
            pass
    a1 = install_and_approve(p1)
    mid = req("POST", "/api/mandates", {"name": "Made-up versions", "kind": "ongoing", "goal": "say a made-up version", "needs": [], "area": "default"})["id"]
    req("POST", f"/api/mandates/{mid}/flow/set", {"segments": [{"id": "t", "input": "tick", "every_minutes": 100000, "weekdays_only": False, "blocks": [{"id": "v", "type": "made_up_times", "settings": {}}]}]})
    i = run(mid, 1)
    check("version 1 runs", a1.get("ok") and i["status"] == "done" and i.get("data", {}).get("version") == 1, (a1, i.get("status"), i.get("data"), [h.get("note") for h in i.get("history", [])]))

    a2 = install_and_approve(p2)
    i = run(mid, 2)
    check("version 2, approved after it, takes over and runs its own code", a2.get("ok") and i["status"] == "done" and i.get("data", {}).get("version") == 2, (a2, i.get("status"), i.get("data"), [h.get("note") for h in i.get("history", [])]))

    req("POST", "/api/blocks/made_up_times/remove", {})
    time.sleep(1)
    a3 = install_and_approve(p1)
    i = run(mid, 3)
    check("removed and installed again, it runs", a3.get("ok") and i["status"] == "done" and i.get("data", {}).get("version") == 1, (a3, i.get("status"), i.get("data"), [h.get("note") for h in i.get("history", [])]))
finally:
    if inst:
        stop_group(inst)
    shutil.rmtree(tmp, ignore_errors=True)
print(f"{sum(checks)}/{len(checks)} checks passed")
sys.exit(0 if all(checks) else 1)
