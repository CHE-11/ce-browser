//! Lets a coupon, price, or dupe search stop between steps when the user clicks Stop.
//!
//! A stop that arrives before the search has registered still applies to that search, and a
//! search started afterwards is left alone.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Mutex;

/// Error returned when the user stops a search. Callers treat it as a quiet cancel.
pub const STOPPED: &str = "stopped";

pub fn is_stopped(error: &str) -> bool {
    error == STOPPED
}

struct Slot {
    /// Generation of the newest run for this search.
    current: u64,
    /// Runs at or below this generation should stop.
    stop_through: u64,
    /// The user clicked Stop before the run registered.
    stop_next: bool,
}

struct Run {
    kind: String,
    key: String,
    generation: u64,
}

fn slots() -> &'static Mutex<HashMap<String, Slot>> {
    static SLOTS: std::sync::OnceLock<Mutex<HashMap<String, Slot>>> = std::sync::OnceLock::new();
    SLOTS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn map_key(kind: &str, key: &str) -> String {
    format!("{kind}\u{1f}{key}")
}

thread_local! {
    static ACTIVE: RefCell<Option<Run>> = const { RefCell::new(None) };
}

/// The search running on this thread. Dropping it restores whatever was running before.
pub struct Guard {
    previous: Option<Run>,
}

impl Drop for Guard {
    fn drop(&mut self) {
        let previous = self.previous.take();
        ACTIVE.with(|cell| *cell.borrow_mut() = previous);
    }
}

/// Registers `kind` + `key` as the search on this thread.
pub fn start(kind: &str, key: &str) -> Guard {
    let generation = {
        let mut slots = slots().lock().unwrap_or_else(|error| error.into_inner());
        let slot = slots.entry(map_key(kind, key)).or_insert(Slot {
            current: 0,
            stop_through: 0,
            stop_next: false,
        });
        slot.current = slot.current.saturating_add(1);
        let generation = slot.current;
        if slot.stop_next {
            slot.stop_through = generation;
            slot.stop_next = false;
        }
        generation
    };
    let previous = ACTIVE.with(|cell| {
        cell.replace(Some(Run {
            kind: kind.to_string(),
            key: key.to_string(),
            generation,
        }))
    });
    Guard { previous }
}

/// Asks the current run of `kind` + `key` to stop. A run that has not registered yet stops too.
pub fn request(kind: &str, key: &str) {
    let mut slots = slots().lock().unwrap_or_else(|error| error.into_inner());
    let slot = slots.entry(map_key(kind, key)).or_insert(Slot {
        current: 0,
        stop_through: 0,
        stop_next: false,
    });
    if slot.current == 0 {
        slot.stop_next = true;
    } else {
        slot.stop_through = slot.current;
    }
}

pub fn stopped(kind: &str, key: &str, generation: u64) -> bool {
    slots()
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .get(&map_key(kind, key))
        .is_some_and(|slot| generation > 0 && generation <= slot.stop_through)
}

/// The search registered on this thread, so a reader on another thread can watch the same run.
pub fn current() -> Option<(String, String, u64)> {
    ACTIVE.with(|cell| {
        cell.borrow()
            .as_ref()
            .map(|run| (run.kind.clone(), run.key.clone(), run.generation))
    })
}

/// True when the search on this thread has been asked to stop.
pub fn halted() -> bool {
    ACTIVE.with(|cell| {
        cell.borrow()
            .as_ref()
            .is_some_and(|run| stopped(&run.kind, &run.key, run.generation))
    })
}

pub fn check() -> Result<(), String> {
    if halted() {
        Err(STOPPED.into())
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stop_ends_the_run_that_is_going() {
        let _guard = start("prices", "stop-ends");
        assert!(!halted());
        request("prices", "stop-ends");
        assert!(halted());
    }

    #[test]
    fn stop_before_start_ends_that_start() {
        request("prices", "stop-before");
        let _guard = start("prices", "stop-before");
        assert!(halted());
    }

    #[test]
    fn a_later_search_keeps_going() {
        let first = start("prices", "stop-later");
        request("prices", "stop-later");
        assert!(halted());
        drop(first);
        let _second = start("prices", "stop-later");
        assert!(!halted());
    }
}
