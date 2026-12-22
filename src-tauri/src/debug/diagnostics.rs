const RING_SIZE: usize = 2000;
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct DebugIpcRecord {
    /// Given by the backend, so records from different webviews never share one.
    pub id: u64,
    pub webview: String,
    /// `invoke` or `event`.
    pub kind: String,
    pub name: String,
    /// Unix ms.
    pub started_at: f64,
    pub duration_ms: Option<f64>,
    pub ok: bool,
    pub args_preview: String,
    pub result_preview: String,
    pub error: String,
    pub bytes: u64,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DebugLogLine {
    pub id: u64,
    /// Unix ms.
    pub at: f64,
    /// `stdout`, `stderr` or `console`.
    pub stream: String,
    /// The `area` in `eprintln!("area: message")`. Empty when the line has none.
    pub area: String,
    pub text: String,
}

/// A console message or uncaught error from a frontend webview.
#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct DebugConsoleEntry {
    /// `error`, `warn`, `uncaught` or `rejection`.
    pub level: String,
    pub text: String,
    /// Unix ms.
    pub at: f64,
    /// `file:line:column` when the browser gave one.
    pub source: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DebugStoreFile {
    pub name: String,
    pub path: String,
    pub bytes: u64,
    /// Unix ms. 0 when the file system does not say.
    pub modified: f64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DebugPaths {
    pub profile: String,
    pub root_data_dir: String,
    pub data_root: String,
    pub data_dir: String,
    pub profile_dir: String,
    /// Files directly inside `data_dir`, such as `settings.json` and `session.json`.
    pub files: Vec<DebugStoreFile>,
}

/// Oldest items fall off the front once `capacity` is reached.
#[derive(Debug)]
struct Ring<T> {
    items: VecDeque<T>,
    capacity: usize,
}

impl<T: Clone> Ring<T> {
    fn new(capacity: usize) -> Self {
        Self {
            items: VecDeque::new(),
            capacity,
        }
    }

    fn push(&mut self, item: T) {
        if self.capacity == 0 {
            return;
        }
        while self.items.len() >= self.capacity {
            self.items.pop_front();
        }
        self.items.push_back(item);
    }

    fn to_vec(&self) -> Vec<T> {
        self.items.iter().cloned().collect()
    }

    fn clear(&mut self) {
        self.items.clear();
    }
}

struct Feed {
    next_id: u64,
    ipc: Ring<DebugIpcRecord>,
    logs: Ring<DebugLogLine>,
}

static FEED: LazyLock<Mutex<Feed>> = LazyLock::new(|| {
    Mutex::new(Feed {
        next_id: 1,
        ipc: Ring::new(RING_SIZE),
        logs: Ring::new(RING_SIZE),
    })
});

static APP: OnceLock<AppHandle> = OnceLock::new();

/// The log reader must never panic: a dead reader would make every later `eprintln!` fail.
fn feed() -> MutexGuard<'static, Feed> {
    FEED.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn now_ms() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs_f64() * 1000.0)
        .unwrap_or(0.0)
}

pub fn init(app: &AppHandle) {
    if APP.set(app.clone()).is_err() {
        return;
    }
    #[cfg(debug_assertions)]
    if tauri::is_dev() {
        passage::start(app);
    }
}

pub(crate) fn push_log(stream: &str, text: &str) {
    push_line(stream, stderr::area_of(text), text, now_ms());
}

fn push_line(stream: &str, area: &str, text: &str, at: f64) {
    if text.trim().is_empty() {
        return;
    }
    let mut feed = feed();
    let line = DebugLogLine {
        id: feed.next_id,
        at,
        stream: stream.to_string(),
        area: area.to_string(),
        text: text.to_string(),
    };
    feed.next_id += 1;
    feed.logs.push(line);
}

/// The area and line a console entry from webview `webview` is logged as.
fn console_line(webview: &str, entry: &DebugConsoleEntry) -> (String, String) {
    let level = if entry.level.trim().is_empty() {
        "error"
    } else {
        entry.level.trim()
    };
    let area = format!("{webview} {level}");
    let mut text = format!("{area}: {}", entry.text.trim_end());
    if !entry.source.is_empty() {
        text.push_str(&format!(" ({})", entry.source));
    }
    (area, text)
}

fn push_console(webview: &str, batch: Vec<DebugConsoleEntry>) {
    for entry in batch {
        let (area, text) = console_line(webview, &entry);
        let at = if entry.at > 0.0 { entry.at } else { now_ms() };
        push_line("console", &area, &text, at);
    }
}

/// Log lines in the feed, oldest first.
pub(crate) fn log_lines() -> Vec<DebugLogLine> {
    feed().logs.to_vec()
}

/// IPC records in the feed, oldest first.
pub(crate) fn ipc_records() -> Vec<DebugIpcRecord> {
    feed().ipc.to_vec()
}

/// The id the next record or line will get.
pub(crate) fn next_id() -> u64 {
    feed().next_id
}

fn push_ipc(batch: Vec<DebugIpcRecord>) {
    #[cfg(debug_assertions)]
    crate::debug::performance::mark("ipc_batch");
    let mut feed = feed();
    for mut record in batch {
        // Passage records timing and outcome only, even for future commands.
        record.args_preview.clear();
        record.result_preview.clear();
        record.error.clear();
        record.bytes = 0;
        record.id = feed.next_id;
        feed.next_id += 1;
        feed.ipc.push(record);
    }
}

pub(crate) fn clear(_app: &AppHandle, target: &str) -> Result<(), String> {
    {
        let mut feed = feed();
        match target {
            "ipc" => {
                feed.ipc.clear();
            }
            "logs" => {
                feed.logs.clear();
            }
            _ => return Err(format!("Unknown debug feed: {target}")),
        }
    }
    Ok(())
}

fn debug_paths_of(app: &AppHandle) -> DebugPaths {
    let data_dir = paths::data_dir(app);
    let mut files: Vec<DebugStoreFile> = std::fs::read_dir(&data_dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let meta = entry.metadata().ok()?;
            if !meta.is_file() {
                return None;
            }
            let modified = meta
                .modified()
                .ok()
                .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
                .map(|elapsed| elapsed.as_secs_f64() * 1000.0)
                .unwrap_or(0.0);
            Some(DebugStoreFile {
                name: entry.file_name().to_string_lossy().into_owned(),
                path: entry.path().display().to_string(),
                bytes: meta.len(),
                modified,
            })
        })
        .collect();
    files.sort_by(|left, right| left.name.cmp(&right.name));
    DebugPaths {
        profile: crate::profiles::active_id(),
        root_data_dir: paths::root_data_dir(app).display().to_string(),
        data_root: paths::data_root(app).display().to_string(),
        data_dir: data_dir.display().to_string(),
        profile_dir: paths::profile_dir(app).display().to_string(),
        files,
    }
}
#[tauri::command]
pub async fn passage_record_ipc(batch: Vec<DebugIpcRecord>) -> Result<(), String> {
    push_ipc(batch);
    Ok(())
}

#[tauri::command]
pub async fn passage_record_console(
    webview: tauri::Webview,
    batch: Vec<DebugConsoleEntry>,
) -> Result<(), String> {
    push_console(webview.label(), batch);
    Ok(())
}

fn reload_webview(app: &AppHandle, label: &str) -> Result<(), String> {
    if let Some(id) = webviews::tab_id(label) {
        return tabs::reload(app, id);
    }
    let webview = app
        .get_webview(label)
        .ok_or_else(|| format!("No webview is labelled {label}."))?;
    webview.reload().map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ring_drops_the_oldest_items_at_capacity() {
        let mut ring = Ring::new(3);
        for item in 0..5 {
            ring.push(item);
        }
        assert_eq!(ring.to_vec(), vec![2, 3, 4]);
    }

    #[test]
    fn a_zero_ring_holds_nothing() {
        let mut ring = Ring::new(0);
        ring.push(1);
    }

    #[test]
    fn console_lines_carry_the_webview_and_level_as_their_area() {
        let entry = DebugConsoleEntry {
            level: "warn".into(),
            text: "Key prop missing\n".into(),
            at: 1.0,
            source: "TabStrip.tsx:12:4".into(),
        };
        let (area, text) = console_line("ui", &entry);
        assert_eq!(area, "ui warn");
        assert_eq!(text, "ui warn: Key prop missing (TabStrip.tsx:12:4)");
        let (area, text) = console_line("popup-main-0", &DebugConsoleEntry::default());
        assert_eq!(area, "popup-main-0 error");
        assert_eq!(text, "popup-main-0 error: ");
    }

    #[test]
    fn a_console_entry_with_missing_fields_deserializes() {
        let entry: DebugConsoleEntry = serde_json::from_str(r#"{"text":"boom"}"#).unwrap();
        assert_eq!(entry.text, "boom");
        assert_eq!(entry.level, "");
    }

    #[test]
    fn a_record_without_an_id_deserializes() {
        let record: DebugIpcRecord = serde_json::from_str(
            r#"{"webview":"ui","kind":"invoke","name":"list_tabs","ok":true}"#,
        )
        .unwrap();
        assert_eq!(record.id, 0);
        assert_eq!(record.name, "list_tabs");
        assert_eq!(record.duration_ms, None);
    }
}
