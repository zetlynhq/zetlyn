#!/bin/sh
# The page's own script must parse: one syntax error (a name declared twice) stops the whole app.
# Needs node. Run before every release (the release workflow does).
set -eu
here=$(cd "$(dirname "$0")/.." && pwd)
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
python3 - "$here/ui/index.html" "$tmp/page.mjs" <<'PY'
import re, sys
s = open(sys.argv[1], encoding="utf-8").read()
scripts = re.findall(r'<script(?![^>]*src)[^>]*>(.*?)</script>', s, re.S)
open(sys.argv[2], "w", encoding="utf-8").write("\n;\n".join(scripts))
PY
node --check "$tmp/page.mjs" && echo "the page's script parses"
