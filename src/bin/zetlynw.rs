//! zetlynw: starts Zetlyn on Windows without a window (2026-12-26).
//!
//! The registry's Run key (start at login), the Start menu's Zetlyn and Restart in Settings call
//! it. It starts `zetlyn.exe serve` from its own folder in the working folder, with a hidden
//! console (Zetlyn stops the kernel with Ctrl+Break through it), its output appended to
//! `%LOCALAPPDATA%\Zetlyn\Logs\zetlyn.log`, and opens the page unless `--quiet`. When Zetlyn runs
//! already it only opens the page.
//!
//!   zetlynw [--folder <working folder>] [--port <port>] [--quiet] [--after <pid>]
//!
//! `--after` waits until that process (the Zetlyn being restarted) has ended.
#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(not(windows))]
fn main() {
    eprintln!("zetlynw starts Zetlyn on Windows; elsewhere run `zetlyn`.");
    std::process::exit(2);
}

#[cfg(windows)]
fn main() {
    if let Err(e) = run() {
        alert(&e);
        std::process::exit(1);
    }
}

#[cfg(windows)]
fn run() -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    use std::path::PathBuf;
    use std::time::{Duration, Instant};
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    let args: Vec<String> = std::env::args().skip(1).collect();
    let value = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned();
    let quiet = args.iter().any(|a| a == "--quiet");
    let home = std::env::var_os("USERPROFILE").map(PathBuf::from).ok_or("USERPROFILE is not set")?;
    let folder = value("--folder").map(PathBuf::from).unwrap_or_else(|| home.join("zetlyn"));
    let port: u16 = value("--port").and_then(|p| p.parse().ok()).unwrap_or(7240);
    let page = format!("http://127.0.0.1:{port}/");
    let up = || std::net::TcpStream::connect_timeout(&([127, 0, 0, 1], port).into(), Duration::from_millis(300)).is_ok();

    if let Some(pid) = value("--after").and_then(|p| p.parse::<u32>().ok()) {
        let start = Instant::now();
        while alive(pid) && start.elapsed() < Duration::from_secs(90) {
            std::thread::sleep(Duration::from_millis(300));
        }
        // The port is free a moment after the process ended.
        let start = Instant::now();
        while up() && start.elapsed() < Duration::from_secs(30) {
            std::thread::sleep(Duration::from_millis(300));
        }
    }
    if up() {
        if !quiet {
            open(&page);
        }
        return Ok(());
    }
    let me = std::env::current_exe().map_err(|e| e.to_string())?;
    let zetlyn = me.with_file_name("zetlyn.exe");
    if !zetlyn.exists() {
        return Err(format!("{} is missing. Run the install command again: irm https://zetlyn.com/install.ps1 | iex", zetlyn.display()));
    }
    std::fs::create_dir_all(&folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    let logs = std::env::var_os("LOCALAPPDATA").map(|p| PathBuf::from(p).join("Zetlyn").join("Logs")).ok_or("LOCALAPPDATA is not set")?;
    std::fs::create_dir_all(&logs).map_err(|e| format!("{}: {e}", logs.display()))?;
    let log_path = logs.join("zetlyn.log");
    let log = std::fs::OpenOptions::new().create(true).append(true).open(&log_path).map_err(|e| format!("{}: {e}", log_path.display()))?;
    std::process::Command::new(&zetlyn)
        .arg("serve")
        .current_dir(&folder)
        .env("ZETLYN_PORT", port.to_string())
        .env("ZETLYN_LAUNCHER", &me)
        .stdin(std::process::Stdio::null())
        .stdout(log.try_clone().map_err(|e| e.to_string())?)
        .stderr(log)
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map_err(|e| format!("Zetlyn did not start: {e}"))?;
    let start = Instant::now();
    while !up() {
        if start.elapsed() > Duration::from_secs(120) {
            return Err(format!("Zetlyn did not start. What it wrote: {}", log_path.display()));
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    if !quiet {
        open(&page);
    }
    Ok(())
}

#[cfg(windows)]
fn open(url: &str) {
    let _ = std::process::Command::new("rundll32").args(["url.dll,FileProtocolHandler", url]).spawn();
}

#[cfg(windows)]
fn alive(pid: u32) -> bool {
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

/// A message box: zetlynw has no window to write into.
#[cfg(windows)]
fn alert(text: &str) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONWARNING, MB_OK, MessageBoxW};
    let wide = |s: &str| s.encode_utf16().chain(Some(0)).collect::<Vec<u16>>();
    let (text, title) = (wide(text), wide("Zetlyn"));
    // SAFETY: both strings are NUL-terminated UTF-16 and live until the call returns.
    unsafe {
        MessageBoxW(std::ptr::null_mut(), text.as_ptr(), title.as_ptr(), MB_OK | MB_ICONWARNING);
    }
}
