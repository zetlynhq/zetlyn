#!/bin/sh
# Installs Zetlyn on a Mac with Apple Silicon, with the kernable it runs on:
#
#   curl -fsSL https://zetlyn.com/install.sh | sh
#
# - Puts Zetlyn.app (Zetlyn, kernable, nothing else) into /Applications, or ~/Applications if that
#   is not writable: no administrator password.
# - Makes the working folder ~/zetlyn, where your data and models stay.
# - Registers Zetlyn with macOS as your login item, off: it starts when you open the Zetlyn app,
#   or at login once you switch that on in Settings → About.
# - Starts Zetlyn and opens it in the browser; the setup there does the rest.
#
# The same command again updates Zetlyn and keeps your data. To remove it:
#   curl -fsSL https://zetlyn.com/install.sh | sh -s uninstall
#
# Settings (for testing): ZETLYN_VERSION (default: the latest release), ZETLYN_DOWNLOAD (where
# the releases lie; default GitHub), ZETLYN_APP (the app's path), ZETLYN_FOLDER (the working
# folder), ZETLYN_PORT, ZETLYN_KERNEL_UI, ZETLYN_LABEL (the login item's name), ZETLYN_OPEN=0
# (do not open the browser), ZETLYN_MIN_MEMORY_GB (default 8; GitHub's test Mac has 7), ZETLYN_SIGN
# (a signing identity on this Mac instead of ad hoc).
set -eu

REPO=https://github.com/zetlynhq/zetlyn
DOWNLOAD=${ZETLYN_DOWNLOAD:-$REPO/releases/download}
LABEL=${ZETLYN_LABEL:-com.zetlyn.zetlyn}
FOLDER=${ZETLYN_FOLDER:-$HOME/zetlyn}
PORT=${ZETLYN_PORT:-7240}
# Ad hoc unless a local signing identity is named (a build on this Mac keeps Full Disk Access).
SIGN=${ZETLYN_SIGN:--}
AGENT=$HOME/Library/LaunchAgents/$LABEL.plist
LOGS=$HOME/Library/Logs/Zetlyn
UID_=$(id -u)

say() { printf '%s\n' "$*"; }
fail() { printf '\nZetlyn was not installed: %s\n' "$*" >&2; exit 1; }

if [ -n "${ZETLYN_APP:-}" ]; then
  APP=$ZETLYN_APP
elif [ -w /Applications ]; then
  APP=/Applications/Zetlyn.app
else
  APP=$HOME/Applications/Zetlyn.app
fi

stop() {
  if launchctl print "gui/$UID_/$LABEL" >/dev/null 2>&1; then
    launchctl bootout "gui/$UID_/$LABEL" 2>/dev/null || true
    # Zetlyn finishes running work and stops its kernel; wait for the port to close.
    i=0
    while lsof -nP -iTCP:"$PORT" -sTCP:LISTEN >/dev/null 2>&1 && [ $i -lt 60 ]; do sleep 0.5; i=$((i + 1)); done
  fi
}

if [ "${1:-}" = uninstall ]; then
  say "Removing Zetlyn…"
  stop
  rm -f "$AGENT"
  [ -d "$APP" ] && rm -rf "$APP"
  say "Zetlyn is removed: the app and its login item."
  say "Your data stays in $FOLDER and the logs in $LOGS: delete them yourself if you want them gone."
  exit 0
fi

say "Installing Zetlyn"
say ""

# This Mac.
[ "$(uname -s)" = Darwin ] || fail "Zetlyn runs on a Mac for now."
[ "$(uname -m)" = arm64 ] || fail "Zetlyn needs a Mac with Apple Silicon (M1 or later): its model is too slow on an Intel Mac."
major=$(sw_vers -productVersion | cut -d. -f1)
[ "$major" -ge 13 ] || fail "Zetlyn needs macOS 13 (Ventura) or later; this Mac has $(sw_vers -productVersion)."
command -v curl >/dev/null && command -v tar >/dev/null && command -v shasum >/dev/null || fail "curl, tar or shasum is missing."
mem_gb=$(( $(sysctl -n hw.memsize) / 1073741824 ))
free_gb=$(df -g "$HOME" | awk 'NR==2 {print $4}')
say "  This Mac: Apple Silicon, macOS $(sw_vers -productVersion), $mem_gb GB memory, $free_gb GB free"
[ "$free_gb" -ge 8 ] || fail "Zetlyn and its model need about 8 GB free on this Mac; $free_gb GB are free."
[ "$mem_gb" -ge "${ZETLYN_MIN_MEMORY_GB:-8}" ] || fail "Zetlyn's model needs at least 8 GB of memory; this Mac has $mem_gb GB."
# Qwen3 8B, the one built-in model, works best with 16 GB (founder, 2026-12-22: allowed below, with this note).
[ "$mem_gb" -ge 16 ] || say "  Note: Zetlyn's language model works best with 16 GB of memory; with $mem_gb GB it may be slow."

# The working folder: empty, or one Zetlyn made before.
if [ -e "$FOLDER" ] && [ ! -f "$FOLDER/.keys/instance.key" ] && [ -n "$(ls -A "$FOLDER" 2>/dev/null)" ]; then
  fail "$FOLDER already holds other files. Move them, or choose another folder: ZETLYN_FOLDER=… before sh."
fi

# The port, unless it is this Zetlyn's own.
if lsof -nP -iTCP:"$PORT" -sTCP:LISTEN >/dev/null 2>&1 && ! launchctl print "gui/$UID_/$LABEL" >/dev/null 2>&1; then
  fail "another program uses port $PORT (another Zetlyn?). Stop it, or choose another port: ZETLYN_PORT=… before sh."
fi

# The release: the latest, unless one is named.
if [ -n "${ZETLYN_VERSION:-}" ]; then
  version=${ZETLYN_VERSION#v}
else
  latest=$(curl -fsSLI -o /dev/null -w '%{url_effective}' "$REPO/releases/latest") || fail "cannot reach GitHub."
  version=${latest##*/v}
  case "$version" in *[!0-9.a-z-]* | "") fail "found no release of Zetlyn on GitHub." ;; esac
fi
name=zetlyn-$version-aarch64-apple-darwin
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

say "  Downloading Zetlyn $version (with kernable)…"
curl -fSL --progress-bar "$DOWNLOAD/v$version/$name.tar.gz" -o "$tmp/$name.tar.gz" || fail "cannot download $name.tar.gz."
curl -fsSL "$DOWNLOAD/v$version/SHA256SUMS" -o "$tmp/SHA256SUMS" || fail "cannot download the checksums of the release."
want=$(grep " $name.tar.gz\$" "$tmp/SHA256SUMS" | cut -d' ' -f1)
got=$(shasum -a 256 "$tmp/$name.tar.gz" | cut -d' ' -f1)
[ -n "$want" ] && [ "$want" = "$got" ] || fail "the download does not match the release's checksum: nothing was changed."
say "  Checked: the download matches the release's checksum"
tar -xzf "$tmp/$name.tar.gz" -C "$tmp"
src=$tmp/$name
[ -x "$src/zetlyn" ] && [ -x "$src/kernable" ] || fail "the release is incomplete."

# Stop a running Zetlyn (an update): it finishes running work first.
start_at_login=false
if [ -f "$AGENT" ] && [ "$(plutil -extract RunAtLoad raw -o - "$AGENT" 2>/dev/null)" = true ]; then start_at_login=true; fi
stop

# The app: Zetlyn and kernable side by side (Zetlyn finds kernable next to itself).
rm -rf "$APP.new"
mkdir -p "$APP.new/Contents/MacOS" "$APP.new/Contents/Resources"
cp "$src/zetlyn" "$src/kernable" "$APP.new/Contents/MacOS/"
[ -f "$src/Zetlyn.icns" ] && cp "$src/Zetlyn.icns" "$APP.new/Contents/Resources/"
for f in LICENSE THIRD-PARTY-NOTICES.html; do [ -f "$src/$f" ] && cp "$src/$f" "$APP.new/Contents/Resources/"; done
cat > "$APP.new/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>CFBundleName</key><string>Zetlyn</string>
  <key>CFBundleDisplayName</key><string>Zetlyn</string>
  <key>CFBundleIdentifier</key><string>$LABEL</string>
  <key>CFBundleExecutable</key><string>zetlyn</string>
  <key>CFBundleIconFile</key><string>Zetlyn</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$version</string>
  <key>CFBundleVersion</key><string>$version</string>
  <key>LSMinimumSystemVersion</key><string>13.0</string>
  <key>LSUIElement</key><true/>
</dict></plist>
PLIST
# Signed on this Mac (ad hoc, no Apple account), so macOS knows the app by its name and can give
# Full Disk Access to Zetlyn itself.
codesign --force --sign "$SIGN" "$APP.new/Contents/MacOS/kernable" >/dev/null 2>&1 || true
codesign --force --sign "$SIGN" "$APP.new" >/dev/null 2>&1 || fail "cannot sign the app on this Mac."
mkdir -p "$(dirname "$APP")"
rm -rf "$APP"
mv "$APP.new" "$APP"
say "  App: $APP"

# The working folder and the login item.
mkdir -p "$FOLDER" "$LOGS" "$(dirname "$AGENT")"
env_extra=""
[ "$PORT" != 7240 ] && env_extra="$env_extra<key>ZETLYN_PORT</key><string>$PORT</string>"
[ -n "${ZETLYN_KERNEL_UI:-}" ] && env_extra="$env_extra<key>ZETLYN_KERNEL_UI</key><string>$ZETLYN_KERNEL_UI</string>"
cat > "$AGENT" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>Label</key><string>$LABEL</string>
  <key>ProgramArguments</key><array><string>$APP/Contents/MacOS/zetlyn</string><string>serve</string></array>
  <key>WorkingDirectory</key><string>$FOLDER</string>
  <key>RunAtLoad</key><$start_at_login/>
  <key>KeepAlive</key><false/>
  <key>ProcessType</key><string>Interactive</string>
  <key>EnvironmentVariables</key><dict><key>ZETLYN_LAUNCH_AGENT</key><string>$AGENT</string>$env_extra</dict>
  <key>StandardOutPath</key><string>$LOGS/zetlyn.log</string>
  <key>StandardErrorPath</key><string>$LOGS/zetlyn.log</string>
</dict></plist>
PLIST
plutil -lint "$AGENT" >/dev/null || fail "the login item came out wrong: $AGENT"
launchctl bootstrap "gui/$UID_" "$AGENT" || fail "macOS did not take Zetlyn's login item."
launchctl kickstart "gui/$UID_/$LABEL" || fail "macOS did not start Zetlyn."
say "  Working folder: $FOLDER"
say "  Start at login: $( [ "$start_at_login" = true ] && echo on || echo 'off (switch it on in Settings → About)')"

# Wait for Zetlyn, then open it.
i=0
until curl -fs -o /dev/null "http://127.0.0.1:$PORT/api/overview"; do
  i=$((i + 1))
  [ $i -lt 120 ] || fail "Zetlyn did not start. What it wrote: $LOGS/zetlyn.log"
  sleep 0.5
done
say ""
say "Zetlyn $version is running: http://127.0.0.1:$PORT"
say "Next time, open the Zetlyn app (Spotlight: Zetlyn)."
if [ "${ZETLYN_OPEN:-1}" != 0 ]; then
  open "http://127.0.0.1:$PORT/"
  say "The setup continues in your browser."
fi
