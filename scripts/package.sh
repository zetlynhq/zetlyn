#!/bin/sh
# Packs a built Zetlyn for install.sh: dist/zetlyn-<version>-aarch64-apple-darwin.tar.gz and
# dist/SHA256SUMS. The archive holds zetlyn, the kernable it is built for (get-kernable.sh,
# checked against kernable's checksums), the app icon, the license and the open-source notices. Run after
# `cargo build --release`, on an Apple Silicon Mac (the release workflow does the same).
set -eu
here=$(cd "$(dirname "$0")/.." && pwd)
cd "$here"
# The version built (ZETLYN_BUILD_VERSION, a local build of the next release), else Cargo.toml's.
version=${ZETLYN_BUILD_VERSION:-$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)}
name=zetlyn-$version-aarch64-apple-darwin
[ -x target/release/zetlyn ] || { echo "package: build first (cargo build --release)" >&2; exit 1; }
[ "$(lipo -archs target/release/zetlyn)" = arm64 ] || { echo "package: target/release/zetlyn is not for Apple Silicon" >&2; exit 1; }

rm -rf dist && mkdir -p "dist/$name"
cp target/release/zetlyn LICENSE "dist/$name/"
cp ui/licenses.html "dist/$name/THIRD-PARTY-NOTICES.html"
./get-kernable.sh "dist/$name"

# The app icon from assets/mark.png.
set_dir=$(mktemp -d)/Zetlyn.iconset
mkdir -p "$set_dir"
for s in 16 32 128 256 512; do
  sips -z $s $s assets/mark.png --out "$set_dir/icon_${s}x${s}.png" >/dev/null
  d=$((s * 2)); [ $d -le 512 ] && sips -z $d $d assets/mark.png --out "$set_dir/icon_${s}x${s}@2x.png" >/dev/null
done
iconutil -c icns "$set_dir" -o "dist/$name/Zetlyn.icns"

tar -czf "dist/$name.tar.gz" -C dist "$name"
(cd dist && shasum -a 256 "$name.tar.gz" > SHA256SUMS)
cp install.sh dist/install.sh
rm -rf "dist/$name"
echo "packed dist/$name.tar.gz ($(du -h "dist/$name.tar.gz" | cut -f1)), dist/SHA256SUMS, dist/install.sh"
