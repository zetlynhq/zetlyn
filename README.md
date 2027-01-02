<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/mark-dark.png">
    <img src="assets/mark.png" alt="" width="96">
  </picture>
</p>

<h1 align="center">Zetlyn</h1>

<p align="center"><b>Your personal AI. For life.</b><br>Knows you. Takes care of things. Belongs to you.</p>

<p align="center">
  <a href="https://github.com/zetlynhq/zetlyn/actions/workflows/ci.yml"><img src="https://github.com/zetlynhq/zetlyn/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="https://github.com/zetlynhq/zetlyn/releases/latest"><img src="https://img.shields.io/github/v/release/zetlynhq/zetlyn?include_prereleases&label=release" alt="Latest release"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-blue.svg" alt="MIT license"></a>
  <a href="https://zetlyn.com"><img src="https://img.shields.io/badge/web-zetlyn.com-0b5fff.svg" alt="zetlyn.com"></a>
</p>

**Give it to Zetlyn. Get on with your life.** The open-source personal agent for the matters that
drag on: the refund that has not come, the contract with a notice date, the bill, the answer you
promised. Hand one over in plain words; Zetlyn keeps track of it until it is done.

Zetlyn waits, watches, follows up and checks the result. A matter is closed only with evidence (the
mail that settles it) or on your word, never because time passed. Every step that leaves your
computer is prepared by Zetlyn and approved by you: it never sends, pays, signs or deletes on its
own. It runs on your own computer (Mac, Linux or Windows) with a language model it runs itself; your
mail, calendar and documents are read there and stay there, unless you turn on, for one area, a
verified confidential model (never for health).

The hand-off is the way in. Where it goes: an assistant that knows your life, notices what needs
doing, is with you on every device, and stands up for your interests towards other people's agents:
open source, with a complete export, so it can stay yours for decades.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/today-dark.png">
    <img src="docs/images/today.png" alt="Today in Zetlyn: two things need you (a date another agent proposes, two things Zetlyn learned), your appointments, what is ahead, and everything else taken care of" width="600">
  </picture>
</p>

<p align="center"><sub>Today: what needs you, your day, what is coming. (Made-up data, arranged in Zetlyn's own interface.)</sub></p>

## What you get

- **Hand it over.** Say it in your own words ("tell me when a contract runs out", "keep my
  invoices", "keep track of what is open"), or pick one of the ready ones. Zetlyn is reliable first
  on a few kinds of matters: what you wait for, deadlines and notice periods, bills, promises and
  contracts. For anything else it says what it can do: watch it and remind you.
- **Built from skills.** A mandate is the matter (its goal, its limits, who decides what); it runs
  as one or more **processes** (what starts it, then steps); each step is a **skill**, a reusable
  ability with a clear input and output, written as a `SKILL.md` like the skills of Claude,
  OpenClaw and Hermes. Describe a new mandate in words and a big model you choose (today Claude Code
  with your own login) puts it together from the skills there are and builds the missing ones with
  tests: code where something is calculated, small local-model steps where something is judged.
  Only words and code go to it, never your data. You see the plan first, step by step with what
  each reads, writes and reaches; a dry run on your own data acts nowhere; then you start it.
- **Repaired, not just reported.** "Something wrong?" on a result sends your words and the code
  (never the data) to the builder; the fix is applied only if its tests pass and it reaches no more
  than before, with Undo.
- **Kept track of until it is done.** What you wait for gets a follow-up prepared after its waiting
  time (a Gmail draft where you allow it); you send it. Your reply closes the request it answers;
  the refund confirmation closes the refund. After two unanswered follow-ups, Zetlyn asks you what
  now.
- **Only what needs you.** Three places: Today, My matters, About me. Today says "All under
  control" and shows only what you alone can decide, at most three things at a time, beside your
  matters and appointments; everything else runs as agreed. Skills, plans and logs are one level
  down, for whoever wants to look. Each week Zetlyn shows what it took off
  your hands: matters closed, deadlines kept, time saved (estimated, and said so).
- **Findings you can rely on.** Every date, amount and notice period shows the passage it comes from
  and whether fixed rules confirmed it, or why it is unsure. When two letters disagree, you pick;
  your corrections are kept and used.
- **Your old mail, read once.** On your computer, Zetlyn reads your mail archive (the last two years
  first) and finds the contracts with their notice dates, the requests still open, your promises and
  the work you could hand over.
- **Connections that read.** Mail and Calendar on a Mac, Gmail and Google Calendar, any mail account
  over IMAP, calendar links, folders. Only a Google account you allow to write may also take a reply
  draft or an appointment, each time only when you press the button.
- **On your phone, too.** Pair a phone to see Today and decide from there, end-to-end encrypted
  through a relay that cannot read it.
- **Under the hood:** a local model (Qwen3 8B, through llama.cpp; no cloud account, no API key),
  [kernable](https://kernable.com) (every step in a signed log, every matter a durable process that
  survives a restart), A2A for agreeing dates with other people's agents, and encrypted backups you
  restore exactly.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/demo-dark.png">
    <img src="docs/images/demo.png" alt="The built-in demo: your agent agrees a dinner date with three fictional friends' agents in signed A2A messages, then asks for your OK" width="600">
  </picture>
</p>

<p align="center"><sub>The built-in demo: your agent agrees a dinner with three fictional friends' agents, then waits for your OK. (Shortened: the other agents answer the same questions.)</sub></p>

## Install

**Without a terminal:** on a Mac, download `Zetlyn-<version>.dmg` from the
[releases](https://github.com/zetlynhq/zetlyn/releases) and drag Zetlyn into Applications; on
Windows, run `Zetlyn-<version>-setup.exe`. Neither is signed yet, so macOS (Privacy & Security →
Open Anyway) or SmartScreen (More info → Run anyway) asks once.

**With one command:**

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
  - [Mandates, processes and skills](docs/flows.md): describing a mandate in words, the plan, the dry run, skills, repairs, starts, block apps.
  - [Other people's agents](docs/agents.md): A2A, consent, your public agent and the relay.
  - [Your phone](docs/phone.md): Today and your decisions on a paired phone, end to end encrypted through the relay.
  - [Always on](docs/always-on.md): a Mac mini, a Linux server or a NAS with Docker; what Zetlyn says about time it was off.
  - [Writing to companies](docs/companies.md): cancellations, complaints, enquiries; sent only when you press Send, followed until done.
  - [Websites](docs/websites.md): your portals, in Zetlyn's own browser window; documents and values fetched, never a password, payment or form sent.
  - [The verified outside model](docs/sovereign.md): optional; only a provider Zetlyn itself verifies cannot see what it reads.
  - [Backups](docs/backups.md): a daily encrypted backup that restores Zetlyn completely and holds your world as readable files.
  - [The working folder](docs/working-folder.md): what is where.
  - [Build it yourself](docs/building.md): requirements, models, commands.
- **[Release notes](docs/releases/).**

## Layout

| Path | What it is |
|---|---|
| `src/` | Zetlyn itself, one Rust program: one file per domain (`skills.rs`, `flows.rs`, `plan.rs`, `compose.rs`, `repair.rs`, `world.rs`, `a2a.rs`, …) |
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

The e2e suites build nothing, so build first. These need no model, and all use made-up data. CI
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
