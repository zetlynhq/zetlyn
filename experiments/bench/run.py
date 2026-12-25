"""Runs the 80 documents through Zetlyn's real steps (folder start → model_sort → model_read →
keep) with one model, and saves what each step gave, with timings. Usage: run.py MODEL [LIMIT]"""
import json, os, shutil, sys, time, urllib.request
B = "http://127.0.0.1:7300"; here = os.path.dirname(os.path.abspath(__file__))
def call(m, p, b=None, t=600):
    r = urllib.request.Request(B + p, data=None if b is None else json.dumps(b).encode(), method=m, headers={"X-Zetlyn": "1", "Content-Type": "application/json"})
    try: return json.loads(urllib.request.urlopen(r, timeout=t).read() or b"null")
    except urllib.error.HTTPError as e: return {"error": e.code, "text": e.read().decode()[:300]}
model = sys.argv[1]; limit = int(sys.argv[2]) if len(sys.argv) > 2 else 999
truth = json.load(open(os.path.join(here, "truth.json")))[:limit]
import hashlib
unique = len({hashlib.sha256(open(os.path.join(here, "docs", t["file"]), "rb").read()).hexdigest() for t in truth})
t0 = time.time(); r = call("POST", "/api/model/use", {"model": model}, 900)
print("model", model, "set:", r.get("ok"), r.get("error") or "", f"{time.time()-t0:.0f}s", flush=True)
if not r.get("ok"): sys.exit(1)
tag = model.replace(":", "-").replace(".", "-").replace("/", "-")
folder = os.path.join(here, "in", tag); shutil.rmtree(folder, ignore_errors=True); os.makedirs(folder)
for t in truth: shutil.copy(os.path.join(here, "docs", t["file"]), folder)
mid = call("POST", "/api/mandates", {"name": f"bench {model}", "kind": "ongoing", "goal": "Benchmark", "needs": []})["id"]
flow = {"segments": [{"id": "folder", "input": "folder", "folder": folder, "existing": True, "all_mail": False, "weekdays_only": False, "blocks": [
    {"id": "sort", "type": "model_sort", "settings": {"labels": "invoice, reminder, shipping, contract, newsletter, personal, appointment, other",
        "hints": "invoice: a bill to pay. reminder: a payment reminder for an unpaid bill. shipping: a delivery or parcel notice. contract: a contract or subscription, its terms or renewal. newsletter: a regular newsletter. personal: a private message from a person. appointment: a confirmed appointment. other: anything else."}},
    {"id": "read", "type": "model_read", "settings": {"fields": "sender, amount:money, currency, due:date, iban:iban"}},
    {"id": "keep", "type": "keep", "settings": {}}]}]}
print("flow", call("POST", f"/api/mandates/{mid}/flow/set", flow).get("ok", "?"), flush=True)
t0 = time.time(); print("run", call("POST", f"/api/mandates/{mid}/run"), flush=True)
while True:
    items = call("GET", f"/api/mandates/{mid}/items")
    files = [i for i in items if i["kind"] == "file"]
    done = [i for i in files if i["status"] not in ("running", "waiting")]
    print(f"  {len(done)}/{unique} done after {time.time()-t0:.0f}s", flush=True)
    if len(done) >= unique or time.time() - t0 > 3600: break
    time.sleep(20)
json.dump({"model": model, "seconds": time.time() - t0, "items": files}, open(os.path.join(here, f"result-{tag}.json"), "w"))
print("saved", len(files), f"in {time.time()-t0:.0f}s", flush=True)
