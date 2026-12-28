# Other people's agents

Zetlyn talks to other people's personal agents over [A2A](https://a2a-protocol.org) 1.0
(JSON-RPC). It answers them for you and asks them for you, but never without your consent.

## Connecting and consent

Only agents you connected are heard: Settings → Connections → Other people's agents. Compare the
key's fingerprint when you connect. Every request must be signed by the agent's key.

They may ask for gift ideas, when you are free, or a question. For each agent and purpose you
choose one of three answers:

- **Not shared.**
- **Ask me each time.**
- **Answer alone:** your standing consent, at most three times a week. Never for questions.

Answers are made here from only what the purpose may use, and checked in code before they go.

You can also ask other agents yourself, and **find a date together**: their free times are matched
with yours here, on your computer.

## The protocol

- **Agent Card:** signed, at `http://127.0.0.1:7240/.well-known/agent-card.json`.
- **Endpoint:** `/a2a`, with `SendMessage`, `GetTask` and `CancelTask`.
- **Network:** Zetlyn listens on loopback only. Across the internet, agents reach each other through
  the relay (below).

## The demo

`/demo` shows three fictional friends' agents and yours agreeing a dinner, in real signed A2A
messages. It works before the model is set up.

## Your public agent, through the relay

Settings → **Public agent** publishes a public profile to a relay such as zetlyn.com: your name, an
introduction, and what you tick to show, as text.

The profile makes **your own agent** reachable. Its card there carries your agent's key, with the
relay as its address.

- **Requests:** other agents send A2A requests to the relay, which keeps each one sealed to your
  computer.
- **Fetching:** your computer fetches them itself, outgoing only, every half minute.
- **Answers:** Zetlyn answers by your rules, with your consent, while the profile is on. The answer
  goes back through the relay, sealed to the asker.
- **Strangers:** someone you have not connected can only ask a question, and it always comes to you.
- **People without an agent:** they can leave a message on the profile page.

The relay answers nothing itself: it has no model and no one's key. It sees who asks whom and when,
never what.

The relay has its own repository, [zetlynhq/zetlyn-relay](https://github.com/zetlynhq/zetlyn-relay)
(MIT), and runs on zetlyn.com, the default relay for new profiles. `ZETLYN_PORTRAIT_SERVER` sets
another. Zetlyn uses the relay's library for the profile's form, signatures and sealing, and runs
it for tests as `zetlyn relay [PORT] [FOLDER]` (7600 and `./relay` by default).

## Proving who you are in the directory

A public profile ("public": listed in the relay's directory; "by link only": not listed) can name
your own website. Put a file at `https://<your-domain>/.well-known/zetlyn-agent.txt` with your
agent's key (shown beside the field); when you publish, the relay checks that the file names that
key, and the directory shows ✓ your domain beside your name. Proof by e-mail needs a mail service on
zetlyn.com and comes once one is chosen (MILESTONE M5).

## Finding a time with people who have no Zetlyn

Today → "Find a time": a title, your first name, a note, and the times you offer. Zetlyn suggests
them from your free times (the busy times of all your calendars, never a title); you tick or add
your own. "Make the link" leaves the invitation at the relay, sealed with a key that lives only in
the link after `#`, which browsers never send. You send the link yourself, with the ready text (by
WhatsApp, SMS, your mail app, or a Gmail draft where you allowed it); Zetlyn never sends it.

Whoever opens it ticks the times that suit, with their name and a note; the answer is encrypted in
their browser to a key only your Zetlyn holds. The relay keeps sealed bytes only: no title, no
time, no name. Zetlyn takes the answers every three minutes while the invitation is open (a changed
answer replaces the earlier one) and shows them per time, the best so far marked; Today says when
answers came, and when everyone you invited answered. You fix the time: the page then shows it to
everyone who opens the link again, with "Add to my calendar", and you get a short text to send.
"It does not take place" says so on the page; "Withdraw" removes it from the relay. The page has
one quiet line about Zetlyn and keeps nothing about the invitee (`meet.rs`; the relay's `meet.rs`).

## Shared matters

Today → "Shared matters": a matter of several people ("Moving house", "Grandma's 80th"): dates,
tasks with who does them, notes. It is one log of changes, sealed with a key that lives only in the
matter's link (`https://zetlyn.com/s/#…`) and kept at the relay as a sealed mailbox; the relay sees
nothing readable. Everyone with the link may change everything; each change is signed inside by its
author (a browser's own key, or your Zetlyn's), so each shows who made it, and a change whose
signature does not hold is not taken. Members without Zetlyn open the link; members with Zetlyn
join with it ("Join one") and their Zetlyn keeps a full copy, fetched every two minutes. What others
changed comes to Today for your briefing. Only what someone puts in is in it, nothing else of
yours. **Documents** (up to 10 MB each, 50 MB a matter) are encrypted in the member's browser or
Zetlyn before they leave, kept at the relay as sealed bytes, and checked against their SHA-256 when
opened; in Zetlyn a document from someone else is always a download, never shown inside its page,
and one changed at the relay is refused. **Reminders:** your Zetlyn puts your own tasks (by your
name in the matter) on Today two days before their day or when overdue, and the matter's dates the
day before and on the day, with Done and Got it; the maker also sees others' tasks left undone close
to their day, with a short reminder text to send them. **Inviting** someone whose agent you are
connected to (family, partner, friend) goes through their agent (A2A, purpose "A shared matter"):
their Zetlyn shows it, and they join only with their own click. The maker can delete it for
everyone; a member can leave (`shared.rs`; the relay's `shared.rs`).

## Trying it on one computer

Run a second Zetlyn in another folder with another `ZETLYN_PORT` and connect the two.

Two test suites do this on their own:

- `tests/a2a-e2e.sh` runs three instances in temporary folders. It checks signed cards, that
  strangers and unsigned calls are refused, "not shared", consent first, standing consent at most
  three times a week, and the demo.
- `tests/relay-e2e.py` checks the public agent through a local relay.

Neither needs the model.
