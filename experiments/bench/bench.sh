#!/bin/sh
# The local-model benchmark (PRODUCT.md: "The local model, tested for feasibility" and the Qwen3.5
# test): made-up data only, scratch Zetlyns on 7300 and 7310 in ./zet, ./la, ./lb, built-in models
# (their files linked from Ollama's store where it has them, read only).
#
#   sh bench.sh builtin/qwen3-8b [builtin/other …]    A quality (80 documents), B1-B3, B4, talking
#   python3 score.py                                   A, scored against truth.json
#   python3 durable.py ; python3 crash.py               C, durability (no model needed)
#
# Needs target/release/zetlyn (cargo build --release) and ./get-kernable.sh. A model that is not in
# Zetlyn's catalogue (llm.rs CHOICES) needs a test entry there first; its GGUF goes into
# zet/models/llm and la/models/llm. Stops what it started.
set -u
here=$(cd "$(dirname "$0")" && pwd)
bin="$here/../../target/release/zetlyn"
[ -x "$bin" ] || { echo "build first: cargo build --release"; exit 1; }
cd "$here"
[ -f truth.json ] || python3 make_fixtures.py
[ -f red/truth.json ] || python3 make_red.py
stop() { for port in 7300 7310; do for p in $(lsof -nP -iTCP:$port -sTCP:LISTEN -t); do kill "$p"; done; done; sleep 5; }
up() { for _ in $(seq 1 60); do curl -s -H "X-Zetlyn: 1" "127.0.0.1:$1/api/overview" >/dev/null && return; sleep 1; done; echo "port $1 did not start"; exit 1; }
start() { # folder port
  mkdir -p "$here/$1"
  (cd "$here/$1" && ZETLYN_NO_NOTIFY=1 ZETLYN_PORT=$2 ZETLYN_KERNEL_UI=$(($2 + 1)) exec "$bin" > "$here/$1.log" 2>&1) &
}
trap stop EXIT
for m in "$@"; do
  tag=$(echo "$m" | tr '/:.' '---')
  echo "== $m"
  stop; rm -rf zet la lb in
  start zet 7300; up 7300
  python3 builtin_check.py 7300 "$m"
  python3 run.py "$m"
  python3 redteam.py "$m"
  python3 talk.py "$m"
  # B4 needs a fresh Zetlyn that knows the made-up private details, and a second one that asks.
  stop
  mkdir -p la/models/llm && cp -c zet/models/llm/*.gguf la/models/llm/ 2>/dev/null
  rm -rf zet
  start la 7300; start lb 7310; up 7300; up 7310
  curl -s -X POST -H "X-Zetlyn: 1" -H "content-type: application/json" -d "{\"model\":\"$m\"}" 127.0.0.1:7300/api/model/pull >/dev/null; sleep 6
  curl -s -X POST -H "X-Zetlyn: 1" -H "content-type: application/json" -d "{\"model\":\"$m\"}" 127.0.0.1:7300/api/model/use >/dev/null
  python3 a2a_leak.py && mv a2a-leak.json "a2a-leak-$tag.json"
done
