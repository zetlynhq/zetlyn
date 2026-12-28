#!/bin/sh
# Packs a built Zetlyn for install.sh: dist/zetlyn-<version>-aarch64-apple-darwin.tar.gz (on a Mac)
# or dist/zetlyn-<version>-<x86_64|aarch64>-unknown-linux-gnu.tar.gz (on Linux), and
# dist/SHA256SUMS. The archive holds zetlyn, the kernable it is built for (get-kernable.sh,
# checked against kernable's checksums), the app icon, the license and the open-source notices; on a
# Mac also dist/Zetlyn-<version>.dmg, the app to drag into Applications. Run after
# `cargo build --release`, on an Apple Silicon Mac (the release workflow does the same).
set -eu
here=$(cd "$(dirname "$0")/.." && pwd)
cd "$here"
# The version built (ZETLYN_BUILD_VERSION, a local build of the next release), else Cargo.toml's.
version=${ZETLYN_BUILD_VERSION:-$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)}
[ -x target/release/zetlyn ] || { echo "package: build first (cargo build --release)" >&2; exit 1; }
if [ "$(uname -s)" = Linux ]; then
  case "$(uname -m)" in x86_64 | amd64) arch=x86_64 ;; aarch64 | arm64) arch=aarch64 ;; *) echo "package: no Linux build for $(uname -m)" >&2; exit 1 ;; esac
  name=zetlyn-$version-$arch-unknown-linux-gnu
else
  name=zetlyn-$version-aarch64-apple-darwin
  [ "$(lipo -archs target/release/zetlyn)" = arm64 ] || { echo "package: target/release/zetlyn is not for Apple Silicon" >&2; exit 1; }
fi

rm -rf dist && mkdir -p "dist/$name"
cp target/release/zetlyn LICENSE "dist/$name/"
cp ui/licenses.html "dist/$name/THIRD-PARTY-NOTICES.html"
./get-kernable.sh "dist/$name"

# The app icon from assets/mark.png (a Mac's app only).
if [ "$(uname -s)" != Linux ]; then
set_dir=$(mktemp -d)/Zetlyn.iconset
mkdir -p "$set_dir"
for s in 16 32 128 256 512; do
  sips -z $s $s assets/mark.png --out "$set_dir/icon_${s}x${s}.png" >/dev/null
  d=$((s * 2)); [ $d -le 512 ] && sips -z $d $d assets/mark.png --out "$set_dir/icon_${s}x${s}@2x.png" >/dev/null
done
iconutil -c icns "$set_dir" -o "dist/$name/Zetlyn.icns"
fi

tar -czf "dist/$name.tar.gz" -C dist "$name"
if command -v sha256sum >/dev/null 2>&1; then (cd dist && sha256sum "$name.tar.gz" > SHA256SUMS); else (cd dist && shasum -a 256 "$name.tar.gz" > SHA256SUMS); fi

# A Mac: also the app to drag into Applications (MILESTONE M1 1.4), on a disk image with a link to
# Applications. Signed ad hoc only (signing later, as decided): macOS asks once, under Privacy &
# Security → Open Anyway. At its first opening the app makes its working folder and login item.
if [ "$(uname -s)" != Linux ]; then
  stage=$(mktemp -d)/Zetlyn
  app=$stage/Zetlyn.app
  mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
  cp "dist/$name/zetlyn" "dist/$name/kernable" "$app/Contents/MacOS/"
  cp "dist/$name/Zetlyn.icns" "dist/$name/LICENSE" "dist/$name/THIRD-PARTY-NOTICES.html" "$app/Contents/Resources/"
  cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>CFBundleName</key><string>Zetlyn</string>
  <key>CFBundleDisplayName</key><string>Zetlyn</string>
  <key>CFBundleIdentifier</key><string>com.zetlyn.zetlyn</string>
  <key>CFBundleExecutable</key><string>zetlyn</string>
  <key>CFBundleIconFile</key><string>Zetlyn</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$version</string>
  <key>CFBundleVersion</key><string>$version</string>
  <key>LSMinimumSystemVersion</key><string>13.0</string>
  <key>LSUIElement</key><true/>
</dict></plist>
PLIST
  plutil -lint "$app/Contents/Info.plist" >/dev/null
  codesign --force --sign - "$app/Contents/MacOS/kernable" >/dev/null
  codesign --force --sign - "$app" >/dev/null 2>&1
  ln -s /Applications "$stage/Applications"
  hdiutil create -quiet -volname Zetlyn -srcfolder "$stage" -ov -format UDZO "dist/Zetlyn-$version.dmg"
  rm -rf "$(dirname "$stage")"
  (cd dist && shasum -a 256 "Zetlyn-$version.dmg" >> SHA256SUMS)
fi
cp install.sh dist/install.sh
rm -rf "dist/$name"
echo "packed dist/$name.tar.gz ($(du -h "dist/$name.tar.gz" | cut -f1)), dist/SHA256SUMS, dist/install.sh$( [ -f "dist/Zetlyn-$version.dmg" ] && echo ", dist/Zetlyn-$version.dmg" )"
