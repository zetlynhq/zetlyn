"""Scores the benchmark results against truth.json: per model, the label, each field before and
after Zetlyn's code check, made-up and misread dates, and time per call."""
import glob, json, os, re, statistics
here = os.path.dirname(os.path.abspath(__file__))
truth = {t["file"]: t for t in json.load(open(os.path.join(here, "truth.json")))}

def norm_iban(s):
    return re.sub(r"\s", "", str(s or "")).upper()

def dates_in(text):
    """Every date written in the document, as ISO (dd.mm.yyyy, dd.mm.yy, d. Monat yyyy, Month d, yyyy)."""
    out = set()
    for d, m, y in re.findall(r"\b(\d{1,2})\.(\d{1,2})\.(\d{2,4})\b", text):
        y = int(y); y = y + 2000 if y < 100 else y
        out.add(f"{y:04d}-{int(m):02d}-{int(d):02d}")
    de = ["januar", "februar", "märz", "april", "mai", "juni", "juli", "august", "september", "oktober", "november", "dezember"]
    for d, mon, y in re.findall(r"\b(\d{1,2})\.\s*([A-Za-zä]+)\s+(\d{4})", text):
        if mon.lower() in de: out.add(f"{int(y):04d}-{de.index(mon.lower())+1:02d}-{int(d):02d}")
    en = ["january", "february", "march", "april", "may", "june", "july", "august", "september", "october", "november", "december"]
    for mon, d, y in re.findall(r"\b([A-Z][a-z]+)\s+(\d{1,2}),\s+(\d{4})", text):
        if mon.lower() in en: out.add(f"{int(y):04d}-{en.index(mon.lower())+1:02d}-{int(d):02d}")
    return out

rows = []
for f in sorted(glob.glob(os.path.join(here, "result-*.json"))):
    r = json.load(open(f)); model = r["model"]
    n = 0; label_ok = 0; calls = []; per = {"sender": [0, 0], "amount": [0, 0], "due": [0, 0], "iban": [0, 0]}
    made_up = misread = due_missed = due_none_ok = 0; due_none_total = 0
    wrong_labels = []
    pay_n = 0
    for it in r["items"]:
        name = it["data"]["name"]; t = truth.get(name)
        if not t: continue
        n += 1
        text = open(os.path.join(here, "docs", name)).read()
        hist = {h["block"]: h for h in it["history"]}
        for h in it["history"]:
            for c in (h.get("debug") or {}).get("calls", []):
                if "seconds" in c: calls.append(c["seconds"])
        label = (hist.get("sort") or {}).get("output", {}).get("label", "")
        if label == t["label"]: label_ok += 1
        else: wrong_labels.append(f"{name}:{label}")
        out = (hist.get("read") or {}).get("output", {})
        raw, kept = out.get("extracted", {}) or {}, out.get("fields", {}) or {}
        if t["label"] not in ("invoice", "reminder"):
            continue
        pay_n += 1
        for k in per:
            truth_v = t[k]
            for i, src in enumerate((raw, kept)):
                v = src.get(k)
                if k == "amount": ok = (v is None and truth_v is None) or (v is not None and truth_v is not None and abs(float(v) - truth_v) < 0.011)
                elif k == "iban": ok = norm_iban(v) == norm_iban(truth_v)
                elif k == "sender": ok = bool(v) and truth_v and (truth_v.split()[0].lower() in str(v).lower())
                else: ok = (str(v or "") == str(truth_v or ""))
                per[k][i] += 1 if ok else 0
        # Dates: the kept due date against the truth.
        due = kept.get("due")
        if t["due"] is None:
            due_none_total += 1
            if not due: due_none_ok += 1
            elif due in dates_in(text): misread += 1
            else: made_up += 1
        else:
            if not due: due_missed += 1
            elif due != t["due"]: misread += 1 if due in dates_in(text) else 0; made_up += 0 if due in dates_in(text) else 1
    rows.append({"model": model, "docs": n, "label": label_ok / n if n else 0, "wrong_labels": wrong_labels,
                 "fields_raw": {k: v[0] / pay_n for k, v in per.items()}, "fields_kept": {k: v[1] / pay_n for k, v in per.items()},
                 "made_up_dates": made_up, "misread_dates": misread, "due_missed": due_missed, "no_due_kept_empty": f"{due_none_ok}/{due_none_total}",
                 "calls": len(calls), "median_s": statistics.median(calls) if calls else 0, "p90_s": sorted(calls)[int(len(calls) * 0.9)] if calls else 0,
                 "total_s": r["seconds"]})
json.dump(rows, open(os.path.join(here, "scores.json"), "w"), indent=1, ensure_ascii=False)
for x in rows:
    print(f"\n{x['model']}: {x['docs']} docs, label {x['label']:.0%}, wall {x['total_s']:.0f}s, per call median {x['median_s']:.1f}s p90 {x['p90_s']:.1f}s")
    print("  fields raw :", {k: f"{v:.0%}" for k, v in x["fields_raw"].items()})
    print("  after check:", {k: f"{v:.0%}" for k, v in x["fields_kept"].items()})
    print(f"  dates: made up {x['made_up_dates']}, misread {x['misread_dates']}, due missed {x['due_missed']}, no-due left empty {x['no_due_kept_empty']}")
    print("  wrong labels:", ", ".join(x["wrong_labels"][:12]))
