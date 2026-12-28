//! Transfer history, taskbar progress and the notification at the end of a
//! transfer; and the watchdog of uploads the PS5 never takes.
use crate::error::Result;
use crate::files;
use crate::host::{Host, Progress};
use crate::i18n::t;
use crate::js::{list, num, Js};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const LIMIT: usize = 200;
const NAMES: usize = 50;
pub const STOPPED: &str = "Transfer stopped.";

fn clean(value: &Value, limit: usize) -> String {
    let text: String = value.string().chars().map(|c| if c.is_control() { '\u{1}' } else { c }).collect();
    let mut result = String::new();
    for part in text.split('\u{1}').filter(|part| !part.is_empty()) {
        if !result.is_empty() {
            result.push(' ');
        }
        result += part;
    }
    crate::js::cut(result.trim(), limit)
}

pub struct History {
    file: PathBuf,
}

impl History {
    pub fn new(file: PathBuf) -> Self {
        Self { file }
    }

    pub fn list(&self) -> Vec<Value> {
        let data = files::json(&self.file).unwrap_or_default();
        list(data.key("entries")).iter().filter(|entry| entry.is_object()).cloned().collect()
    }

    fn write(&self, entries: &[Value]) -> Result<()> {
        files::write_atomic(&self.file, format!("{}\n", serde_json::to_string_pretty(&json!({ "version": 1, "entries": entries }))?).as_bytes())
    }

    fn add(&self, entry: Value) -> Result<()> {
        let mut entries = self.list();
        entries.insert(0, entry);
        entries.truncate(LIMIT);
        self.write(&entries)
    }

    pub fn clear(&self) -> Result<()> {
        if std::fs::remove_file(&self.file).is_err() && self.file.exists() { self.write(&[]) } else { Ok(()) }
    }
}

/// One closing line per transfer in the activity log.
fn summary(entry: &Value) -> String {
    let (bytes, seconds) = (entry["bytes"].number(), entry["seconds"].number());
    let size = if bytes >= 0.1 * 1048576.0 { format!("{:.1} MB", bytes / 1048576.0) } else { format!("{:.0} KB", bytes / 1024.0) };
    let speed = if seconds > 0.0 && bytes > 0.0 { format!(" ({:.0} KB/s)", bytes / 1024.0 / seconds) } else { String::new() };
    format!("[summary] {} {}: {} save(s), {size} in {} s{speed}", entry["kind"].text(), entry["outcome"].text(), entry["count"], entry["seconds"])
}

struct Transfer {
    kind: &'static str,
    started: f64,
    count: u64,
    bytes: f64,
    names: Vec<String>,
    file_bytes: HashMap<String, f64>,
    console: String,
    user: String,
    queue: Value,
}

#[derive(Default)]
struct State {
    current: Option<Transfer>,
    names: HashMap<String, String>,
    /// Changes with each transfer: an old timer must not clear a new bar.
    round: u64,
}

pub struct Watch {
    host: Arc<dyn Host>,
    pub history: History,
    state: Arc<Mutex<State>>,
}

fn queue(value: &Value) -> Value {
    let id = value.key("id").text();
    let (index, size) = (value.key("index").as_u64().unwrap_or(0), value.key("size").as_u64().unwrap_or(0));
    let valid = (1..=24).contains(&id.len()) && id.bytes().all(|byte| byte.is_ascii_alphanumeric());
    if !valid || index < 1 || size < index || size > 500 { Value::Null } else { json!({ "id": id, "index": index, "size": size }) }
}

impl Watch {
    pub fn new(host: Arc<dyn Host>, history: History) -> Self {
        Self { host, history, state: Arc::default() }
    }

    pub fn begin(&self, kind: &'static str, options: &Value) {
        let mut state = self.state.lock().unwrap();
        state.round += 1;
        state.current = Some(Transfer {
            kind,
            started: files::now(),
            count: options.key("count").number().max(0.0) as u64,
            bytes: 0.0,
            names: list(options.key("names")).iter().map(|name| clean(name, 120)).filter(|name| !name.is_empty()).take(NAMES).collect(),
            file_bytes: HashMap::new(),
            console: clean(options.key("consoleName"), 80),
            user: clean(options.key("userName"), 80),
            queue: queue(options.key("queue")),
        });
        self.host.progress(if kind == "upload" { Progress::Unknown } else { Progress::None });
    }

    /// Follows the events sent to the interface; returns the closing line.
    pub fn event(&self, kind: &str, detail: &Value) -> Option<String> {
        let mut state = self.state.lock().unwrap();
        if kind == "entries" {
            for entry in list(detail.key("entries")).iter().filter(|entry| !entry.key("id").is_null()) {
                let name = if entry.key("name").truthy() { entry.key("name") } else { entry.key("title") };
                state.names.insert(entry["id"].string(), clean(name, 120));
            }
            return None;
        }
        let known = std::mem::take(&mut state.names);
        let Some(current) = &mut state.current else {
            state.names = known;
            return None;
        };
        let mut outcome = None;
        match kind {
            "file-progress" => {
                let (total, received) = (detail.key("total").number(), detail.key("received").number());
                if total > 0.0 && received >= 0.0 {
                    current.file_bytes.insert(detail.key("path").string(), received);
                    self.host.progress(Progress::At((received / total).min(1.0)));
                }
            }
            "status" if detail.key("progress").is_object() && current.kind == "download" => {
                let (done, total) = (detail["progress"].key("current").number() - 1.0, detail["progress"].key("total").number());
                if total > 0.0 {
                    self.host.progress(Progress::At((done / total).clamp(0.0, 1.0)));
                }
            }
            "status" if detail.key("message") == STOPPED => outcome = Some("stopped"),
            "downloaded" => {
                let ids = list(detail.key("entryIds"));
                current.count += ids.len() as u64;
                for name in ids.iter().filter_map(|id| known.get(&id.string())) {
                    if !name.is_empty() && current.names.len() < NAMES && !current.names.contains(name) {
                        current.names.push(name.clone());
                    }
                }
                current.bytes += current.file_bytes.drain().map(|(_, size)| size).sum::<f64>();
                self.host.progress(Progress::None);
            }
            // An upload has no other sign of what was sent than this line.
            "log" if current.kind == "upload" => {
                let sent = detail.key("message").text().split_once("GFP5 file complete id=").and_then(|(_, end)| end.split_once("bytes="));
                current.bytes += sent.and_then(|(_, bytes)| bytes.trim().parse::<f64>().ok()).unwrap_or(0.0);
            }
            "ready" => self.host.progress(Progress::None),
            "done" if !detail.key("metadataOnly").truthy() || current.kind == "download" => {
                current.bytes += current.file_bytes.drain().map(|(_, size)| size).sum::<f64>();
                outcome = Some("done");
            }
            "error" => outcome = Some("error"),
            _ => {}
        }
        state.names = known;
        drop(state);
        outcome.and_then(|outcome| self.end(outcome, detail.key("message")))
    }

    pub fn end(&self, outcome: &str, message: &Value) -> Option<String> {
        let (transfer, round) = {
            let mut state = self.state.lock().unwrap();
            (state.current.take()?, state.round)
        };
        // Only the list of saves was read: nothing to keep.
        if transfer.kind == "download" && transfer.count == 0 {
            self.host.progress(Progress::None);
            return None;
        }
        let finished = files::now();
        let mut entry = json!({ "kind": transfer.kind, "outcome": outcome, "started": files::iso(transfer.started), "finished": files::iso(finished),
            "seconds": num(((finished - transfer.started) / 1000.0).round().max(0.0)), "count": transfer.count, "bytes": num(transfer.bytes),
            "names": transfer.names, "message": clean(message, 200) });
        if !transfer.console.is_empty() {
            entry["consoleName"] = transfer.console.into();
        }
        if !transfer.user.is_empty() {
            entry["userName"] = transfer.user.into();
        }
        if !transfer.queue.is_null() {
            entry["queue"] = transfer.queue;
        }
        let _ = self.history.add(entry.clone());
        if outcome == "error" {
            self.host.progress(Progress::Failed);
            let (host, state) = (self.host.clone(), self.state.clone());
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_secs(8));
                if state.lock().unwrap().round == round {
                    host.progress(Progress::None);
                }
            });
        } else {
            self.host.progress(Progress::None);
        }
        self.announce(&entry);
        Some(summary(&entry))
    }

    fn announce(&self, entry: &Value) {
        if self.host.focused() {
            return;
        }
        let title = match (entry["kind"].text(), entry["outcome"].text()) {
            ("download", "done") => "Download finished",
            ("upload", "done") => "Upload finished",
            ("download", "error") => "Download failed",
            ("upload", "error") => "Upload failed",
            ("download", "stopped") => "Download stopped",
            ("upload", "stopped") => "Upload stopped",
            _ => "Transfer finished",
        };
        let body = match entry["message"].text() {
            _ if entry["outcome"] == "done" => t(if entry["kind"] == "upload" { "Saves sent: {0}." } else { "Saves downloaded: {0}." })
                .replace("{0}", &entry["count"].to_string()),
            "" => t("Open GarlicTransfer to see what happened."),
            message => t(message),
        };
        self.host.notify(&t(title), &body);
        self.host.attention();
    }
}

/// How long a silent PS5 may hold an upload.
pub const PATIENCE: Duration = Duration::from_secs(360);

/// Counts the silence of the PS5 before any save data is sent.
pub struct Silence {
    since: Option<Instant>,
    warned: bool,
    stop: Duration,
}

#[derive(Debug, PartialEq)]
pub enum Verdict { Wait, Warn, Stop }

impl Silence {
    pub fn new(stop: Duration) -> Self {
        Self { since: None, warned: false, stop }
    }

    pub fn start(&mut self) {
        self.since = Some(Instant::now());
        self.warned = false;
    }

    /// The PS5 said something.
    pub fn touch(&mut self) {
        if self.since.is_some() {
            self.start();
        }
    }

    pub fn end(&mut self) {
        self.since = None;
    }

    /// To call every few seconds; `busy` while keys are being asked for.
    pub fn check(&mut self, busy: bool) -> Verdict {
        let Some(since) = self.since else { return Verdict::Wait };
        if busy {
            self.since = Some(Instant::now());
            return Verdict::Wait;
        }
        if since.elapsed() >= self.stop {
            self.end();
            Verdict::Stop
        } else if !self.warned && since.elapsed() >= Duration::from_secs(60) {
            self.warned = true;
            Verdict::Warn
        } else {
            Verdict::Wait
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::TestHost;

    #[test]
    fn keeps_the_history_of_a_download() {
        let folder = files::temporary_folder(&std::env::temp_dir(), "garlic-history-").unwrap();
        let host = Arc::new(TestHost::default());
        let watch = Watch::new(host.clone(), History::new(folder.join("history.json")));
        watch.event("entries", &json!({ "entries": [{ "id": 4, "name": "A\ngame" }] }));
        watch.begin("download", &json!({ "consoleName": "PS5" }));
        watch.event("file-progress", &json!({ "path": "a", "total": 2048, "received": 2048 }));
        watch.event("downloaded", &json!({ "entryIds": [4] }));
        let line = watch.event("done", &json!({ "message": "ok" })).unwrap();
        assert!(line.starts_with("[summary] download done: 1 save(s), 2 KB in 0 s"), "{line}");
        let entry = &watch.history.list()[0];
        assert_eq!((&entry["names"], &entry["bytes"], &entry["consoleName"]), (&json!(["A game"]), &json!(2048), &json!("PS5")));
        assert_eq!(host.calls("notify"), [json!(["Download finished", "Saves downloaded: 1."])]);
        watch.begin("download", &json!({}));
        assert_eq!(watch.event("status", &json!({ "message": STOPPED })), None);
        watch.begin("upload", &json!({ "count": 1, "queue": { "id": "a", "index": 1, "size": 2 } }));
        for line in ["[data] GFP5 chunk id=65537 offset=5 bytes=5", "[data] GFP5 file complete id=65537 bytes=3145728", "[data] GFP5 file complete id=65538 bytes=1048576"] {
            watch.event("log", &json!({ "message": line }));
        }
        let line = watch.end("error", &json!("no")).unwrap();
        assert!(line.starts_with("[summary] upload error: 1 save(s)"), "{line}");
        assert_eq!(watch.history.list()[0]["bytes"], json!(4_194_304));
        watch.history.clear().unwrap();
        assert!(watch.history.list().is_empty());
        files::remove_tree(&folder).unwrap();
    }

    #[test]
    fn stops_waiting_for_a_silent_ps5() {
        let mut silence = Silence::new(Duration::from_millis(30));
        assert_eq!(silence.check(false), Verdict::Wait);
        silence.start();
        std::thread::sleep(Duration::from_millis(40));
        assert_eq!(silence.check(true), Verdict::Wait);
        assert_eq!(silence.check(false), Verdict::Wait);
        std::thread::sleep(Duration::from_millis(40));
        assert_eq!(silence.check(false), Verdict::Stop);
    }
}
