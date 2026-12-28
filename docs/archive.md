# What I could take off your hands: reading your archive

Zetlyn can read the whole history of your mail once, and the documents you add, to find what
changes something for you: dates you are bound to, work that comes again and again, and what is
still waiting for you. Everything happens on your computer. Nothing is sent, moved or changed,
and old mail is never acted on: new mail keeps the rules of your mandates.

Open it from Today (**From your mail**) or at `/archive`.

## What is read

- **Mail:** every connection that is on. The Mail app on a Mac is read through Mail's own index,
  one account per connection. Gmail is read straight from Google through the read-only access,
  attachments included. IMAP accounts are read from the server. Trash, junk and drafts are left
  out. Your sent mail is read too, from Gmail and IMAP (the Mail app not yet): which mails it
  answers comes from its headers, without the model; the local model reads the last 60 days of it
  for what you promised.
- **Documents you add:** PDFs and pictures (PNG, JPG, TIF), dropped on the page or chosen. They
  are kept in the data store. A scan or photo needs text recognition, which you download in
  Settings once.

Reading starts only when you press **Read my mail archive**: Today offers it as step one once a
mail connection is set up. Your yes is kept, so after a restart it goes on where it was until
everything has been read once; a pause holds across restarts too. It reads the last 24 months
first, newest first (with your documents), so the first findings come within hours; older mail
follows when the computer has been left alone for 5 minutes (on a Mac; elsewhere straight on). It
waits while the computer runs on battery and goes on when it is plugged in, with Zetlyn's window
closed too. The local model needs about 3 seconds a mail, so a large mailbox takes a few nights.
**Read what is new** later reads only what came since.

The three most pressing findings (the next notice deadline, the newest open request, one thing to
hand over) show on Today with their buttons; the rest is on this page.

## What is asked of each mail

The local model fills in fixed fields only: whether the mail is about an obligation (a contract,
insurance, subscription, membership, lease, loan, tax duty), a bill or a request to you; the
counterpart; amount, how often it is paid and how long it renews for; due, end or renewal dates
and the notice period; and what could be handed over. No catalogue of kinds or areas, no free text.
Where the model is known to slip, code checks it: no kind of obligation on a bill, a whole amount
gets its cents back from the text ("39,99"), a request gets its deadline from "by 15.01.2027".

## What you see

- **Dates that would otherwise surprise you:** obligations, one per counterpart, with the next
  renewal and the last day for notice. If that day has passed, the card says so and shows the next
  chance to end it. **Watch this** puts it into Your world, so it shows in Ahead; **Not mine**
  keeps it from coming back.
- **What I could take over:** work that recurs in the last 12 months (from 3 bills, 4 requests, 6
  deliveries or 2 tax letters), with a mandate in words. **Hand over** opens the drawer with those
  words, as when you tell Zetlyn yourself; **Not now** asks again in 3 months.
- **Still open:** requests to you from the last 60 days, with their deadline if they have one,
  unless your sent mail answers them; and what you promised in your sent mail in the same time,
  with its date from the text. **Keep track** puts either into Your world as an open matter, with
  whom; a tracked request is closed later by your reply to it ([Open matters](flows.md)).
- **Where it comes from:** each date, notice period and amount on a card shows the passage it
  stands in and whether it is **checked** (found as written and passing the rules, e.g. "three
  months" read as a 3-month notice) or **unsure**, with why; **Open** shows the whole mail or
  document with the passage marked. How sure comes from these checks, never from the model.
- **Two sources disagree:** when your mails and documents give a counterpart different notice
  periods or renewal dates (each date carried on to its next renewal first, so last year's letter
  and this year's agree when they mean the same), both values are shown with their sources, on the
  card and under Needs you. Your pick is kept as your correction for that counterpart and counts
  from then on, in Ahead too if you watch it; a newer mail that says otherwise again is named on the
  card, not taken. Corrections are kept in `data/corrections.jsonl`, plain and yours only.
- **Ask about your mail:** a question is answered by the local model from the best matching mails
  and documents, naming the ones it used.

Every decision is listed under **Decisions** and can be undone: a watched date leaves Your world, a
suggestion comes back. A mandate you made from a suggestion stays; you stop it on its page.

## Where it is kept

In `data/archive/` of the working folder: `findings.jsonl` (one line per mail or document read),
`decisions.jsonl`, `documents.jsonl` (the documents you added; the files themselves are in the
data store) and `index.db` (the words, for questions). They are plain files like the data store and
the Mail app's own, readable only by your user. Removing the folder makes Zetlyn read again from
the start.

## Trying it

`tests/archive-e2e.py` reads a fake Gmail account and made-up documents end to end. It needs the
built-in model, so it runs on your computer and not in CI. For a look at your own mail without
the app, `zetlyn scan-mail FOLDER [COUNT]` and `zetlyn scan-docs FOLDER OUT [COUNT]` read a sample
into a folder of your choice, with the same fields.
