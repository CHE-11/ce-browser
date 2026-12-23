//! Background work may wait. Explicit tab activation never takes this permit.
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

static BUSY: AtomicBool = AtomicBool::new(false);
static FRAME_DELAY: std::sync::Mutex<Option<Instant>> = std::sync::Mutex::new(None);

pub fn monitor_frames(app: &tauri::AppHandle) {
    use tauri::Listener;
    app.listen("ce-restore-slow-frame", |_| {
        if active() {
            *FRAME_DELAY.lock().unwrap_or_else(|e| e.into_inner()) = Some(Instant::now());
        }
    });
}

fn slow_frames() -> bool {
    FRAME_DELAY
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .is_some_and(|last| last.elapsed() < Duration::from_millis(1200))
}

static UI_DELAY: AtomicU64 = AtomicU64::new(0);

pub struct Permit;

fn acquire(flag: &AtomicBool) -> bool {
    flag.compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_ok()
}

pub fn reserve() -> Option<Permit> {
    acquire(&BUSY).then(|| Permit)
}

impl Drop for Permit {
    fn drop(&mut self) {
        BUSY.store(false, Ordering::Release);
    }
}

pub fn active() -> bool {
    BUSY.load(Ordering::Acquire)
}

pub fn heartbeat(delay: Duration) {
    UI_DELAY.store(delay.as_millis() as u64, Ordering::Relaxed);
}

#[repr(C)]
struct LastInput {
    size: u32,
    tick: u32,
}

#[link(name = "user32")]
unsafe extern "system" {
    fn GetLastInputInfo(info: *mut LastInput) -> i32;
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetTickCount() -> u32;
    fn GetSystemTimes(idle: *mut u64, kernel: *mut u64, user: *mut u64) -> i32;
}

// Only sample time since input. This also covers keyboard and wheel events
// delivered to remote webviews without injecting listeners into those pages.
pub fn interacting() -> bool {
    let mut info = LastInput {
        size: std::mem::size_of::<LastInput>() as u32,
        tick: 0,
    };
    unsafe { GetLastInputInfo(&mut info) != 0 && GetTickCount().wrapping_sub(info.tick) < 450 }
}

fn cpu_times() -> (u64, u64) {
    let (mut idle, mut kernel, mut user) = (0, 0, 0);
    if unsafe { GetSystemTimes(&mut idle, &mut kernel, &mut user) } == 0 {
        return (0, 0);
    }
    (idle, kernel.saturating_add(user))
}

fn overloaded(previous: (u64, u64), current: (u64, u64), delay: u64) -> bool {
    let total = current.1.saturating_sub(previous.1);
    let idle = current.0.saturating_sub(previous.0);
    delay >= 50 || (previous.1 > 0 && total > 0 && idle < total / 5)
}

fn eligible(elapsed: Duration, interaction: bool, pressure: bool, loading: bool) -> bool {
    !interaction
        && (!pressure || elapsed >= Duration::from_secs(15))
        && (!loading || elapsed >= Duration::from_secs(8))
}

pub struct Pace {
    cpu: (u64, u64),
    gap: u64,
}

impl Pace {
    pub fn new() -> Self {
        Self {
            cpu: cpu_times(),
            gap: 900,
        }
    }

    pub fn wait(&mut self, app: &tauri::AppHandle, loading: impl Fn() -> bool) -> bool {
        let start = Instant::now();
        loop {
            if crate::panel_startup::recovering() {
                return false;
            }
            let now = cpu_times();
            let pressure =
                slow_frames() || overloaded(self.cpu, now, UI_DELAY.load(Ordering::Relaxed));
            self.cpu = now;
            let busy = interacting() || crate::popup::any_open(app);
            if !crate::panel_startup::restoring()
                && eligible(start.elapsed(), busy, pressure, loading())
            {
                return true;
            }
            if pressure {
                self.gap = (self.gap + 200).min(2400);
            }
            std::thread::sleep(Duration::from_millis(200));
        }
    }

    pub fn next_gap(&mut self, cost: Duration) -> Duration {
        self.gap = if cost >= Duration::from_millis(100) {
            (self.gap * 2).min(2400)
        } else {
            self.gap.saturating_sub(100).max(500)
        };
        Duration::from_millis(self.gap)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interaction_wins_and_slow_sites_do_not_starve_pins() {
        assert!(!eligible(Duration::from_secs(30), true, false, false));
        assert!(!eligible(Duration::from_secs(1), false, false, true));
        assert!(eligible(Duration::from_secs(9), false, false, true));
        assert!(!eligible(Duration::from_secs(9), false, true, true));
        assert!(eligible(Duration::from_secs(16), false, true, true));
    }

    #[test]
    fn cpu_and_ui_latency_back_off_and_fast_creations_ramp_up() {
        assert!(overloaded((10, 100), (15, 200), 0));
        assert!(overloaded((10, 100), (80, 200), 60));
        assert!(!overloaded((10, 100), (80, 200), 5));
        let mut pace = Pace {
            cpu: (0, 0),
            gap: 900,
        };
        assert_eq!(pace.next_gap(Duration::from_millis(120)).as_millis(), 1800);
        assert_eq!(pace.next_gap(Duration::from_millis(5)).as_millis(), 1700);
    }

    #[test]
    fn competing_background_creations_are_exclusive() {
        let flag = AtomicBool::new(false);
        assert!(acquire(&flag));
        assert!(!acquire(&flag));
    }
}
