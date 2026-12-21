#!/bin/sh
# Puts the kernable kernel Zetlyn is built for next to Zetlyn's executable, so Zetlyn needs no
# kernable installed: the official release from kernable.com, checked against the checksums below.
#
#   ./get-kernable.sh               into target/release/ (next to target/release/zetlyn)
#   ./get-kernable.sh <folder>      into another folder (e.g. an app bundle's Contents/MacOS)
#
# Does nothing when the right version is there already.
set -eu

VERSION=0.6.0
# SHA-256 of the release archives (https://kernable.com/download/0.6.0/SHA256SUMS, 2026-12-18).
sum_of() {
  case "$1" in
    kernable-0.6.0-aarch64-apple-darwin.tar.gz) echo 3b0f4816af7f5afcb83c6808c186157d4a8443fa830445baca98200d6d687fc4 ;;
    kernable-0.6.0-x86_64-apple-darwin.tar.gz) echo 8ce5701da32e88ad2df6b6cf2b3f7b147d688afea76f5c0efeb1869244c7e6c2 ;;
    kernable-0.6.0-aarch64-unknown-linux-gnu.tar.gz) echo 2d15f20669c4a09ac876da0c912efc0a9d8985f1aa3335f814d83242b076cd95 ;;
    kernable-0.6.0-x86_64-unknown-linux-gnu.tar.gz) echo 57a1f9ae3f9cf3e8ae1167e56c1ef105f87f77a8d40a2a5e378c40bee8e20c82 ;;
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
