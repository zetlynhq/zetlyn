"""Setting up mandates in words, per model: 5 ordinary requests to /api/mandates/draft, the drafts
kept for reading, plus time per draft and the process's memory. Usage: talk.py MODEL"""
import json, os, subprocess, sys, time, urllib.request
A = "http://127.0.0.1:7300"; here = os.path.dirname(os.path.abspath(__file__))
def call(m, p, b=None, t=900):
    r = urllib.request.Request(A + p, data=None if b is None else json.dumps(b).encode(), method=m, headers={"X-Zetlyn": "1", "Content-Type": "application/json"})
    try: return json.loads(urllib.request.urlopen(r, timeout=t).read() or b"null")
    except urllib.error.HTTPError as e: return {"error": e.code, "text": e.read().decode()[:300]}
model = sys.argv[1]; tag = model.replace("/", "-").replace(":", "-").replace(".", "-")
print("model", call("POST", "/api/model/use", {"model": model}).get("ok"))
texts = [
    "Sammle jeden Monat meine Stromrechnungen aus den Mails und sag mir, wenn eine teurer ist als die letzte.",
    "Every Monday at 8, give me a short overview of the week's appointments.",
    "Lies die PDFs in meinem Ordner Steuer 2026 und liste Belege für die Steuererklärung auf.",
    "Watch the RSS feed of my bank's news page and tell me when fees change.",
    "Erinnere mich drei Tage vorher an jede Kündigungsfrist meiner Verträge.",
]
out = []
for t in texts:
    t0 = time.time(); d = call("POST", "/api/mandates/draft", {"text": t}); dt = time.time() - t0
    out.append({"text": t, "seconds": round(dt, 1), "draft": {k: d.get(k) for k in ("name", "goal", "first_steps", "kind", "error", "text")}})
    print(f"{dt:5.1f}s", json.dumps(out[-1]["draft"], ensure_ascii=False)[:260], flush=True)
pid = subprocess.run(["lsof", "-nP", "-iTCP:7300", "-sTCP:LISTEN", "-t"], capture_output=True, text=True).stdout.split()[0]
rss = int(subprocess.run(["ps", "-o", "rss=", "-p", pid], capture_output=True, text=True).stdout.strip()) // 1024
print("zetlyn memory (RSS):", rss, "MB")
json.dump({"model": model, "drafts": out, "rss_mb": rss}, open(os.path.join(here, f"talk-{tag}.json"), "w"), indent=1, ensure_ascii=False)
