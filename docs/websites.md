# Websites under control

Today → "Websites": your portals (insurance, utilities, tax office, bank). You say in words what
Zetlyn should fetch there ("Download the newest statement from the postbox", "Read my contract
number and monthly premium"), and it does it in **its own browser window**: a separate profile of
the Chrome or Edge on your computer, in `browser/` of the working folder. Your everyday browser is
not touched (decided 2026-12-28).

## Logging in

Add a site, then "Log in in Zetlyn's window": a window of Zetlyn's profile opens at the site and you
log in there yourself. Zetlyn never sees, types or keeps a password. It keeps the session the site
gives (its cookies), sealed with this computer's key and only for the sites in your list, and gives
it back to its window at each run; a site that ends sessions sends you back to log in, and Zetlyn
says so.

## How a run works

The local model sees the page as data (its address, title, text, and its numbered links, buttons
and fields) and chooses one next step: open a link, download a document, read values, type into a
search field, done, or stuck. Fixed limits in code hold whatever it chooses:

- only the sites in your list (and their own subdomains): a step that leads elsewhere stops the run;
- never a password, payment or signature field; typing only into a search field;
- never a button that sends a filled form, pays, buys, orders, signs, deletes, cancels or logs out;
- at most 15 steps and three minutes; the same step three times stops it;
- a login page stops it, and asks you to log in.

Values are kept only as written on the page; one written differently (12.90 for 12,90) is marked
unsure, and one not on the page is not kept. Documents are kept only if they are documents (PDF,
CSV, pictures, spreadsheets), not saved web pages.

"Try it now" shows what happened step by step and keeps nothing. "Hand it over" makes a mandate that
runs every week or month; the documents it downloads are sorted, invoices read, everything kept,
like your bills. Every run and the pages it opened are listed in Tools ("Websites in Zetlyn's
window"), never their content.

## Filling in a form

"Fill it in Zetlyn's window", with what you write ("Open Change my address and fill in: street
Musterstraße 5, postcode 12345, city Berlin"): Zetlyn opens its window where you can see it, finds the
form and fills it. Fixed limits again: every value it types must stand in what you wrote, so nothing
is made up and nothing else of yours goes in; never a password, payment, IBAN or signature field;
never a box to tick (terms, consent), a choice or a file: those are yours. It never presses the
button that sends or saves: when it reaches for it, it stops, and the window stays open for you to
check, tick what is yours to tick, and press the site's Send yourself, or close it.
