"""Checks the built-in model in a running scratch Zetlyn: status, getting the model (Ollama's file
if it has one), the model test, then several requests at once. Usage: builtin_check.py PORT MODEL"""
import json, sys, time, threading, urllib.request
port, model = sys.argv[1], sys.argv[2]
def call(m, p, b=None, t=900):
    r = urllib.request.Request(f"http://127.0.0.1:{port}{p}", data=None if b is None else json.dumps(b).encode(), method=m, headers={"X-Zetlyn": "1", "Content-Type": "application/json"})
    try: return json.loads(urllib.request.urlopen(r, timeout=t).read() or b"null")
    except urllib.error.HTTPError as e: return {"error": e.code, "text": e.read().decode()[:400]}
b = call("GET", "/api/model")["status"]["builtin"]
print("recommended:", b["recommended"], "|", b["why"])
for m in b["models"]: print(f"  {m['id']}: present {m['present']}, Ollama has it {m['from_ollama']}, {m['size']/1e9:.1f} GB")
if not next(m for m in b["models"] if m["id"] == model)["present"]:
    print("get:", call("POST", "/api/model/pull", {"model": model}))
    t0 = time.time()
    while True:
        p = call("GET", "/api/model")["pull"]
        if p["done"] or p["error"]: break
        time.sleep(2)
    print(f"  {p['status']}: done {p['done']}, error {p['error']}, {time.time()-t0:.0f}s")
t0 = time.time(); t = call("POST", "/api/model/use", {"model": model})
print(f"model test: ok {t.get('ok')}, {t.get('seconds',0):.1f}s (first request loads the model), {t.get('tokens_per_second')} tok/s, error {t.get('error')}, answer {t.get('answer')}")
t = call("POST", "/api/model/use", {"model": model}); print(f"again: ok {t.get('ok')}, {t.get('seconds',0):.2f}s, {t.get('tokens_per_second')} tok/s")
print("area uses:", call("GET", "/api/model")["space"])
# Several at once: the same test four times in parallel.
res = []; th = [threading.Thread(target=lambda: res.append(call("POST", "/api/model/use", {"model": model}))) for _ in range(4)]
t0 = time.time(); [x.start() for x in th]; [x.join() for x in th]
print(f"4 at once: all ok {all(r.get('ok') for r in res)}, {time.time()-t0:.2f}s together, each {[round(r.get('seconds',0),2) for r in res]}")
