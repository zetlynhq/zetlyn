#!/bin/sh
# Writes ui/licenses.html, the open-source notices Zetlyn shows (/licenses) and ships in each
# release: every Rust library from Cargo.lock (cargo-about, about.toml, about.hbs), plus llama.cpp
# and kernable (licenses/kernable-LICENSE.txt, a copy of kernable's LICENSE). Run after changing dependencies; the release workflow checks it is current.
set -eu
here=$(cd "$(dirname "$0")/.." && pwd)
cd "$here"
command -v cargo-about >/dev/null || { echo "notices: needs cargo-about (cargo install cargo-about)" >&2; exit 1; }
tmp=$(mktemp)
cargo about generate --locked about.hbs -o "$tmp" 2>/dev/null || { cargo about generate --locked about.hbs -o "$tmp"; exit 1; }
llama=$(ls -d "${CARGO_HOME:-$HOME/.cargo}"/registry/src/*/llama-cpp-sys-2-"$(sed -n '/^name = "llama-cpp-sys-2"/{n;s/version = "\(.*\)"/\1/p;}' Cargo.lock)" | head -1)
[ -f "$llama/llama.cpp/LICENSE" ] || { echo "notices: llama.cpp's LICENSE not found (cargo fetch first)" >&2; exit 1; }
python3 - "$tmp" "$llama/llama.cpp/LICENSE" <<'PY'
import html, sys
page, llama = sys.argv[1], sys.argv[2]
s = open(page).read()
kernable = open('licenses/kernable-LICENSE.txt').read()
for key, text in [('@@ZETLYN_LICENSE@@', open('LICENSE').read()), ('@@LLAMA_LICENSE@@', open(llama).read()), ('@@KERNABLE_LICENSE@@', kernable)]:
    s = s.replace(key, html.escape(text.strip()))
open('ui/licenses.html', 'w').write(s)
PY
rm -f "$tmp"
echo "notices: ui/licenses.html ($(grep -c '<details>' ui/licenses.html) licence texts)"
