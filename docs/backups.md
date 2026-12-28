# Backups and the export of your world

Zetlyn's value grows with what it keeps for you over years, so losing it must not be possible
(MILESTONE.md M0 0.1). Two things protect it: **backups** restore Zetlyn completely; the **export**
gives you your world as readable files, so it is never locked into Zetlyn.

## Backups

Set them up under **Settings → Backups**: choose a folder (an external disk or a NAS is best: a copy
on the same disk does not help when the disk fails). Zetlyn then shows you a **recovery key**, once:

```
GMPEN-84KRA-08X32-M3SP2-HZNHB-0BDXP-D205R-QH1DS-WE61A-QCG4B-0Q550
```

(an example; yours is your own). Write it down or put it in your password manager. Zetlyn keeps only
its public half: it can write backups but never read them. Without the key, nobody can read a backup,
Zetlyn included; with it, any computer can restore one. Its mark (8 characters, shown beside it) tells
keys apart.

- **Every day** a backup, and whenever you press **Back up now**. When one fails (the disk not
  connected, the folder full), it shows as a problem on Today and is tried again within the hour.
- **What one holds:** everything Zetlyn keeps: what you told it, mandates and their results,
  documents, connections with their sealed passwords and sign-ins, what reading your archive found,
  block apps, and the key. Not the models (they download again) and not the search index (it
  rebuilds itself).
- **Complete and checked:** the kernel's part comes from `kernable export`, which signs a checkpoint
  first; a manifest lists every entry's size and SHA-256. A backup is written under a hidden name and
  renamed only when complete. Copying the working folder by hand while Zetlyn runs can catch its
  records halfway; a backup cannot.
- **Kept:** the newest of each of the last 7 days and of the 4 weeks before them. Older backups
  Zetlyn made are removed from the folder.
- **A new recovery key** (Settings → Backups, if you lost yours): backups from then on need the new
  key, older ones still the old.

## Restoring

On this or another computer: install Zetlyn, make an empty folder, and in it run

```
zetlyn restore /Volumes/Backup/Zetlyn/zetlyn-backup-2026-12-28-102707.zbk
```

It asks for the recovery key (or takes it from `ZETLYN_RECOVERY_KEY`). Everything is checked before
anything is written: a wrong key, a typo in it, a changed or cut-off file is refused, and nothing half
restored stays behind. Then start Zetlyn in that folder: it is the working folder, with everything as
it was, and it goes on backing up to the same recovery key.

## The file

`zetlyn-backup-<date>-<time>.zbk`, format 1: `ZBK1`, a fresh X25519 public key, then chunks of at most
1 MiB, each a `u32` length and ChaCha20-Poly1305 ciphertext under a key from X25519 with the recovery
key. A chunk's nonce is its number and whether it is the last, so chunks cannot be reordered, dropped
or cut off unnoticed. Inside: entries one after the other (`E`, path, size, bytes), `MANIFEST.json`
last, `Z` at the end. The recovery key is the X25519 secret: 32 bytes and a 2-byte check, in
Crockford's base32 (no I, L, O or U), groups of five. Code: `src/backup.rs`.

## The export of your world

Under **Settings → Backups → Export your world**, into a folder you choose:
`zetlyn-export-<date>-<time>/` with

- `world/`: what Zetlyn knows of your world, one Markdown file per kind (people, contracts, promises,
  waiting for, …), each with its dates, notes and where it came from;
- `about-you.md`, `mandates.md`, `results.md`, `from-your-mail.md`;
- `documents/`: your documents as their original files, by mandate and those you added;
- `zetlyn.json`: all of it as JSON.

No secret goes into it (no passwords, no sign-ins, no calendar link addresses). It is not a backup:
Zetlyn cannot be restored from it. Code: `src/export.rs`.

## Tests

`tests/backup-e2e.py` (in CI on macOS, Linux and Windows): a made-up instance backed up, the backup
encrypted, a restore refusing a folder with files, a typo in the key and a changed file, then restored
into an empty folder with its key: world, mandate, a document and a calendar link whose sealed secret
still reads, all back; the export's Markdown, JSON and original documents, with no secret in them.
