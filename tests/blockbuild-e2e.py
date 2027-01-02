#!/usr/bin/env python3
"""Reproducible block builds (2026-12-29), end to end on this computer with a made-up block: the same
Rust source packed from two different folders gives byte for byte the same program, named in its
block.json; installed, "Check its build" builds it again from the package's source and finds it the
same; a package whose source or program was changed afterwards is found to differ; a package that
says nothing about its build is not checkable. Needs Rust (cargo, rustc) and its crates (fetches
them once). Builds nothing of Zetlyn: run `cargo build --release` and `./get-kernable.sh` first.
Stops what it started, removes its folders.

    python3 tests/blockbuild-e2e.py     ports 7450, 7451 (kernel UI)"""
import hashlib, json, os, shutil, subprocess, sys, tempfile, time, urllib.request

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from zproc import BIN, spawn, stop as stop_group

Z = "http://127.0.0.1:7450"
checks = []


def check(name, ok, detail=""):
    checks.append(bool(ok))
    print(("ok   " if ok else "FAIL ") + name + ("" if ok else " " + json.dumps(detail, default=str, ensure_ascii=False)[:900]), flush=True)


def req(m, p, b=None, timeout=60):
    r = urllib.request.Request(Z + p, data=None if b is None else json.dumps(b).encode(), method=m, headers={"X-Zetlyn": "1", "Content-Type": "application/json"})
    try:
        return json.loads(urllib.request.urlopen(r, timeout=timeout).read() or b"null")
    except urllib.error.HTTPError as e:
        return {"status": e.code, "error": e.read().decode()[:300]}


CARGO = """[package]
name = "made-up-echo"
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

async fn handle(req: Request) -> Out {
    let n = req.data["n"].as_i64().unwrap_or(0);
    Out::passed(serde_json::json!({ "twice": n * 2 }), format!("made-up echo: {}", n * 2))
}

#[tokio::main]
async fn main() {
    zetlyn_block::run(handle).await;
}
"""
BLOCK = {"kind": "made_up_echo", "name": "Made-up echo", "does": "Doubles a made-up number", "version": "1", "input": "record", "output": "record", "timeout": "1m", "reaches": {"network": [], "files": False, "paths": []}, "settings": {}}
TESTS = [{"request": {"data": {"n": 2}}, "expect": {"outcome": "passed", "data_has": ["twice"]}}, {"request": {"data": {}}, "expect": {"outcome": "passed"}}]


def project(d):
    os.makedirs(os.path.join(d, "src"))
    open(os.path.join(d, "Cargo.toml"), "w").write(CARGO)
    open(os.path.join(d, "src", "main.rs"), "w").write(MAIN)
    json.dump(BLOCK, open(os.path.join(d, "block.json"), "w"))
    json.dump(TESTS, open(os.path.join(d, "tests.json"), "w"))


def pack(src, out):
    r = subprocess.run([BIN, "block", "pack", src, out], capture_output=True, text=True, timeout=1500)
    return r.returncode == 0, r.stdout + r.stderr


sha = lambda p: hashlib.sha256(open(p, "rb").read()).hexdigest()
if not os.path.isfile(BIN):
    sys.exit("build first: cargo build --release")
if shutil.which("cargo") is None:
    sys.exit("needs Rust: cargo")
tmp = tempfile.mkdtemp(prefix="zetlyn-blockbuild-e2e-")
z = None
try:
    a, b = os.path.join(tmp, "one", "echo"), os.path.join(tmp, "elsewhere", "other-name")
    project(a)
    ok, log = pack(a, os.path.join(tmp, "pa"))
    check("a Rust block packs (a Cargo.lock made where it had none)", ok and os.path.isfile(os.path.join(a, "Cargo.lock")), log[-800:])
    shutil.copytree(a, b, ignore=shutil.ignore_patterns("target"))
    ok2, log2 = pack(b, os.path.join(tmp, "pb"))
    pa, pb = os.path.join(tmp, "pa"), os.path.join(tmp, "pb")
    ma, mb = json.load(open(os.path.join(pa, "block.json"))), json.load(open(os.path.join(pb, "block.json")))
    prog_a, prog_b = os.path.join(pa, "bin", "made-up-echo"), os.path.join(pb, "bin", "made-up-echo")
    check("packed from another folder, the program is byte for byte the same", ok2 and sha(prog_a) == sha(prog_b), log2[-800:])
    build = ma.get("build") or {}
    check("block.json names the build: Rust, computer, the program's hash", build.get("sha256") == sha(prog_a) and build.get("rustc", "").startswith("rustc ") and build.get("target") and ma == mb, ma)
    raw = open(prog_a, "rb").read()
    found = [n.decode() for n in (tmp.encode(), os.path.realpath(tmp).encode(), os.path.expanduser("~").encode() + b"/", b"/tmp/zetlyn-build") if n in raw]
    check("no folder of this computer is written into the program", not found, [found, [raw[max(0, raw.find(n.encode()) - 60):raw.find(n.encode()) + 120] for n in found]])
    run = subprocess.run([prog_a, "--test"], cwd=pa, capture_output=True, text=True, timeout=60)
    check("its own tests pass from the package folder", run.returncode == 0, run.stdout[-300:] + run.stderr[-300:])

    here = os.path.join(tmp, "z")
    os.makedirs(here)
    # With only the search path macOS gives an app (2026-12-30: the app found no Rust): Zetlyn finds
    # Rust in its own folder (~/.cargo/bin) itself.
    app_path = "/usr/bin:/bin:/usr/sbin:/sbin" if sys.platform == "darwin" else os.environ.get("PATH", "")
    z = spawn([BIN], cwd=here, env={**os.environ, "PATH": app_path, "ZETLYN_NO_NOTIFY": "1", "ZETLYN_PORT": "7450", "ZETLYN_KERNEL_UI": "7451"}, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    for _ in range(120):
        time.sleep(0.5)
        try:
            urllib.request.urlopen(Z + "/api/overview", timeout=2); break
        except Exception:
            pass

    def install_and_check(pkg):
        inst = req("POST", "/api/blocks/install", {"path": pkg})
        return inst, req("POST", "/api/blocks/made_up_echo/check-build", timeout=1500)

    inst, c = install_and_check(pa)
    check("installed, its build checks out (Zetlyn with an app's search path finds Rust itself): built here from its source, the same program", c.get("same") is True and c.get("checked") is True and "byte for byte" in c.get("note", ""), c.get("note") or c)

    changed = os.path.join(tmp, "changed-source")
    shutil.copytree(pa, changed)
    p = os.path.join(changed, "source", "src", "main.rs")
    text = open(p).read()
    open(p, "w").write(text.replace('"twice": n * 2', '"twice": n * 3'))
    inst, c = install_and_check(changed)
    check("source changed after packing: differs, not to approve", c.get("same") is False and c.get("checked") is True and "Differs" in c.get("note", ""), [inst, c])

    swapped = os.path.join(tmp, "changed-program")
    shutil.copytree(pa, swapped)
    open(os.path.join(swapped, "bin", "made-up-echo"), "ab").write(b"\0")
    inst, c = install_and_check(swapped)
    check("program changed after packing: differs from what its package names", c.get("same") is False and c.get("checked") is True and "not the one its package names" in c.get("note", ""), [inst, c])

    old = os.path.join(tmp, "no-build")
    shutil.copytree(pa, old)
    m = json.load(open(os.path.join(old, "block.json")))
    m.pop("build")
    json.dump(m, open(os.path.join(old, "block.json"), "w"))
    inst, c = install_and_check(old)
    check("a package that says nothing about its build: not checkable, said so", c.get("same") is False and c.get("checked") is False and "Not checkable" in c.get("note", ""), [inst, c])
    listed = [x["app"] for x in req("GET", "/api/blocks").get("apps", []) if x["app"].get("kind") == "made_up_echo"]
    check("nothing was approved by checking", listed and not listed[0].get("approved"), listed)
finally:
    if z:
        stop_group(z)
    shutil.rmtree(tmp, ignore_errors=True)
print(f"{sum(checks)}/{len(checks)} checks passed")
sys.exit(0 if checks and all(checks) else 1)
