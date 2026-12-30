"""Starting and stopping Zetlyn in the e2e suites on macOS, Linux and Windows (2026-12-26).

Each instance leads its own process group. Stopping it is the stop it expects: SIGTERM on macOS
and Linux, Ctrl+Break on Windows (as Ctrl+C in a terminal); it is killed only if it has not ended
in time.
"""
import os, signal, subprocess

WINDOWS = os.name == "nt"
EXE = ".exe" if WINDOWS else ""
ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
BIN = os.path.join(ROOT, "target", "release", "zetlyn" + EXE)


def spawn(args, **kw):
    """Popen in its own process group."""
    if WINDOWS:
        kw["creationflags"] = kw.get("creationflags", 0) | subprocess.CREATE_NEW_PROCESS_GROUP
    else:
        kw["start_new_session"] = True
    return subprocess.Popen(args, **kw)


def stop(p, timeout=30):
    """Asks the process group to end, waits, and kills it only if it is still there."""
    if p.poll() is not None:
        return
    try:
        if WINDOWS:
            os.kill(p.pid, signal.CTRL_BREAK_EVENT)
        else:
            os.killpg(p.pid, signal.SIGTERM)
    except OSError:
        pass
    try:
        p.wait(timeout)
    except subprocess.TimeoutExpired:
        if WINDOWS:
            subprocess.run(["taskkill", "/PID", str(p.pid), "/T", "/F"], capture_output=True)
        else:
            try:
                os.killpg(p.pid, signal.SIGKILL)
            except OSError:
                pass
        p.wait(10)


def commands():
    """The command lines of the running processes."""
    if WINDOWS:
        out = subprocess.run(["powershell", "-NoProfile", "-Command", "Get-CimInstance Win32_Process | ForEach-Object { $_.CommandLine }"], capture_output=True, text=True).stdout
    else:
        out = subprocess.run(["ps", "-A", "-o", "command="], capture_output=True, text=True).stdout
    return out


CHROME = {
    "darwin": "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
}.get(__import__("sys").platform, "")


def browser(driver, args, here, port, timeout=240):
    """Runs a suite's node driver against headless Chrome (tests/browser.mjs): Chrome on `port` with its
    own profile in `here`, the driver as `here/drv.mjs` (it imports `connect` from `./browser.mjs`),
    its last printed line read as JSON. None when this computer has no Chrome or node (the suite
    then says it skipped that part)."""
    import json, shutil
    if not (CHROME and os.path.exists(CHROME) and shutil.which("node")):
        return None
    os.makedirs(here, exist_ok=True)
    shutil.copy(os.path.join(ROOT, "tests", "browser.mjs"), os.path.join(here, "browser.mjs"))
    drv = os.path.join(here, "drv.mjs")
    open(drv, "w").write(driver)
    chrome = spawn([CHROME, "--headless=new", "--remote-debugging-port=%d" % port, "--user-data-dir=" + os.path.join(here, "chrome-profile"), "--no-first-run", "about:blank"], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    try:
        out = subprocess.run(["node", drv, *[str(a) for a in args]], capture_output=True, text=True, timeout=timeout)
    finally:
        stop(chrome, 10)
    lines = out.stdout.strip().splitlines()
    try:
        return json.loads(lines[-1]) if lines else {"driver_error": out.stderr[-1500:]}
    except ValueError:
        return {"driver_error": (out.stdout[-800:] + out.stderr[-800:])}
