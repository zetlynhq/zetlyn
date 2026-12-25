//! The one clock Zetlyn reads (2026-12-25). In use it is the system's time. A test instance may
//! move it forward by whole days with `ZETLYN_TEST_CLOCK_DAYS` (only together with
//! `ZETLYN_NO_NOTIFY`, which every test instance sets), to play "months later" through in minutes:
//! schedules, due dates, reminders and tokens then see that day. The kernel's own clock is not moved.
use std::{
    sync::OnceLock,
    time::{Duration, SystemTime},
};

fn offset() -> Duration {
    static OFF: OnceLock<Duration> = OnceLock::new();
    *OFF.get_or_init(|| {
        if std::env::var_os("ZETLYN_NO_NOTIFY").is_none() {
            return Duration::ZERO;
        }
        let days: u64 = std::env::var("ZETLYN_TEST_CLOCK_DAYS").ok().and_then(|d| d.trim().parse().ok()).unwrap_or(0).min(3650);
        if days > 0 {
            eprintln!("clock: a test instance, {days} day(s) ahead of this computer's time");
        }
        Duration::from_secs(days * 86_400)
    })
}

/// Now, as Zetlyn sees it.
pub fn system_now() -> SystemTime {
    SystemTime::now() + offset()
}
