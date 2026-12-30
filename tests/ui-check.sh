#!/bin/sh
# The page's own script must parse: one syntax error (a name declared twice) stops the whole app.
# Needs node. Run before every release (the release workflow does).
set -eu
here=$(cd "$(dirname "$0")/.." && pwd)
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
python3 - "$here/ui" "$tmp/page.mjs" <<'PY'
import os, re, sys
# The page from its parts, as Zetlyn assembles it (src/uipage.rs).
ui = sys.argv[1]
s = "\n".join(open(os.path.join(ui, m.group(1)), encoding="utf-8").read().rstrip("\n") if (m := re.fullmatch(r"<!--include ([A-Za-z0-9/._-]+)-->", l)) else l for l in open(os.path.join(ui, "index.html"), encoding="utf-8").read().split("\n"))
scripts = re.findall(r'<script(?![^>]*src)[^>]*>(.*?)</script>', s, re.S)
open(sys.argv[2], "w", encoding="utf-8").write("\n;\n".join(scripts))
PY
node --check "$tmp/page.mjs" && echo "the page's script parses"
