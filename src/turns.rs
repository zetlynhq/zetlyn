//! One reader per connection (2026-12-27, founder: hundreds of mandates must not claim the same
//! connection at once). Mandates, the archive reading and Zetlyn's own pages never talk to a
//! provider each on their own:
//!
//! - **One request at a time per connection:** every request to a connection's provider (Gmail,
//!   Google Calendar, an IMAP server, a calendar link) first takes its turn; others wait for it.
//!   However many mandates read a connection, the provider sees one request after the other.
//! - **A provider that asks to wait is left alone:** after "too many requests" (429, or Google's
//!   rate limit as a 403) the connection waits 1 minute, then 2, 4, … up to 30 minutes; the first
//!   request that goes through ends the waiting.
//!
//! What each mandate needs is combined before reading (intake reads a connection once per round
//! for all its mandates and hands each its own mail).

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

type Turns = Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>;

fn turns() -> &'static Turns {
    static T: OnceLock<Turns> = OnceLock::new();
    T.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Waits for this connection's turn: held until the guard is dropped.
pub async fn turn(connection: &str) -> tokio::sync::OwnedMutexGuard<()> {
    let m = turns().lock().unwrap().entry(connection.to_string()).or_default().clone();
    m.lock_owned().await
}

#[derive(Clone, Copy, Debug, Default)]
struct Wait {
    until: i64,
    strikes: u32,
}

fn waits() -> &'static Mutex<HashMap<String, Wait>> {
    static W: OnceLock<Mutex<HashMap<String, Wait>>> = OnceLock::new();
    W.get_or_init(|| Mutex::new(HashMap::new()))
}

fn now() -> i64 {
    crate::calendar::unix_now()
}

/// A moment as the local time of day, 14:05.
fn clock(t: i64) -> String {
    let s = (t + crate::briefing::utc_offset()).rem_euclid(86_400);
    format!("{:02}:{:02}", s / 3600, s % 3600 / 60)
}

/// Whether a provider's answer asks to wait.
pub fn asks_to_wait(note: &str) -> bool {
    let n = note.to_lowercase();
    n.contains("asks zetlyn to wait") || n.contains("too many requests") || n.contains("rate limit") || n.contains("ratelimit") || n.contains("quota")
}

/// How long to wait after so many answers in a row that asked to wait: 1, 2, 4 … 30 minutes.
fn pause_secs(strikes: u32) -> i64 {
    (60_i64 << strikes.saturating_sub(1).min(5)).min(30 * 60)
}

/// Before a request: `Err` while the provider asked this connection to wait.
pub fn ready(connection: &str) -> Result<(), String> {
    match waits().lock().unwrap().get(connection) {
        Some(w) if w.until > now() => Err(format!("Google asks Zetlyn to wait: it tries again at {}", clock(w.until))),
        _ => Ok(()),
    }
}

/// After a request: an answer that asks to wait makes the connection wait longer; any other ends it.
pub fn answered<T>(connection: &str, r: &Result<T, String>) {
    let mut w = waits().lock().unwrap();
    match r {
        Err(e) if asks_to_wait(e) => {
            let e = w.entry(connection.to_string()).or_default();
            e.strikes += 1;
            e.until = now() + pause_secs(e.strikes);
        }
        Err(_) => {}
        Ok(_) => {
            w.remove(connection);
        }
    }
}

/// One request to a connection's provider: its turn, not while it must wait, and what it answered.
pub async fn request<T, F, Fut>(connection: &str, f: F) -> Result<T, String>
where
    F: FnOnce() -> Fut,
    Fut: std::future::Future<Output = Result<T, String>>,
{
    let _turn = turn(connection).await;
    ready(connection)?;
    let r = f().await;
    answered(connection, &r);
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn waiting_grows_from_a_minute_to_half_an_hour_and_ends_with_an_answer() {
        assert_eq!(pause_secs(1), 60);
        assert_eq!(pause_secs(2), 120);
        assert_eq!(pause_secs(3), 240);
        assert_eq!(pause_secs(9), 1800);
        let c = "test-wait";
        answered::<()>(c, &Err("Google asks Zetlyn to wait: it reads again in 15 minutes".into()));
        assert!(ready(c).is_err());
        answered::<()>(c, &Err("this calendar is no longer there".into()));
        assert!(ready(c).is_err(), "another error does not end the waiting");
        answered(c, &Ok(()));
        assert!(ready(c).is_ok());
        assert!(asks_to_wait("Google answered 429: Too Many Requests") && !asks_to_wait("Google does not allow reading this calendar"));
    }

    #[tokio::test]
    async fn requests_to_one_connection_take_turns() {
        let running = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let most = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let mut tasks = vec![];
        for _ in 0..20 {
            let (running, most) = (running.clone(), most.clone());
            tasks.push(tokio::spawn(async move {
                request("test-turns", || async {
                    let n = running.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
                    most.fetch_max(n, std::sync::atomic::Ordering::SeqCst);
                    tokio::time::sleep(std::time::Duration::from_millis(5)).await;
                    running.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
                    Ok::<(), String>(())
                })
                .await
            }));
        }
        for t in tasks {
            t.await.unwrap().unwrap();
        }
        assert_eq!(most.load(std::sync::atomic::Ordering::SeqCst), 1, "never two at once");
    }
}
