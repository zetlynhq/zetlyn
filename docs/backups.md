# Backups

Zetlyn's value grows with what it keeps for you over years, so losing it must not be possible
(MILESTONE.md M0 0.1). A backup and an export are one thing (founder, 2026-12-28): **every backup is
complete both ways**. It restores Zetlyn completely, and it holds your world as readable files, which
you can open with your recovery key without any Zetlyn, so it is never locked in.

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
  block apps, and the key; and a **readable copy** of your world (see below). Not the models (they
  download again) and not the search index (it rebuilds itself).
- **Back up now into another folder:** the same complete backup, once, somewhere else (a USB stick,
  a folder to take along). Nothing is removed there.
- **Complete and checked:** the kernel's part comes from `kernable export`, which signs a checkpoint
  first; a manifest lists every entry's size and SHA-256. A backup is written under a hidden name and
  renamed only when complete. Copying the working folder by hand while Zetlyn runs can catch its
  records halfway; a backup cannot.
- **Kept:** the newest of each of the last 7 days and of the 4 weeks before them. Older backups
  Zetlyn made are removed from the folder.
- **A new recovery key** (Settings → Backups, if you lost yours): backups from then on need the new
  key, older ones still the old.

## Restoring

**In the app:** a new Zetlyn (the first screen: "Restore Zetlyn from a backup", or Settings → Backups
→ Restore…) takes the backup file's path and your recovery key. It reads and checks the whole backup,
then starts again (installed, by itself; else you start it again) and puts it in place before
anything else runs. What the new Zetlyn held is kept aside in `.before-restore-<time>/`, not deleted.
A Zetlyn that already holds things of yours refuses: restoring never mixes two.

**From a terminal:** install Zetlyn, make an empty folder, and in it run

```
zetlyn restore /Volumes/Backup/Zetlyn/zetlyn-backup-2026-12-28-102707.zbk
```

It asks for the recovery key (or takes it from `ZETLYN_RECOVERY_KEY`); then start Zetlyn there.

Either way, everything is checked before anything is written: a wrong key, a typo in it, a changed or
cut-off file is refused, and nothing half restored stays behind. The restored Zetlyn has everything as
it was and goes on backing up to the same recovery key.

## Opening a backup: the readable copy

Every backup holds your world as readable files. Open it with the recovery key, in Settings → Backups
→ Open a backup, or with no Zetlyn running:

```
zetlyn open /Volumes/Backup/Zetlyn/zetlyn-backup-2026-12-28-102707.zbk ~/Documents/zetlyn-copy
```

into a new or empty folder:

- `world/`: what Zetlyn knows of your world, one Markdown file per kind (people, contracts, promises,
  waiting for, …), each with its dates, notes and where it came from;
- `about-you.md`, `mandates.md`, `results.md`, `from-your-mail.md`;
- `documents/`: your documents as their original files, by mandate and those you added;
- `zetlyn.json`: all of it as JSON.

The readable copy holds no secret (no passwords, no sign-ins, no calendar link addresses): those stay
in the rest of the backup, for restoring. Code: `src/export.rs`.

## The file

`zetlyn-backup-<date>-<time>.zbk`, format 1: `ZBK1`, a fresh X25519 public key, then chunks of at most
1 MiB, each a `u32` length and ChaCha20-Poly1305 ciphertext under a key from X25519 with the recovery
key. A chunk's nonce is its number and whether it is the last, so chunks cannot be reordered, dropped
or cut off unnoticed. Inside: entries one after the other (`E`, path, size, bytes): `kernel.export`,
Zetlyn's own files, the readable copy under `readable/`, `MANIFEST.json` last, `Z` at the end. The recovery key is the X25519 secret: 32 bytes and a 2-byte check, in
Crockford's base32 (no I, L, O or U), groups of five. Code: `src/backup.rs`.

## Tests

`tests/backup-e2e.py` (in CI on macOS, Linux and Windows): a made-up instance backed up (daily folder
and once into another), the backup encrypted; its readable copy opened in the app and by `zetlyn open`
(Markdown, JSON, original documents, no secret); `zetlyn restore` refusing a folder with files, a typo
in the key and a changed file, then restoring into an empty folder: world, mandate, a document and a
calendar link whose sealed secret still reads, all back; restoring in the app into a new Zetlyn as it
starts again, one that holds things refusing, what it held kept aside.
