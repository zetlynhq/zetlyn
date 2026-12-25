"""C: durability on a scratch Zetlyn (7320; its kernel on 7321). No model needed.
C1 a hard crash mid-run (Zetlyn alone; then Zetlyn and kernel): nothing lost, nothing twice.
C2 a step that waits for your answer survives a restart.
C3 a scheduled run missed while Zetlyn was down is caught up the same day, once."""
import datetime, json, os, shutil, signal, subprocess, time, urllib.request
here = os.path.dirname(os.path.abspath(__file__)); work = os.path.join(here, "dur"); BIN = os.path.join(here, "..", "..", "target", "release", "zetlyn")
U = "http://127.0.0.1:7320"
def call(m, p, b=None, t=120):
    r = urllib.request.Request(U + p, data=None if b is None else json.dumps(b).encode(), method=m, headers={"X-Zetlyn": "1", "Content-Type": "application/json"})
    try: return json.loads(urllib.request.urlopen(r, timeout=t).read() or b"null")
    except urllib.error.HTTPError as e: return {"error": e.code, "text": e.read().decode()[:300]}
    except Exception as e: return {"error": str(e)}
def pid_on(port):
    out = subprocess.run(["lsof", "-nP", f"-iTCP:{port}", "-sTCP:LISTEN", "-t"], capture_output=True, text=True).stdout.split()
    return [int(p) for p in out]
def start():
    log = open(os.path.join(here, "dur.log"), "a")
    subprocess.Popen([BIN], cwd=os.path.join(work, "z"), env={**os.environ, "ZETLYN_NO_NOTIFY": "1", "ZETLYN_PORT": "7320"}, stdout=log, stderr=log, start_new_session=True)
    for _ in range(80):
        time.sleep(0.5)
        if not call("GET", "/api/overview").get("error"): return True
    return False
def kernel_pids():
    """This folder's kernel(s), found by the instance key in their command line."""
    key = os.path.join(work, "z", ".keys", "instance.key")
    out = subprocess.run(["ps", "-A", "-o", "pid=,command="], capture_output=True, text=True).stdout
    return [int(l.split()[0]) for l in out.splitlines() if "kernable start" in l and f"--instance-key {key} " in l]
def kill(which):
    pids = pid_on(7320) + (kernel_pids() if which == "both" else [])
    for p in pids: os.kill(p, signal.SIGKILL)
    time.sleep(2)
def stop():
    for p in pid_on(7320): os.kill(p, signal.SIGTERM)
    time.sleep(5)
    for p in pid_on(7320) + kernel_pids(): os.kill(p, signal.SIGKILL)
    time.sleep(1)
def wait_items(mid, n, timeout=240, states=("done",)):
    t0 = time.time()
    while time.time() - t0 < timeout:
        items = [i for i in call("GET", f"/api/mandates/{mid}/items") or [] if isinstance(i, dict) and i.get("kind") == "file"]
        if len([i for i in items if i["status"] in states]) >= n: return items
        time.sleep(2)
    return items
shutil.rmtree(work, ignore_errors=True); os.makedirs(os.path.join(work, "z"))
report = {}
assert start(), "did not start"

def folder_mandate(name, n, blocks):
    folder = os.path.join(work, name); os.makedirs(folder)
    for i in range(n): open(os.path.join(folder, f"{name}-{i:03d}.txt"), "w").write(f"Document {i} of {name}.")
    mid = call("POST", "/api/mandates", {"name": name, "kind": "ongoing", "goal": "Durability", "needs": []})["id"]
    call("POST", f"/api/mandates/{mid}/flow/set", {"segments": [{"id": "folder", "input": "folder", "folder": folder, "existing": True, "all_mail": False, "weekdays_only": False, "blocks": blocks}]})
    return mid

# C1a and C1b: crash mid-run (400 documents, so the crash falls in the middle).
N = 400
for case, which in (("crash-zetlyn", "zetlyn"), ("crash-both", "both")):
    mid = folder_mandate(case, N, [{"id": "keep", "type": "keep", "settings": {}}])
    call("POST", f"/api/mandates/{mid}/run"); time.sleep(3)
    before = len([i for i in call("GET", f"/api/mandates/{mid}/items") or [] if isinstance(i, dict) and i.get("status") == "done"])
    kill(which)
    ok = start()
    items = wait_items(mid, N, 600)
    orphans_left = kernel_pids()
    results = call("GET", f"/api/mandates/{mid}/results") or []
    names = [r.get("title") or "" for r in results if isinstance(r, dict)]
    report[case] = {"kernels_after_restart": len(orphans_left), "restarted": ok, "done_before_crash": before, "items": len(items), "done": len([i for i in items if i["status"] == "done"]),
                    "other_states": sorted({i["status"] for i in items} - {"done"}), "results": len(results), "duplicate_results": len(names) - len(set(names))}
    print(case, report[case], flush=True)

# C2: waiting for your answer, across a restart.
mid = folder_mandate("waits", 3, [{"id": "ask", "type": "ask_you", "settings": {"question": "Keep this?", "remember": ""}}, {"id": "keep", "type": "keep", "settings": {}}])
call("POST", f"/api/mandates/{mid}/run")
w = wait_items(mid, 3, 60, ("waiting",))
waiting_before = len([i for i in w if i["status"] == "waiting"])
stop(); start()
w = [i for i in call("GET", f"/api/mandates/{mid}/items") if i.get("kind") == "file"]
waiting_after = len([i for i in w if i["status"] == "waiting"])
ans = call("POST", f"/api/items/{w[0]['id']}/answer", {"take": True})
done = wait_items(mid, 1, 60)
report["wait-restart"] = {"waiting_before": waiting_before, "waiting_after_restart": waiting_after, "answer": ans, "done_after_answer": len([i for i in done if i["status"] == "done"])}
print("wait-restart", report["wait-restart"], flush=True)

# C3: a daily run due while Zetlyn was down: caught up once, the same day.
now = datetime.datetime.now()
if now.hour >= 23 and now.minute >= 50:
    report["missed-run"] = "skipped: too close to midnight"
else:
    at = (now + datetime.timedelta(minutes=1)).strftime("%H:%M")
    mid = call("POST", "/api/mandates", {"name": "daily", "kind": "ongoing", "goal": "Durability", "needs": []})["id"]
    feed = {"id": "keep", "type": "keep", "settings": {}}
    call("POST", f"/api/mandates/{mid}/flow/set", {"segments": [{"id": "tick", "input": "tick", "every_minutes": 1440, "at": at, "all_mail": False, "weekdays_only": False, "blocks": [feed]}]})
    ticks_before = len([i for i in call("GET", f"/api/mandates/{mid}/items") if i.get("kind") == "tick"])
    stop()
    time.sleep(150)  # the time passes while Zetlyn is down
    start(); time.sleep(130)  # ticks are looked at each minute
    ticks = [i for i in call("GET", f"/api/mandates/{mid}/items") if i.get("kind") == "tick"]
    report["missed-run"] = {"at": at, "ticks_before": ticks_before, "ticks_after_restart": len(ticks), "states": [i["status"] for i in ticks]}
    print("missed-run", report["missed-run"], flush=True)
stop()
json.dump(report, open(os.path.join(here, "durable.json"), "w"), indent=1)
print("done", flush=True)
