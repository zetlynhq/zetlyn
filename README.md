# Zetlyn

**Your life, less work.** The open-source personal agent that manages your tasks, automates your
routines and represents you — on your behalf, under your control.

> **Pre-alpha.** It runs and is tested, but it is not ready for everyday use: formats still
> change without migration. It runs on Macs with Apple Silicon, on Linux (x86_64 and arm64) and on
> Windows 10 and 11 (x64).
> MIT licensed. Website: [zetlyn.com](https://zetlyn.com) · How it fits together:
> [ARCHITECTURE.md](ARCHITECTURE.md).

Your personal agent: you hand it work as **mandates** (they live in **areas of life**: Personal,
Family, a company, a goal); it reads through **connections** (Mail and Calendar on a Mac, Gmail and
Google Calendar, mail accounts over IMAP with an app password, calendar links; as many as you like, read-only), keeps a model of **your world**, shows on **Today** only what needs you,
and talks to other people's agents over **A2A**, with your consent first. See [PRODUCT.md](PRODUCT.md): vision, rules, decisions, how it works, where it stands and how it got here, and in its appendix the concept as people see it (the same text as the app's page "How Zetlyn works"); [USE-CASES.md](USE-CASES.md): the real cases, with checks.

Zetlyn runs on [kernable](https://kernable.com) and uses it unchanged.

## Install

On a Mac with Apple Silicon (M1 or later) and macOS 13 or later, open Terminal and paste:

```sh
curl -fsSL https://zetlyn.com/install.sh | sh
```

It downloads Zetlyn and the kernable it runs on (one archive of about 40 MB from this
repository's releases, checked against its checksum) and puts them into `/Applications/Zetlyn.app`
(or `~/Applications` without write access there; no administrator password). It makes the working
folder `~/zetlyn`, registers Zetlyn with macOS as a login item, starts it and opens it in your
browser, where the setup gets the model (about 5 GB, once) and guides you through the first steps.
After that you need no terminal:

- **Open Zetlyn** like any app (Spotlight: Zetlyn); it starts and opens in the browser.
- **Start at login** is off; switch it on in Settings → About.
- **Mail**: give Zetlyn (not Terminal) Full Disk Access in System Settings → Privacy & Security,
  then restart it in Settings → About.
- **Update**: run the same command again; your data stays.
- **Remove**: `curl -fsSL https://zetlyn.com/install.sh | sh -s uninstall` removes the app and the
  login item; your data stays in `~/Zetlyn`, the log in `~/Library/Logs/Zetlyn`.

### On Linux

On Linux with glibc 2.39 or later (Ubuntu 24.04 or newer, Debian 13, Fedora 40 or newer, …), x86_64
or arm64, the same command:

```sh
curl -fsSL https://zetlyn.com/install.sh | sh
```

It puts Zetlyn and kernable into `~/.local/share/zetlyn-app`, makes the working folder `~/zetlyn`,
and runs Zetlyn as a systemd user service (`zetlyn`; start at login off until you switch it on in
Settings → About; without systemd it is started in the background). The log goes to
`~/.local/state/zetlyn`. Then open http://127.0.0.1:7240 in your browser. The language model runs on
the processor there: slower than on a Mac; 16 GB memory recommended. The Mail and Calendar apps are a
Mac's: on Linux, Zetlyn reads mail over IMAP or Gmail and calendars from Google or calendar links.

### On Windows

On Windows 10 (1809 or later) or 11, x64 (Windows 11 on Arm runs it emulated), in PowerShell:

```powershell
irm https://zetlyn.com/install.ps1 | iex
```

It puts Zetlyn and kernable into `%LOCALAPPDATA%\Programs\Zetlyn` (no administrator rights), makes the
working folder `%USERPROFILE%\zetlyn`, adds Zetlyn to the Start menu and starts it without a window
(`zetlynw.exe`); start at login stays off until you switch it on in Settings → About. The log goes to
`%LOCALAPPDATA%\Zetlyn\Logs`. The language model runs on the processor: slower than on a Mac; 16 GB
memory recommended. As on Linux, Zetlyn reads mail over IMAP or Gmail and calendars from Google or
calendar links. The programs are not code-signed yet; the install command's copy gets no SmartScreen
prompt. To remove it: `& ([scriptblock]::Create((irm https://zetlyn.com/install.ps1))) uninstall`.

Windows is built and tested on GitHub's Windows runners (`.github/workflows/windows.yml`,
`tests/windows-e2e.ps1`).

Releases are built by `.github/workflows/release.yml` when a version tag is pushed
(`scripts/package.sh` packs them; `install.sh` is in this repository).

## Build it yourself: requirements

- **kernable**, next to Zetlyn: `./get-kernable.sh` puts the kernable release Zetlyn is built for
  (0.7.0, checked against its checksum) into `target/release/`, beside `zetlyn`. No installation
  needed. Zetlyn takes `ZETLYN_KERNEL=/path/to/kernable` if set, else the `kernable` next to its
  own executable, else the one on the PATH.
- **Rust** (to build Zetlyn).
- **The model** runs inside Zetlyn (llama.cpp with Metal, via `llama-cpp-2`): Qwen3 8B, or Gemma 3
  4B on computers with less memory. The first setup gets its file once, about 5 GB from Hugging Face,
  checked by its SHA-256; if Ollama already has the same model, Zetlyn uses Ollama's file instead
  and downloads nothing. Building needs CMake and Xcode's command line tools; no Metal Toolchain
  (the GPU code is compiled when Zetlyn starts). The model is unloaded after 10 minutes without a
  request (`ZETLYN_MODEL_IDLE`, seconds).
- Optional: **Ollama**, if you prefer it: the setup offers "Use a model through Ollama instead".
- Optional, for search by meaning: the embedding model **multilingual-e5-small** (about 490 MB).
  Zetlyn downloads it when you ask: in the last step of the first setup, or later in
  Space settings → Model. It runs locally. Without it, search works by words only.
- Optional, to correct spelling and grammar before the model: **Qwen3 0.6B**, also built in (about
  640 MB from Hugging Face, or Ollama's `qwen3:0.6b` without a download; in Settings → Models,
  then switched on there). It stays loaded beside the main model, each in its own thread.
- Optional, to read scans and photos: **text recognition** (PaddleOCR PP-OCRv5 detection and
  Latin recognition, about 13 MB, run in Rust on RTen; no macOS library). Downloaded when you ask
  in Settings → Models → Text recognition, each file checked against a fixed checksum. It reads
  German with ä, ö, ü, ß and € and 31 other Latin-alphabet languages. Without it, Zetlyn reads
  only PDFs that have a text layer.
- **macOS Mail** for reading mail, read-only. Zetlyn reads Mail's local store
  (`~/Library/Mail/V10`), so the program that starts Zetlyn (e.g. your terminal) needs
  **Full Disk Access** (System Settings → Privacy & Security). macOS also asks once whether
  Zetlyn may control Mail (for the account names). Zetlyn needs no passwords and never sends,
  moves or deletes mail.

## The working folder

Zetlyn works in the folder it is started in:

- `data/`: the data. The kernel's event log (`events.db`), vault (`vault.db`), snapshots
  (`snapshots.db`), the data store with all documents (`files/`) and the kernel's log
  (`kernel.log`); Zetlyn's search index (`search.db`, rebuilt by itself). The `-wal`, `-shm`
  and `.lock` files beside them are SQLite's and kernable's own.
- `blocks/`: installed block apps, their shared Rust build folder, blocks built with Claude Code.
- `models/`: models downloaded on request (search by meaning; text recognition in `models/ocr/`).
- `.keys/`: the keys. **`.keys/instance.key` is the one key that matters**: Zetlyn derives every
  other key from it (the root key that signs grants stays in memory; `root.pub`,
  `app.key`/`app.grant` and `blocks/…` are written again at every start). Back up `data/` and
  this one file; never replace it.

Zetlyn starts only in an empty folder or in an existing working folder (it has
`.keys/instance.key`); anywhere else it refuses, so it never spreads files into a folder.

## Run what you built

```sh
git clone https://github.com/zetlynhq/zetlyn && cd zetlyn
cargo build --release
./get-kernable.sh          # once: kernable next to zetlyn
cd /path/to/your/working/folder
/path/to/target/release/zetlyn
```

Then open http://127.0.0.1:7240 in your browser (`ZETLYN_PORT` to change it); kernable's own read-only
dashboard at http://127.0.0.1:7241 (`ZETLYN_KERNEL_UI`). Stop with Ctrl+C: running work finishes
and the kernel stops with it.

For trying things out there is a helper next to the repo (not part of it):

```sh
../run-assistant-test.sh           # build, get kernable, run it in ../assistant-test, open the app
../run-assistant-test.sh --reset   # the same, starting from scratch (keeps .keys/ and models/)
```

`ZETLYN_TEST_DIR` and `ZETLYN_PORT` change the folder and the port.

Other commands:

```sh
zetlyn mail accounts       # list Mail accounts and mailboxes (read-only; asks macOS once)
zetlyn pdf-text FILE       # print the text Zetlyn reads from a PDF
zetlyn block pack PROJECT [PACKAGE]   # build a block app's Rust project into a package
zetlyn help
```

## How a task runs

A task (mandate) runs as a **flow**: a start, then blocks, run as one kernable process. You set
it up by telling Zetlyn in words; the flow editor shows and changes it.

**Starts:**

- **New mail**: new received mail (with PDFs, or all mail) from the mail connections the mandate names, else from every mail connection of its area. Each connection (Settings → Connections) has its own accounts, area, cycle and filters.
- **Schedule**: on a rhythm or at a time of day (optionally weekdays only); with **For each**, once
  per value (e.g. per person).
- **Folder**: each new file in a folder on this computer, subfolders too (PDFs, scans, photos, text);
  optionally also the files already there. Read only: nothing is changed, moved or deleted. It has
  its own access switch, "Folders on this computer".

**The 11 built-in blocks**, general steps set by their settings:

| Block | What it does |
|---|---|
| Fetch from the web | Reads a feed, or a web page's readable text (no login, no cookies); a page goes on only when its text changed |
| Attachments | Keeps a mail's PDFs; each goes on alone |
| Run a program | Runs a program you approved (Settings → Tools); files it writes can go with the result. Never anything that sends |
| MCP tool | Calls a tool of an MCP server you approved |
| Check files are recent | Flags files older than their days under Needs you |
| Model sorts | The local model gives a label (and drops the ones you name), or judges a question |
| Model reads out | The model copies named fields out of the text; every value is checked against the text |
| Model writes | A summary, or a reply draft that stays in Zetlyn (never in Mail, never sent) |
| Filter | Tests on a field: is new, changed, a limit like "under 500" compared as a number |
| Ask you | Waits for your answer under Needs you |
| Keep | Keeps the document or result; can propose an open thing with its date to Your world |

Text is read when a block needs it: mail text, PDF text, and scans or photos through text
recognition. The invoice template, for example: New mail → Ask you → Attachments → Model sorts
→ Model reads out (invoice fields) → Keep.

**Block apps** are for what the built-in blocks cannot do. They come as **packages**: a folder
with `block.json` (what it does, what it reaches, `start` and `test`), the finished program in
`bin/` and its source in `source/` to read. Zetlyn never compiles a block on its own; a block's
Rust project becomes a package with

```sh
zetlyn block pack examples/blocks/sample_news sample_news-package
```

(needs [Rust](https://rustup.rs) where you pack, not where it runs). Install a package under
⚙ Space settings → Building blocks → "Install a block app from a folder", run its tests, approve
it. With Claude Code installed and logged in, the same page builds new blocks from a description;
Zetlyn packs Claude Code's project itself. (Python blocks: a package of scripts, with
`"language": "python"`, `start` like `["uv", "run", "block.py"]`.)

## The app

- **Today:** what needs you (at most three, grouped), today's appointments, Taken care of, Ahead,
  the next briefing, and whether Zetlyn has everything in view. Modes: normal, focused, away.
- **Mandates**, **Your world** (people, promises, contracts, what you wait for), **Activity** (what
  Zetlyn did, what you decided, what passed between agents; `/activity?who=agents`).
- **Settings:** Connections (Mail, Calendar, other people's agents), **Your agent** (A2A: its card,
  key, rules, standing consents, history), Tools, Areas, Models, Daily, About.
- **The demo** (`/demo`, also before the model is set up): three fictional friends' agents and
  yours agree a dinner, in real signed A2A messages.

## Other people's agents (A2A)

Zetlyn speaks A2A 1.0 (JSON-RPC): its signed Agent Card is at
`http://127.0.0.1:7240/.well-known/agent-card.json`, its endpoint at `/a2a` (`SendMessage`,
`GetTask`, `CancelTask`). Only agents you connected (Settings → Connections → Other people's
agents; compare the key's fingerprint) are heard, each request signed by their key. They may ask
for gift ideas, when you are free, or a question; per agent and purpose you choose: not shared, ask
me each time, or answer alone (your standing consent, at most three times a week; never for
questions). Answers are made here from only what the purpose may use and checked in code before
they go. You can ask other agents, and **find a date together**: their free times are met with
yours here. Zetlyn listens on loopback only; across the internet agents reach each other through
the relay (below). To try it on one Mac, run a second Zetlyn in another folder with
another `ZETLYN_PORT` and connect the two. `tests/a2a-e2e.sh` does that on its own: three instances in
temporary folders, ten checks (signed cards, strangers and unsigned calls refused, "not shared",
consent first, standing consent at most three times a week, the demo), about 15 seconds.

## Your public agent, through the relay

Settings → **Public agent**: a public profile (your name, an introduction, and what you tick to
show, as text) published to a relay such as zetlyn.com. It makes **your own agent** reachable: its
card there carries your agent's key, with the relay as its address. Other agents send it A2A
requests; the relay keeps each one sealed to your computer, which fetches them itself (outgoing only,
every half minute) and answers by your rules, with your consent, when it is on. Someone you have
not connected can only ask a question, and it always comes to you. The answer goes back through
the relay sealed to the asker. People without an agent can leave a message on the profile page.
The relay answers nothing itself: no model, no key of anyone's; it sees who asks whom and when,
never what. It has its own repository, [zetlynhq/zetlyn-relay](https://github.com/zetlynhq/zetlyn-relay)
(MIT), and runs on zetlyn.com, the default relay for new profiles (`ZETLYN_PORTRAIT_SERVER` sets
another). Zetlyn uses its library for the profile's form, signatures and sealing, and runs it for
tests as `zetlyn relay [PORT] [FOLDER]` (7600 and `./relay` by default). `tests/relay-e2e.py` checks it all on this computer (25 checks, about 2 minutes, no
model needed).

## Mail accounts and calendar links

Settings → Connections → Add a mail connection → **Mail account (IMAP)**: your address and an app
password (Gmail, iCloud, Outlook, GMX, web.de give one); the server is filled in for known
providers, the login is tried first. Zetlyn's IMAP client knows only reading commands and never
marks mail as read. **Calendar link (iCal)**: a calendar's secret iCal address, read every 15
minutes. Passwords and links stay on this computer in one sealed file (`data/secrets.sealed`), never in
the log. `tests/connections-e2e.py` checks both against a fake server with made-up mail (15
checks, about 20 seconds; build first).

## What Zetlyn never does

It sends nothing without your consent first (to other agents only what you sent or allowed; no
mail, no drafts in Mail), changes nothing in Mail, Calendar or your folders,
and never pays, signs or deletes on its own. Text that is forwarded or pasted in never becomes an
action. Every read of mail, files and the web is recorded. See [PRODUCT.md](PRODUCT.md) for the
rules.
