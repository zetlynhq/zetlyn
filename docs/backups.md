# Backups

Zetlyn's value grows with what it keeps for you over years, so losing it must not be possible
(MILESTONE.md M0 0.1). A backup is **everything Zetlyn keeps, in one file encrypted to your recovery
key**; restored, Zetlyn is exactly as it was when the backup was made (founder, 2026-12-28). Not in it:
the models (they download again) and the search index (it rebuilds itself).

Settings → Backups offers three things (founder, 2026-12-28: nothing else):

## Back up now

Any time, into a folder you choose (type its path or press **Choose…** for your system's picker): a
USB stick, an external disk. The first time, Zetlyn first makes your **recovery key** and shows it
once:

```
GMPEN-84KRA-08X32-M3SP2-HZNHB-0BDXP-D205R-QH1DS-WE61A-QCG4B-0Q550
```

(an example; yours is your own), with its mark (8 characters) to label it. Write it down or put it in
your password manager. Zetlyn keeps only its public half: it can write backups but never read them.
Without the key, nobody can read or restore a backup, Zetlyn included; with it, any computer can.

## Daily backup

Set up once with a folder (an external disk or a NAS is best: a copy on the same disk does not help
when the disk fails); the recovery key first if there is none yet. Then Zetlyn backs up there every
day, keeps the newest of each of the last 7 days and of the 4 weeks before them, and shows the last
and the next backup. One that fails (the disk not connected, the folder full) shows as a problem on
Today and is tried again within the hour. It can be turned off.

## Restore from a backup

Settings → Backups → Restore… (or the first screen of a new Zetlyn: "Restore Zetlyn from a backup"):
the backup file and your recovery key, and the yes to *"replace this Zetlyn: what is newer than the
backup is lost"* (wanted: a restore puts Zetlyn back exactly as it was). Zetlyn reads and checks the
whole backup, starts again (installed, by itself; else you start it again) and puts it in place before
anything else runs. The state it replaced is kept aside in a hidden folder, `.before-restore-<time>/`
in the working folder.

From a terminal, into an empty folder on any computer: `zetlyn restore <backup file>`, then start
Zetlyn there.

Either way, everything is checked before anything is written: a wrong key, a typo in it, a changed or
cut-off file is refused, and nothing half restored stays behind. The restored Zetlyn goes on backing up
as before, to the same recovery key.

## What a backup holds

Everything Zetlyn keeps: what you told it, mandates and their results, documents, connections with
their sealed passwords and sign-ins, what reading your archive found, block apps, and the key. The
kernel's part comes from `kernable export`, which signs a checkpoint first; a manifest lists every
entry's size and SHA-256. A backup is written under a hidden name and renamed only when complete.
Copying the working folder by hand while Zetlyn runs can catch its records halfway; a backup cannot.

It also holds a readable copy of your world (Markdown, JSON, your documents as their files, no
secret), which `zetlyn open <backup file> <folder>` unpacks with the recovery key and no Zetlyn
running.

## The file

`zetlyn-backup-<date>-<time>.zbk`, format 1: `ZBK1`, a fresh X25519 public key, then chunks of at most
1 MiB, each a `u32` length and ChaCha20-Poly1305 ciphertext under a key from X25519 with the recovery
key. A chunk's nonce is its number and whether it is the last, so chunks cannot be reordered, dropped
or cut off unnoticed. Inside: entries one after the other (`E`, path, size, bytes): `kernel.export`,
Zetlyn's own files, the readable copy under `readable/`, `MANIFEST.json` last, `Z` at the end. The recovery key is the X25519 secret: 32 bytes and a 2-byte check, in
Crockford's base32 (no I, L, O or U), groups of five. Code: `src/backup.rs`.

## Tests

`tests/backup-e2e.py` (in CI on macOS, Linux and Windows): the recovery key made once; a made-up
instance backed up daily and into a folder picked by hand, the backup encrypted; its readable copy
opened by `zetlyn open` (Markdown, JSON, original documents, no secret); `zetlyn restore` refusing a
folder with files, a typo in the key and a changed file, then restoring into an empty folder: world,
mandate, a document and a calendar link whose sealed secret still reads, all back; restoring in the
app only with the yes to replacing, then exactly the backup: what was newer is gone, the replaced
state kept aside.
