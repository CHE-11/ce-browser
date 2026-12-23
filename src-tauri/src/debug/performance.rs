//! Bounded process-relative measurements for startup traces and debug Passage.
use std::collections::BTreeMap;
use std::sync::{LazyLock, Mutex};
use std::time::Instant;

/// A synthetic session is only ever available to an explicitly launched guest.
#[cfg(debug_assertions)]
pub fn guest_workload() -> Option<usize> {
    if !crate::guest::active() {
        return None;
    }
    std::env::var("CE_BENCH_TABS")
        .ok()?
        .parse()
        .ok()
        .filter(|count| matches!(*count, 0 | 5 | 10 | 15 | 25 | 50 | 100))
}

static START: LazyLock<Instant> = LazyLock::new(Instant::now);
static METRICS: Mutex<BTreeMap<&'static str, Metric>> = Mutex::new(BTreeMap::new());

#[derive(Default, serde::Serialize)]
struct Metric {
    count: u64,
    first_us: u64,
    total_us: u64,
    max_us: u64,
}

pub fn mark(name: &'static str) {
    record(name, 0);
}

fn record(name: &'static str, elapsed: u64) {
    if !cfg!(debug_assertions) && !tracing() {
        return;
    }
    record_at(name, elapsed, uptime_us());
}

pub fn uptime_us() -> u64 {
    START.elapsed().as_micros() as u64
}

/// Cumulative CPU of the native host only. No process enumeration or page data.
pub fn native_cpu_us() -> Option<u64> {
    use windows::Win32::Foundation::FILETIME;
    use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};

    let [mut created, mut exited, mut kernel, mut user] = [FILETIME::default(); 4];
    unsafe {
        GetProcessTimes(GetCurrentProcess(), &mut created, &mut exited, &mut kernel, &mut user)
            .ok()?;
    }
    let ticks = |t: FILETIME| (u64::from(t.dwHighDateTime) << 32) | u64::from(t.dwLowDateTime);
    Some((ticks(kernel) + ticks(user)) / 10)
}

fn record_at(name: &'static str, elapsed: u64, now: u64) {
    let mut metrics = METRICS.lock().unwrap_or_else(|e| e.into_inner());
    let metric = metrics.entry(name).or_insert_with(|| Metric {
        first_us: now,
        ..Default::default()
    });
    metric.count += 1;
    metric.total_us = metric.total_us.saturating_add(elapsed);
    metric.max_us = metric.max_us.max(elapsed);
    drop(metrics);
    if tracing() {
        let mut trace = TRACE.lock().unwrap_or_else(|e| e.into_inner());
        if trace.len() < 8192 {
            trace.push((now, name, elapsed));
        }
    }
}

#[cfg(debug_assertions)]
pub fn snapshot() -> serde_json::Value {
    serde_json::json!(&*METRICS.lock().unwrap_or_else(|e| e.into_inner()))
}

pub struct Span(pub &'static str, pub Instant);

impl Drop for Span {
    fn drop(&mut self) {
        record(self.0, self.1.elapsed().as_micros() as u64);
    }
}

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

static ENABLED: AtomicBool = AtomicBool::new(false);
type Sample = (u64, &'static str, u64);
static TRACE: Mutex<Vec<Sample>> = Mutex::new(Vec::new());

pub fn tracing() -> bool {
    ENABLED.load(Ordering::Relaxed)
}

pub fn script() -> &'static str {
    if tracing() {
        "window.__ceStartupTrace = true;"
    } else {
        ""
    }
}

pub fn begin() {
    ENABLED.store(
        std::env::args_os().any(|arg| arg == "--ce-startup-trace"),
        Ordering::Relaxed,
    );
    mark("launch");
}

pub fn timed<T>(name: &'static str, run: impl FnOnce() -> T) -> T {
    let _span = (cfg!(debug_assertions) || tracing()).then(|| Span(name, Instant::now()));
    run()
}

// Interval counters can be summed across reporting webviews without knowing
// their identities. Timing pairs hold age at dispatch and duration, in us.
#[derive(serde::Deserialize)]
struct FrontendSample {
    counters: [u64; 6],
    frames: Vec<[u64; 2]>,
    inputs: Vec<[u64; 2]>,
    pointers: Vec<[u64; 2]>,
}

fn frontend_sample(payload: &str) {
    if payload.len() > 4096 {
        return;
    }
    let Ok(sample) = serde_json::from_str::<FrontendSample>(payload) else {
        return;
    };
    let now = uptime_us();
    for (key, value) in [
        "ui_commits_delta",
        "ui_ipc_delta",
        "long_tasks_delta",
        "blocked_delta_us",
        "input_delay_us",
        "bookmarks_ipc_delta_us",
    ].into_iter().zip(sample.counters) {
        if value > 0 {
            record_at(key, value, now);
        }
    }
    for (key, pairs) in [
        ("frame_us", sample.frames),
        ("input_sample_us", sample.inputs),
        ("pointer_delay_us", sample.pointers),
    ] {
        for [age, value] in pairs.into_iter().take(32) {
            record_at(key, value, now.saturating_sub(age));
        }
    }
}

// Only an explicitly requested trace writes data. No release debugging endpoint.
pub fn observe(app: &tauri::AppHandle) {
    use tauri::Listener;
    if !tracing() {
        return;
    }
    let app = app.clone();
    let listener = app.listen("ce-startup-sample", |event| {
        if tracing() {
            frontend_sample(event.payload());
        }
    });
    let ready = app.listen("ce-bookmarks-ready", |_| {
        if tracing() {
            mark("bookmarks_ready");
        }
    });
    std::thread::spawn(move || {
        let mut cpu_due = Instant::now();
        // Queue one probe at a time. A stall must not fill the UI message queue.
        let deadline = Instant::now() + Duration::from_secs(60);
        let waiting = std::sync::Arc::new(AtomicBool::new(false));
        while Instant::now() < deadline {
            if Instant::now() >= cpu_due {
                if let Some(cpu) = native_cpu_us() {
                    record("native_cpu_us", cpu);
                }
                cpu_due = Instant::now() + Duration::from_secs(1);
            }
            if !waiting.swap(true, Ordering::Relaxed) {
                let flag = waiting.clone();
                let start = Instant::now();
                if app
                    .run_on_main_thread(move || {
                        record("ui_queue", start.elapsed().as_micros() as u64);
                        flag.store(false, Ordering::Relaxed);
                    })
                    .is_err()
                {
                    break;
                }
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        app.unlisten(listener);
        app.unlisten(ready);
        ENABLED.store(false, Ordering::Relaxed);
        let samples = std::mem::take(&mut *TRACE.lock().unwrap_or_else(|e| e.into_inner()));
        let path = crate::paths::root_local_dir(&app).join("startup-trace.json");
        if let Err(error) = crate::files::write_json(&path, &samples) {
            eprintln!("startup trace: {error}");
        }
    });
}
