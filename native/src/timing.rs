//! Where the time goes, for tuning. Off unless `HL_TIMING=1` is set, and then each
//! `span` is one cached check and nothing else. When it's on, every thread keeps its
//! own tally per span (no locks) and every few seconds appends a summary to
//! `timing.log` next to the settings: calls a second, average and worst time, and how
//! much of each second it took up.
//!
//! ```ignore
//! let _t = timing::span("yard.step");   // timed until the end of the scope
//! ```

use std::cell::RefCell;
use std::io::Write;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

/// How often each thread writes its summary.
const EVERY: Duration = Duration::from_secs(5);

pub fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("HL_TIMING").is_some_and(|v| v != "0"))
}

/// Times from now until the guard is dropped. `None` (free) when timing is off.
#[inline]
pub fn span(name: &'static str) -> Option<Span> {
    if on() {
        Some(Span { name, start: Instant::now() })
    } else {
        None
    }
}

pub struct Span {
    name: &'static str,
    start: Instant,
}

impl Drop for Span {
    fn drop(&mut self) {
        record(self.name, self.start.elapsed());
    }
}

#[derive(Default, Clone, Copy)]
struct Tally {
    calls: u32,
    total: Duration,
    worst: Duration,
}

struct Book {
    since: Instant,
    rows: Vec<(&'static str, Tally)>,
}

thread_local! {
    static BOOK: RefCell<Book> = RefCell::new(Book { since: Instant::now(), rows: Vec::new() });
}

fn record(name: &'static str, took: Duration) {
    BOOK.with(|b| {
        let mut b = b.borrow_mut();
        // a handful of spans per thread: a short list beats a map
        let i = match b.rows.iter().position(|r| r.0 == name) {
            Some(i) => i,
            None => {
                b.rows.push((name, Tally::default()));
                b.rows.len() - 1
            }
        };
        let t = &mut b.rows[i].1;
        t.calls += 1;
        t.total += took;
        t.worst = t.worst.max(took);
        let held = b.since.elapsed();
        if held >= EVERY {
            write_out(&b.rows, held);
            b.rows.clear();
            b.since = Instant::now();
        }
    });
}

fn write_out(rows: &[(&'static str, Tally)], held: Duration) {
    let secs = held.as_secs_f64();
    let thread = std::thread::current();
    let mut out = format!("--- {:?} {} over {:.1}s\n", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0), thread.name().map(String::from).unwrap_or_else(|| format!("{:?}", thread.id())), secs);
    out.push_str(&format!("{:<26}{:>9}{:>10}{:>10}{:>9}\n", "span", "calls/s", "avg us", "worst us", "% of s"));
    let mut rows = rows.to_vec();
    rows.sort_by(|a, b| b.1.total.cmp(&a.1.total));
    for (name, t) in rows {
        let avg = t.total.as_secs_f64() * 1e6 / t.calls.max(1) as f64;
        out.push_str(&format!(
            "{:<26}{:>9.1}{:>10.0}{:>10.0}{:>8.2}%\n",
            name,
            t.calls as f64 / secs,
            avg,
            t.worst.as_secs_f64() * 1e6,
            t.total.as_secs_f64() / secs * 100.0
        ));
    }
    let path = crate::config::config_dir().join("timing.log");
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = f.write_all(out.as_bytes());
    }
}
