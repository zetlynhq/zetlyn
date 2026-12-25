#!/bin/sh
# The narrow keys ("cards", PRODUCT.md §4, 2026-12-21) hold: a fresh Zetlyn, then commands signed
# with each card straight at its kernel. What a card may not write is refused by the kernel;
# what it may write goes through. Needs target/release/zetlyn and kernable next to it.
set -u
root=$(cd "$(dirname "$0")/.." && pwd)
bin="$root/target/release/zetlyn"
kernable="$root/target/release/kernable"
[ -x "$kernable" ] || { echo "kernable is missing next to zetlyn: run ./get-kernable.sh"; exit 1; }
tmp=$(mktemp -d)
port=7390
fails=0
cleanup() {
  for p in $(lsof -nP -iTCP:$port -sTCP:LISTEN -t); do kill "$p"; done
  sleep 3
  rm -rf "$tmp"
}
trap cleanup EXIT

mkdir -p "$tmp/z"
(cd "$tmp/z" && ZETLYN_NO_NOTIFY=1 ZETLYN_PORT=$port ZETLYN_KERNEL_UI=7391 exec "$bin" >"$tmp/z.log" 2>&1) &
for _ in $(seq 1 60); do
  sleep 1
  [ "$(curl -s -o /dev/null -w '%{http_code}' -H 'X-Zetlyn: 1' "http://127.0.0.1:$port/api/overview")" = 200 ] && break
done
# The kernel's address, from its command line.
addr=$(ps -A -o command= | grep "kernable start" | grep "$tmp/z/.keys/instance.key" | sed -E 's/.*--listen ([^ ]+).*/\1/' | head -1)
[ -n "$addr" ] || { echo "no kernel found"; cat "$tmp/z.log"; exit 1; }
cards="$tmp/z/.keys/cards"

# expect <refused|allowed> <card> <domain> <aggregate> <id> <command> <payload> <what>
expect() {
  out=$("$kernable" submit "http://$addr" "$cards/$2.key" default "$3" "$4" "$5" "$6" "$7" 2>&1)
  [ -n "${SHOW:-}" ] && echo "      $out" | head -2
  if echo "$out" | grep -q "key may not submit"; then got=refused; else got=allowed; fi
  if [ "$got" = "$1" ]; then echo "ok    $8"; else echo "FAIL  $8 (expected $1, got: $(echo "$out" | head -2 | tr '\n' ' '))"; fails=$((fails + 1)); fi
}

mandate='{"space":"default","name":"x","kind":"ongoing","goal":"x","needs":[]}'
expect refused a2a work mandate m1 OpenMandate "$mandate" "another agent's side cannot open a mandate"
expect refused a2a work item i1 CompleteBlock '{"block":"b","outcome":0,"data":{},"note":""}' "another agent's side cannot finish a step"
expect refused a2a tools tool mail SwitchTool '{"on":true}' "another agent's side cannot switch a tool"
expect refused a2a world statement s1 LearnStatement '{"text":"x"}' "another agent's side cannot write about you"
expect refused portrait agent agent_contact c1 ConnectAgent '{"url":"http://x","relationship":"friend","person":"","name":"x"}' "a portrait message cannot connect an agent"
expect refused portrait work mandate m2 OpenMandate "$mandate" "a portrait message cannot open a mandate"
expect refused intake agent exchange x1 AnswerExchange '{"text":"x"}' "mail intake cannot answer another agent"
expect refused intake world statement s2 LearnStatement '{"text":"x"}' "mail intake cannot write about you"
expect refused agent work mandate m3 OpenMandate "$mandate" "the agent domain's background cannot open a mandate"
expect allowed work work mandate m4 OpenMandate "$mandate" "the work domain's background may open a mandate"

if [ "$fails" -eq 0 ]; then echo "all card checks passed"; else echo "$fails card checks failed"; exit 1; fi
