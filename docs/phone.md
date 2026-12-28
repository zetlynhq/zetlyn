# Your phone

Today and your decisions on your phone, while your data stays on your computer (MILESTONE.md M0
0.5). The phone reaches your Zetlyn through the relay on zetlyn.com, end to end encrypted: the relay
passes sealed messages on and sees only that a phone and a Zetlyn talk, when and how much.

## Pairing

Settings → **Your phone** → **Show a pairing code**: a QR code, valid ten minutes, for one phone.
Scanned with the phone's camera, it opens Zetlyn's page on zetlyn.com, where the phone makes its own
keys and sends a hello. Settings then shows *"… asks to be paired"*: **Allow to watch**, **Allow to
decide** or **Refuse**. Only allow a phone you just scanned the code with.

The code carries, in its fragment only (never sent to a server in a URL): the channel, a token for the
relay, a secret only your Zetlyn checks, and your Zetlyn's keys. The relay holds just the token's hash,
for one pairing; without the secret no hello is accepted, so the relay cannot pair a phone of its own.

## The page on your phone

`zetlyn.com/m/` (served by the relay, under a strict content policy: its own script only, connections
only to the relay, never framed). At pairing it makes a **passkey** (Face ID or your fingerprint) and
the phone's own keys (Ed25519 and X25519 in the browser, which no script can read out), and removes the
code's secrets from the address bar. Then: **Today** (what needs you, with Done and Later, or Take and
Not needed, when the phone may decide), **This week** (what Zetlyn took off your hands) and **Ahead**.
Every decision asks for the passkey first; without its yes nothing is decided. **Notifications**
switches on the empty push (on an iPhone, after Share → Add to Home Screen).

The passkey asks *you* before every decision on the phone; it is not yet bound to the phone's keys
(that would take the WebAuthn PRF extension). The keys themselves never leave the phone's browser.

## What a phone may do

| | Watch | Decide |
|---|---|---|
| Today: what needs you, dates close at hand, whether Zetlyn was off | ✓ | ✓ |
| What Zetlyn took off your hands, Ahead | ✓ | ✓ |
| Mark a date done, put it off, answer a question of a run | | ✓ |
| Anything else (paying, signing, deleting, approving programs, settings) | | |

Every decision counts and shows in Activity as *decided on your phone*. You change how a phone may act,
or remove it, in Settings → Your phone; a removed phone is refused by the relay at once.

## Encryption

What the phone sends is sealed to your Zetlyn (X25519 + AES-256-GCM, which browsers do themselves) and
signed inside by the phone's own key; each answer is sealed to that phone and signed by your Zetlyn.
The relay can neither read nor forge either side, nor send an old message again (each is answered
once). Your Zetlyn's keys come from its instance key, like every other key.

## While your computer is off

Settings → Your phone → *While this computer is off*: either a message waits two minutes and is gone
(your phone reaches Zetlyn only while it runs), or messages wait, encrypted, up to seven days at the
relay, and Zetlyn takes them when it is back.

## Notifications

They carry no content: when something cannot wait (as Settings → Notifications says), your phones
are woken with an empty push and show "Zetlyn: something is waiting". **Send a test notification**
checks it.

## Asking the relay only with a reason

While no phone is paired and none is being paired, Zetlyn does not contact the relay at all. Then it
fetches every few seconds, slower when nothing happens.

## Tests

`tests/phone-web-e2e.py`: the page in headless Chrome as a phone, with a simulated passkey: pairing,
the code's secrets out of the address bar, Today, a decision with and without the passkey's yes, the
week and Ahead, removal, the content policy, no script errors.

`tests/phone-e2e.py`: a relay, a Zetlyn and a phone played with a browser's keys and sealing, on one
computer: pairing (a hello without the secret's proof refused), watch and decide, Activity, forged and
repeated messages unanswered, live or keep, an empty notification, removal; the relay never holds
the phone's name or anything readable. The relay's own side: `tests/devices.py` in zetlyn-relay.
