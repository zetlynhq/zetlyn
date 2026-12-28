//! Zetlyn as installed by `install.sh` (2026-12-22): an app, `Zetlyn.app`, and a macOS login item
//! of the user (a LaunchAgent in `~/Library/LaunchAgents`) that runs it in the working folder.
//!
//! - Opening the app (Finder, Spotlight, Launchpad) starts nothing itself: the app's program, run
//!   without arguments from inside `Zetlyn.app`, asks macOS to start the login item (if it is not
//!   running yet), waits for it and opens the browser. Zetlyn itself always runs under macOS, so
//!   Full Disk Access goes to Zetlyn, not to a terminal.
//! - Start at login is off by default (founder, 2026-12-22): the switch in Settings → About sets
//!   `RunAtLoad` in the login item's file. The login item names its own file in
//!   `ZETLYN_LAUNCH_AGENT`; without it Zetlyn was not installed this way and offers no switch.
//! - Restart: macOS ends and starts the login item again (`launchctl kickstart -k`), e.g. after
//!   Full Disk Access was given.
//! - Stop (2026-12-24, founder): Zetlyn ends itself as Ctrl+C would, cleanly. The login item has no
//!   KeepAlive, so it stays stopped until you open the app again.
//! - On Linux (2026-12-25): a systemd user service (`~/.config/systemd/user/zetlyn.service`) that
//!   names itself in `ZETLYN_SYSTEMD_UNIT`; start at login is the service enabled; restart is
//!   `systemctl --user restart`.
//! - On Windows (2026-12-26): `install.ps1` puts zetlyn.exe, kernable.exe and zetlynw.exe into
//!   `%LOCALAPPDATA%\Programs\Zetlyn`. zetlynw starts Zetlyn without a window and names itself in
//!   `ZETLYN_LAUNCHER`; start at login is its value in the registry's Run key; restart is zetlynw
//!   started to wait for this Zetlyn to end; stop is Zetlyn ending itself.

use std::{
    path::{Path, PathBuf},
    process::Command,
    time::{Duration, Instant},
};

use serde_json::{Value, json};

type BoxError = Box<dyn std::error::Error + Send + Sync>;

/// Stop in Settings (and restart on Windows): Zetlyn's main loop ends as on Ctrl+C.
pub static STOP: tokio::sync::Notify = tokio::sync::Notify::const_new();

/// Whether this program is the app's program, started by opening the app.
pub fn opened_as_app(args: &[String]) -> bool {
    args.is_empty()
        && std::env::current_exe().is_ok_and(|p| p.to_string_lossy().contains(".app/Contents/MacOS/"))
        && std::env::var_os("ZETLYN_LAUNCH_AGENT").is_none()
}

/// The login item's file, when Zetlyn runs as installed.
pub fn agent() -> Option<PathBuf> {
    std::env::var_os("ZETLYN_LAUNCH_AGENT").map(PathBuf::from).filter(|p| p.exists())
}

fn plist_get(file: &Path, key: &str) -> Option<String> {
    let out = Command::new("plutil").args(["-extract", key, "raw", "-o", "-"]).arg(file).output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
}

fn uid() -> u32 {
    #[cfg(unix)]
    // SAFETY: getuid has no preconditions and cannot fail.
    return unsafe { libc::getuid() };
    #[cfg(not(unix))]
    0
}

fn label(file: &Path) -> Option<String> {
    plist_get(file, "Label")
}

/// Whether Zetlyn runs as installed by the script: the login item on macOS, the systemd user
/// service on Linux.
pub fn installed() -> bool {
    agent().is_some() || unit().is_some() || launcher().is_some()
}

/// Windows: zetlynw.exe, which started this Zetlyn without a window, when installed by the script.
pub fn launcher() -> Option<PathBuf> {
    std::env::var_os("ZETLYN_LAUNCHER").map(PathBuf::from).filter(|p| p.exists())
}

/// Windows: the arguments zetlynw needs to start this Zetlyn again (its folder and port).
#[cfg(windows)]
fn launch_args() -> Vec<String> {
    let folder = std::env::current_dir().map(|d| d.display().to_string()).unwrap_or_default();
    let port = std::env::var("ZETLYN_PORT").unwrap_or_else(|_| "7240".into());
    vec!["--folder".into(), folder, "--port".into(), port, "--quiet".into()]
}

/// The systemd user service Zetlyn runs as on Linux, when installed by the script.
pub fn unit() -> Option<String> {
    std::env::var("ZETLYN_SYSTEMD_UNIT").ok().filter(|u| !u.is_empty())
}

fn systemctl(args: &[&str]) -> std::io::Result<std::process::Output> {
    Command::new("systemctl").arg("--user").args(args).output()
}

/// Start at login: whether Zetlyn runs as installed and whether the switch is on.
pub fn autostart() -> Value {
    #[cfg(windows)]
    if launcher().is_some() {
        return json!({ "installed": true, "on": crate::win::autostart() });
    }
    if let Some(u) = unit() {
        let on = systemctl(&["is-enabled", &u]).is_ok_and(|o| String::from_utf8_lossy(&o.stdout).trim() == "enabled");
        return json!({ "installed": true, "on": on });
    }
    match agent() {
        Some(f) => json!({ "installed": true, "on": plist_get(&f, "RunAtLoad").as_deref() == Some("true") }),
        None => json!({ "installed": false, "on": false }),
    }
}

/// Switches start at login on or off (the login item's `RunAtLoad`; macOS reads it at the next login).
pub fn set_autostart(on: bool) -> Result<Value, BoxError> {
    #[cfg(windows)]
    if let Some(l) = launcher() {
        let quote = |a: &str| if a.contains(' ') || a.is_empty() { format!("\"{a}\"") } else { a.to_string() };
        let command = std::iter::once(format!("\"{}\"", l.display())).chain(launch_args().iter().map(|a| quote(a))).collect::<Vec<_>>().join(" ");
        crate::win::set_autostart(on, &command).map_err(|e| format!("Windows did not take it: {e}"))?;
        return Ok(autostart());
    }
    if let Some(u) = unit() {
        let o = systemctl(&[if on { "enable" } else { "disable" }, &u])?;
        if !o.status.success() {
            return Err(format!("systemd did not take it: {}", String::from_utf8_lossy(&o.stderr).trim()).into());
        }
        return Ok(autostart());
    }
    let f = agent().ok_or("Zetlyn was not installed with the install script, so it has no login item to switch")?;
    let ok = Command::new("plutil").args(["-replace", "RunAtLoad", "-bool", if on { "true" } else { "false" }]).arg(&f).status()?;
    if !ok.success() {
        return Err(format!("could not change {}", f.display()).into());
    }
    Ok(autostart())
}

/// Asks macOS to end Zetlyn and start it again, a moment after this answer went out.
pub fn restart() -> Result<(), BoxError> {
    // Windows: zetlynw waits for this Zetlyn to end, then starts it again in the same folder.
    #[cfg(windows)]
    if let Some(l) = launcher() {
        Command::new(l).arg("--after").arg(std::process::id().to_string()).args(launch_args()).spawn()?;
        stop();
        return Ok(());
    }
    if let Some(u) = unit() {
        Command::new("sh").arg("-c").arg(format!("sleep 1; systemctl --user restart {u}")).spawn()?;
        return Ok(());
    }
    let f = agent().ok_or("Zetlyn was not installed with the install script: stop it and start it again yourself")?;
    let label = label(&f).ok_or("the login item has no label")?;
    Command::new("sh").arg("-c").arg(format!("sleep 1; launchctl kickstart -k gui/{}/{label}", uid())).spawn()?;
    Ok(())
}

/// Ends Zetlyn cleanly, a moment after this answer went out: the same signal as macOS or Ctrl+C
/// sends, so it stops its block apps, the model and the kernel as always.
pub fn stop() {
    std::thread::spawn(|| {
        std::thread::sleep(Duration::from_secs(1));
        STOP.notify_one();
    });
}

/// The login item whose program is this one: `~/Library/LaunchAgents/*.plist`.
fn own_agent() -> Option<PathBuf> {
    let me = std::env::current_exe().ok()?.canonicalize().ok()?;
    let dir = PathBuf::from(std::env::var_os("HOME")?).join("Library/LaunchAgents");
    std::fs::read_dir(dir).ok()?.flatten().map(|e| e.path()).find(|p| {
        p.extension().is_some_and(|x| x == "plist")
            && plist_get(p, "ProgramArguments.0").is_some_and(|prog| Path::new(&prog).canonicalize().is_ok_and(|q| q == me))
    })
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    #[test]
    fn the_login_item_an_app_makes_is_a_valid_one_of_its_own() {
        use std::path::Path;
        let dir = std::env::temp_dir().join(format!("zetlyn-agent-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let agent = dir.join("com.zetlyn.test.plist");
        let text = super::agent_plist("com.zetlyn.test", Path::new("/Applications/Zetlyn & Co.app/Contents/MacOS/zetlyn"), Path::new("/Users/x/zetlyn"), Path::new("/Users/x/Library/Logs/Zetlyn"), &agent, Some(7300));
        std::fs::write(&agent, &text).unwrap();
        assert!(std::process::Command::new("plutil").arg("-lint").arg(&agent).status().unwrap().success(), "{text}");
        assert_eq!(super::plist_get(&agent, "ProgramArguments.0").as_deref(), Some("/Applications/Zetlyn & Co.app/Contents/MacOS/zetlyn"));
        assert_eq!(super::plist_get(&agent, "RunAtLoad").as_deref(), Some("false"), "not at login until you switch it on");
        assert_eq!(super::plist_get(&agent, "EnvironmentVariables.ZETLYN_PORT").as_deref(), Some("7300"));
        let _ = std::fs::remove_dir_all(dir);
    }
}

fn alert(text: &str) {
    let text = text.replace('\\', "\\\\").replace('"', "\\\"");
    let _ = Command::new("osascript").arg("-e").arg(format!("display alert \"Zetlyn\" message \"{text}\"")).status();
}

/// Opening the app: start the login item if it is not running, wait for Zetlyn, open the browser.
pub fn open_app() -> Result<(), BoxError> {
    let r = open_app_inner();
    if let Err(e) = &r {
        alert(&e.to_string());
    }
    r
}

/// The login item an app makes for itself (MILESTONE M1 1.4), as `install.sh` writes it: Zetlyn run
/// in the working folder, not at login until you switch that on, its log in `~/Library/Logs/Zetlyn`.
pub fn agent_plist(label: &str, exe: &Path, folder: &Path, logs: &Path, agent: &Path, port: Option<u16>) -> String {
    let x = |s: &str| s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    let port_env = port.filter(|p| *p != 7240).map(|p| format!("<key>ZETLYN_PORT</key><string>{p}</string>")).unwrap_or_default();
    let log = x(&logs.join("zetlyn.log").display().to_string());
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>Label</key><string>{}</string>
  <key>ProgramArguments</key><array><string>{}</string><string>serve</string></array>
  <key>WorkingDirectory</key><string>{}</string>
  <key>RunAtLoad</key><false/>
  <key>KeepAlive</key><false/>
  <key>ProcessType</key><string>Interactive</string>
  <key>EnvironmentVariables</key><dict><key>ZETLYN_LAUNCH_AGENT</key><string>{}</string>{port_env}</dict>
  <key>StandardOutPath</key><string>{log}</string>
  <key>StandardErrorPath</key><string>{log}</string>
</dict></plist>
"#,
        x(label),
        x(&exe.display().to_string()),
        x(&folder.display().to_string()),
        x(&agent.display().to_string())
    )
}

/// The first opening of an app dragged into Applications (MILESTONE M1 1.4): no install command ran,
/// so the app makes the working folder and its login item itself; an app moved since points the
/// login item to where it is now. Not from the disk image or Downloads, where macOS runs a hidden
/// copy (App Translocation) that is gone next time.
fn first_open() -> Result<PathBuf, BoxError> {
    let exe = std::env::current_exe()?.canonicalize()?;
    let at = exe.display().to_string();
    if at.contains("/AppTranslocation/") || at.starts_with("/Volumes/") {
        return Err("Move Zetlyn into your Applications folder first (drag it there from the disk image), then open it from there.".into());
    }
    let home = PathBuf::from(std::env::var_os("HOME").ok_or("no home folder")?);
    let label = std::env::var("ZETLYN_LABEL").unwrap_or_else(|_| "com.zetlyn.zetlyn".into());
    let agent = home.join("Library/LaunchAgents").join(format!("{label}.plist"));
    let folder = std::env::var_os("ZETLYN_FOLDER").map(PathBuf::from).unwrap_or_else(|| home.join("zetlyn"));
    let logs = home.join("Library/Logs/Zetlyn");
    for d in [&folder, &logs, &agent.parent().unwrap_or(&home).to_path_buf()] {
        std::fs::create_dir_all(d)?;
    }
    let port = std::env::var("ZETLYN_PORT").ok().and_then(|p| p.parse().ok());
    if agent.exists() {
        // Another copy of the app had it: this one takes over, at the next start.
        let target = format!("gui/{}/{label}", uid());
        let _ = Command::new("launchctl").args(["bootout", &target]).output();
        let ok = Command::new("plutil").args(["-replace", "ProgramArguments.0", "-string", &at]).arg(&agent).status()?.success();
        if !ok {
            return Err(format!("Zetlyn's login item could not be changed: {}", agent.display()).into());
        }
    } else {
        std::fs::write(&agent, agent_plist(&label, &exe, &folder, &logs, &agent, port))?;
    }
    let lint = Command::new("plutil").arg("-lint").arg(&agent).output()?;
    if !lint.status.success() {
        return Err(format!("Zetlyn's login item came out wrong: {}", agent.display()).into());
    }
    Ok(agent)
}

fn open_app_inner() -> Result<(), BoxError> {
    let f = match own_agent() {
        Some(f) => f,
        None => first_open()?,
    };
    let label = label(&f).ok_or("Zetlyn's login item has no label")?;
    let target = format!("gui/{}/{label}", uid());
    let loaded = Command::new("launchctl").args(["print", &target]).output().is_ok_and(|o| o.status.success());
    if !loaded {
        Command::new("launchctl").args(["bootstrap", &format!("gui/{}", uid())]).arg(&f).status()?;
    }
    Command::new("launchctl").args(["kickstart", &target]).status()?;
    let port: u16 = plist_get(&f, "EnvironmentVariables.ZETLYN_PORT").and_then(|p| p.parse().ok()).unwrap_or(7240);
    let start = Instant::now();
    while std::net::TcpStream::connect(("127.0.0.1", port)).is_err() {
        if start.elapsed() > Duration::from_secs(60) {
            let log = plist_get(&f, "StandardErrorPath").unwrap_or_default();
            return Err(format!("Zetlyn did not start within a minute. What it wrote: {log}").into());
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    // ZETLYN_OPEN=0: start only (tests).
    if std::env::var("ZETLYN_OPEN").as_deref() != Ok("0") {
        Command::new("open").arg(format!("http://127.0.0.1:{port}/")).status()?;
    }
    Ok(())
}

/// The system's own picker for a folder (or a file): the path chosen, `None` if you cancelled.
/// macOS: AppleScript's choose dialog; Linux: zenity or kdialog; Windows: the shell's dialogs.
pub fn pick(folder: bool) -> Result<Option<String>, String> {
    let out = if cfg!(target_os = "macos") {
        let what = if folder { "choose folder with prompt \"Where Zetlyn's backup goes\"" } else { "choose file with prompt \"The Zetlyn backup to restore\"" };
        Command::new("osascript").args(["-e", &format!("POSIX path of ({what})")]).output()
    } else if cfg!(windows) {
        let ps = if folder {
            "Add-Type -AssemblyName System.Windows.Forms; $d = New-Object System.Windows.Forms.FolderBrowserDialog; if ($d.ShowDialog() -eq 'OK') { $d.SelectedPath }"
        } else {
            "Add-Type -AssemblyName System.Windows.Forms; $d = New-Object System.Windows.Forms.OpenFileDialog; $d.Filter = 'Zetlyn backup (*.zbk)|*.zbk'; if ($d.ShowDialog() -eq 'OK') { $d.FileName }"
        };
        Command::new("powershell").args(["-NoProfile", "-STA", "-Command", ps]).output()
    } else {
        let mut args = vec!["--file-selection"];
        if folder {
            args.push("--directory");
        }
        Command::new("zenity").args(&args).output().or_else(|_| Command::new("kdialog").args(if folder { vec!["--getexistingdirectory"] } else { vec!["--getopenfilename"] }).output())
    };
    let out = out.map_err(|_| "this computer has no picker Zetlyn can open: type the path".to_string())?;
    let path = String::from_utf8_lossy(&out.stdout).trim().trim_end_matches('/').to_string();
    Ok((out.status.success() && !path.is_empty()).then_some(path))
}
