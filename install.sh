#!/bin/sh
# Installs Zetlyn on a Mac with Apple Silicon or on Linux (x86_64 or arm64, glibc), with the kernable
# it runs on:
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
# On Linux: Zetlyn and kernable go to ~/.local/share/zetlyn-app, a systemd user service (zetlyn,
# not started at login until you switch that on in Settings → About) runs it in ~/zetlyn, its log
# goes to ~/.local/state/zetlyn; without systemd it is started in the background. The language model
# runs on the processor there: slower than on a Mac.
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
OS=$(uname -s)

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

# ---------- Linux ----------
if [ "$OS" = Linux ]; then
  APPDIR=${ZETLYN_APP:-${XDG_DATA_HOME:-$HOME/.local/share}/zetlyn-app}
  LOGS=${XDG_STATE_HOME:-$HOME/.local/state}/zetlyn
  UNITDIR=${XDG_CONFIG_HOME:-$HOME/.config}/systemd/user
  UNIT=zetlyn.service
  has_systemd() { command -v systemctl >/dev/null 2>&1 && systemctl --user show-environment >/dev/null 2>&1; }
  up() { curl -fs -o /dev/null "http://127.0.0.1:$PORT/api/overview"; }
  lstop() {
    if has_systemd && systemctl --user is-active --quiet "$UNIT"; then systemctl --user stop "$UNIT" || true; fi
    if [ -f "$LOGS/zetlyn.pid" ]; then kill "$(cat "$LOGS/zetlyn.pid")" 2>/dev/null || true; rm -f "$LOGS/zetlyn.pid"; fi
    i=0
    while up && [ $i -lt 60 ]; do sleep 0.5; i=$((i + 1)); done
  }
  if [ "${1:-}" = uninstall ]; then
    say "Removing Zetlyn…"
    lstop
    if has_systemd; then systemctl --user disable "$UNIT" >/dev/null 2>&1 || true; fi
    rm -f "$UNITDIR/$UNIT"
    has_systemd && systemctl --user daemon-reload || true
    rm -rf "$APPDIR"
    say "Zetlyn is removed: the program and its service."
    say "Your data stays in $FOLDER and the log in $LOGS: delete them yourself if you want them gone."
    exit 0
  fi
  say "Installing Zetlyn"
  say ""
  case "$(uname -m)" in
    x86_64 | amd64) arch=x86_64 ;;
    aarch64 | arm64) arch=aarch64 ;;
    *) fail "Zetlyn runs on x86_64 and arm64; this computer is $(uname -m)." ;;
  esac
  ldd --version 2>&1 | grep -qi musl && fail "Zetlyn needs a Linux with glibc (Debian, Ubuntu, Fedora, …), not musl (Alpine)."
  command -v curl >/dev/null && command -v tar >/dev/null && command -v sha256sum >/dev/null || fail "curl, tar or sha256sum is missing."
  mem_gb=$(( ($(awk '/^MemTotal:/ {print $2}' /proc/meminfo) + 524288) / 1048576 ))
  free_gb=$(df -Pk "$HOME" | awk 'NR==2 {print int($4 / 1048576)}')
  say "  This computer: Linux $arch, $mem_gb GB memory, $free_gb GB free"
  [ "$free_gb" -ge 8 ] || fail "Zetlyn and its model need about 8 GB free; $free_gb GB are free."
  [ "$mem_gb" -ge "${ZETLYN_MIN_MEMORY_GB:-8}" ] || fail "Zetlyn's model needs at least 8 GB of memory; this computer has $mem_gb GB."
  say "  Note: on Linux the language model runs on the processor: slower than on a Mac (16 GB memory recommended)."
  if [ -e "$FOLDER" ] && [ ! -f "$FOLDER/.keys/instance.key" ] && [ -n "$(ls -A "$FOLDER" 2>/dev/null)" ]; then
    fail "$FOLDER already holds other files. Move them, or choose another folder: ZETLYN_FOLDER=… before sh."
  fi
  if up && ! { has_systemd && systemctl --user is-active --quiet "$UNIT"; } && [ ! -f "$LOGS/zetlyn.pid" ]; then
    fail "another program uses port $PORT (another Zetlyn?). Stop it, or choose another port: ZETLYN_PORT=… before sh."
  fi
  if [ -n "${ZETLYN_VERSION:-}" ]; then
    version=${ZETLYN_VERSION#v}
  else
    latest=$(curl -fsSLI -o /dev/null -w '%{url_effective}' "$REPO/releases/latest") || fail "cannot reach GitHub."
    version=${latest##*/v}
    case "$version" in *[!0-9.a-z-]* | "") fail "found no release of Zetlyn on GitHub." ;; esac
  fi
  name=zetlyn-$version-$arch-unknown-linux-gnu
  tmp=$(mktemp -d)
  trap 'rm -rf "$tmp"' EXIT
  say "  Downloading Zetlyn $version (with kernable)…"
  curl -fSL --progress-bar "$DOWNLOAD/v$version/$name.tar.gz" -o "$tmp/$name.tar.gz" || fail "cannot download $name.tar.gz (is there a Linux build of $version?)."
  curl -fsSL "$DOWNLOAD/v$version/SHA256SUMS" -o "$tmp/SHA256SUMS" || fail "cannot download the checksums of the release."
  want=$(grep " $name.tar.gz\$" "$tmp/SHA256SUMS" | cut -d' ' -f1)
  got=$(sha256sum "$tmp/$name.tar.gz" | cut -d' ' -f1)
  [ -n "$want" ] && [ "$want" = "$got" ] || fail "the download does not match the release's checksum: nothing was changed."
  say "  Checked: the download matches the release's checksum"
  tar -xzf "$tmp/$name.tar.gz" -C "$tmp"
  src=$tmp/$name
  [ -x "$src/zetlyn" ] && [ -x "$src/kernable" ] || fail "the release is incomplete."
  "$src/zetlyn" --version >/dev/null 2>&1 || fail "this Linux cannot run Zetlyn's program (too old a glibc or C++ library?): $("$src/zetlyn" --version 2>&1 | head -1)"
  enabled=false
  if has_systemd && systemctl --user is-enabled --quiet "$UNIT" 2>/dev/null; then enabled=true; fi
  lstop
  rm -rf "$APPDIR.new"
  mkdir -p "$APPDIR.new"
  cp "$src/zetlyn" "$src/kernable" "$APPDIR.new/"
  for f in LICENSE THIRD-PARTY-NOTICES.html; do [ -f "$src/$f" ] && cp "$src/$f" "$APPDIR.new/"; done
  rm -rf "$APPDIR"
  mv "$APPDIR.new" "$APPDIR"
  mkdir -p "$FOLDER" "$LOGS"
  say "  Program: $APPDIR"
  if has_systemd; then
    mkdir -p "$UNITDIR"
    {
      printf '[Unit]\nDescription=Zetlyn, your personal agent\n\n[Service]\n'
      printf 'ExecStart=%s/zetlyn serve\nWorkingDirectory=%s\n' "$APPDIR" "$FOLDER"
      printf 'Environment=ZETLYN_SYSTEMD_UNIT=%s\n' "$UNIT"
      [ "$PORT" != 7240 ] && printf 'Environment=ZETLYN_PORT=%s\n' "$PORT"
      [ -n "${ZETLYN_KERNEL_UI:-}" ] && printf 'Environment=ZETLYN_KERNEL_UI=%s\n' "$ZETLYN_KERNEL_UI"
      printf 'KillSignal=SIGTERM\nTimeoutStopSec=60\nStandardOutput=append:%s/zetlyn.log\nStandardError=append:%s/zetlyn.log\n\n[Install]\nWantedBy=default.target\n' "$LOGS" "$LOGS"
    } > "$UNITDIR/$UNIT"
    systemctl --user daemon-reload || fail "systemd did not read Zetlyn's service."
    [ "$enabled" = true ] && systemctl --user enable "$UNIT" >/dev/null 2>&1
    systemctl --user start "$UNIT" || fail "systemd did not start Zetlyn. What it wrote: $LOGS/zetlyn.log"
    say "  Service: $UNITDIR/$UNIT"
    say "  Start at login: $( [ "$enabled" = true ] && echo on || echo 'off (switch it on in Settings → About)')"
  else
    (cd "$FOLDER" && ZETLYN_PORT=$PORT nohup "$APPDIR/zetlyn" serve >> "$LOGS/zetlyn.log" 2>&1 & echo $! > "$LOGS/zetlyn.pid")
    say "  Started in the background (no systemd user session here): run the same command again to start it after a restart."
  fi
  say "  Working folder: $FOLDER"
  i=0
  until up; do
    i=$((i + 1))
    [ $i -lt 120 ] || fail "Zetlyn did not start. What it wrote: $LOGS/zetlyn.log"
    sleep 0.5
  done
  say ""
  say "Zetlyn $version is running: http://127.0.0.1:$PORT"
  if [ "${ZETLYN_OPEN:-1}" != 0 ] && command -v xdg-open >/dev/null 2>&1 && { [ -n "${DISPLAY:-}" ] || [ -n "${WAYLAND_DISPLAY:-}" ]; }; then
    xdg-open "http://127.0.0.1:$PORT/" >/dev/null 2>&1 || true
    say "The setup continues in your browser."
  else
    say "Open it in your browser to set it up."
  fi
  exit 0
fi

# ---------- macOS ----------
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
[ "$OS" = Darwin ] || fail "Zetlyn runs on a Mac or on Linux; this computer runs $OS."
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
