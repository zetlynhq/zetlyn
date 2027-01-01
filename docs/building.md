# Build it yourself

## Requirements

- **Rust**, through [rustup](https://rustup.rs).
- **CMake**, for llama.cpp.
- **Platform tools:**
  - Mac: Xcode's command line tools. No Metal Toolchain is needed, because the GPU code is compiled
    when Zetlyn starts.
  - Linux: GCC 14, clang and libclang.
  - Windows: Visual Studio's C++ tools and LLVM (for libclang).
- **kernable**, next to Zetlyn: `./get-kernable.sh` (Windows: `.\get-kernable.ps1`) puts the
  kernable release Zetlyn is built for into `target/release/`, beside `zetlyn`, checked against its
  checksum. Nothing is installed.
  - Zetlyn looks for kernable in this order: `ZETLYN_KERNEL=/path/to/kernable` if set, then the
    `kernable` next to its own program, then the one on the PATH.

## Build and run

```sh
git clone https://github.com/zetlynhq/zetlyn && cd zetlyn
cargo build --release
./get-kernable.sh
cd /path/to/an/empty/folder
/path/to/zetlyn/target/release/zetlyn
```

- **The app:** http://127.0.0.1:7240 (`ZETLYN_PORT` changes it).
- **kernable's own dashboard:** http://127.0.0.1:7241, read-only (`ZETLYN_KERNEL_UI`).
- **Stop** with Ctrl+C. Running work finishes, and the kernel stops with it.

See [the working folder](working-folder.md) for what Zetlyn writes there.

## Other commands

```sh
zetlyn mail accounts                  # list Mail accounts and mailboxes (read-only; asks macOS once)
zetlyn pdf-text FILE                  # print the text Zetlyn reads from a PDF
zetlyn block pack PROJECT [PACKAGE]   # build a block app's Rust project into a package
zetlyn relay [PORT] [FOLDER]          # run a relay locally, for tests
zetlyn help
```

## Models

**The main model** runs inside Zetlyn, through llama.cpp (`llama-cpp-2`): Metal on a Mac, the
processor elsewhere.

- **Which:** Qwen3 8B, or Gemma 3 4B on computers with less memory.
- **Download:** the first setup gets the file once, about 5 GB from Hugging Face, checked by its
  SHA-256. If Ollama already has the same model, Zetlyn uses Ollama's file and downloads nothing.
- **Unloading:** the model is unloaded after 10 minutes without a request (`ZETLYN_MODEL_IDLE`, in
  seconds).

The others are optional. Each is downloaded only when you ask:

- **Ollama, instead of the built-in model:** the setup offers "Use a model through Ollama
  instead".
- **Search by meaning:** multilingual-e5-small, about 490 MB. You get it in the last step of the
  first setup, or later in Space settings → Model. Without it, search works by words only.
- **Spelling and grammar before the model:** Qwen3 0.6B, about 640 MB, or Ollama's `qwen3:0.6b`
  without a download. Get it in Settings → Models, then switch it on there. It stays loaded beside
  the main model, each in its own thread.
- **Reading scans and photos:** text recognition (PaddleOCR PP-OCRv5 detection and Latin
  recognition), about 13 MB, run in Rust on RTen. Get it in Settings → Models → Text recognition;
  each file is checked against a fixed checksum. It reads German with ä, ö, ü, ß and €, and 31 other
  Latin-alphabet languages. Without it, Zetlyn reads only PDFs that have a text layer.

## Tests

```sh
cargo test --release              # unit tests
sh tests/ui-check.sh              # the page's script parses (needs node)
python3 tests/connections-e2e.py  # IMAP and calendar links against a fake server
python3 tests/oauth-e2e.py        # Google sign-in and access against a fake Google
python3 tests/relay-e2e.py        # the public agent through a local relay
python3 tests/relay-web-e2e.py    # a visitor asks on a profile page, in headless Chrome
sh tests/a2a-e2e.sh               # three instances talking A2A
sh tests/cards-e2e.sh             # the kernel refuses what a narrow key may not write
python3 tests/plan-e2e.py         # processes and the plan card
python3 tests/guard-e2e.py        # the guard before acting steps, dry runs
python3 tests/builtin-skills-e2e.py  # the built-in skills and the navigation
python3 tests/compose-e2e.py      # a mandate in words, with a stand-in for Claude Code (needs the model)
```

- **Before you run them:** the suites build nothing, so run `cargo build --release` and
  `./get-kernable.sh` first.
- **What they use:** made-up data only; no model, except where a suite says so (`compose-e2e.py` runs a new model skill's examples on the built-in model). None calls the real builder: a stand-in script named `claude` takes its place.
- **CI** (`.github/workflows/ci.yml`) runs them on Linux, macOS and Windows on every push to `main`
  and every pull request. On Windows it also installs the package and runs `tests/windows-e2e.ps1`.

The use cases with the real model are in `experiments/usecases` (see
[USE-CASES.md](../USE-CASES.md)).
