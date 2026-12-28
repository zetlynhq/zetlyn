<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/mark-dark.png">
    <img src="assets/mark.png" alt="" width="96">
  </picture>
</p>

<h1 align="center">Zetlyn</h1>

<p align="center">
  <a href="https://github.com/zetlynhq/zetlyn/actions/workflows/ci.yml"><img src="https://github.com/zetlynhq/zetlyn/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="https://github.com/zetlynhq/zetlyn/releases/latest"><img src="https://img.shields.io/github/v/release/zetlynhq/zetlyn?include_prereleases&label=release" alt="Latest release"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-blue.svg" alt="MIT license"></a>
  <a href="https://zetlyn.com"><img src="https://img.shields.io/badge/web-zetlyn.com-0b5fff.svg" alt="zetlyn.com"></a>
</p>

**Your life, less work.** The open-source personal agent that manages your tasks, automates your
routines and represents you: on your behalf, under your control.

Zetlyn runs on your own computer (Mac, Linux or Windows) with a language model it runs itself.
Your mail, calendar and documents are read on your computer and stay there. You hand it work in
plain words; it does the work in steps you can see and asks you before anything leaves.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/today-dark.png">
    <img src="docs/images/today.png" alt="Today in Zetlyn: two things need you (a date another agent proposes, two things Zetlyn learned), your appointments, what is ahead, and everything else taken care of" width="600">
  </picture>
</p>

<p align="center"><sub>Today: what needs you, your day, what is coming. (Made-up data, arranged in Zetlyn's own interface.)</sub></p>

## What you get

- **Mandates.** Hand Zetlyn a task in words ("keep my invoices", "tell me when a contract runs
  out"). It becomes a flow of steps you can see and change, in an area of life: Personal, Family, a
  company, a goal.
- **Today.** Only what needs you, at most three things at a time, beside your appointments and what
  was taken care of.
- **Your world.** People, promises, contracts and what you are waiting for, kept from what Zetlyn
  reads.
- **What I could take off your hands.** Zetlyn reads all your old mail and the documents you add
  once, on your computer, and finds the contracts with their notice dates, the work that recurs and
  what is still open. You can ask about your mail, too.
- **Connections that read.** Mail and Calendar on a Mac, Gmail and Google Calendar, any mail
  account over IMAP, calendar links, folders on your computer. Only a Google account you allow to
  write may also take a reply draft or an appointment, each time only when you press the button.
- **Other people's agents.** Zetlyn speaks A2A: it agrees dates and answers questions with other
  agents, signed, and only with your consent. A public profile makes your agent reachable through
  a relay that cannot read the messages.
- **A local model.** Qwen3 8B (or Gemma 3 4B) runs inside Zetlyn through llama.cpp. No cloud
  account, no API key.
- **Built on [kernable](https://kernable.com).** Every step is recorded in a signed log, and every
  mandate runs as a durable process that survives a restart.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/demo-dark.png">
    <img src="docs/images/demo.png" alt="The built-in demo: your agent agrees a dinner date with three fictional friends' agents in signed A2A messages, then asks for your OK" width="600">
  </picture>
</p>

<p align="center"><sub>The built-in demo: your agent agrees a dinner with three fictional friends' agents, then waits for your OK. (Shortened: the other agents answer the same questions.)</sub></p>

## Install

| | Requires | Command |
|---|---|---|
| **Mac** | Apple Silicon, macOS 13 or later | `curl -fsSL https://zetlyn.com/install.sh \| sh` |
| **Linux** | x86_64 or arm64, glibc 2.39 or later (Ubuntu 24.04+, Debian 13, Fedora 40+) | `curl -fsSL https://zetlyn.com/install.sh \| sh` |
| **Windows** | Windows 10 (1809+) or 11, x64, in PowerShell | `irm https://zetlyn.com/install.ps1 \| iex` |

The command downloads Zetlyn and kernable from this repository's releases, checks them against
their checksums, starts Zetlyn and opens it in your browser. No administrator password. The first
setup gets the model (about 5 GB, once) and walks you through the first steps.

**Update:** run the same command again; your data stays. **Remove:** see
[docs/install.md](docs/install.md), which also says where everything goes on each system.

## What Zetlyn never does

- It sends nothing without your consent first.
- It changes nothing in Mail, Calendar or your folders.
- It never pays, signs or deletes on its own.
- Text that is forwarded or pasted in never becomes an action.

Every read of mail, files and the web is recorded. [PRODUCT.md](PRODUCT.md) has the full rules.

## Documentation

- **[PRODUCT.md](PRODUCT.md):** the vision, the rules, the decisions and where things stand.
- **[ARCHITECTURE.md](ARCHITECTURE.md):** how it fits together.
- **[USE-CASES.md](USE-CASES.md):** the real cases Zetlyn is built for, each with its checks.
- **Guides in [docs/](docs/):**
  - [Install](docs/install.md): each system in detail, update, remove.
  - [Connections](docs/connections.md): Mail, Gmail, IMAP, calendar links.
  - [Reading your archive](docs/archive.md): contracts, bills and what you could hand over, from all your mail and documents.
  - [Mandates and blocks](docs/flows.md): starts, the built-in blocks, block apps.
  - [Other people's agents](docs/agents.md): A2A, consent, your public agent and the relay.
  - [Your phone](docs/phone.md): Today and your decisions on a paired phone, end to end encrypted through the relay.
  - [Always on](docs/always-on.md): a Mac mini, a Linux server or a NAS with Docker; what Zetlyn says about time it was off.
  - [Backups](docs/backups.md): a daily encrypted backup that restores Zetlyn completely and holds your world as readable files.
  - [The working folder](docs/working-folder.md): what is where.
  - [Build it yourself](docs/building.md): requirements, models, commands.
- **[Release notes](docs/releases/).**

## Layout

| Path | What it is |
|---|---|
| `src/` | Zetlyn itself, one Rust program: one file per domain (`flows.rs`, `world.rs`, `a2a.rs`, `imap.rs`, …) |
| `src/bin/zetlynw.rs` | The Windows launcher, which starts Zetlyn without a console window |
| `ui/` | The app's page, embedded in the program |
| `tests/` | End-to-end suites (connections, Google sign-in, relay, A2A, narrow keys, Windows install) |
| `experiments/` | The use-case harness, model tests and benchmarks |
| `examples/blocks/` | A sample block app |
| `assets/` | The logo, the helpers built into block apps (`zetlyn_block.py`, `.rs`), a sample scan |
| `scripts/` | Packaging and the open-source notices |
| `install.sh`, `install.ps1` | The install scripts behind zetlyn.com's commands |
| `get-kernable.sh`, `get-kernable.ps1` | Fetch the kernable release Zetlyn is built for |
| `docs/` | Guides and release notes |

## Develop

```sh
git clone https://github.com/zetlynhq/zetlyn && cd zetlyn
cargo build --release
./get-kernable.sh                 # once: kernable next to zetlyn (Windows: .\get-kernable.ps1)
cd /path/to/an/empty/folder && /path/to/zetlyn/target/release/zetlyn
```

Then open http://127.0.0.1:7240. Zetlyn works in the folder it is started in
([docs/working-folder.md](docs/working-folder.md)).

```sh
cargo test --release              # unit tests
sh tests/ui-check.sh              # the page's script parses (needs node)
python3 tests/connections-e2e.py  # IMAP and calendar links against a fake server
python3 tests/oauth-e2e.py        # Google sign-in and access against a fake Google
python3 tests/relay-e2e.py        # the public agent through a local relay
sh tests/a2a-e2e.sh               # three instances talking A2A
sh tests/cards-e2e.sh             # the kernel refuses what a narrow key may not write
```

The e2e suites build nothing, so build first. None needs the model, and all use made-up data. CI
runs them on Linux, macOS and Windows on every push and pull request.
[docs/building.md](docs/building.md) covers the requirements (Rust, CMake, Xcode's command line
tools on a Mac) and the optional models.

## Status

Zetlyn is **pre-alpha**. It runs and is tested, but it is not ready for everyday use. Formats still
change between releases without migration, so a working folder from one version may not open in
the next.

## Contributing

Issues and pull requests are welcome: see [CONTRIBUTING.md](.github/CONTRIBUTING.md). Report
security issues privately, as [SECURITY.md](.github/SECURITY.md) describes.

## License

Zetlyn is open source under the [MIT license](LICENSE). It runs on
[kernable](https://kernable.com) (MIT), unchanged.
