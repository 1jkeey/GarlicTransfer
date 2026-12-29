//! The local relay between the Python backend and the volunteer workers of
//! GarlicSaves: Python asks 127.0.0.1 for keys as it would ask a jailbroken
//! PS5 (32 bytes in, 40 bytes out).
use crate::cancel::Cancel;
use crate::error::{Error, Result};
use crate::garlic::{daily_limit, free_ppr_limit, suspended_message, DAILY_LIMIT, SUSPENDED};
use crate::http::{form, never_sent, Request};
use crate::js::{list, Js};
use crate::{bail, files, queue};
use serde_json::Value;
use std::io::{Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub type Log = Arc<dyn Fn(&str) + Send + Sync>;

pub struct Options {
    pub server: String,
    pub key: String,
    pub proxy: String,
    pub wait: Duration,
    pub log: Log,
    pub failed: Box<dyn Fn(&Error) + Send + Sync>,
    pub suspended: Box<dyn Fn() -> bool + Send + Sync>,
}

pub struct Relay {
    pub port: u16,
    cancel: Cancel,
    open: Arc<AtomicUsize>,
    last_error: Arc<Mutex<String>>,
}

impl Relay {
    pub fn start(options: Options) -> Result<Self> {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let port = listener.local_addr()?.port();
        listener.set_nonblocking(true)?;
        let relay = Self { port, cancel: Cancel::default(), open: Arc::default(), last_error: Arc::default() };
        let (cancel, open, last_error, options) = (relay.cancel.clone(), relay.open.clone(), relay.last_error.clone(), Arc::new(options));
        std::thread::spawn(move || while !cancel.stopped() {
            let Ok((socket, _)) = listener.accept() else {
                std::thread::sleep(Duration::from_millis(20));
                continue;
            };
            let (cancel, open, last_error, options) = (cancel.clone(), open.clone(), last_error.clone(), options.clone());
            open.fetch_add(1, Ordering::SeqCst);
            std::thread::spawn(move || {
                serve(socket, &cancel, &last_error, &options);
                open.fetch_sub(1, Ordering::SeqCst);
            });
        });
        Ok(relay)
    }

    /// Keys are being asked for right now.
    pub fn busy(&self) -> bool {
        self.open.load(Ordering::SeqCst) > 0
    }

    pub fn last_error(&self) -> String {
        self.last_error.lock().unwrap().clone()
    }

    pub fn stop(&self) {
        self.cancel.stop();
    }
}

impl Drop for Relay {
    fn drop(&mut self) {
        self.stop();
    }
}

fn serve(mut socket: TcpStream, cancel: &Cancel, last_error: &Mutex<String>, options: &Options) {
    let _ = socket.set_nonblocking(false);
    if let Ok(copy) = socket.try_clone() {
        cancel.on_stop(move || { let _ = copy.shutdown(Shutdown::Both); });
    }
    let mut request = [0; 32];
    if socket.read_exact(&mut request).is_err() {
        return;
    }
    last_error.lock().unwrap().clear();
    let peer = socket.try_clone();
    let gone = || cancel.stopped() || peer.as_ref().is_ok_and(|peer| {
        // The backend may close its side after asking: only an error means gone.
        let _ = peer.set_nonblocking(true);
        let result = peer.peek(&mut [0]);
        let _ = peer.set_nonblocking(false);
        result.is_err_and(|error| error.kind() != std::io::ErrorKind::WouldBlock)
    });
    let job = Job { options, cancel, gone: &gone, deadline: Instant::now() + options.wait };
    match job.derive(&hex::encode(&request[..16]), &hex::encode(&request[16..])) {
        Ok(keys) => { let _ = socket.write_all(&keys); }
        Err(error) => {
            *last_error.lock().unwrap() = error.message.clone();
            if !gone() {
                (options.log)(&format!("[oracle] {error}"));
                (options.failed)(&error);
            }
        }
    }
    let _ = socket.shutdown(Shutdown::Both);
}

struct Job<'a> {
    options: &'a Options,
    cancel: &'a Cancel,
    gone: &'a (dyn Fn() -> bool + 'a),
    deadline: Instant,
}

struct Attempts<'a> {
    most: u32,
    statuses: &'a [u16],
    seconds: u64,
    /// A job must not be sent twice: only try again if it never left.
    submission: bool,
    label: &'a str,
}

/// The HTML error pages of a proxy or a gateway, in a few words.
pub fn page_text(text: &str) -> String {
    static TITLE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    static TAGS: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    let one_line = |text: &str| text.split_whitespace().collect::<Vec<_>>().join(" ");
    let title = TITLE.get_or_init(|| regex::Regex::new("(?i)<title[^>]*>([^<]{1,120})</title>").unwrap())
        .captures(text).map(|found| one_line(&found[1])).filter(|title| !title.is_empty());
    title.unwrap_or_else(|| crate::js::cut(&one_line(&TAGS.get_or_init(|| regex::Regex::new("<[^>]*>").unwrap()).replace_all(text, " ")), 200))
}

struct Answer { status: u16, retry_after: u64, data: Value }

impl Answer {
    fn ok(&self) -> bool {
        (200..300).contains(&self.status)
    }

    fn error(&self, fallback: &str) -> Error {
        Error::new(if self.data.key("error").truthy() { self.data["error"].string() } else { fallback.into() })
    }
}

impl Job<'_> {
    fn check(&self) -> Result<()> {
        if (self.gone)() {
            bail!("The Data Transfer connection closed");
        }
        Ok(())
    }

    fn address(&self, path: &str) -> String {
        format!("{}/api/v1/jobs{path}", self.options.server.trim_end_matches('/'))
    }

    fn ask<'r>(&self, request: &dyn Fn() -> Result<Request<'r>>, attempts: &Attempts) -> Result<Answer> {
        for attempt in 1.. {
            self.check()?;
            let mut status = 0;
            let result = request().and_then(|request| {
                let response = Request { proxy: &self.options.proxy, timeout: Duration::from_secs(attempts.seconds), ..request }.send()?;
                status = response.status;
                let retry_after = response.header("retry-after").parse().unwrap_or(0);
                let text = response.text(16 * 1024 * 1024)?;
                let data = serde_json::from_str(&text)
                    .map_err(|_| Error::new(format!("GarlicSaves returned a non-JSON response ({status}): {}", page_text(&text))))?;
                Ok(Answer { status, retry_after, data })
            });
            let again = match &result {
                Err(error) if status == 0 => !attempts.submission || never_sent(error) || error.code == "TIMEOUT",
                Err(_) => attempts.statuses.contains(&status),
                Ok(answer) => {
                    let error = answer.data.key("error").text();
                    attempts.statuses.contains(&status) && !suspended_message(error) && !daily_limit(error) && !free_ppr_limit(error)
                }
            };
            if !again || attempt >= attempts.most {
                return result;
            }
            let pause = (1u64 << (attempt - 1)).min(15);
            let reason = match &result {
                _ if status > 0 => format!("HTTP {status}"),
                Err(error) if error.code == "TIMEOUT" => "timeout".into(),
                _ => "network error".into(),
            };
            (self.options.log)(&format!("[oracle] GarlicSaves {}: {reason}, retrying in {pause} s ({attempt}/{})", attempts.label, attempts.most - 1));
            self.cancel.sleep(Duration::from_secs(pause));
        }
        unreachable!()
    }

    /// Sends the job, and waits for the queue to open while there is time.
    fn submit(&self, client: &str, server: &str) -> Result<(String, String)> {
        let (address, id) = (self.address(""), files::uuid());
        loop {
            let key = &self.options.key;
            let result = self.ask(&|| {
                let (kind, body) = form(&[("operation", "ppr_derive"), ("client_value", client), ("server_value", server)], &[])?;
                Ok(Request { url: &address, method: "POST", headers: Vec::new(), body, timeout: Duration::ZERO, proxy: "" }
                    .header("Content-Type", kind).header("X-Worker-Key", key).header("Idempotency-Key", &id))
            }, &Attempts { most: 3, statuses: &[429, 502, 503, 504], seconds: 60, submission: true, label: "job submission" });
            let (error, status, retry_after) = match result {
                Ok(answer) if answer.ok() => {
                    let job = answer.data.key("job_id").string();
                    if job.is_empty() {
                        bail!("GarlicSaves did not return a job ID");
                    }
                    return Ok((job, answer.data.key("job_token").string()));
                }
                Ok(answer) => (answer.error(&format!("GarlicSaves rejected the derivation ({})", answer.status)), answer.status, answer.retry_after),
                Err(error) => (error, 0, 0),
            };
            if free_ppr_limit(&error.message) {
                self.said(&error);
                return Err(Error::coded("FREE_PPR_LIMIT", error.message));
            }
            if daily_limit(&error.message) {
                self.said(&error);
                return Err(Error::coded("FREE_DAILY_LIMIT", DAILY_LIMIT));
            }
            let lower = error.message.to_lowercase();
            let closed = [429, 503].contains(&status) || ["queue", "closed", "busy", "too many"].iter().any(|word| lower.contains(word));
            if !closed && error.code != "TIMEOUT" {
                return Err(error);
            }
            if suspended_message(&error.message) || (self.options.suspended)() {
                self.said(&error);
                return Err(Error::coded("FREE_QUEUE_SUSPENDED", SUSPENDED));
            }
            let pause = Duration::from_secs(if retry_after > 0 { retry_after.clamp(5, 120) } else { 30 });
            let left = self.deadline.saturating_duration_since(Instant::now());
            if left <= pause {
                bail!("GarlicSaves did not take the job within {} minutes ({error}). Try again later.",
                    minutes(self.options.wait));
            }
            (self.options.log)(&format!("[oracle] GarlicSaves is not taking free jobs right now ({error}). \
                Trying again in {} s; about {} min left to wait.", pause.as_secs(), left.as_secs().div_ceil(60)));
            self.cancel.sleep(pause);
        }
    }

    fn said(&self, error: &Error) {
        (self.options.log)(&format!("[oracle] GarlicSaves said: {}", crate::js::cut(&error.message, 300)));
    }

    fn derive(&self, client: &str, server: &str) -> Result<Vec<u8>> {
        let log = &self.options.log;
        let (job, token) = self.submit(client, server)?;
        log(&format!("[oracle] submitted PPR job {job}"));
        let read = |path: String, most, label| {
            let address = self.address(&path);
            self.ask(&|| Ok(Request::get(&address, "", 30).header("X-Worker-Key", &self.options.key).header("X-Job-Token", &token)),
                &Attempts { most, statuses: &[429, 500, 502, 503, 504], seconds: 30, submission: false, label })
        };
        let (mut logs, mut position, mut last_note) = (0, 0, Instant::now());
        let mut estimate = queue::Estimate::default();
        loop {
            if Instant::now() >= self.deadline {
                bail!("No volunteer worker finished the derivation within {} minutes; try again later", minutes(self.options.wait));
            }
            let answer = read(format!("/{job}"), 5, "job status")?;
            if !answer.ok() {
                return Err(answer.error("Could not read the derivation job"));
            }
            let entries = list(answer.data.key("logs"));
            for entry in entries.iter().skip(logs) {
                last_note = Instant::now();
                if entry.key("msg").truthy() {
                    log(&format!("[worker] {}", entry["msg"].string()));
                }
            }
            logs = entries.len();
            let status = answer.data.key("status").text();
            let now_at = answer.data.key("queue_position").as_u64().unwrap_or(0);
            if status == "queued" && now_at > 0 && now_at != position {
                (position, last_note) = (now_at, Instant::now());
                log(&queue::line(position, &answer.data.key("queue_total").string(), estimate.update(position)));
            }
            match status {
                "done" => break,
                "failed" => return Err(answer.error("The volunteer worker failed")),
                _ => {}
            }
            if last_note.elapsed() >= Duration::from_secs(30) {
                last_note = Instant::now();
                log(&format!("[oracle] still waiting for GarlicSaves ({})", if status.is_empty() { "unknown" } else { status }));
            }
            self.check()?;
            self.cancel.sleep(Duration::from_secs(1));
        }
        let answer = read(format!("/{job}/result"), 3, "job result")?;
        if !answer.ok() {
            return Err(answer.error("Could not download the derivation result"));
        }
        let mut keys = Vec::new();
        for (name, size) in [("key1", 16), ("key2", 16), ("nonce1", 4), ("nonce2", 4)] {
            let Some(text) = answer.data.key(name).as_str() else { bail!("Worker result is missing {name}") };
            match hex::decode(text) {
                Ok(value) if value.len() == size => keys.extend(value),
                _ => bail!("Worker returned an invalid {name}"),
            }
        }
        Ok(keys)
    }
}

fn minutes(time: Duration) -> u64 {
    (time.as_secs_f64() / 60.0).round() as u64
}
