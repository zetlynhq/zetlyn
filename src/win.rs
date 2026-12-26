//! Windows only (2026-12-26): what Zetlyn asks of Windows where macOS and Linux have their own
//! ways. Stopping a console program the way it expects (Ctrl+Break, which kernable treats as
//! SIGTERM), whether a process still runs, the computer's memory, disk and name, the registry's
//! Run key (start at login), notifications, Explorer and the browser.
#![cfg(windows)]

use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::Command;

/// The child leads its own process group: Ctrl+Break can be sent to it alone (and Ctrl+C in a
/// terminal reaches Zetlyn only, which then stops the kernel in order).
pub const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
/// A console program run without a console window (it still has a hidden console).
pub const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// The registry key whose values Windows starts when you log in.
const RUN: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";

/// Ctrl+Break to the process group a program leads (started with CREATE_NEW_PROCESS_GROUP; the
/// group's id is its process id). It arrives when the program shares Zetlyn's console, a visible
/// one in a terminal or the hidden one zetlynw gives Zetlyn.
pub fn ctrl_break(pid: u32) -> bool {
    use windows_sys::Win32::System::Console::{CTRL_BREAK_EVENT, GenerateConsoleCtrlEvent};
    // SAFETY: plain call with a process group id; no memory is passed.
    unsafe { GenerateConsoleCtrlEvent(CTRL_BREAK_EVENT, pid) != 0 }
}

/// Whether a process with this id still runs.
pub fn alive(pid: u32) -> bool {
    use windows_sys::Win32::Foundation::{CloseHandle, STILL_ACTIVE};
    use windows_sys::Win32::System::Threading::{GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
    // SAFETY: the handle is checked before use and closed after; `code` is a valid out pointer.
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return false;
        }
        let mut code = 0u32;
        let ok = GetExitCodeProcess(h, &mut code) != 0;
        CloseHandle(h);
        ok && code == STILL_ACTIVE as u32
    }
}

/// Ends a process and the processes it started, at once (`taskkill /T /F`): only when the
/// orderly stop did not work.
pub fn kill_tree(pid: u32) {
    let _ = Command::new("taskkill").args(["/PID", &pid.to_string(), "/T", "/F"]).creation_flags(CREATE_NO_WINDOW).output();
}

/// The kernable processes running on this computer: (pid, parent pid, command line).
pub fn kernels() -> Vec<(u32, u32, String)> {
    let script = "Get-CimInstance Win32_Process -Filter \"Name='kernable.exe'\" | ForEach-Object { \"$($_.ProcessId)`t$($_.ParentProcessId)`t$($_.CommandLine)\" }";
    let Ok(out) = Command::new("powershell").args(["-NoProfile", "-NonInteractive", "-Command", script]).creation_flags(CREATE_NO_WINDOW).output() else { return vec![] };
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|l| {
            let mut p = l.splitn(3, '\t');
            Some((p.next()?.trim().parse().ok()?, p.next()?.trim().parse().ok()?, p.next().unwrap_or("").trim().to_string()))
        })
        .collect()
}

/// Installed memory in GB, rounded.
pub fn memory_gb() -> u64 {
    use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    // SAFETY: MEMORYSTATUSEX is plain data; dwLength is set as the call requires.
    let mut m: MEMORYSTATUSEX = unsafe { std::mem::zeroed() };
    m.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
    if unsafe { GlobalMemoryStatusEx(&mut m) } != 0 { (m.ullTotalPhys + (1 << 29)) >> 30 } else { 0 }
}

/// Free disk space where `path` lies, in GB.
pub fn free_disk_gb(path: &Path) -> u64 {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
    let mut free = 0u64;
    // SAFETY: `wide` is a NUL-terminated UTF-16 path; the other out pointers may be null.
    let ok = unsafe { GetDiskFreeSpaceExW(wide.as_ptr(), &mut free, std::ptr::null_mut(), std::ptr::null_mut()) };
    if ok != 0 { free >> 30 } else { 0 }
}

/// A text value from the registry (`reg query`), if it is there.
pub fn reg_value(key: &str, name: &str) -> Option<String> {
    let out = Command::new("reg").args(["query", key, "/v", name]).creation_flags(CREATE_NO_WINDOW).output().ok()?;
    if !out.status.success() {
        return None;
    }
    String::from_utf8_lossy(&out.stdout).lines().find_map(|l| {
        let l = l.trim();
        let rest = l.strip_prefix(name)?.trim_start();
        let (_, value) = rest.split_once(char::is_whitespace)?;
        Some(value.trim().to_string())
    })
}

/// The processor's name.
pub fn chip() -> String {
    reg_value(r"HKLM\HARDWARE\DESCRIPTION\System\CentralProcessor\0", "ProcessorNameString").unwrap_or_default()
}

/// Windows' name and version, e.g. "Windows 11 Pro 24H2" (the registry still says "Windows 10"
/// on Windows 11: its build number tells them apart).
pub fn system_name() -> String {
    let key = r"HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion";
    let mut name = reg_value(key, "ProductName").unwrap_or_else(|| "Windows".into());
    if reg_value(key, "CurrentBuild").and_then(|b| b.parse::<u32>().ok()).is_some_and(|b| b >= 22000) {
        name = name.replace("Windows 10", "Windows 11");
    }
    match reg_value(key, "DisplayVersion") {
        Some(v) => format!("{name} {v}"),
        None => name,
    }
}

/// Whether Zetlyn starts when you log in (its value in the Run key).
pub fn autostart() -> bool {
    reg_value(RUN, "Zetlyn").is_some()
}

/// Start at login on (the Run key gets `command`) or off (its value removed).
pub fn set_autostart(on: bool, command: &str) -> Result<(), String> {
    let out = if on {
        Command::new("reg").args(["add", RUN, "/v", "Zetlyn", "/t", "REG_SZ", "/d", command, "/f"]).creation_flags(CREATE_NO_WINDOW).output()
    } else {
        Command::new("reg").args(["delete", RUN, "/v", "Zetlyn", "/f"]).creation_flags(CREATE_NO_WINDOW).output()
    }
    .map_err(|e| e.to_string())?;
    if out.status.success() || (!on && !autostart()) { Ok(()) } else { Err(String::from_utf8_lossy(&out.stderr).trim().to_string()) }
}

/// A Windows notification. The texts go in through the environment, never into the script.
pub fn notify(title: &str, text: &str) {
    let script = "$ErrorActionPreference='Stop';\
        [void][Windows.UI.Notifications.ToastNotificationManager, Windows.UI.Notifications, ContentType = WindowsRuntime];\
        $x = [Windows.UI.Notifications.ToastNotificationManager]::GetTemplateContent([Windows.UI.Notifications.ToastTemplateType]::ToastText02);\
        $t = $x.GetElementsByTagName('text');\
        [void]$t.Item(0).AppendChild($x.CreateTextNode($env:ZETLYN_TOAST_TITLE));\
        [void]$t.Item(1).AppendChild($x.CreateTextNode($env:ZETLYN_TOAST_TEXT));\
        $app = '{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\\WindowsPowerShell\\v1.0\\powershell.exe';\
        [Windows.UI.Notifications.ToastNotificationManager]::CreateToastNotifier($app).Show([Windows.UI.Notifications.ToastNotification]::new($x))";
    let _ = Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .env("ZETLYN_TOAST_TITLE", title)
        .env("ZETLYN_TOAST_TEXT", text)
        .creation_flags(CREATE_NO_WINDOW)
        .output();
}

/// Opens a web address in the default browser (also one with `&` in it).
pub fn open_url(url: &str) -> std::io::Result<()> {
    Command::new("rundll32").args(["url.dll,FileProtocolHandler", url]).creation_flags(CREATE_NO_WINDOW).spawn().map(|_| ())
}

/// Shows a file or folder in Explorer, selected.
pub fn reveal(path: &Path) -> std::io::Result<()> {
    // Explorer reads `/select,"path"` itself, not by the usual quoting rules.
    Command::new("explorer").raw_arg(format!("/select,\"{}\"", path.display())).spawn().map(|_| ())
}

/// The user's folder (%USERPROFILE%).
pub fn home() -> Option<std::path::PathBuf> {
    std::env::var_os("USERPROFILE").map(std::path::PathBuf::from)
}

/// Zetlyn's own folder for logs: %LOCALAPPDATA%\Zetlyn.
pub fn app_data() -> Option<std::path::PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(|p| std::path::PathBuf::from(p).join("Zetlyn"))
}
