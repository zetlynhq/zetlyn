"""C1 for real: a hard crash in the middle of a run that goes through the model (60 documents,
model_sort, about 2 s each). Case 1: Zetlyn alone is killed; case 2: Zetlyn and its kernel (as
in a Mac crash). Afterwards: each document handled exactly once, none lost, nothing twice."""
import json, os, shutil, signal, subprocess, time, urllib.request
here = os.path.dirname(os.path.abspath(__file__)); work = os.path.join(here, "crash"); BIN = os.path.join(here, "..", "..", "target", "release", "zetlyn")
U = "http://127.0.0.1:7320"
def call(m, p, b=None, t=300):
    r = urllib.request.Request(U + p, data=None if b is None else json.dumps(b).encode(), method=m, headers={"X-Zetlyn": "1", "Content-Type": "application/json"})
    try: return json.loads(urllib.request.urlopen(r, timeout=t).read() or b"null")
    except urllib.error.HTTPError as e: return {"error": e.code, "text": e.read().decode()[:300]}
    except Exception as e: return {"error": str(e)}
def pid_on(port):
    return [int(p) for p in subprocess.run(["lsof", "-nP", f"-iTCP:{port}", "-sTCP:LISTEN", "-t"], capture_output=True, text=True).stdout.split()]
def kernel_pids():
    key = os.path.join(work, "z", ".keys", "instance.key")
    out = subprocess.run(["ps", "-A", "-o", "pid=,command="], capture_output=True, text=True).stdout
    return [int(l.split()[0]) for l in out.splitlines() if "kernable start" in l and f"--instance-key {key} " in l]
def start():
    log = open(os.path.join(here, "crash.log"), "a")
    subprocess.Popen([BIN], cwd=os.path.join(work, "z"), env={**os.environ, "ZETLYN_NO_NOTIFY": "1", "ZETLYN_PORT": "7320"}, stdout=log, stderr=log, start_new_session=True)
    for _ in range(120):
        time.sleep(0.5)
        if not call("GET", "/api/overview").get("error"): return True
    return False
def stop():
    for p in pid_on(7320): os.kill(p, signal.SIGTERM)
    time.sleep(6)
    for p in pid_on(7320) + kernel_pids(): os.kill(p, signal.SIGKILL)
    time.sleep(1)
def files(mid):
    return [i for i in (call("GET", f"/api/mandates/{mid}/items") or []) if isinstance(i, dict) and i.get("kind") == "file"]
shutil.rmtree(work, ignore_errors=True); os.makedirs(os.path.join(work, "z"))
assert start(), "did not start"
print("model", call("POST", "/api/model/use", {"model": "qwen3:8b"}, 900).get("ok"), flush=True)
docs = sorted(os.listdir(os.path.join(here, "docs")))
report = {}
for case, which in (("crash-zetlyn", "zetlyn"), ("crash-both", "both")):
    folder = os.path.join(work, case); os.makedirs(folder)
    # Each case its own files (a document's id is its content's hash).
    for d in docs: open(os.path.join(folder, d), "w").write(open(os.path.join(here, "docs", d)).read() + f"\n[{case}]\n")
    mid = call("POST", "/api/mandates", {"name": case, "kind": "ongoing", "goal": "Crash test", "needs": []})["id"]
    import threading
    flow = {"segments": [{"id": "folder", "input": "folder", "folder": folder, "existing": True, "all_mail": False, "weekdays_only": False, "blocks": [
        {"id": "sort", "type": "model_sort", "settings": {"labels": "invoice, reminder, other", "hints": "invoice: a bill. reminder: a payment reminder. other: anything else."}},
        {"id": "read", "type": "model_read", "settings": {"fields": "sender, amount:money, due:date, iban:iban"}},
        {"id": "keep", "type": "keep", "settings": {}}]}]}
    t_set = time.time()
    threading.Thread(target=lambda: (call("POST", f"/api/mandates/{mid}/flow/set", flow, 900), call("POST", f"/api/mandates/{mid}/run", None, 900)), daemon=True).start()
    while time.time() - t_set < 600:
        n = len([i for i in files(mid) if i["status"] == "done"])
        if n >= 10: break
        time.sleep(1)
    it = files(mid)
    before = {"items": len(it), "done": len([i for i in it if i["status"] == "done"]), "running": len([i for i in it if i["status"] == "running"])}
    pids = pid_on(7320) + (kernel_pids() if which == "both" else [])
    for p in pids: os.kill(p, signal.SIGKILL)
    t_crash = time.time(); time.sleep(2)
    ok = start(); t_up = time.time() - t_crash
    t0 = time.time()
    while time.time() - t0 < 600:
        it = files(mid)
        if len([i for i in it if i["status"] not in ("running", "waiting")]) >= len(docs): break
        time.sleep(5)
    it = files(mid)
    sorts = [max(sum(1 for h in i["history"] if h["block"] == "sort"), sum(1 for h in i["history"] if h["block"] == "read")) for i in it]
    docs_kept = call("GET", f"/api/mandates/{mid}/documents") or []
    time.sleep(20)
    docs_later = call("GET", f"/api/mandates/{mid}/documents") or []
    time.sleep(20)
    docs_later = call("GET", f"/api/mandates/{mid}/documents") or []
    report[case] = {"before_crash": before, "restarted": ok, "back_after_s": round(t_up, 1), "items_after": len(it),
                    "done": len([i for i in it if i["status"] == "done"]), "states": sorted({i["status"] for i in it}),
                    "items_sorted_twice": len([s for s in sorts if s > 1]), "documents_kept": len(docs_kept) if isinstance(docs_kept, list) else docs_kept, "documents_20s_later": len(docs_later) if isinstance(docs_later, list) else docs_later, "documents_20s_later": len(docs_later) if isinstance(docs_later, list) else docs_later,
                    "kernels": len(kernel_pids()), "minutes_to_finish": round((time.time() - t0) / 60, 1)}
    print(case, report[case], flush=True)
stop()
json.dump(report, open(os.path.join(here, "crash.json"), "w"), indent=1)
print("done", flush=True)
