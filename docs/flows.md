# Mandates, processes and skills

Three words carry everything (PRODUCT.md §7.6):

- A **mandate** is the matter you hand over: its goal, its limits, who decides what ("daily swing
  recommendations for my holdings: read only, never trade, send only after my OK").
- A **process** is how it runs: what starts it (new mail, a schedule, a folder) and its steps in
  order. A mandate can have several.
- A **skill** is a reusable ability with a clear input and output ("read an invoice", "calculate
  swing signals"). Processes use skills as steps; several mandates share a skill, each with its own
  settings. Skills are listed under **About me → How Zetlyn works**.

All of a mandate's processes run as one kernable process. You set a mandate up by describing it in
words; its page shows the plan, and the flow editor lets you change it step by step.

## Describe it, see the plan, start it

**A mandate in words** (`compose.rs`, `/api/compose`): your words go to the builder (Claude Code
with your login, one session, a turn per answer) after you saw what goes; its turns end with
`questions.json` or `plan.json`; Zetlyn builds and tests the new skills (code skills wait for your
approval), sets the mandate up paused and shows the plan card. "Try it" approves the new skills and
runs each scheduled process once with `dry: true`: the gate holds every step that would keep, write,
pay, sign or delete and says what it would do. A new skill that reaches the internet is approved only
once you say whether it only reads or also sends. "Start" waits for the dry run and resumes the
mandate; after a failed dry run it starts only with "Start anyway". A plan with a step that runs a
program is refused: programs are added only by you, under Settings → Tools. The builder gets your
words, the skills there are (`library/`, with the connected MCP servers' reading tools in
`library/mcp.md`) and the rules for what it writes; never your data or what a
run read.

**The plan card** (`plan.rs`, `/api/mandates/<id>/plan`): each process as steps in plain words with
the skill each uses, how it runs, what it reads and writes, what it reaches, where it asks or holds;
the seam check (each field a step needs comes from the start or an earlier step of its process; a
gap is named before a run; after a step without a contract it is "not checked"); the reliability line
from the runs of the last 30 days. Code skills declare typed fields (`text`, `number`, `money`,
`date`, `bool`, `list`, `record`, `any`); model skills may leave types out.

**Processes** (PRODUCT.md §7.6, 2027-01-01): a mandate can have several. A part with a `name`
starts a process of its own, from a schedule, mail or a folder; the parts after it, up to the next
named one, belong to it; the first part always starts one (`flows::processes`). Things split off go
to the next part of their own process only; the schedule starts each process by its own start;
"Run now" takes `?process=<part id>`. Without names a flow is one process, as before.

**Skills** (PRODUCT.md §7.6): a step `{"type": "skill", "settings": {"skill": "<id>", ...}}` runs
the skill's block with the skill's settings and the step's own on top (`skills::resolve`, when the
process is set up; set up again when a skill changes). A skill is a SKILL.md in `data/skills/<id>/`
(earlier versions beside it): `name`, `description`, the instructions, and the Zetlyn part as one line
of JSON in `metadata` (`{"zetlyn": {"runs", "settings", "input", "output"}}`), so the file stays a
skill for Claude, OpenClaw and Hermes too. A model step becomes one with "Make it a skill"
(`/api/skills/from-step`: its instructions, checks, examples and `show` go into the skill, what it
goes through stays in the step); a block app brings its own in `skills/*.md` with its approval; a
SKILL.md from elsewhere is kept and waits to be built. A repair of a skill step changes the skill (a
new version), so every mandate with it follows, if it is your own skill and the step sets nothing of
its own on top; otherwise the step changes.

**Skills built into Zetlyn** (phase 4, `skills::built_in`): sort-mail, summarize-mail, draft-reply,
sort-documents, read-invoice, daily-brief, find-open-matters, read-contracts, read-bank-statement;
they cannot be overwritten or removed and change with Zetlyn's updates. The ready-made mandates
(inbox, invoices, daily brief, open matters) use them as skill steps; existing mandates keep their
flows.

**Quiet and loud** (phase 3, 2027-01-01): before a step of a scheduled process that acts (keeps,
writes, sends, pays, signs, deletes) a built-in `guard` step compares the run with the last one that
went through (`repair::missing`, lists as JSON text too); a field empty in every entry stops the run
there, says why, and "Try again" goes on past it. A dry run (`/api/mandates/<id>/dry`, "Try it on my
data" on the plan card) passes the guard and is held where it would act. Today shows one line per
mandate (`/api/mandate-lines`). "That was wrong" on a result opens the repair; a repair counts the
tests it adds. What building and repairing cost is kept per build and repair (`/api/builder/costs`);
the builder's new model skills run their examples on the local model first, failures go back to it.

**Repair** ("Something wrong?" on a result, a run or a step; or "Have this repaired" when Zetlyn
noticed a failed step or a field empty in every entry while the run before had it): Zetlyn shows
the repair job, exactly as it goes to Claude Code: your words, how each step ended, the code of the
flow's block apps and the instructions, checks and test examples of its model steps (`instructions,
hints, labels, examples, never, max_words, fallback, show`), never the run's data or other settings.
On Send, Claude Code changes them in `blocks/repairs/<id>/`; Zetlyn packs the block as its next
version, runs its tests and the changed steps' test examples on the local model, and applies all of
it only if everything passes and no block reaches more than before: then by itself, with Undo on
Results and Runs (the version and instructions before). A block that wants to reach more waits for
your approval under Settings → Tools; built-in steps change only with Zetlyn's updates
(`repair.rs`).

## Starts


- **New mail:** new received mail (with PDFs, or all mail) from the mail connections the mandate
  names. Without names, it uses every mail connection of the mandate's area. The start also says
  whether only the inbox counts, and how far back before it was set up: the last 3 days, or 3 or 12
  months for mail with PDFs (all mail never more than 3 days, so no reply is drafted to old mail). A
  connection only gives access: which mail and how far back is the mandate's. **Also my sent mail**
  adds what you sent (from Gmail and IMAP accounts; the Mail app not yet), marked as sent, so a
  mandate knows what you answered and what you promised. Drafts, spam and trash are never read.
- **Schedule:** on a rhythm or at a time of day, optionally on weekdays only. With **For each**, it
  runs once per value, for example once per person.
- **Folder:** each new file in a folder on this computer, subfolders too (PDFs, scans, photos,
  text), and optionally the files already there. It reads only: nothing is changed, moved or
  deleted.

## The built-in blocks

Blocks are what steps and skills run on. There are 11 general ones, each set by its settings:

| Block | What it does |
|---|---|
| Fetch from the web | Reads a feed, or a web page's readable text (no login, no cookies). A page goes on only when its text changed |
| Attachments | Keeps a mail's PDFs; each goes on alone |
| Run a program | Runs a program you approved (Settings → Tools). Files it writes can go with the result. Never anything that sends |
| MCP tool | Calls a tool of an MCP server you approved |
| Check files are recent | Flags files older than their days under Needs you |
| Model sorts | The local model gives a label (and drops the ones you name), or judges a question |
| Model reads out | The model copies named fields out of the text. Every value is checked against the text and shows where it stands: **checked** (found as written, passing the rules) or **unsure**, with why; one click opens the whole text with the passage marked, where you can correct the value. Your correction is kept for that sender: the next reading whose account number or name differs from it is unsure, and the model gets your corrections as examples |
| Model writes | A summary, or a reply draft that stays in Zetlyn |
| Filter | Tests a field: is new, changed, or a limit like "under 500" compared as a number |
| Ask you | Waits for your answer under Needs you |
| Keep | Keeps the document or result; can propose an open thing with its date to Your world |

**Over a list's entries** (`each`, 2026-12-31): Model sorts and Model writes can go through a list
a step before wrote (one headline, one name) instead of looking at the whole item: `each` names the
list (an MCP tool's answer kept as JSON text works too), `show` the entry's fields the model sees.
The model is asked once per entry and its answer goes into that entry (`label` and `label_why`; a
written text into `into`, default `note`); the item stays one, so the steps after it see the whole
list. Model writes needs `instructions` here and holds each text to `max_words` (default 40), to
the numbers the entry has, and to the words it must `never` contain; a text that fails is not used:
the entry's `fallback` field (a fixed text a step before wrote) takes its place, or nothing. At most
400 entries.

**Test examples** (`examples`, with `each`): made-up entries with the label they must get (Model
sorts) or words their text must contain (Model writes, whose text must also pass its checks), e.g.
`[{"entry": {"company": "…", "title": "…"}, "label": "legal"}]`. Before the step works, they run
against the model set up here, once for each model, instruction and set of examples
(`data/step-examples.json`): after the model or a hint changes they run again. If one fails, the
step does not run and says which failed (`entries.rs`; PRODUCT.md §7.5).

**Days of the week**: a schedule at a time can name its days (`"days": "fri"`, `"mon,wed,fri"`,
German names too; `flows::runs_on`); a scheduled run's data carries its local `date`.

One more step belongs to the ready mandate **Open matters**, of the same name: it reads each mail for
what is open. In received mail it finds requests to you (a promise "Reply to …", with the sender's
address) and what you wait for; in your sent mail, what you promised. A mail closes a matter only as
evidence: your reply that answers a tracked request (by its Message-ID, no model needed), or a mail
from the same party that the local model reads as settling it (the refund is issued, the answer
came). A date comes from the text by fixed rules ("bis Freitag", counted from the mail's day), never
from the model; nothing is added twice. What a mail closed shows on Today once, with Right and Open
again. It never sends anything (`matters.rs`).

The ready mandate **My contracts** has a step of its own too: it reads each new mail (with its first
PDF) and each document in a folder you name, those there before too, the same way the mail archive
does, for a contract, insurance, subscription, membership, lease or loan: its counterpart, end or
renewal, notice period, term and fee. A contract not known yet is proposed to Your world and waits
for your OK; a known one gets what it lacked; another end than the one you confirmed is shown beside
it for you to decide, never taken over. Four weeks before the last day to give notice it comes to
Today, one week before with a notification. You keep it (its end moves on by its term) or end it:
Zetlyn drafts the notice letter, in German or English, for you to complete and send yourself, or puts
it into your Gmail drafts where a Google connection may write. It never sends, cancels or signs
(`contracts.rs`).

The ready mandate **My bank statements** reads the statements you save to a folder or add on its
page, read only: no bank login, nothing is paid or moved. A CSV export is read by rule: the header row
is found below any lines before it, its columns recognised by name (the common German banks' and
English ones), amounts in German or English notation, debit and credit columns or an S/H column,
Windows-1252 files too. A PDF statement (or a scan, by text recognition) is read by the local model a
part at a time, and each booking is checked against the text: its date and amount as written in one
line make it checked, with that line as its source, and the sign written there wins; else it is
unsure. The bookings stay in `data/bank/`, in Personal, until you delete a statement or all. Month by
month shows money in and out and where most of it went; a booking in two overlapping statements
counts once, a double charge twice (`bank.rs`).

From the bookings Zetlyn also says, each time afresh: which bills "My bills" read were paid (an
outgoing booking of the amount, in the bill's time, that names its account number, its invoice number
or its sender; the amount alone only when one booking fits) and which are not paid yet after their
due date, but only as far as your statements reach; recurring payments (monthly, quarterly, yearly,
the amount alike) from a payee not in Your world, with Watch it (a contract with its fee and term,
for you to complete) or Not a contract; and unusual debits: a new payee debiting after at least two
months of statements, the same amount from the same payee twice within three days, a regular payment
that rose. Unusual debits and unpaid bills come to Today, the recurring payments as one card for the
next briefing. Your word (That's right, Paid already, Not mine) keeps a finding from coming back.

## Ready starts

Any mandate can be saved as a **ready start** (its Settings, "Save as a ready start"): only how it
works, its name, goal, flow with your instructions to the model, how long runs are kept and its
limits (how much it does on its own). What it read or found, Your world, its saved knowledge, your
answers to "Ready for more", the folder it reads and the connections it reads from stay out. Ready
starts are listed under Mandates: use one again (a folder it reads is asked for), save it as a file
(`<name>.zetlyn-start.json`) to give someone, or add one from a file someone gave you. A file is
checked before it is kept and shown in words before it is used; its limits only narrow: a level
above the usual one is left out, and building blocks Zetlyn does not have wait for your approval
(`starts.rs`, kept in `data/starts/`).

**On zetlyn.com** (MILESTONE M5): "Publish to zetlyn.com" sends one of your ready starts, signed
with your agent's key, for review; a block app is published from its package folder
(`POST /api/blocks/publish`). Listed only after the founder approved it. "Find on zetlyn.com"
searches what is listed; "Add" checks the author's signature again here: a ready start comes in
like one from a file (its limits only narrow), a block app is proposed and waits for your approval
in Tools, with its author named. No payments (`catalog.rs`).

## How much a mandate does on its own

On a mandate's Settings, each kind of action it has gets a level: Watch only · Suggest · Prepare ·
After your OK · On its own (you are told) · Only exceptions (told only when something is unusual).
Its **decisions** (an Ask you step) ask you, or are taken on their own; what it finds for **Your
world** is only mentioned, proposed for you to confirm, or taken in; its **drafts** are prepared, only
suggested, or not made. **Keeping and sorting** run on their own, on your computer. **Sending** needs
your OK every time, and **paying, signing and deleting** are never done alone: they cannot be set
higher. Until you set a level, a mandate does what it did before (`autonomy.rs`).

**Trust** shows beside each level, from what came of it: for decisions the share taken as suggested
since its flow or the model last changed, for Your world the share kept, for drafts the share sent as
drafted. With at least 10 and 90% or more, Zetlyn suggests under Needs you to let it do that on its own;
only you raise it, "Not now" holds for a month. Never for sending, paying, signing or deleting, never for
drafts, never in a mandate that pays, signs or deletes, never for Your world where contracts or
decisions are among what it found.

## What came of it

A mandate's Settings also show what came of what it did: decisions taken as suggested, not needed or
taken on its own; things it put into Your world that you kept, that wait for your OK, or that you did
not want; drafts made, copied, put into Gmail, and how your sent reply compares with the draft (sent
as drafted, edited, rewritten: your sent mail is read on this computer and only the score is kept);
open matters closed by a mail or by you, given up, how long they took and how many follow-ups; money
you confirmed as saved (`outcomes.rs`, `data/outcomes.jsonl` for what nothing else records).

Text is read when a block needs it: mail text, PDF text, and scans or photos through text
recognition.

**Example**, the ready mandate My invoices: New mail → Ask you → Attachments; then for each PDF →
the skill *Sort a document* → the skill *Read an invoice* → Keep.

## Block apps

Block apps do what the built-in blocks cannot. They come as **packages**, folders with three
parts:

- `block.json`: what the block does, what it reaches, and its `start` and `test` commands.
- `bin/`: the finished program.
- `source/`: its source, for you to read.

Zetlyn never compiles a block on its own. To turn a block's Rust project into a package:

```sh
zetlyn block pack examples/blocks/sample_news sample_news-package
```

This needs [Rust](https://rustup.rs) on the computer where you pack, not where the block runs.

The build is reproducible: the same source (with its `Cargo.lock`, which `pack` makes if there is
none) and the same Rust give byte for byte the same program, on any computer of the same kind.
`pack` builds in one fixed folder, renames the folders written into the program (`/src`, `/cargo`)
and leaves out symbols; `block.json` names the Rust, the computer and the program's hash (`build`).

- **Install:** Settings → Tools → Available → "A block app": a dialog in three steps. Choose its
  folder ("Choose folder…" opens the system's picker), check it (its tests, its build), approve it
  or leave it waiting. Programs, MCP servers and "Build a block" open the same kind of dialog.
- **Check its build:** before you approve, "Check its build" builds it again from the package's
  `source/` and compares: the same bytes mean the program is what the source says. It needs the
  same Rust as the package names; without it the page says it is not checked.
- **Build new blocks:** with Claude Code installed and logged in, the same page builds new blocks
  from a description, and Zetlyn packs Claude Code's project itself.
- **Python blocks:** a package of scripts with `"language": "python"` and a `start` like
  `["uv", "run", "block.py"]`.

## Where you see it

Since 2027-01-02 (PRODUCT.md §7.7) the page is built around three words: hand over, let it be done,
decide.

- **Today:** one headline ("All under control", or "Something needs a look"), the decisions that
  wait for you (at most three, grouped), "N more matters need nothing from you", the bar to hand
  something over; beside it each matter with its part of life and how it stands, and your
  appointments. Modes: normal, focused, away.
- **My matters:** grouped by part of life; each matter's page answers what I take care of, what
  matters now, what I did and what I may do alone; its plan, steps, runs and settings are under
  "How it works". A matter that keeps a report on a schedule shows the latest report first, with
  one sentence, earlier reports, how reliable it is and its own rules (`/api/mandates/<id>/gist`). Below: what else Zetlyn can take off your hands, ready starts and zetlyn.com.
- **About me:** what Zetlyn may do (I do this myself · I ask you first · I never decide this
  alone), what it did (what got done, relief, ahead, who has the ball, attention, coverage,
  problems), how it works underneath (skills, models, the explanation, Settings); then what it knows
  about you: people, promises, contracts, what you wait for.
