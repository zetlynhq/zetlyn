#!/usr/bin/env python3
"""A model step over a list's entries (`each`) with test examples, with the local model (PRODUCT.md
§7.5, the swing mandate's catalyst check), made-up headlines only: a throwaway Zetlyn gets a list of
headlines from a made-up MCP tool, sorts each headline with the built-in model (Qwen3 8B, its file
linked from Ollama's store where it has it) after its test examples passed, and writes one German
note per name, held to its checks. Not in CI (it needs the model). Builds nothing: run
`cargo build --release` and `./get-kernable.sh` first. Stops what it started, removes its folders.

    python3 tests/entries-model-e2e.py     port 7440

Checks: each headline gets one allowed label, written into that headline, the item stays one; the
examples ran once and are not run again for the same model and instruction; a changed hint runs
them again; examples that cannot pass stop the step before it works on the list, saying which
failed; each name gets a note in the Sie form without codes and numbers it was not given, or its
fixed text when a check fails; a list that is not there fails with a plain note."""
import json, os, shutil, subprocess, sys, tempfile, time, urllib.request

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from zproc import BIN, spawn, stop as stop_group

PORT = 7440
U = f"http://127.0.0.1:{PORT}"
FIX = os.path.join(os.path.dirname(os.path.abspath(__file__)), "fixtures", "list_mcp.py")
checks = []


def check(name, ok, detail=""):
    checks.append(bool(ok))
    print(("ok   " if ok else "FAIL ") + name + ("" if ok else " " + json.dumps(detail, default=str, ensure_ascii=False)[:1500]), flush=True)


def call(m, p, b=None, t=400):
    r = urllib.request.Request(U + p, data=None if b is None else json.dumps(b).encode(), method=m, headers={"X-Zetlyn": "1", "Content-Type": "application/json"})
    try:
        return json.loads(urllib.request.urlopen(r, timeout=t).read() or b"null")
    except urllib.error.HTTPError as e:
        return {"status": e.code, "error": e.read().decode()[:300]}


LABELS = "earnings_date, upgrade, downgrade, guidance_up, guidance_down, legal, deal, other"
HINTS = ("earnings_date: the headline announces or names the date of quarterly results; upgrade: an analyst raises the rating or price target; "
         "downgrade: an analyst lowers the rating or price target; guidance_up: the company raises its own outlook or beats expectations; "
         "guidance_down: the company cuts its outlook, warns, or misses expectations; legal: lawsuit, investigation or probe (also antitrust), fine, recall, "
         "regulator action against the company; deal: merger, acquisition, takeover, large contract; other: anything else, including general market news and opinion pieces.")
EXAMPLES = [
    {"entry": {"company": "Fenwick Robotics", "title": "Fenwick Robotics to report third-quarter results on November 4"}, "label": "earnings_date"},
    {"entry": {"company": "Fenwick Robotics", "title": "Morgan Hale upgrades Fenwick Robotics to Buy, sees 30% upside"}, "label": "upgrade"},
    {"entry": {"company": "Fenwick Robotics", "title": "Fenwick Robotics price target cut to $80 at Larch Securities"}, "label": "downgrade"},
    {"entry": {"company": "Fenwick Robotics", "title": "Fenwick Robotics warns of weaker demand, shares slide"}, "label": "guidance_down"},
    {"entry": {"company": "Fenwick Robotics", "title": "EU opens antitrust probe into Fenwick Robotics"}, "label": "legal"},
    {"entry": {"company": "Fenwick Robotics", "title": "Fenwick Robotics agrees to buy sensor maker Orrin for $2 billion"}, "label": "deal"},
    {"entry": {"company": "Calder Foods", "title": "Calder Foods beats quarterly profit estimates on strong snack sales"}, "label": "guidance_up"},
    {"entry": {"company": "Calder Foods", "title": "Stocks rise as inflation cools"}, "label": "other"},
]
HEADLINES = [
    {"id": "VARN-1", "ticker": "VARN", "company": "Varn Energy", "date": "2027-01-04", "title": "Varn Energy sets Q4 earnings call for January 28"},
    {"id": "VARN-2", "ticker": "VARN", "company": "Varn Energy", "date": "2027-01-04", "title": "Shareholders sue Varn Energy over pipeline disclosures"},
    {"id": "VARN-3", "ticker": "VARN", "company": "Varn Energy", "date": "2027-01-03", "title": "Varn Energy reiterated at Overweight, target raised to $115"},
    {"id": "PELL-1", "ticker": "PELL", "company": "Pell Mobility", "date": "2027-01-04", "title": "Pell Mobility to be acquired by Halden Group in all-stock deal"},
    {"id": "PELL-2", "ticker": "PELL", "company": "Pell Mobility", "date": "2027-01-02", "title": "Pell Mobility lowers delivery outlook after supplier outage"},
]
WANT = {"VARN-1": "earnings_date", "VARN-2": "legal", "VARN-3": "upgrade", "PELL-1": "deal", "PELL-2": "guidance_down"}
NOTE_RULES = """Sie schreiben für einen Swing-Trader eine Notiz zu einer Aktie.
Regeln:
- Genau ein Satz auf Deutsch, höchstens 30 Wörter, in der Sie-Form (nie du, dich, dein).
- Der Satz beginnt mit dem Firmennamen, dann ein Doppelpunkt, dann die wichtigste Warnung in **fett**, auf Deutsch, in eigenen Worten aus der Bedeutung (nie eine englische Überschrift in fett).
- Gibt es zwei Warnungen, nennen Sie beide, die wichtigere zuerst.
- Verwenden Sie nur die gegebenen Belege; Daten und Zahlen genau so, wie sie dort stehen. Englische Überschriften fassen Sie kurz auf Deutsch zusammen.
- Keine eigenen Empfehlungen, keine Kürzel, keine Fachcodes."""
NAMES = [
    {"firma": "Fenwick Robotics", "signal": "Kauf (Rücksetzer)", "warnungen": [{"bedeutung": "Quartalszahlen stehen kurz bevor: Kauf erst danach (Gap-Risiko)", "beleg": "Quartalszahlen am 08.01.2027, in 3 Handelstagen"}],
     "fest": "Fenwick Robotics: **Quartalszahlen am 08.01.2027, in 3 Handelstagen** – Kauf erst danach (Gap-Risiko)."},
    {"firma": "Calder Foods", "signal": "Reduzieren", "warnungen": [{"bedeutung": "Widerspruch: Verkaufssignal, aber Insider kaufen", "beleg": "2 Insider-Käufe, zusammen 1.250.000 USD"}],
     "fest": "Calder Foods: **Widerspruch:** Verkaufssignal, aber 2 Insider-Käufe, zusammen 1.250.000 USD."},
]


def run_and_wait(mid, n):
    call("POST", "/api/mandates/%s/run" % mid, {})
    for _ in range(1200):
        items = call("GET", "/api/mandates/%s/items" % mid)
        if isinstance(items, list) and len(items) >= n and items[0]["status"] not in ("new", "running"):
            return items
        time.sleep(0.5)
    return call("GET", "/api/mandates/%s/items" % mid)


def history(item):
    return item.get("history", [])


def item_data(mid, item):
    return item.get("data") or {}


def flow(mid, give, step):
    call("POST", "/api/mandates/%s/flow/set" % mid, {"segments": [{"id": "t", "input": "tick", "every_minutes": 100000, "weekdays_only": False, "blocks": [
        {"id": "g", "type": "mcp_tool", "settings": {"server": "lists", "tool": "give", "arguments": {"text": json.dumps(give, ensure_ascii=False)}, "as": "list"}}, step]}]})


if not os.path.isfile(BIN):
    sys.exit("build first: cargo build --release")
here = tempfile.mkdtemp(prefix="zetlyn-entries-model-e2e-")
inst = spawn([BIN], cwd=here, env={**os.environ, "ZETLYN_NO_NOTIFY": "1", "ZETLYN_PORT": str(PORT), "ZETLYN_KERNEL_UI": str(PORT + 1)}, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
try:
    for _ in range(120):
        time.sleep(0.5)
        try:
            urllib.request.urlopen(U + "/api/overview", timeout=2); break
        except Exception:
            pass
    call("POST", "/api/model/pull", {"model": "builtin/qwen3-8b"})
    for _ in range(120):
        if call("GET", "/api/model").get("pull", {}).get("done"): break
        time.sleep(2)
    call("POST", "/api/model/use", {"model": "builtin/qwen3-8b"})
    # A made-up stand-in, approved by the test in its own instance.
    r = call("POST", "/api/mcp", {"name": "lists", "command": [sys.executable, FIX]})
    call("POST", "/api/mcp/lists/approve", {"effects": ["reads"]})
    mid = call("POST", "/api/mandates", {"name": "Made-up catalysts", "kind": "ongoing", "goal": "sort made-up headlines", "needs": [], "area": "default"})["id"]

    sort = {"id": "s", "type": "model_sort", "settings": {"each": "list", "show": "company, title", "labels": LABELS, "hints": HINTS, "examples": EXAMPLES}}
    flow(mid, HEADLINES, sort)
    t0 = time.time()
    items = run_and_wait(mid, 1)
    took1 = time.time() - t0
    it = items[0]
    data = item_data(mid, it)
    lst = data.get("list")
    got = {h["id"]: h.get("label") for h in lst} if isinstance(lst, list) else {}
    check("one run is one item, done", len(items) == 1 and it["status"] == "done", [(i["status"], [h.get("note") for h in history(i)]) for i in items])
    check("each headline got an allowed label, written into that headline", isinstance(lst, list) and len(lst) == 5 and all(h.get("label") in LABELS.split(", ") and h.get("label_why") for h in lst), lst)
    right = sum(got.get(k) == v for k, v in WANT.items())
    check("the labels are the expected ones (at least 4 of 5)", right >= 4, got)
    check("the headline's own fields stay", isinstance(lst, list) and all(h.get("ticker") and h.get("date") for h in lst), lst)
    note = next((h.get("note", "") for h in history(it) if h.get("block") == "s"), "")
    check("the step says what it did, by label", "5 list" in note, note)
    rec = json.load(open(os.path.join(here, "data", "step-examples.json")))
    check("its test examples ran and passed, kept for this model and instruction", len(rec) == 1 and list(rec.values())[0]["passed"] and list(rec.values())[0]["total"] == len(EXAMPLES), rec)

    t0 = time.time()
    items = run_and_wait(mid, 2)
    took2 = time.time() - t0
    rec2 = json.load(open(os.path.join(here, "data", "step-examples.json")))
    check("a second run does not run them again (faster, nothing new kept)", items[0]["status"] == "done" and len(rec2) == 1 and took2 < took1, (round(took1, 1), round(took2, 1)))

    sort2 = json.loads(json.dumps(sort))
    sort2["settings"]["hints"] = HINTS.replace("anything else", "everything else")
    flow(mid, HEADLINES, sort2)
    items = run_and_wait(mid, 3)
    rec3 = json.load(open(os.path.join(here, "data", "step-examples.json")))
    check("a changed hint runs the examples again", items[0]["status"] == "done" and len(rec3) == 2, rec3)

    bad = json.loads(json.dumps(sort)); bad["settings"]["examples"] = EXAMPLES[:2] + [{"entry": {"company": "Calder Foods", "title": "Stocks rise as inflation cools"}, "label": "deal"}]
    flow(mid, HEADLINES, bad)
    items = run_and_wait(mid, 4)
    it = items[0]
    note = next((h.get("note", "") for h in history(it) if h.get("block") == "s"), "")
    data = item_data(mid, it)
    lst = data.get("list")
    check("examples that cannot pass stop the step before it works on the list, saying which failed",
          it["status"] == "failed" and "test examples failed" in note and "expected deal" in note and not (isinstance(lst, list) and any("label" in h for h in lst)), (it["status"], note, lst))

    write = {"id": "w", "type": "model_write", "settings": {"each": "list", "show": "firma, signal, warnungen", "instructions": NOTE_RULES, "max_words": 30, "never": "du, dich, dir, dein, deine, _", "fallback": "fest"}}
    flow(mid, NAMES, write)
    items = run_and_wait(mid, 5)
    it = items[0]
    data = item_data(mid, it)
    lst = data.get("list") or []
    notes = [h.get("note", "") for h in lst]
    check("each name got a note, from the model or its fixed text, never unchecked", it["status"] == "done" and len(lst) == 2 and all(n.strip() for n in notes) and all(isinstance(h.get("text_from_model"), bool) for h in lst), lst)
    check("… each starts with its company, in German, without codes", all(n.startswith(h["firma"]) and "_" not in n for n, h in zip(notes, lst)), notes)
    print("     notes:", json.dumps([(h.get("note"), h.get("text_from_model"), h.get("text_problem")) for h in lst], ensure_ascii=False))

    flow(mid, NAMES, {"id": "w", "type": "model_write", "settings": {"each": "nothing_here", "instructions": NOTE_RULES}})
    items = run_and_wait(mid, 6)
    note = next((h.get("note", "") for h in history(items[0]) if h.get("block") == "w"), "")
    check("a list that is not there fails with a plain note", items[0]["status"] == "failed" and "no list nothing_here" in note, note)
finally:
    stop_group(inst)
    shutil.rmtree(here, ignore_errors=True)
print(f"{sum(checks)}/{len(checks)} checks passed")
sys.exit(0 if all(checks) else 1)
