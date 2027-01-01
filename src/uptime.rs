//! Always on (MILESTONE.md M0 0.3, 2026-12-28): Zetlyn says when it was not running, and can keep
//! the computer awake.
//!
//! - **Off time:** every minute Zetlyn notes that it runs (`data/alive`). When it starts again after
//!   being off, or finds the computer slept, and the gap was 15 minutes or more, it keeps the gap and
//!   what fell into it, checked late: scheduled runs that were due, mail connections that looked
//!   late, dates that came. Today says so once, until you have seen it (`data/off.json`, the last 20).
//! - **Keep this computer awake** (a setting, off by default, `data/awake.json`): while Zetlyn runs,
//!   the computer does not go to sleep by itself. macOS: `caffeinate -is` tied to Zetlyn's process;
//!   Linux: `systemd-inhibit`; Windows: the system is told it is required. The screen may still turn
//!   off; switched off, or when Zetlyn ends, the computer sleeps as before.

use std::{
    fs,
    path::{Path, PathBuf},
    sync::{Mutex, OnceLock},
    time::Duration,
};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::domain::Zetlyn;

/// A gap shorter than this is not worth saying.
const GAP: i64 = 15 * 60;

static DIR: OnceLock<PathBuf> = OnceLock::new();

pub fn set_dir(data: &Path) {
    let _ = DIR.set(data.to_path_buf());
}

fn dir() -> PathBuf {
    DIR.get().cloned().unwrap_or_else(|| PathBuf::from("data"))
}

fn now() -> i64 {
    crate::calendar::unix_now()
}

/* ---------- off time ---------- */

/// A time Zetlyn was not running (or the computer slept), and what fell into it.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Gap {
    pub from: i64,
    pub to: i64,
    /// `off` (Zetlyn was not running) or `asleep` (the computer slept while it ran).
    pub kind: String,
    /// Scheduled runs that were due meanwhile (their mandates' names): run now, late.
    #[serde(default)]
    pub runs: Vec<String>,
    /// Mail connections that looked later than their rhythm.
    #[serde(default)]
    pub mail: Vec<String>,
    /// Dates that came meanwhile (promises, notice periods, what you wait for).
    #[serde(default)]
    pub dates: Vec<String>,
    #[serde(default)]
    pub seen: bool,
}

fn gaps() -> Vec<Gap> {
    fs::read_to_string(dir().join("off.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

fn save_gaps(list: &[Gap]) {
    let p = dir().join("off.json");
    let tmp = p.with_extension("json.tmp");
    if fs::write(&tmp, serde_json::to_vec_pretty(list).unwrap_or_default()).is_ok() {
        let _ = fs::rename(&tmp, &p);
    }
}

fn alive_at() -> Option<i64> {
    fs::read_to_string(dir().join("alive")).ok()?.trim().parse().ok()
}

fn mark_alive(t: i64) {
    let _ = fs::write(dir().join("alive"), t.to_string());
}

/// What fell into a gap: scheduled runs due, mail connections that looked late, dates that came.
async fn fell_into(z: &Zetlyn, from: i64, to: i64) -> (Vec<String>, Vec<String>, Vec<String>) {
    let off = crate::briefing::utc_offset();
    let mut runs = vec![];
    if let Ok(o) = crate::domain::overview(z).await {
        for (id, m) in o["mandates"].as_object().into_iter().flatten() {
            if m["paused"].as_bool() == Some(true) {
                continue;
            }
            let Ok(Some(flow)) = serde_json::from_value::<Option<crate::flows::Flow>>(m["flow"].clone()) else { continue };
            for (_, seg) in crate::flows::starts(&flow).into_iter().filter(|(_, s)| s.input == "tick") {
            let due = match seg.at.as_deref().and_then(crate::flows::minutes_of_day) {
                // Daily at a time: was that time, on a day it runs, inside the gap?
                Some(at) => ((from + off).div_euclid(86_400)..=(to + off).div_euclid(86_400)).any(|d| {
                    let t = d * 86_400 + at * 60 - off;
                    t >= from && t < to && (!seg.weekdays_only || (d + 3).rem_euclid(7) < 5)
                }),
                None => i64::from(seg.every_minutes.unwrap_or(360).max(5)) * 60 <= to - from,
            };
            if due {
                runs.push(m["name"].as_str().unwrap_or(id).to_string());
            }
            }
        }
    }
    let mail = crate::intake::of_kind(z, "mail")
        .await
        .unwrap_or_default()
        .into_iter()
        .filter(|c| c.set.on && i64::from(c.set.every_minutes) * 60 < to - from)
        .map(|c| c.set.name)
        .collect();
    let mut dates = vec![];
    if let Ok(w) = crate::world::get(z).await {
        let (a, b) = ((from + off).div_euclid(86_400), (to + off).div_euclid(86_400));
        for l in crate::world::open_loops(&w, crate::world::today_days()) {
            if let Some((d, why)) = w.things.get(&l.id).and_then(crate::world::key_date) {
                if d >= a && d <= b {
                    dates.push(format!("{} ({why})", l.name));
                }
            }
        }
    }
    (runs, mail, dates)
}

async fn keep(z: &Zetlyn, from: i64, to: i64, kind: &str) {
    let (runs, mail, dates) = fell_into(z, from, to).await;
    let mut list = gaps();
    list.push(Gap { from, to, kind: kind.into(), runs, mail, dates, seen: false });
    let skip = list.len().saturating_sub(20);
    save_gaps(&list[skip..]);
}

/// At start: a gap since Zetlyn last ran is kept; then every minute Zetlyn notes that it runs, and
/// a minute that took far longer means the computer slept.
pub fn start(z: Zetlyn) {
    tokio::spawn(async move {
        let started = now();
        if let Some(last) = alive_at().filter(|l| started - l >= GAP) {
            keep(&z, last, started, "off").await;
        }
        mark_alive(started);
        let mut last = started;
        loop {
            tokio::time::sleep(Duration::from_secs(60)).await;
            let t = now();
            if t - last >= GAP {
                keep(&z, last, t, "asleep").await;
            }
            mark_alive(t);
            last = t;
        }
    });
    apply_awake();
}

/// For Today: the newest gap not seen yet, within the last two days.
pub fn unseen() -> Value {
    gaps().into_iter().rev().find(|g| !g.seen && now() - g.to < 2 * 86_400).map(|g| serde_json::to_value(g).unwrap_or_default()).unwrap_or(Value::Null)
}

/// "Got it": every gap counts as seen.
pub fn seen() {
    let mut list = gaps();
    for g in &mut list {
        g.seen = true;
    }
    save_gaps(&list);
}

/* ---------- keep the computer awake ---------- */

#[derive(Default, Serialize, Deserialize)]
struct Awake {
    on: bool,
}

pub fn awake() -> bool {
    fs::read_to_string(dir().join("awake.json")).ok().and_then(|t| serde_json::from_str::<Awake>(&t).ok()).is_some_and(|a| a.on)
}

pub fn set_awake(on: bool) -> Result<(), String> {
    fs::write(dir().join("awake.json"), serde_json::to_vec(&Awake { on }).unwrap_or_default()).map_err(|e| e.to_string())?;
    apply_awake();
    Ok(())
}

/// What keeps the computer awake now (a child process on macOS and Linux).
static HOLD: Mutex<Option<std::process::Child>> = Mutex::new(None);

/// Holds or lets go of the computer's wakefulness, as the setting says.
fn apply_awake() {
    let on = awake();
    let mut hold = HOLD.lock().unwrap();
    if let Some(mut c) = hold.take() {
        let _ = c.kill();
        let _ = c.wait();
    }
    #[cfg(windows)]
    win_awake(on);
    if !on {
        return;
    }
    let pid = std::process::id().to_string();
    let child = if cfg!(target_os = "macos") {
        // -i: no idle sleep; -s: no system sleep on mains power; -w: ends with Zetlyn.
        std::process::Command::new("caffeinate").args(["-is", "-w", &pid]).stdin(std::process::Stdio::null()).spawn().ok()
    } else if cfg!(target_os = "linux") {
        std::process::Command::new("systemd-inhibit")
            .args(["--what=sleep:idle", "--who=Zetlyn", "--why=Keeps the computer awake while Zetlyn runs (Settings → About)", "--mode=block", "sh", "-c", &format!("while kill -0 {pid} 2>/dev/null; do sleep 60; done")])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .ok()
    } else {
        None
    };
    *hold = child;
}

/// Whether something holds the computer awake right now (for the settings page).
pub fn holding() -> bool {
    #[cfg(windows)]
    {
        return awake();
    }
    #[allow(unreachable_code)]
    HOLD.lock().unwrap().as_mut().is_some_and(|c| c.try_wait().ok().flatten().is_none())
}

/// Windows: a thread of its own tells the system it is required, until switched off.
#[cfg(windows)]
fn win_awake(on: bool) {
    use std::sync::atomic::{AtomicBool, Ordering};
    use windows_sys::Win32::System::Power::{ES_CONTINUOUS, ES_SYSTEM_REQUIRED, SetThreadExecutionState};
    static RUNNING: AtomicBool = AtomicBool::new(false);
    static WANT: AtomicBool = AtomicBool::new(false);
    WANT.store(on, Ordering::SeqCst);
    if on && !RUNNING.swap(true, Ordering::SeqCst) {
        std::thread::spawn(|| {
            // SAFETY: plain flags; the state belongs to this thread and ends with it.
            unsafe { SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED) };
            while WANT.load(Ordering::SeqCst) {
                std::thread::sleep(Duration::from_secs(5));
            }
            unsafe { SetThreadExecutionState(ES_CONTINUOUS) };
            RUNNING.store(false, Ordering::SeqCst);
        });
    }
}

/// The settings page's view.
pub fn status() -> Value {
    json!({ "on": awake(), "holding": holding() })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_gap_is_kept_and_seen_once() {
        let d = std::env::temp_dir().join(format!("zetlyn-uptime-test-{}", std::process::id()));
        let _ = fs::create_dir_all(&d);
        let _ = DIR.set(d.clone());
        if DIR.get() != Some(&d) {
            return; // another test set the folder first
        }
        let t = now();
        save_gaps(&[Gap { from: t - 3600, to: t - 60, kind: "off".into(), runs: vec!["Morning briefing".into()], ..Default::default() }]);
        assert_eq!(unseen()["runs"][0], "Morning briefing");
        seen();
        assert!(unseen().is_null());
        let _ = fs::remove_dir_all(&d);
    }
}
