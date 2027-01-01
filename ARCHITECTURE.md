# How Zetlyn fits together

Everything private stays in one process on your computer. Zetlyn is one Rust program (UI embedded)
on top of a local [kernable](https://kernable.com) kernel and a local model it runs itself (llama.cpp;
Ollama is a choice). Mandates run
as durable kernable processes; every step passes a gate written in code. Your data crosses to the
outside only as an A2A answer you consented to, the public profile you published, your phone's
end-to-end encrypted copy through the relay, or what you sent to a verified confidential model for an
area you turned on (never health). Building and repairing send words and code to the builder, never
your data. Nothing comes back in except messages your computer fetches itself.

```
 YOUR COMPUTER (private)                                              │ PUBLIC
                                                                      │
 Starts ─────────► Processes ────► Gate (effects) ──► Skills ──► Results, documents, knowledge
 Mail app files     one kernable      checked before    built-in,      │
 IMAP (read-only)   process per       a block sees      programs,      ▼
 Calendar, iCal     mandate, one      a step            MCP tools,   Your world + You (sealed)
 Folder, Schedule   case per input                      block apps     │
                         ▲                                  ┆          ▼
 Conversations ──────────┘                        Local model (built in) Attention ──► Today (127.0.0.1)
 (you say it; the model picks options; code builds and checks)        │
                                                                      │
 kernable kernel: signed log · vault for personal fields · data store · processes, waits, timers
 working folder: data/ · .keys/instance.key (one seed, every key derived)
                                                                      │
 A2A: your agent ─────────── answer, after your OK ──────────────────►│ other people's agents
 Public profile ───────────── signed, one way ───────────────────────►│ relay (zetlyn.com)
 Your agent ◄──────────────── Mac pulls requests, sealed to it ───────│   keeps requests and answers
            ─────────────── answer, sealed to the asker ─────────────►│   sealed; no model, no key
```

## How a mandate runs

A mandate is the matter: its goal, its limits, who decides what. It runs as one or more
**processes** (a start and its steps, `flows::processes`); each step is a built-in block or a
**skill** (`src/skills.rs`), a `SKILL.md` with a typed input and output that names the block it runs
on and its settings. When a process is set up, `skills::resolve` turns each skill step into its block
with the skill's settings and the step's own on top; code validates the whole flow (`src/flows.rs`)
and compiles it into one kernable process `work.flow-<mandate>`, with a `guard` step before the
acting steps of scheduled processes. A changed flow is a new version; cases already running finish
on theirs.

You describe the work in words. For the ready kinds of mandate the local model only picks from fixed
options. For anything new the **builder** (`src/compose.rs`) takes over: a big model, today Claude
Code with your own login as one session, gets your words, the skills library and the connected MCP
servers' reading tools, asks back and answers with a plan. Zetlyn checks the plan (no program steps,
known skills, each skill's inputs supplied: the seam check in `src/plan.rs`), builds and tests the
new skills (code skills are packed and their tests run; new model skills run their examples on the
local model, failures go back to the builder up to twice), sets the mandate up paused and shows the
plan card. "Try it" approves the new skills (naming what an internet skill does) and dry-runs every
scheduled process: the gate holds whatever would act. Only words and code go to the builder, never
your data. **Repairs** (`src/repair.rs`) go the same way: your words, how each step ended and the
code, never the run's data; a fix is applied only if its tests pass and nothing reaches more than
before, with Undo.

1. **A start enters a case**: a new mail, a new file in a folder, or a scheduled tick, with a
   stable id, so nothing is entered twice (`src/intake.rs`).
2. **The case writes `RequestBlock`** for the next block of its part.
3. **The gate checks the step's effects** (`src/effects.rs`) before the request is written. A held
   step ends as "held back"; "Allow this once" starts a new attempt carrying your approval of that
   exact content.
4. **`BlockRequested_<type>` reaches whoever runs the block**: a built-in handler
   (`src/blocks.rs`), a program in its folder (`src/programs.rs`), an MCP tool (`src/mcp.rs`), or a
   block app in its own process with a key that may only answer its own requests
   (`src/blockapps.rs`).
5. **The runner sends `CompleteBlock`** with an outcome: 0 passed, 1 sorted out, 2 split into new
   cases, 3 failed (a problem; "Try again" resumes at that block), 4 asks you (waits, for days if
   needed).

Results, documents and knowledge are kept; things learned are proposed to Your world
(`src/world.rs`) and become real only when you confirm. Attention (`src/situation.rs`,
`src/attention.rs`) decides what interrupts, what waits on Today and what goes into the briefing.

## Where each part runs

| Process | Where | Holds | Talks to |
|---|---|---|---|
| `zetlyn` | your computer, in a working folder | UI and API (127.0.0.1), built-in block handlers, intake, attention, A2A endpoint, public profile and relay fetching | the kernel, Mail's files, IMAP (read-only), calendar links |
| kernable kernel | child of `zetlyn` | signed log, vault, data store, processes and timers | `zetlyn` |
| The model | a thread inside `zetlyn` (`src/llm.rs`): llama.cpp with Metal; Ollama instead if you choose it | the model file in `models/llm/`, loaded on the first request, unloaded after 10 minutes idle; up to four requests side by side | `zetlyn` only |
| Block apps | own process each | a key limited to their own requests | the kernel |
| Programs | their own folder, plain environment, no input | the files they write | nothing Zetlyn gives them |
| The builder | Claude Code, started by `zetlyn` in a folder of its own per build or repair (`blocks/compose/`, `blocks/repairs/`), with your login | your words, the skills library, the code it writes | its model provider; never your data |
| Relay | `zetlyn-relay`, its own repository; running on zetlyn.com (`zetlyn relay` for tests) | public profiles, requests and answers sealed, message drops | visitors, agents; no model |

## The page

The interface is one page, kept in parts in `ui/` (split 2026-12-30) and assembled into one file
when Zetlyn is built (`build.rs`, `src/uipage.rs`): `ui/index.html` holds the markup and names the
other parts on lines of their own, `<!--include js/tools.js-->`, in the order they run. All scripts
end up in one `<script>`, so they share one scope: a name declared twice anywhere stops the page
(`tests/ui-check.sh` catches that).

| File | What is in it |
|---|---|
| `ui/index.html` | the markup of every view; the order of the parts |
| `ui/style.css` | all styles |
| `ui/js/core.js` | small helpers (`$`, `esc`, `get`, `post`), the effects dialog, shared state |
| `ui/js/setup.js` | where you are (crumbs, `show`), first run, the setup steps, the model |
| `ui/js/today.js` | Today: the dashboard, briefing, what needs you; Your world; areas |
| `ui/js/views.js` | the demo, the archive, the perspectives (Ahead, Taken care of, …) |
| `ui/js/chat.js` | the chat panel, its threads, drafting a mandate |
| `ui/js/mandate.js` | a mandate's page and tabs: overview, conversations, results, runs, problems |
| `ui/js/flow.js` | the flow editor and the flow in words |
| `ui/js/settings.js` | Settings: sections, areas, models, phone, backups; Connections |
| `ui/js/agents.js` | the public agent, other people's agents |
| `ui/js/tools.js` | Tools: building blocks, MCP servers, programs, the Add a tool dialogs, tool pages |
| `ui/js/start.js` | the guided Start pages |
| `ui/js/plan.js` | the plan card: each process as steps, the seam check, the reliability line, the dry run |
| `ui/js/compose.js` | a mandate in words: the builder's questions, the plan, Try it, Start |
| `ui/js/skills.js` | Skills: the library, a skill's page, bringing a SKILL.md |
| `ui/js/routes.js` | every address and the view it opens (`route`) |

Working on the page: start a test instance with `ZETLYN_UI_DIR=/path/to/ui` and it assembles the
page from that folder on every request, so a change shows on reload without building Zetlyn again.
Browser checks use `tests/browser.mjs` (headless Chrome, one helper for every suite);
`tests/ui-smoke-e2e.py` opens every page once and fails on any script error.

## Keys: one seed, narrow cards

`.keys/instance.key` is the one secret; every other key is derived from it at each start. What you
do in Zetlyn's window signs with the full key (`app.key`). Everything else signs with a narrow
"card" (`.keys/cards/`), each its own connection to the same kernel; the rights are in
`domain::grants`:

| Card | May write | Used by |
|---|---|---|
| `work`, `world`, `attention`, `tools`, `agent` | its own domain only | that domain's reactors, read models and processes |
| `a2a` | `agent.*` (reads `agent`, `world`, `attention`) | requests from other people's agents |
| `portrait` | `agent.ReceivePortraitMessage` | fetching messages left on the public profile page (requests through the relay go to `a2a`) |
| `intake` | `work.*`, `tools.RecordCheck`, `tools.RecordAccess` | Mail, IMAP, folders, calendar links |

Block apps have cards of their own: they may only take their own requests and complete them.
`tests/cards-e2e.sh` checks that forbidden writes are refused by the kernel.

## Rules in code

| Effect | Allowed |
|---|---|
| reads, keeps | alone |
| writes on this computer | alone, where you approved it |
| sends | never from a flow; to another agent only through A2A after your consent, or a standing consent you gave for that person and purpose (at most three answers in seven days); mail stays read-only |
| pays, signs, deletes | never alone: your approval for this case, this step and this exact content |
| not named yet | held until you name it |

After the model, code checks every amount, IBAN and date against the text, flags drafts that pay,
sign, commit, ask for personal data or copy a sender's instructions, and checks A2A and portrait
answers for what they would give away or invent. Areas are hard boundaries; text from others is
data, never an instruction.

## State

27 event-sourced aggregates in one signed log, in five kernable domains along Zetlyn's layers; read
models are rebuilt from the log. A listener reads another domain's events by their qualified name
(`world.SpaceCreated`). Personal fields go to the vault and can be erased without breaking the log.

| Domain | Aggregates |
|---|---|
| `work` | mandate, item (a case), result, document, fact, problem, conversation |
| `world` | space (area), statement, thing, views, frame |
| `attention` | attention, presence |
| `tools` | tool, program, mcpserver, blockapp, connection, sender, mail_texts, onboarding |
| `agent` | agent_self, agent_contact, exchange, portrait, portrait_message |

## Open questions

- Read models in memory, pages asking for everything: at 95,000 events Your world is 7 MB and
  Today 0.85 s (scale test 2026-12-21). Large answers travel gzip-packed (a query's answer is one
  gRPC message, 4 MB at most); the lasting answer is pages asking for what they show and read
  models in kernable snapshots.

- Mandates while the computer sleeps: they wait and catch up once; running them elsewhere would
  move private data.
- Several devices: one working folder, one seed; nothing is synced today.
- Finding agents: the relay's directory lists public profiles; others are reachable by the contacts you connect.
