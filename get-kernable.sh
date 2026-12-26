#!/bin/sh
# Puts the kernable kernel Zetlyn is built for next to Zetlyn's executable, so Zetlyn needs no
# kernable installed: the official release from kernable.com, checked against the checksums below.
#
#   ./get-kernable.sh               into target/release/ (next to target/release/zetlyn)
#   ./get-kernable.sh <folder>      into another folder (e.g. an app bundle's Contents/MacOS)
#
# Does nothing when the right version is there already.
set -eu

VERSION=0.7.0
# SHA-256 of the release archives (https://kernable.com/download/0.7.0/SHA256SUMS, 2026-12-26).
sum_of() {
  case "$1" in
    kernable-0.7.0-aarch64-apple-darwin.tar.gz) echo 7f9e7f98dc529c61bf824ee4386508c39dfd14537f06afc7feb4e3a7f9b5ca9d ;;
    kernable-0.7.0-x86_64-apple-darwin.tar.gz) echo 9994ebe4f0fa51dae2b81a77f7d2fa5bbb1bef7b8daea5a7ca72088ae81e3a9b ;;
    kernable-0.7.0-aarch64-unknown-linux-gnu.tar.gz) echo cab3ad2728b28977542a8854186c848255e1dee23c7036a163990b2f8b90eb07 ;;
    kernable-0.7.0-x86_64-unknown-linux-gnu.tar.gz) echo 675a033ba64a0bf8197299c808a231e66247f416100ca0fc5fed67887e4b64fb ;;
    kernable-0.7.0-x86_64-pc-windows-msvc.zip) echo 5a91974f24b497c279a1749fb4a21bc023e96b3964a9fe316cdfbd7dd6c0c9cf ;;
  esac
}

fail() { echo "get-kernable: $*" >&2; exit 1; }

here=$(cd "$(dirname "$0")" && pwd)
dest=${1:-$here/target/release}

if [ -x "$dest/kernable" ] && "$dest/kernable" --version 2>/dev/null | grep -q "^kernable $VERSION "; then
  exit 0
fi

case "$(uname -s)" in
  Darwin) os=apple-darwin ;;
  Linux) os=unknown-linux-gnu ;;
  *) fail "no kernable release for $(uname -s)" ;;
esac
case "$(uname -m)" in
  x86_64 | amd64) arch=x86_64 ;;
  arm64 | aarch64) arch=aarch64 ;;
  *) fail "no kernable release for $(uname -m)" ;;
esac
name=kernable-$VERSION-$arch-$os
want=$(sum_of "$name.tar.gz")
[ -n "$want" ] || fail "no checksum for $name.tar.gz"

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
echo "getting kernable $VERSION ($arch-$os)…"
curl -fsSL "https://kernable.com/download/$VERSION/$name.tar.gz" -o "$tmp/$name.tar.gz" || fail "cannot download $name.tar.gz"
got=$(shasum -a 256 "$tmp/$name.tar.gz" 2>/dev/null || sha256sum "$tmp/$name.tar.gz")
got=${got%% *}
[ "$got" = "$want" ] || fail "$name.tar.gz does not match its checksum: not used"
tar -xzf "$tmp/$name.tar.gz" -C "$tmp"
mkdir -p "$dest"
install -m 755 "$tmp/$name/kernable" "$dest/kernable"
echo "kernable $VERSION is next to Zetlyn: $dest/kernable"
