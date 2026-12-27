# Install

Zetlyn installs with one command, without an administrator password. It downloads Zetlyn and the
kernable it runs on from this repository's
[releases](https://github.com/zetlynhq/zetlyn/releases), checks them against their checksums,
starts Zetlyn and opens it in your browser. There the setup gets the model (about 5 GB, once) and
walks you through the first steps.

- **Update:** run the same command again. Your data stays.
- **Start at login** is off on every system; switch it on in Settings → About.

## Mac

Requires a Mac with Apple Silicon (M1 or later) and macOS 13 or later. In Terminal:

```sh
curl -fsSL https://zetlyn.com/install.sh | sh
```

- **Where things go:** the app to `/Applications/Zetlyn.app`, or `~/Applications` without write
  access there. The working folder is `~/zetlyn`, and the log goes to `~/Library/Logs/Zetlyn`.
- **After that you need no terminal.** Open Zetlyn like any app (Spotlight: Zetlyn); it starts and
  opens in the browser.
- **Mail:** give Zetlyn (not Terminal) Full Disk Access in System Settings → Privacy & Security,
  then restart it in Settings → About. See [connections](connections.md).
- **Remove:**

  ```sh
  curl -fsSL https://zetlyn.com/install.sh | sh -s uninstall
  ```

  This removes the app and the login item. Your data stays in `~/zetlyn`.

## Linux

Requires x86_64 or arm64 with glibc 2.39 or later: Ubuntu 24.04 or newer, Debian 13, Fedora 40 or
newer, and others. The same command:

```sh
curl -fsSL https://zetlyn.com/install.sh | sh
```

- **Where things go:** the programs to `~/.local/share/zetlyn-app`, the working folder to
  `~/zetlyn`, the log to `~/.local/state/zetlyn`.
- **How it runs:** as a systemd user service (`zetlyn`). Without systemd it is started in the
  background.
- **Then** open http://127.0.0.1:7240 in your browser.
- **The model** runs on the processor, so it is slower than on a Mac. 16 GB of memory is
  recommended.
- **Mail and calendars:** the Mail and Calendar apps are a Mac's. On Linux, Zetlyn reads mail over
  IMAP or Gmail, and calendars from Google or calendar links.
- **Remove:** `curl -fsSL https://zetlyn.com/install.sh | sh -s uninstall`. Your data stays in
  `~/zetlyn`.

## Windows

Requires Windows 10 (1809 or later) or 11 on x64. Windows 11 on Arm runs it emulated. In
PowerShell:

```powershell
irm https://zetlyn.com/install.ps1 | iex
```

- **Where things go:** the programs to `%LOCALAPPDATA%\Programs\Zetlyn`, the working folder to
  `%USERPROFILE%\zetlyn`, the log to `%LOCALAPPDATA%\Zetlyn\Logs`.
- **How it runs:** Zetlyn is added to the Start menu and runs without a window (`zetlynw.exe`).
- **The model** runs on the processor, as on Linux. 16 GB of memory is recommended.
- **Mail and calendars:** as on Linux, Zetlyn reads mail over IMAP or Gmail, and calendars from
  Google or calendar links.
- **Not code-signed yet.** The copy the install command downloads gets no SmartScreen prompt.
- **Remove:**

  ```powershell
  & ([scriptblock]::Create((irm https://zetlyn.com/install.ps1))) uninstall
  ```

  Your data stays in `%USERPROFILE%\zetlyn`.

## How releases are made

A version tag starts `.github/workflows/release.yml`. It builds and tests Zetlyn on macOS, Linux
(x86_64 and arm64) and Windows (`windows.yml`), and packs it with `scripts/package.sh` or, on
Windows, in the workflow. Each package is installed and started before the release is published,
with one checksum list for all of them. After a release, `released.yml` runs the public commands
above on fresh Windows, Ubuntu and macOS machines.

Windows is built and tested on GitHub's Windows runners (`.github/workflows/windows.yml`,
`tests/windows-e2e.ps1`).
