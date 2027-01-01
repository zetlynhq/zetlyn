# The working folder

Zetlyn works in the folder it is started in. The install command uses `~/zetlyn`
(`%USERPROFILE%\zetlyn` on Windows).

| Path | What it holds |
|---|---|
| `data/` | The data: the kernel's event log (`events.db`), vault (`vault.db`), snapshots (`snapshots.db`), the data store with all documents (`files/`) and the kernel's log (`kernel.log`); Zetlyn's search index (`search.sealed`, encrypted, which it rebuilds by itself); what reading your archive found (`archive/`: findings, decisions, the documents you added and the words for questions, plain like the data store; see [Reading your archive](archive.md)); your skills (`skills/<id>/SKILL.md`, earlier versions beside it) and the repairs Zetlyn applied, for Undo (`repairs.json`) |
| `blocks/` | Installed block apps, their shared Rust build folder, and the builder's folders: a mandate described in words (`compose/`), a repair (`repairs/`), a block built with Claude Code |
| `browser/` | Zetlyn's own browser profile for your websites (`profile/`), the sessions your sites gave (`sessions.sealed`, encrypted), downloads while a run is under way; not in backups (after a restore you log in again) |
| `models/` | Models downloaded on request (search by meaning; text recognition in `models/ocr/`) |
| `.keys/` | The keys |

The `-wal`, `-shm` and `.lock` files in `data/` belong to SQLite and kernable.

## The one key that matters

**`.keys/instance.key`** is the one key that matters. Zetlyn derives every other key from it:

- the root key that signs grants stays in memory;
- `root.pub`, `app.key`/`app.grant` and `blocks/…` are written again at every start.

**Never replace the key.** To back up, use Settings → Backups ([Backups](backups.md)): every day a
complete, checked copy, encrypted to your recovery key. Copying `data/` by hand while Zetlyn runs
can catch its records halfway; stop Zetlyn first if you do.

## Where Zetlyn starts

Zetlyn starts only in an empty folder or in an existing working folder (one that has
`.keys/instance.key`). Anywhere else it refuses, so it never spreads files into a folder.
