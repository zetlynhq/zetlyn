# Connections

Connections are where Zetlyn reads from: mail, calendars and folders. You add them in
Settings → Connections; you can have as many as you like. Each has its own accounts or calendars,
its area of life and how often it looks. A connection is only the access: it takes no mail by
itself. Which mail a mandate takes (only the inbox or all incoming mail, and your sent mail too) and how far back is set at
the mandate's start ([Flows](flows.md)); reading your whole archive once is [its own
step](archive.md).

Connections read. Nothing is ever sent, moved or deleted. Only a Google account you allow to write
may also take a reply draft into Gmail or an appointment into your calendar, each time only when
you press the button for it.

## Mail and Calendar on a Mac

Zetlyn reads the accounts set up in the Mail app (iCloud, Google, Exchange, IMAP) from Mail's own
files (`~/Library/Mail/V10`), and the calendars set up in the Calendar app. It needs no passwords.

- **Full Disk Access:** the program that starts Zetlyn needs it, under System Settings → Privacy &
  Security. When installed, that is Zetlyn itself; when you start it from a terminal, it is the
  terminal.
- **Account names:** macOS asks once whether Zetlyn may control Mail, to read the account names.
- **Check what Zetlyn sees:** `zetlyn mail accounts` lists the accounts and mailboxes, read-only.

## Google account (Gmail, Google Calendar)

You sign in with your Google account in the browser. Google then gives Zetlyn the right to read
(`gmail.readonly`), unless you choose to allow writing. No password is kept, and removing the
connection withdraws Zetlyn's access at Google.

Zetlyn asks Google only what changed. After a complete look at Gmail it keeps where the mailbox
stood (Gmail's history position), and the next look for the same mandates asks only what came in
since. A calendar's next read asks only what changed since the last one (its sync token), and once a
day the calendar is read whole as the window moves on. Both are kept in memory only. A full read
happens after a restart, when a mandate is added or wants mail from further back, and when Google no
longer knows where Zetlyn stood. However many mandates read one connection, its requests go to
Google one at a time, and when Google asks Zetlyn to wait, it waits and the connection's page says
until when.

## Microsoft account (Outlook, Microsoft 365)

You sign in with your Microsoft account in the browser: Outlook.com and Hotmail, or Microsoft 365 at
work. Microsoft then gives Zetlyn the right to read your mail (`Mail.Read`) and nothing else: no
sending, no changes, no deleting. No password is kept. Zetlyn lists new mail through Microsoft Graph
and fetches each message whole (its MIME), as it does for Gmail; it reads the inbox and the other
folders of incoming mail, never drafts, junk or deleted items, and your sent items only for a mandate
that wants your sent mail. Microsoft has no way for Zetlyn's app to withdraw its own access: removing
the connection forgets it here, and the page says where to withdraw it in your Microsoft account
(account.microsoft.com → Privacy → Apps and services; at work myapps.microsoft.com); while another
connection still reads the same account, nothing is said, as withdrawing it would end that one too.

The Outlook calendar is a connection of its own: you sign in for calendars (`Calendars.Read`, nothing
else), pick the calendars, and Zetlyn reads them when something needs its appointments, at most every
15 minutes, from two days back to two months ahead, recurring events expanded by Microsoft, times in
UTC; cancelled events and invitations you declined are left out; kept in memory only.

Zetlyn's app at Microsoft is a public desktop app without a secret; its client id is built in from
`oauth-clients.local.env` (`ZETLYN_MICROSOFT_CLIENT_ID=…`), like Google's.

## Mail account (IMAP)

Settings → Connections → Add a mail connection → **Mail account (IMAP)**.

- **What you give it:** your address and an app password. Gmail, iCloud, Outlook, GMX and web.de
  all give one.
- **Server:** filled in for known providers; the login is tried before it is saved.
- **Read-only by design:** Zetlyn's IMAP client knows only reading commands and never marks mail as
  read.

## Calendar link (iCal)

A calendar's secret iCal address (Google, iCloud and Outlook all give one). Like a Google calendar it is
read only when something needs its appointments (Today, Ahead, the briefing, finding a date, a mandate),
at most every 15 minutes: one nothing asks for is not read.
The link can only be read from.

## Folders on this computer

A mandate can start on each new file in a folder, subfolders too: PDFs, scans, photos and text. It
reads only, and has its own access switch, "Folders on this computer".

## Where passwords and links are kept

On this computer, in one sealed file (`data/secrets.sealed`), and never in the log.

## Tests

`tests/connections-e2e.py` checks the IMAP account and the calendar link against a fake server with
made-up mail. `tests/matters-mail-e2e.py` checks reading sent mail from an IMAP account and a reply
closing what it answers. `tests/outlook-e2e.py` checks the Microsoft sign-in and Outlook mail against a fake Microsoft.
`tests/oauth-e2e.py` checks signing in and access against a fake Google. Build first.
