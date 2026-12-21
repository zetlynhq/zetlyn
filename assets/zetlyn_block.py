"""Zetlyn block helper (protocol 1). A block app only writes `handle(request)`; this runs it.

    from zetlyn_block import run

    def handle(request):
        # request: {"block", "block_type", "settings", "mandate", "kind", "data"}
        return {"outcome": "passed", "data": {...}, "note": "what happened"}

    run(handle)

Outcomes: "passed" (go on), "sorted out" (the item stops here), "failed" (with a note),
"split" with "items": [{"id": "...", "kind": "record", "data": {...}}]: each item goes on alone
into the next part of the flow (Zetlyn enters them; an item with an id seen before is skipped).

`python block.py --test` runs handle() on the requests in tests.json, without a kernel, and checks
each "expect" ({"outcome": ..., "data_has": [...]}): exit 0 when all pass.

Live, the app connects to the kernel with its own key (KERNABLE_KEY, KERNABLE_URL and
KERNABLE_SERVICE are set by Zetlyn). Its key may only listen to `BlockRequested_<its kind>` and
send `CompleteBlock`.
"""

import json
import os
import sys
import traceback

PROTOCOL = 1
OUTCOMES = {"passed": 0, "sorted out": 1, "split": 2, "failed": 3}


def _complete(request, out):
    out = out or {}
    outcome = out.get("outcome", "passed")
    if outcome not in OUTCOMES:
        return {"block": request["block"], "outcome": 3, "data": {}, "note": f"unknown outcome {outcome!r}"}
    data = dict(out.get("data") or {})
    if outcome == "split":
        data["items"] = list(out.get("items") or [])
    return {"block": request["block"], "outcome": OUTCOMES[outcome], "data": data, "note": str(out.get("note", ""))[:500]}


def _safe(handle, request):
    try:
        return _complete(request, handle(request))
    except Exception as e:  # a block's failure is reported, never crashes the app
        traceback.print_exc()
        return {"block": request["block"], "outcome": 3, "data": {}, "note": f"{type(e).__name__}: {e}"[:500]}


def _test(handle):
    here = os.path.dirname(os.path.abspath(sys.argv[0]))
    with open(os.path.join(here, "tests.json"), encoding="utf-8") as f:
        cases = json.load(f)
    failed = 0
    results = []
    for i, case in enumerate(cases):
        request = {"block": "test", "block_type": os.environ.get("ZETLYN_BLOCK_KIND", "test"), "settings": {}, "mandate": "test", "kind": "record", "data": {}}
        request.update(case.get("request") or {})
        got = _safe(handle, request)
        expect = case.get("expect") or {}
        ok = True
        if "outcome" in expect and OUTCOMES.get(expect["outcome"]) != got["outcome"]:
            ok = False
        for key in expect.get("data_has") or []:
            if key not in got["data"]:
                ok = False
        failed += 0 if ok else 1
        results.append({"case": i, "ok": ok, "got": {**got, "data": {k: (v if k != "items" else f"{len(v)} item(s)") for k, v in got["data"].items()}}})
    print(json.dumps({"protocol": PROTOCOL, "cases": len(cases), "failed": failed, "results": results}, ensure_ascii=False, indent=1, default=str)[:20000])
    sys.exit(1 if failed or not cases else 0)


def run(handle):
    if "--test" in sys.argv:
        _test(handle)
        return
    from kernable import Kernable, Rejected, domain

    kind = os.environ["ZETLYN_BLOCK_KIND"]
    zetlyn = domain("zetlyn")
    reactor = zetlyn.reactor("block-app-" + kind.replace("_", "-"))

    @reactor.on("BlockRequested_" + kind)
    def _(data, evt, ctx):
        payload = _safe(handle, data)
        try:
            ctx.submit("item", evt.aggregate_id, "CompleteBlock", payload, id=f"done-{evt.aggregate_id}-{data['block']}", wait="committed")
        except Rejected as r:
            if getattr(r, "code", "") != "not_running":  # late already, or done before a redelivery
                raise

    Kernable().app(domains=[zetlyn]).run()
