# Milestones

Where Zetlyn is going (2026-12-27). The founder took up an outside product analysis in full: every
point in it is to be followed or built. Part 1 is the plan made from it, as milestones. Part 2 is the
analysis itself, complete, so nothing of it is lost. Part 3 says how this file is used.

Zetlyn is to become the **personal delegation OS**: an operating system for the responsibilities of
your life. It starts as the **autopilot for your personal administration**. Its main number is
**responsibilities you handed over** that Zetlyn reliably takes care of, not time spent in the app.

The long frame (decided 2026-12-28): **Zetlyn — your personal AI. For life.** Big vision, small entry:
the hand-off of matters is the way in, the relationship over years the reason to stay. Phases, in
order: 1 delegation (M1–M2) · 2 context (Your world over time, 2.4) · 3 proactivity (the archive, open
matters, suggested levels) · 4 presence (the phone, later voice and hardware) · 5 representation (A2A,
the public agent). See PRODUCT.md §1, "The long view".

What is already decided stays, in every milestone: Zetlyn never pays, signs or deletes on its own;
every send needs your OK first; your private data stays on your computer, the only exceptions being
your paired phones (end to end encrypted) and, after M2, verified sovereign inference you switch on;
you approve programs, connections and apps yourself.

Status: ○ not started · ◐ in progress · ✅ done

---

# Part 1 · The plan

One step more than the analysis: **M0, a trust foundation**, comes before new features (backup,
Today never hiding anything, measuring the relief). After it, the analysis's own order: personal
administration, delegation, family and friends, representative, ecosystem.

Each milestone lists its open questions with options and a recommendation. They are answered when
work on that milestone starts, not before.

**First steps, in this order (recommended):** 1. Today never hides anything (small, a few days).
2. Backup and restore. 3. Open matters with states and evidence, on top of the archive. 4. What
Zetlyn took off your hands (the weekly report). 5. Sources and how sure Zetlyn is.

## M0 · Trust foundation ✅

What everything else rests on. Answers analysis 4.1, 4.4, 4.6, 5.5 and 11; the P0 rows of the table
in 5.

| # | What | There already | To build |
|---|---|---|---|
| 0.1 ✅ | **Backup, restore, export** (done 2026-12-28; one encrypted file with everything, restored exactly as it was: Settings → Backups with three things, back up now, the daily backup, restore (replaces this Zetlyn); the recovery key made when first needed and shown once; `zetlyn restore`, `zetlyn open` for the readable copy inside; [docs/backups.md](docs/backups.md), `tests/backup-e2e.py`) | The data store and the event log, plain files | One click backs Zetlyn up to a folder or disk you choose; restoring onto a new computer, tested end to end; your world (people, contracts, deadlines) exported as readable files. Needs no migration. |
| 0.2 | **Formats that survive updates** | Rule: formats stay at version 1 until the first release | Formats frozen from the first release; every later change with a migration, tested on old data. |
| 0.3 ✅ | **Always on** (done 2026-12-28: Today says when Zetlyn was off or the computer slept and what it checked late; Settings → About → Keep this computer awake; tested setups for a Mac mini, a Linux server and a NAS with Docker, the page through an SSH tunnel until 0.5; [docs/always-on.md](docs/always-on.md), `docker/`, `tests/alwayson-e2e.py`) | Linux packages; catch-up rules after sleep | "Zetlyn on a computer that is always on" (a Mac mini, a Linux box, a NAS) as a documented, tested setup. After time switched off, Today says what was checked late. |
| 0.4 ✅ | **Today never hides anything** (done 2026-12-28: a date close at hand that no card shows, today, tomorrow or the day after, overdue too, shows as "Close at hand"; what is due never waits behind "Show all"; a line says what else there is and the next date; `tests/today-e2e.py`) | At most three things | A line that says "nothing else urgent" or "+2 more, nothing due before Friday"; the complete list one click away; a deadline close at hand always shown, even beyond three. The aim: you can be sure no fourth urgent thing was forgotten. |
| 0.5 ✅ | **Decisions from the phone** (0.5a done 2026-12-28 in zetlyn-relay, local: the device channel, pairing, sealed messages, live or keep, notifications without content; 0.5b done the same day in Zetlyn, local: Settings → Your phone, pairing with a QR code, watch or decide, what a phone may do, Activity, a test notification; [docs/phone.md](docs/phone.md), `tests/phone-e2e.py`; 0.5c done the same day, local: the phone page `zetlyn.com/m/` in the relay, a passkey before every decision, Today, the week, Ahead, notifications; `tests/phone-web-e2e.py`; 0.5d done the same day: live on zetlyn.com (the relay with its device channel and `/m/`, Caddy), checked there with the browser test, 9/9) | The concept (PRODUCT.md, 2026-12-17), the relay on zetlyn.com, X25519 and ChaCha20-Poly1305 in Zetlyn | In the browser through zetlyn.com (decided below): pairing, authentication of every request from outside, the device list, the end-to-end encrypted channel; tested end to end. |
| 0.6 ✅ | **What Zetlyn took off your hands** (done 2026-12-28: the page `/relief`, week by week, and on Monday a line on Today; responsibilities reliably, time saved estimated and net, dates kept and missed, questions, money estimated and confirmed apart; contracts carry their fee from your mail; `tests/relief-e2e.py`) | Activity and the logs | A weekly report: matters taken over and closed, deadlines kept, questions it had to ask, time saved (estimated and proven, apart), money saved (estimated and proven, apart). Main number: responsibilities handed over. |

Open questions:
- **Backup and export (0.1):** *decided 2026-12-28:* daily snapshots into a folder you choose (and a
  button), each a complete, checked copy (kernable's export of the running kernel, Zetlyn's own files
  beside it, a manifest with checksums), the newest 7 daily and 4 weekly kept; encrypted to a recovery
  key Zetlyn shows you once (Zetlyn itself cannot read its backups; any computer restores with the
  key); restoring onto a new computer tested end to end. *Decided the same day:* backup and export are
  one thing, complete both ways: every backup holds the readable copy (Markdown and JSON, your
  documents as their files), opened with the recovery key and no Zetlyn; restoring also in the app.
  *And:* the page offers three things only (back up now into a folder you pick, the daily backup,
  restore); a restore replaces this Zetlyn, what is newer than the backup is lost (wanted); models
  and the search index stay out.
- **What Zetlyn took off your hands (0.6):** *decided 2026-12-28:* the main number counts every
  running mandate and every date Zetlyn watches for you (contracts, promises, routines), "reliably"
  when the week had no missed run, no missed date and no open problem for it; time saved is a fixed,
  visible estimate per thing done minus what Zetlyn cost you in questions and reading, always marked
  estimated; money saved apart: estimated from contracts whose notice deadline was kept, proven only
  when you confirm it (cancelled or changed, with the amount); a card on Today on Monday morning
  (instead of the Saturday review) and a page with this week and the weeks before, no notification.
- **Formats from the first release:** *decided 2026-12-28:* backup and restore now; from the first
  release formats are frozen and every later change comes with a migration tested on old data. Until
  then formats stay at version 1.
- **Decisions from the phone:** *decided 2026-12-28: in the browser, through a private area on
  zetlyn.com* (the channel of PRODUCT.md, 2026-12-17): no app to install; a phone is paired once
  (passkey, a key exchange the relay cannot get between), and from then on every request from outside
  needs a paired device (the browser on this computer stays as it is); content goes end-to-end
  encrypted through the relay, which cannot read it; devices are listed and can be removed. Weighed and
  accepted: the page's code comes from zetlyn.com, so the encryption is only as trustworthy as that
  server (an app would not have this). Considered: an app with the same channel; your own VPN.
  *Settled 2026-12-28:* content may leave the computer this way, end-to-end encrypted, only to your
  paired devices (a change to "private data does not move" for exactly this); both live only and kept
  encrypted on zetlyn.com while the computer is off (at most about 7 days) are possible, as you choose;
  notifications without content; watch or decide, chosen per device.

## M1 · Autopilot for personal administration ◐

Contracts, deadlines, bills, promises and open matters, found and followed to the end. Answers
analysis 3, 4.3, 5.1, 10 (phase 01) and the open-loop row of the table in 5.

- **1.1 Open matters to the end** ✅ (1.1a done 2026-12-28: what you wait for gets a follow-up prepared
  a day after its expected date or after the waiting time, a Gmail draft where Zetlyn may write, you
  send it; after two unanswered, Today asks what now; done only with evidence (a mail, 1.1b, or your
  word); open requests from your archive can be kept track of; `matters.rs`, `tests/matters-e2e.py`;
  1.1b done 2026-12-28: the ready mandate "Open matters" reads new mail and sent mail (Gmail, IMAP;
  the Mail app not yet), finds requests, waiting and promises, closes by your reply or a settling
  mail from the same party, shows "Closed by a mail" once; `tests/matters-mail-e2e.py`,
  `tests/matters-model-e2e.py`; 1.1c done 2026-12-28: reading the archive reads sent mail too,
  answered requests leave "Still open", your promises of the last 60 days can be kept track of, a
  tracked request is closed by your reply; `tests/archive-e2e.py`): each one open → waiting → followed up → done, with evidence:
  contracts and notice periods, bills and recurring costs, what you promised (A8 in
  [USE-CASES.md](USE-CASES.md)), unanswered mail, refunds, deliveries, what was probably forgotten.
  After a time of waiting Zetlyn prepares a follow-up. Nothing is closed without evidence or your OK.
  A refund, for example, is done only when the money is seen or you confirm it.
- **1.2 Findings you can rely on** ✅ (1.2a done 2026-12-28: each value with its passage and checked or
  unsure with why, in flows, the first check and the archive; the whole text opens with the passage
  marked; 1.2b done 2026-12-28: sources that disagree shown both, you pick, kept; your corrections kept
  per sender and field, used to check and as examples; `corrections.rs`, `tests/findings-e2e.py`,
  `tests/archive-e2e.py`): the source of each (the passage in the mail or document, one
  click away); how sure Zetlyn is, and "unsure" said openly; dates, amounts and notice periods checked
  by fixed rules (partly there for the archive: cents, deadlines, notice periods); two sources that
  disagree shown; your corrections kept and used to check later findings.
- **1.3 Your archive in daily use** ◐ (done 2026-12-28 locally: offered as step one, consent kept and
  resumed, the last 24 months first, older mail when idle, waits on battery, the top three on Today;
  `tests/archive-e2e.py`; open: the full run over the founder's real mailbox, numbers only): what [reading your whole archive](docs/archive.md) finds
  (contracts, notice periods, what to hand over) becomes the start; the full run over a real mailbox
  included.
- **1.4 Installing without a terminal** ◐ (done 2026-12-28 locally: `Zetlyn-<version>.dmg`, the app
  makes its working folder and login item at its first opening; `Zetlyn-<version>-setup.exe` by Inno
  Setup; the disk image checked here, the first opening and the installer tested in the release and
  Windows workflows at the next push): a Mac app to drag in, a Windows installer (signing later, as
  decided).
- **1.5 Said simply** ✅ (done 2026-12-28 locally: README, the app's texts; the website prepared in its
  repo, deployed on the founder's OK once a release has the .dmg and setup.exe): README and website lead with the autopilot for personal administration;
  mandates, agents and kernable come later. *Decided 2026-12-28* (from an outside product note the
  founder brought): the lead is the hand-off, with honest edges: "Give it to Zetlyn": the matters that
  drag on are kept track of until they are done and closed with evidence; Zetlyn prepares every outward
  step and you approve it; reliable first on a few kinds (what you wait for, deadlines and notice
  periods, bills, promises, contracts). The one number that counts: matters handed over and closed with
  evidence without you. 1.5 changes the words (README, website prepared and deployed on the founder's
  OK, the app's texts); merging the app into three areas (hand over, what Zetlyn looks after, what
  needs you) is its own step after M1, with a design proposal first.

Decided 2026-12-28 for 1.1: after a waiting time (7 days by default, per matter) Zetlyn prepares a
follow-up (the text, and a draft in Gmail where it may write), you send it; after a second unanswered
one it asks you what now; never sent by Zetlyn. A matter is done when a mail proves it (the local model
finds it and shows which) or when you say so, never because time passed. Zetlyn may read your sent mail,
its text too (to know a request was answered and to find what you promised). Open matters come from
new mail, your archive and what you tell Zetlyn. Built in three parts: 1.1a the path to the end in
Your world (waiting, follow-up, evidence, done; from what you tell Zetlyn and the archive), 1.1b new
mail and sent mail, 1.1c the archive with sent mail.

Decided 2026-12-28 for 1.2: each finding shows its exact passage, and one click opens the whole mail
or document with the passage marked; how sure comes from fixed checks, never the model's own feeling:
"checked" (found word for word and passing the rules), "unsure" (said openly, with why), "sources
disagree"; when two sources disagree both are shown with their sources under Needs you and your
choice is kept and used from then on; your corrections are kept per sender or counterpart and field,
a later finding that differs is marked unsure instead of taken, and they are given to the local
model as examples.

Decided 2026-12-28 for 1.3: reading the archive is offered as step one once mail is connected (one
button, your consent), first findings on Today while it reads; the last 24 months first, newest first,
older mail afterwards when the computer is idle; Today shows the three most pressing findings (the next
notice deadline, an open request, one offer to hand over) with their buttons, the rest on the archive
page; reading goes on while the computer is plugged in, with the window closed too, and pauses on
battery. The full run over a real mailbox happens on the founder's own instance; only numbers come back.

Open question:
- **Stronger models:** *decided 2026-12-28:* local models only (larger ones where they help), with
  checks by fixed rules; no cloud model for what Zetlyn reads.

## M2 · Personal delegation ◐

Zetlyn takes over recurring work and learns what works. Answers analysis 4.2, 5.2, 5.3, 5.4, 10
(phase 02) and the P1/P2 rows of the table in 5.

- **2.1 Levels of autonomy** ✅ (done 2026-12-28 locally: per mandate and kind on its Settings; decisions,
  Your world and drafts change behaviour; sending, paying, signing, deleting capped; `autonomy.rs`,
  `tests/levels-e2e.py`), per mandate and per kind of action, as in 4.2: 0 observe, 1 recommend,
  2 prepare, 3 act after your OK, 4 act within a mandate, 5 ask only about exceptions. Paying, signing
  and deleting never on its own.
- **2.2 What came of it (outcome memory)** ✅ (done 2026-12-28 locally: per mandate and kind on its
  Settings; your sent reply compared with the draft, only the score kept; `outcomes.rs`,
  `tests/levels-e2e.py`, `tests/matters-model-e2e.py`): each action keeps its outcome: closed or not, money saved,
  how often you corrected a draft, whether you accepted (table in 5.2).
- **2.3 Trust per kind of action** ✅ (done 2026-12-28 locally: shown beside each level; at least 10 and
  90% → a suggestion under Needs you, only you raise it; `tests/levels-e2e.py`), from those outcomes, corrections and risks (example in 5.4).
  Zetlyn suggests a higher level; you grant it.
- **2.4 Your world over time** ✅ (done 2026-12-28 locally: each thing's history from the event log,
  old → new values, other sources, your decisions, valid since/until, on its page; `tests/history-e2e.py`): how long something is valid, its history (example in 5.3), its
  sources, what contradicts it, earlier decisions and what came of them. The event log is the base.
- **2.5 More sources** ◐ (2.5a and 2.5b done 2026-12-28 locally: Outlook and Microsoft 365 mail and
  the Outlook calendar, read only, tested against a fake Microsoft; open: the founder's app
  registration at Microsoft, `ZETLYN_MICROSOFT_CLIENT_ID`; iCloud later, as decided): Microsoft 365, iCloud, Outlook (already shown as "coming").
- **2.6 Mandates to reuse** ✅ (done 2026-12-28 locally. 2.6a: "My contracts" as a fifth guided start;
  new mail and a folder read for contracts, reminders four weeks and one week before the last day to
  give notice, Keep it or End it with a drafted notice letter; `tests/contracts-e2e.py`,
  `tests/contracts-model-e2e.py` with the local model. 2.6b: any mandate saved as a ready start, used
  again or given as a file, limits from a file only narrow; `tests/starts-e2e.py`) (P2): "watch my contracts" as a ready start.
- **2.7 Bank statements, read only** ✅ (done 2026-12-28 locally. 2.7a: "My bank statements" as a sixth
  guided start, CSV by rule, PDF by the model with each booking checked, kept until you delete them,
  month by month. 2.7b: bills paid or not yet after their due date, recurring payments not in Your
  world, unusual debits on Today; `tests/bank-e2e.py`, `tests/bank-model-e2e.py` with the local model) (decided 2026-12-28, see below): statements you drop in or save
  to a folder, PDF or CSV, read on this computer.

Decided 2026-12-28 for 2.7:
- **What Zetlyn does with them:** says which bills and debits in Your world were paid (and which are
  still open after their due date); finds recurring payments (subscriptions, insurances, contracts)
  not yet in Your world and proposes them; points out unusual debits on Today (a new payee
  debiting, the same amount twice, a regular payment that rose); a monthly overview of money in and
  out by payee, no budgeting.
- **Reading:** CSV exports by rule (the columns of the common German banks recognised, a general
  fallback); PDF statements by the local model, each booking checked against the text, doubtful ones
  marked unsure.
- **Where:** a sixth guided start, "My bank statements": a folder where you save them, or files
  dropped on its page. Kept in Personal, never in a shared area.
- **Keeping:** the bookings stay on this computer, plain like your other documents, until you delete
  them (one statement or all).

Decided 2026-12-28 for 2.6:
- **What it is:** a fifth guided start, "My contracts", and any mandate saved as a ready start: only its
  flow, goal and limits, never your data; used again here or given to someone as a file.
- **Where contracts come from:** what the mail archive found, new mail (renewals, price changes,
  confirmations), and a folder of contract documents you choose. Reading only.
- **Reminders:** four weeks before the last day to give notice (on Today), and again one week before
  (with a notification). Each says what to decide: keep it, or end it.
- **Ending one:** Zetlyn drafts the notice letter (text to copy, or a Gmail draft where you allowed
  it) for you to check and send yourself. Never sent, never signed.

Decided 2026-12-28:
- **Acting within a mandate (level 4):** *no*: every send needs its own OK, as before. For sending the
  levels stop at 3 (act after your OK); levels 4 and 5 only for actions that stay on your computer
  (keeping, sorting, reminding, filling Your world). Paying, signing and deleting never on its own.
- **Bank statements, read only:** later in M2, only statements you drop in or save to a folder (PDF or
  CSV), read on your computer; no bank login, no aggregator, no bank API.
- **More sources (2.5):** Microsoft 365 and Outlook first (mail and calendar through Microsoft's
  read-only access, like Google), iCloud later.

**Sovereign inference** (decided 2026-12-28, founder: "souveräne KI wäre auch ok"; built after M2):
besides the local model, what Zetlyn reads may go to a model outside the computer only when the
provider provably cannot see it (hardware attestation, confidential computing), stores nothing and
trains on nothing; off by default, switched on by you per area of life; local stays the default;
Today and Activity show each use. Anything short of that stays excluded.

**S1 done 2026-12-28 locally:** Tinfoil, checked by Zetlyn itself before every use (verified for
real against Tinfoil's router enclave: report, signed code, pinned key); switched on per area, marked
steps or local failure, health never; each use recorded without content and shown on Today, in Tools
and in Settings; `tests/sovereign-e2e.py`, `tests/sovereign-model-e2e.py` (local model and a test
provider on this computer). Open: Privatemode, when it can be checked by Zetlyn itself.

The cloud models offered since 2026-12-22 (OpenAI, Anthropic, Mistral, each behind a consent warning
and the data rule "leaves-this-computer") stay, as they are (founder, 2026-12-28).

Decided 2026-12-28 for building it (S1):
- **Provider:** Tinfoil first: Zetlyn itself checks, on this computer and before anything is sent, the
  hardware report (AMD SEV-SNP or Intel TDX, NVIDIA GPUs in confidential-computing mode), that the
  code running is the one published and signed (Sigstore), and pins every connection to the attested
  key (`tinfoil-rs`, Apache-2.0). Privatemode (Edgeless, Germany) later, once it offers a Rust SDK
  or a headless proxy for macOS and Windows that Zetlyn can run and check itself; today its check
  runs only in its own proxy (Docker or a desktop app that asks to trust a local certificate).
- **When:** in an area where you switched it on, only when the local model is not enough: steps you
  mark, or a step the local model failed. The local model stays first.
- **When the check fails** (no valid report, other code, unreachable): nothing is sent; the step runs
  with the local model and Today says the check failed and why.
- **Account:** your own API key with the provider, sealed on this computer. Things about health and
  feelings always stay with the local model, whatever the area.

## M3 · Family and friends ✅ (locally, 2026-12-28)

Answers analysis 4.5, 10 (phase 03) and the row "coordination with people who use no Zetlyn".

- **3.1 With people who have no agent** ✅ (done 2026-12-28 locally: "Find a time", a link you send
  yourself, the invitee's answer sealed in their browser, the relay sees nothing readable, you fix the
  time and the page shows it; relay `meet.rs` and `/t/`; `tests/meet-e2e.py`. Before pushing: push
  zetlyn-relay, bump its rev, drop the local `[patch]` in Cargo.toml; deploying the relay on
  zetlyn.com on the founder's OK): a link or a mail to find a time, the answers read and taken
  in. Every coordination becomes a possible invitation.

  Decided 2026-12-28: a link you send yourself (a page on zetlyn.com, the times sealed with the key in
  the link, answers sealed in the browser to your Zetlyn; a ready text, or a Gmail draft where you
  allowed it); Zetlyn suggests times from your free ones and you pick (invitees see only those, the
  title and your first name); you confirm the time Zetlyn names, then the page shows it, your calendar
  takes it with your OK and you get a text to send; one quiet line about Zetlyn on the page.
- **3.2 Shared matters** ✅ (done 2026-12-28 locally: dates, tasks, notes and documents in one sealed,
  signed log per matter; members by link or with their own Zetlyn; reminders on Today, others' tasks
  for the maker with a text to send; inviting a connected agent through A2A, joined only by its
  person's click; `tests/shared-e2e.py`) in a family: shared deadlines, who does what, clear rules on who sees what.

  Decided 2026-12-28: members with their own Zetlyn and members without (a link to a page, like
  "Find a time"); dates, tasks with who does them, notes, and documents, all encrypted so the relay
  sees nothing readable; every member may change everything, each change shown with who made it;
  reminders each their own way (a member's own Zetlyn reminds them; for members without one, the
  page shows what is due and your Today what others leave undone close to a date, with a text you
  can send). Built as one log of signed changes per matter, sealed with the key in the link and kept
  at the relay as a sealed mailbox; every member holds a full copy; no readable central store.

## M4 · Personal representative ✅ (locally, 2026-12-28)

Answers analysis 10 (phase 04) and the row "controlled browser automation".

- **4.1 Websites, under control** ✅ (done 2026-12-28 locally. 4.1a: Zetlyn's own browser window, your
  site list, you log in yourself, the local model finds its way within fixed limits, documents and
  values. 4.1b: forms filled only with your own words in the window you see, never a password,
  payment, signature or box to tick, you press Send; `tests/websites-e2e.py`,
  `tests/websites-model-e2e.py` with the local model and Chrome on a made-up portal): reading portals and statements first, then forms filled in for your
  OK, never sent on its own.

  Decided 2026-12-28: Zetlyn's own browser window (a separate profile of the Chrome or Edge on the
  computer; you log in there yourself, Zetlyn never sees or keeps a password, only the site's session
  in its own profile; your everyday browser is untouched); what to do is said in words and the local
  model finds its way each time, within fixed limits in code (only the sites you added, never a
  password, payment or signature field, never a button that sends a filled form, a fixed number of
  steps); reading first: documents from portals into My bills, My contracts or My bank statements,
  and values from a page into Your world, checked like everything else; forms are filled in Zetlyn's
  window and you press the site's Send yourself.
- **4.2 Dealing with companies** ✅ (done 2026-12-28 locally: "Write to a company", cancellations from
  My contracts, complaints and enquiries from your words with added numbers pointed out, sent after
  each OK through a Google connection that may write, or a PDF letter to print, followed until done
  with reminders after your OK; `tests/cases-e2e.py`, sending in `tests/oauth-e2e.py`): cancellations, claims and enquiries prepared, sent after your OK,
  followed until done (closes the loop of 1.1).

  Decided 2026-12-28: Zetlyn sends after each OK of yours, through a Google connection you allowed to
  send (Gmail's send permission, asked once at Google); without one, a draft as before; never alone.
  First cases: cancellations (from My contracts, followed until the end date is confirmed), claims
  and complaints (a refund, a wrong bill, a defect), enquiries (the answer read into Your world).
  Letters by post as a PDF to print and sign by hand; you post it and say "sent". When a company does
  not answer: after 14 days (or your time) a reminder is prepared and goes after your OK; after two,
  Today asks you what now.

## M5 · Ecosystem ◐ (live on zetlyn.com 2026-12-29; open: the proof by e-mail, left out until a mail service is chosen, and the business model, decided later)

Answers analysis 8, 10 (phase 05), 12 and the row "agent marketplace".

- Mandates shared with others, extensions ✅ (done 2026-12-29 locally: ready starts as files (2.6b) and
  on zetlyn.com with block apps, see below).
- Identity, trust and a directory on zetlyn.com ◐ (done 2026-12-29 locally: the directory lists only
  public profiles (opt-in), searchable; a profile's own website proves who it is, checked by the
  relay, ✓ shown; `tests/relay-e2e.py`; open: proof by e-mail, which needs a mail service on
  zetlyn.com (the founder's choice of provider)): the
  part where a network effect of Zetlyn's own can arise (analysis 8).
- A place to find mandates and extensions (P3) ✅ (live 2026-12-29; the founder sets the review token on the server himself, see zetlyn-relay deploy/README.md: signed by the author,
  listed after the founder's review at /catalog/review, added only after the person approves;
  `tests/catalog-e2e.py`).

Decided 2026-12-28:
- **Directory:** opt-in; your agent's key shown with what proves it: a code on your own website's
  domain, or a confirmed e-mail address; searchable by name, nothing else of you.
- **Mandates and extensions to find:** a list on zetlyn.com of ready starts and block apps, each signed
  by its author's key, listed only after the founder approved it; installing still asks the user to
  approve, as today. No payments.
- **How Zetlyn earns money** (analysis 12; never with your data): (c) decided later; nothing built for
  it now. Managed private hosting stays out.

Decided 2026-12-29: proof by e-mail is left out for now (proof by your own domain is live); it is
built once the founder chooses a mail service for zetlyn.com. The catalog's review token is set on
the server by the founder, not by Claude.

End of the run (founder, 2026-12-28): after all milestones, all suites and the Windows and Linux
builds pass: push zetlyn-relay, set Zetlyn's pin to it and drop the local patch, push Zetlyn, deploy
the relay and the website on zetlyn.com (on top of the live files).

---

# Part 2 · The analysis (complete, translated from German)

*An outside product analysis written with ChatGPT, 2026-12-27, from the public README, PRODUCT.md,
ARCHITECTURE.md and USE-CASES.md. Its own caveat is at the end.*

## Zetlyn: product analysis, weaknesses and strategic moat

Zetlyn takes an interesting approach: it does not build yet another AI assistant, but a **personal,
permanently working agent that takes over tasks, knows obligations and can represent its user
towards the outside world.**

The combination of local AI, durable processes, a personal world model, controlled autonomy and
agent-to-agent communication is strategically far more interesting than the individual features on
their own.

Provisional verdict: Zetlyn has the potential to become a kind of personal operating system for one's
own life. The biggest challenge is less the technical architecture than the step from a technically
convincing system to a product people actually entrust their everyday life to.

## 1. Overall assessment

| Area | Rating |
|---|---|
| Product concept and potential | 8.5/10 |
| Everyday readiness today | 4/10 |
| Relevance of the user's problem | 9/10 |
| Product philosophy | 9/10 |
| Privacy and control | 9/10 |
| UX concept | 8.5/10 |
| Technical architecture | 8/10 |
| Differentiation | 8/10 |
| Practical automation | 5/10 |
| Fit for the mass market | 4/10 |
| Strategic moat today | 5/10 |
| Potential long-term moat | 9/10 |

A qualitative strategic assessment, not empirical test results. Zetlyn calls itself pre-alpha. The
basis is the public repository; what matters is the difference between what is built today and what
could grow from this architecture in the long run.

## 2. What Zetlyn has solved particularly well

**Today: attention instead of amounts of information.** At most three things that need a decision now.
No further dashboard with 50 open tasks. The product optimises for relieving the person, not for
their interaction with the software.

**Mandates: delegation instead of prompts.** The user hands over a task for good instead of having to
phrase it again and again. A continuing responsibility arises instead of a single AI interaction.

**Your World: context instead of chat history.** People, obligations, contracts, projects and open
matters form a structured picture of a life. That is worth far more than a collection of past chats.

**Governance: knowing is not permission.** Just because an agent knows something, it may not yet act on
it or pass it on. This separation is one of the most important architecture decisions of the whole
project.

**Durable execution: reliability instead of agent loops.** Durable workflows, defined process steps and
signed logs make longer-running tasks traceable and less dependent on spontaneous model decisions.

**A2A: answers instead of raw data.** Another agent does not need to know my calendar to learn when I
have time. Purpose-bound communication that shares as little as possible is a convincing approach.

These principles are visible in the detailed product specification too. Zetlyn has thought unusually
hard about the relation between knowledge, responsibility, trust and authority to act.

### The most important architecture decision

Many agent systems mix these layers (model, knowledge, permissions, execution). Zetlyn separates them
on purpose. The language model can therefore be exchanged in the long run without the whole product
concept having to be rebuilt.

**The model is a component of the product, not the product itself.** That is strategically right.

## 3. Assessment by actual usefulness

What matters is not how intelligent the agent seems, but how much work and mental load it removes for
good.

| Use case | Potential | Assessment |
|---|---|---|
| Watching notice periods | 10/10 | Concrete financial benefit |
| Following up open promises | 10/10 | Relieves memory |
| Waiting for answers and following up | 9/10 | A universal everyday problem |
| Collecting bills | 9/10 | Regularly recurring |
| Managing contracts and insurance | 9/10 | High long-term value |
| Recognising tasks in mail | 9/10 | A very good way in |
| Taking over recurring routines | 9/10 | Strong user retention |
| Personal daily briefing | 8/10 | Good for daily use |
| Family organisation | 8/10 | Potential for organic growth |
| Coordinating dates between agents | 7/10 | Useful, but depends on the network |
| Personal public agent profile | 5/10 | Benefit not yet clear enough |
| General questions to a local AI | 4/10 | Many established alternatives |

The biggest chances lie first in the unspectacular tasks: deadlines, bills, promises, obligations and
things one is waiting for. Here Zetlyn can create considerable value without any other Zetlyn users.

## 4. The biggest weaknesses

### 4.1 Local-first conflicts with always-on

The biggest structural contradiction. A personal agent should work reliably while its user sleeps,
travels or is on holiday. An agent running locally depends on its computer being available. A durable
process can continue after a restart, but that does not mean it works while the computer is off.
Especially critical for deadlines, timely answers, agent communication and urgent events.

**Solution:** an optional always-on instance on one's own home server, NAS or controlled private
infrastructure, plus a mobile interface for decisions and notifications. Local-first need not mean
laptop-only.

### 4.2 Too few real ways to act

The strict safety rules make sense but limit the benefit for now. The documented features focus on
reading and a few explicitly approved writing actions. If Zetlyn only recognises that a task must be
done and the person then does everything themselves, the result is a smarter task manager, not yet a
full delegation agent. A finely graded autonomy is missing.

Recommended autonomy model:

| Level | Name | Meaning |
|---|---|---|
| 0 | Observe | Recognise and collect information |
| 1 | Recommend | Suggest a concrete action |
| 2 | Prepare | Prepare an action completely |
| 3 | Act after approval | The user confirms the action |
| 4 | Act within a mandate | Limited, revocable standing authority |
| 5 | Escalate exceptions | Ask only about risks or deviations |

The basic bans on paying, signing and deleting on its own can stay.

### 4.3 The quality of the local model

A small local language model is good for privacy, cost control and independence, but a potential weak
spot with complicated contracts, contradicting information, long mail threads and ambiguous
obligations. A wrongly recognised notice period can do far more harm than a bad chat answer.

Zetlyn therefore needs especially:
- a source for every important finding;
- confidence and explicit uncertainty;
- deterministic validation of critical data;
- detection of contradicting information;
- optionally stronger models under the user's clear approval.

The quality of the world model must not erode unnoticed through wrong extractions.

### 4.4 The three-things rule can hide problems

The reduced Today view is excellent. A hard limit of three matters can however lull users into false
security. It needs a visible escalation logic, a complete backlog and a mechanism for critical
exceptions. The goal should not be that the user sees only three tasks, but that they **can be sure no
fourth urgent task was forgotten.**

### 4.5 The A2A chicken-and-egg problem

Agent-to-agent communication becomes really valuable only when other people use compatible agents
too. For finding a date with friends, four installed agents is a rather high barrier; a simple link or
message causes less friction today. Zetlyn should work excellently with people who have no agent of
their own. Only then does every coordination become a possible invitation into the network.

### 4.6 Installation and data durability

Installing through Terminal or PowerShell is acceptable for developers but a considerable barrier for
the mass market, together with local model requirements and running on one's own device.

Especially critical: according to the README, data formats are not yet reliably migrated between
versions. For a product whose value grows with a personal history built over years, that is
fundamental. Data migration, backup and restore are not secondary technical features but part of the
central product promise.

## 5. What Zetlyn still lacks

Many sensible use cases are already captured in concept (USE-CASES.md, ARCHITECTURE.md). The problem
is less a lack of ideas than their prioritisation and complete implementation.

| Capability missing or to extend | Priority | Strategic value |
|---|---|---|
| Open-loop management throughout | P0 | Very high |
| Reliable always-on operation | P0 | Very high |
| Data migration and restore | P0 | Very high |
| Mobile approvals and notifications | P0 | Very high |
| Measuring the actual relief | P0 | Very high |
| Learning from the outcomes of actions | P1 | Very high |
| A world model over time | P1 | Very high |
| Trust that develops | P1 | Very high |
| Coordination with people who use no Zetlyn | P1 | Very high |
| Controlled browser automation | P1 | High |
| More data sources and integrations | P1 | High |
| Reusable mandates | P2 | High |
| Agent marketplace | P3 | Medium |

Five of these stand out.

### 5.1 Closed-loop management

Zetlyn should not only recognise that something is open, but systematically make sure it is closed.
Example: a pending refund, followed until the money has arrived. That of course needs reliable access
to payment information or a confirmation by the user. This is the difference between a reminder and a
system that takes operational responsibility. The pattern is foreseen in the documented use cases but
not yet shown as working throughout.

### 5.2 A real outcome memory

Zetlyn should store not only what it did, but whether it succeeded.

| Ordinary agent memory | Outcome memory |
|---|---|
| The user has an insurance. | The last contract review saved €180. |
| The user knows Thomas. | Thomas prefers two concrete proposals when arranging dates. |
| A mail was prepared. | The user had to correct the draft several times. |
| A task was carried out. | The task was completed successfully. |
| The user approved something. | This kind of action was delegated successfully again and again. |

Zetlyn could then learn from actual results instead of merely piling up more context: a far stronger
difference from classic AI memory systems.

### 5.3 A world model over time

The personal world model should not only hold facts and relations but understand how they develop.

Example, an insurance contract:
1. 2024: contract signed
2. 2025: premium raised
3. 2026: cover changed
4. 2026: the user wants a cheaper alternative
5. 2027: chance to cancel, and the decision

That includes validity periods, sources, contradicting statements, earlier decisions and their
consequences. Zetlyn's event-based architecture is a good base; what matters is making this history
usable for decisions.

### 5.4 Trust as a model that depends on context

Trust should not be one global setting. A user may trust Zetlyn fully with filing bills, partly with
work mail and not at all to act alone on contract decisions.

Example of a trust profile (illustrative, not an existing feature):

| Kind of action | Trust |
|---|---|
| Filing documents | 100% |
| Classifying bills | 95% |
| Coordinating dates | 80% |
| Writing mail drafts | 75% |
| Sending messages | 40% |
| Negotiating contracts | 15% |
| Making payments | 0% |

Zetlyn has recognised the principle already. The next step is to make the development of trust
operational, from corrections, successes, risks and concrete kinds of action. The permission itself
must still be given by the person.

### 5.5 A measurable promise of relief

Zetlyn should show its value not by the number of processes run, but by what the user no longer had
to do themselves.

Example of a weekly report (made-up figures):

| | |
|---|---|
| Time saved | 3h 42m |
| Tasks taken over | 47 |
| Missed deadlines prevented | 2 |
| Estimated saving | €186 |
| Matters closed | 12 |
| Questions needed | 4 |

At once a tool for product development, retention and monetisation. Estimated and actually proven
savings should be kept apart.

## 6. What is Zetlyn's actual moat?

Zetlyn's product specification itself names five possible advantages: network, personal life model and
trust, controlled disclosure, execution architecture and local-first. They weigh differently.

### What is not yet a lasting moat

| Technology | How easy to copy | Moat strength |
|---|---|---|
| Local LLM | Very easy | 2/10 |
| Open-source code | Easy | 2/10 |
| A2A protocol | Easy | 2/10 |
| Today interface | Easy | 3/10 |
| Mail and calendar integration | Medium | 3/10 |
| Workflow engine | Medium | 5/10 |
| Governance and disclosure | Harder | 7/10 |
| A grown personal world model | Hard to replicate | 8/10 |
| A history of successful delegation | Very hard to replicate | 9/10 |
| An established trust network | Very hard to build | 10/10 |

The last three describe potential advantages after successful adoption, not barriers proven in the
market.

### The core: a personal delegation graph

The actual moat is best called a **personal delegation graph**: a dynamic model of who a person is,
which responsibilities they carry, which relationships they have, what they delegated, which limits
apply and which actions have proven themselves in the past.

A competitor can copy the code, rebuild the language model, the interface and the workflow engine.
Two years of successful collaboration between a person and their agent are much harder to reproduce.

But Zetlyn should not secure this advantage through artificial data lock-in. Exportability and data
sovereignty are part of the product promise. The lasting advantage must come from the quality of the
collaboration, not from the user being unable to leave.

## 7. The decisive flywheel

Delegated responsibilities → outcomes → a better world model and more trust → more responsibilities
delegated. Most important: this cycle works with a single user already. Zetlyn needs no agent network
for it. The network is the second flywheel, added later.

## 8. The network as the biggest long-term moat

In the long run Zetlyn could become infrastructure for trustworthy personal representation: a network
of autonomous but limited, authorised representatives. The interesting part is not that agents talk to
each other (open standards make that interchangeable), but that each agent represents a concrete
person and knows:
- which information it may disclose;
- which interests it should represent;
- which commitments it may make;
- which relationships and earlier agreements exist;
- when it must involve its person.

This could become a kind of **trust layer for the agent economy**. But because A2A is open, Zetlyn does
not automatically profit alone from the growth of the agent network. A network effect of Zetlyn's own
arises only when Zetlyn establishes a particularly valuable identity, trust, directory or
coordination service.

## 9. Positioning against the competition

Conceptual, not a verified feature comparison of individual competitors.

| Product category | Primary focus | Zetlyn's difference |
|---|---|---|
| ChatGPT, Claude, Gemini | Intelligence and assistance | Lasting personal responsibility |
| OpenClaw, Hermes | Flexible agents and tool use | Controlled, structured delegation |
| n8n, Zapier | Process automation | A personal life model |
| Notion, Obsidian | Organising knowledge | Knowledge joined with execution |
| Todoist and task managers | Managing tasks | Actually taking tasks over |
| A2A infrastructure | Connecting agents | Personal interests and permissions |
| Zetlyn | Personal delegation | The combination of all these layers |

Intended strategic positioning, not an empirical market survey. Zetlyn should not try to become the
most intelligent AI system; a small company can hardly win that against the big model providers. It
should try to become **the most reliable system for personal delegation**.

## 10. Which product to build first

The vision of a personal operating system is big. For entering the market, reduce it clearly:
**Zetlyn as the autopilot for personal administration.**

The user connects their mail, calendar and documents. Zetlyn recognises from them:
- running contracts and notice periods;
- bills and recurring costs;
- open promises and unanswered messages;
- pending refunds and deliveries;
- recurring tasks and obligations;
- things the user has probably forgotten.

Then Zetlyn follows these matters until they are done. A clearly understandable product with directly
measurable value, without anyone first having to understand mandates, A2A, kernable or governance.

### Recommended roadmap

| Phase | Name | What | Goal |
|---|---|---|---|
| 01 | Personal administration | Recognise and follow deadlines, contracts, bills, promises and open matters reliably | Immediate personal value |
| 02 | Personal delegation | Take over recurring tasks, record outcomes, develop trust that depends on context | Daily use and long-term retention |
| 03 | Family & friends | Coordinate shared matters, with and without compatible agents on the other side | Organic spread |
| 04 | Personal representative | Deal with companies, insurers, service providers and other agents on the user's behalf | Building a trust network |
| 05 | Personal agent ecosystem | Reusable mandates, extensions, identity and trust services | Platform and network effects |

## 11. The right North Star metric

Neither chat messages nor active users nor workflows run. The central number:

**Successfully delegated responsibilities per user**: how many responsibilities a user could hand over
for good and Zetlyn provably takes care of reliably.

Supporting metrics: success rate of delegated tasks, obligations overlooked, corrections needed,
questions per task, actual time saved, and retention over several months.

A successful Zetlyn might even make users spend less and less time in the app. That is no negative
engagement signal but a sign that the product works.

## 12. Business model

| Business model | Fit |
|---|---|
| Free local open-source agent | Very high |
| Paid always-on service | Very high |
| Secure access from several devices | Very high |
| Family subscription | High |
| Professional agent profiles | High |
| Managed private hosting | High |
| Enterprise governance | High |
| Marketplace for mandates and extensions | Medium |
| Advertising and selling data | Very low |

Especially attractive: Zetlyn is paid for reliable availability, coordination and infrastructure, not
for access to personal data. Business model and user interests would then largely be aligned.

## 13. Final verdict

| | |
|---|---|
| Vision | 9/10 |
| Timing | 9/10 |
| Product architecture | 8.5/10 |
| Market entry strategy | 5/10 |
| Moat today | 5/10 |
| Long-term potential | 9/10 |

**What Zetlyn does right:** it understands that the next step of AI is not only better answers, but
taking over responsibility within clear limits.

**What Zetlyn still lacks:** convincing proof that it can take over real matters lastingly and reliably
until they are done.

**What could endanger Zetlyn:** wanting to build a universal agent network too early, before the single
personal agent has become indispensable.

**What the actual moat is:** the connection, grown over years, of personal context, delegated
responsibilities, outcomes of actions, trust and human relationships. The local model, kernable and A2A
are the technical preconditions for it, not the actual asset.

Zetlyn should therefore see itself less as an AI assistant and more as a new product category:

> **The Personal Delegation OS.**
> An operating system for the responsibilities of your life.

If Zetlyn manages that people really no longer have to keep certain matters in their head, because
they know their agent reliably takes care of them, an exceptionally valuable product arises. Not
because the agent knows everything, but because the person no longer has to think of everything.

*Methodological limits (the analysis's own):* it evaluated the public README, the product
specification, the architecture description and the documented use cases. It did not install Zetlyn,
did no full source-code or security audit, and had no retention data. Ratings, priorities, roadmap and
business-model proposals are strategic estimates; the long-term moat in particular has yet to prove
itself through real use.

---

# Part 3 · How this file is used

- A new session starts here: the status marks say where work stands, the open questions of the
  current milestone are asked first, with their options.
- Answers to open questions are written into the milestone (decided, with the date), and the status
  marks are kept up to date as work goes on.
- Part 2 stays as it is: the analysis as it was given.
