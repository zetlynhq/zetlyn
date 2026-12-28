# Always on

A personal agent should keep working while you sleep, travel or are on holiday. On a laptop that
sleeps, Zetlyn makes up what it missed when it is back, and says so; on a computer of yours that is
always on, nothing is missed (MILESTONE.md M0 0.3). Your data stays on that computer either way.

## What Zetlyn does about time it was off

Every minute Zetlyn notes that it runs. When it starts again after being off, or finds that the
computer slept, and the gap was 15 minutes or more, Today says so once:

> **Zetlyn was not running: Mon 28 Dec 22:10 – Tue 29 Dec 07:30 (9 h 20 min).** Checked late:
> scheduled runs, made now: Morning briefing · mail, looked at now: Gmail · dates that came: Send Anna
> the photos (due).

- A daily run that was due meanwhile runs once when Zetlyn is back (missed for days, it says since
  when).
- Mail and calendars are read at once, from where they left off.
- Dates that came meanwhile show on Today as usual (close at hand, or due).
- **Got it** puts the note away; the last 20 gaps are kept in `data/off.json`.

## Keep this computer awake

Settings → About → **Keep this computer awake** (off by default): while Zetlyn runs, the computer does
not go to sleep by itself; the screen may still turn off. Switched off, or when Zetlyn ends, the
computer sleeps as its energy settings say.

- macOS: `caffeinate -is`, tied to Zetlyn's process.
- Linux: `systemd-inhibit` (where systemd runs).
- Windows: the system is told it is required.

## A Mac that is always on (a Mac mini)

1. Install Zetlyn as usual ([Install](install.md)).
2. Settings → About: **Start at login** on, **Keep this computer awake** on.
3. So that it comes back on its own after a power cut, in System Settings → Energy: *Start up
   automatically after a power failure*; and log in automatically (System Settings → Users & Groups),
   since Zetlyn is a login item of your user.

## A Linux server

1. Install Zetlyn with the install command ([Install](install.md)): a systemd service of your user.
2. Settings → About: **Start at login** on (the service enabled).
3. So that it runs without anyone logged in, and starts when the server starts:

   ```
   loginctl enable-linger "$USER"
   ```

4. On a server that should never sleep, **Keep this computer awake** is not needed; on a desktop it is.

## A NAS or home server with Docker

The image is built from Zetlyn's source; kernable comes from its official release, checked. In the
repository:

```
docker compose -f docker/compose.yaml up -d --build
```

- The working folder is `docker/zetlyn-data/` next to the compose file (the volume `/data`): back it up
  with Settings → Backups like any working folder.
- `restart: unless-stopped`: Docker starts Zetlyn again after a crash or a restart of the NAS.
- The container runs in the host's network (`network_mode: host`), because Zetlyn's page listens on
  127.0.0.1 only.

## Reaching the page from your laptop

Zetlyn's page answers only on the computer it runs on (127.0.0.1), and only to its own address, so
nothing else on the network can reach it. Until paired devices exist (MILESTONE.md M0 0.5), reach it
through an SSH tunnel:

```
ssh -N -L 7240:127.0.0.1:7240 you@your-server
```

and open <http://127.0.0.1:7240> on your laptop. The tunnel is encrypted and needs your SSH login;
Zetlyn itself is not opened to the network.

## Tests

`tests/alwayson-e2e.py` (in CI on macOS, Linux and Windows): Zetlyn started again a day later (the test
clock) says on Today that it was not running and what it checked late (the daily run that was due, the
date that came); a start right after a stop says nothing; **Keep this computer awake** off by default,
holding the computer awake when switched on (macOS: caffeinate tied to Zetlyn) and letting go when
switched off. The Docker image was built and run locally (2026-12-28): Zetlyn starts in it and answers
on the host's network.
