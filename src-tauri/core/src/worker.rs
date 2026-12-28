//! The helper that runs on a jailbroken PS5 (GarlicWorker.elf): its messages
//! (a length, then JSON), one save job, and its launch from this PC.
use crate::cancel::Cancel;
use crate::error::{Error, Result};
use crate::files;
use crate::js::{list, Js};
use crate::oracle::Log;
use crate::bail;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::io::{Read, Seek, SeekFrom, Write};
use std::net::{Ipv4Addr, Shutdown, SocketAddr, TcpStream};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Inside the app and not next to it: the tool that makes the AppImage would
/// change this program of the PS5.
static ELF: &[u8] = include_bytes!("../../../poc/local_worker/garlic-local-worker.elf");
const LOADER_PORT: u16 = 9021;
pub const KEYS_PORT: u16 = 9022;
const SAVE_PORT: u16 = 9023;
const CONTROL_PORT: u16 = 9024;
const MAX_ARCHIVE: u64 = 0xffff_ffff;
const READY: Duration = Duration::from_secs(15);

fn greeting(message: &Value) -> bool {
    message.key("type") == "hello" && message.key("protocol") == "garlic-local-v1" && message.key("platform") == "ps5"
}

fn capable(hello: &Value, name: &str) -> bool {
    list(hello.key("capabilities")).iter().any(|item| item == name)
}

fn read_exactly(socket: &mut impl Read, data: &mut [u8]) -> Result<()> {
    socket.read_exact(data).map_err(|error| match error.kind() {
        std::io::ErrorKind::UnexpectedEof => Error::new("Local PS5 helper disconnected before the job finished"),
        _ => error.into(),
    })
}

fn read_message(socket: &mut impl Read) -> Result {
    let mut size = [0; 4];
    read_exactly(socket, &mut size)?;
    let size = u32::from_be_bytes(size) as usize;
    if size == 0 || size > 64 * 1024 {
        bail!("Invalid local helper message size");
    }
    let mut data = vec![0; size];
    read_exactly(socket, &mut data)?;
    let message: Value = serde_json::from_slice(&data).map_err(|error| Error::new(format!("Invalid local helper message: {error}")))?;
    if !message.key("type").is_string() {
        bail!("Invalid local helper message: invalid message object");
    }
    Ok(message)
}

fn send_message(socket: &mut TcpStream, message: &Value) -> Result<()> {
    let body = message.to_string();
    if body.len() > 8191 {
        bail!("Local helper job parameters are too large");
    }
    socket.write_all(&[&(body.len() as u32).to_be_bytes()[..], body.as_bytes()].concat())?;
    Ok(())
}

fn connect(host: &str, port: u16, timeout: Duration) -> std::io::Result<TcpStream> {
    let host: Ipv4Addr = host.trim().parse().map_err(|_| std::io::Error::from(std::io::ErrorKind::InvalidInput))?;
    let socket = TcpStream::connect_timeout(&SocketAddr::from((host, port)), timeout)?;
    socket.set_nodelay(true)?;
    Ok(socket)
}

pub struct Job<'a> {
    pub host: &'a str,
    /// "decrypt", "encrypt" or "resign"
    pub operation: &'a str,
    /// "ps4" or "ps5"
    pub platform: &'a str,
    pub params: Value,
    pub input: &'a Path,
    pub result: &'a Path,
}

/// Sends a ZIP to the helper and receives the ZIP it makes.
pub fn run_job(job: &Job, cancel: &Cancel, log: &dyn Fn(&str), status: &dyn Fn(&str)) -> Result<()> {
    run_job_at(job, SAVE_PORT, cancel, log, status)
}

fn run_job_at(job: &Job, port: u16, cancel: &Cancel, log: &dyn Fn(&str), status: &dyn Fn(&str)) -> Result<()> {
    let id = files::uuid();
    let folder = job.result.parent().unwrap_or(Path::new(""));
    let temporary = folder.join(format!(".{}.local-{id}.tmp", files::name_of(job.result)));
    let result = exchange(job, port, &id, &temporary, cancel, log, status);
    if result.is_err() {
        let _ = std::fs::remove_file(&temporary);
        if cancel.stopped() {
            return Err(Error::coded("CANCELED", "Local save operation canceled"));
        }
    }
    result
}

fn exchange(job: &Job, port: u16, id: &str, temporary: &Path, cancel: &Cancel, log: &dyn Fn(&str), status: &dyn Fn(&str)) -> Result<()> {
    let target = job.params.key("target_title_id");
    if !target.is_null() && (job.platform != "ps5" || job.operation == "decrypt" || !files::title_folder(target.text()) || !target.text().starts_with("PPSA")) {
        bail!("Invalid target PPSA for the local save operation");
    }
    cancel.check()?;
    let mut input = std::fs::File::open(job.input)?;
    let size = input.metadata()?.len();
    if size == 0 || size > MAX_ARCHIVE {
        bail!("Local helper input must be a nonempty classic ZIP archive smaller than 4 GiB");
    }
    let mut socket = connect(job.host, port, Duration::from_secs(5)).map_err(|error| {
        if error.kind() == std::io::ErrorKind::TimedOut { Error::new("Local PS5 helper connection timed out") } else { error.into() }
    })?;
    // A silent helper: an hour at most, as the longest save takes minutes.
    socket.set_read_timeout(Some(Duration::from_secs(3600)))?;
    let copy = socket.try_clone()?;
    cancel.on_stop(move || { let _ = copy.shutdown(Shutdown::Both); });
    let hello = read_message(&mut socket)?;
    if !greeting(&hello) {
        bail!("The PS5 is not running the compatible Garlic local save helper");
    }
    if job.platform == "ps4" && !capable(&hello, "ps4") {
        bail!("Restart the local PS5 helper with the updated GarlicWorker.elf payload to process PS4 saves.");
    }
    if !target.is_null() && !capable(&hello, "target_title_id") {
        bail!("Restart the local PS5 helper with the updated GarlicWorker.elf payload to change the PPSA.");
    }
    send_message(&mut socket, &json!({ "type": "job", "id": id, "operation": job.operation, "platform": job.platform, "params": job.params }))?;
    status("running");
    let (mut sent, mut received) = (false, false);
    loop {
        let message = read_message(&mut socket)?;
        if message.key("job_id") != id {
            bail!("Local helper returned a mismatched job ID");
        }
        match message["type"].text() {
            "log" => log(message.key("msg").text()),
            "file_request" if !sent && !received => {
                sent = true;
                send_message(&mut socket, &json!({ "type": "file_data", "job_id": id, "size": size }))?;
                input.seek(SeekFrom::Start(0))?;
                if std::io::copy(&mut (&mut input).take(size), &mut socket)? != size {
                    bail!("The local job input archive changed while sending");
                }
            }
            "file_request" => bail!("Unexpected duplicate local helper file request"),
            "result_start" if sent && !received => {
                let size = message.key("size").as_u64().filter(|size| (1..=MAX_ARCHIVE).contains(size))
                    .ok_or_else(|| Error::new("Invalid local helper result archive size"))?;
                received = true;
                files::make_folder(temporary.parent().unwrap_or(Path::new("")))?;
                let mut output = files::create_private(temporary)?;
                if std::io::copy(&mut (&mut socket).take(size), &mut output)? != size {
                    bail!("Local PS5 helper disconnected before the job finished");
                }
                output.sync_all()?;
                send_message(&mut socket, &json!({ "type": "result_ok", "job_id": id }))?;
            }
            "result_start" => bail!("Unexpected duplicate local helper result"),
            "status" => match message.key("status").text() {
                "running" => status("running"),
                "failed" => {
                    let reason = message.key("error").text();
                    bail!("{}", if reason.is_empty() { "Local PS5 save operation failed" } else { reason });
                }
                "done" if received => {
                    cancel.check()?;
                    files::rename_patiently(temporary, job.result)?;
                    status("done");
                    return Ok(());
                }
                "done" => bail!("Local helper finished without a complete result archive"),
                _ => bail!("Unexpected local helper job status"),
            },
            other => bail!("Unexpected local helper message type: {other}"),
        }
    }
}

fn shut_down(host: &str, instance: &str) -> Result<()> {
    let mut socket = connect(host, CONTROL_PORT, Duration::from_secs(5))?;
    socket.set_read_timeout(Some(Duration::from_secs(5)))?;
    let hello = read_message(&mut socket)?;
    if hello["type"] != "hello" || hello.key("protocol") != "garlic-local-control-v1" || hello.key("platform") != "ps5" || hello.key("instance_id") != instance {
        bail!("The local PS5 helper changed; its process was left running");
    }
    send_message(&mut socket, &json!({ "type": "shutdown", "instance_id": instance }))?;
    let reply = read_message(&mut socket)?;
    if reply["type"] != "shutdown_accepted" || reply.key("instance_id") != instance {
        bail!("The local PS5 helper did not confirm shutdown");
    }
    Ok(())
}

/// Asks the keys service for a key, as a transfer does; returns the bytes received.
fn try_keys(host: &str) -> Result<usize> {
    let mut socket = connect(host, KEYS_PORT, Duration::from_secs(20))?;
    socket.set_read_timeout(Some(Duration::from_secs(20)))?;
    socket.write_all(&files::random::<32>())?;
    let (mut data, mut size) = ([0; 64], 0);
    while size < 40 {
        match socket.read(&mut data[size..]) {
            Ok(0) => bail!("the helper closed the connection after {size}/40 bytes"),
            Ok(more) => size += more,
            Err(error) if matches!(error.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => bail!("no answer within 20 s"),
            Err(error) => return Err(error.into()),
        }
    }
    Ok(size)
}

#[derive(Clone, Copy, PartialEq)]
enum Service { Saves, Keys(u16) }

struct Probe { ready: bool, connected: bool, hello: Value }

/// Starts the helper on a PS5 when it does not answer, and remembers it so
/// it can be stopped when the app closes.
pub struct Helper {
    log: Log,
    cancel: Cancel,
    /// One start at a time per PS5, and until when a new helper may take to answer.
    hosts: Mutex<HashMap<String, Arc<Mutex<Option<Instant>>>>>,
    used: Mutex<HashMap<String, String>>,
    deployed: Mutex<HashSet<String>>,
    warned: Mutex<HashSet<String>>,
}

impl Helper {
    pub fn new(log: Log) -> Self {
        Self { log, cancel: Cancel::default(), hosts: Mutex::default(), used: Mutex::default(), deployed: Mutex::default(), warned: Mutex::default() }
    }

    fn probe(&self, host: &str, service: Service) -> Probe {
        let port = match service { Service::Saves => SAVE_PORT, Service::Keys(port) => port };
        let wait = Duration::from_millis(500);
        let mut probe = Probe { ready: false, connected: false, hello: Value::Null };
        let Ok(mut socket) = connect(host, port, wait) else { return probe };
        probe.connected = true;
        if service != Service::Saves {
            probe.ready = true;
        } else if socket.set_read_timeout(Some(wait)).is_ok() {
            if let Ok(hello) = read_message(&mut socket) {
                probe.ready = greeting(&hello);
                probe.hello = hello;
            }
        }
        probe
    }

    fn remember(&self, host: &str, service: Service, probe: Probe) {
        let probe = match service {
            Service::Saves => probe,
            Service::Keys(KEYS_PORT) => self.probe(host, Service::Saves),
            Service::Keys(_) => return,
        };
        let hello = probe.hello;
        if !probe.ready || service != Service::Saves && *hello.key("owns_ppr") != Value::Bool(true) {
            return;
        }
        let instance = hello.key("instance_id").text();
        if !capable(&hello, "shutdown") || !files::hex_name(instance, 32) || hello.key("shutdown_port") != CONTROL_PORT {
            if self.warned.lock().unwrap().insert(host.into()) {
                (self.log)(&format!("[local] The helper at {host} cannot stop automatically. Restart it with the updated payload."));
            }
            return;
        }
        self.warned.lock().unwrap().remove(host);
        self.used.lock().unwrap().insert(host.into(), instance.into());
    }

    /// The service that decrypts and signs saves.
    pub fn ensure_saves(&self, host: &str) -> Result<()> {
        self.ensure(host, Service::Saves)
    }

    /// The service that gives the keys of a transfer.
    pub fn ensure_keys(&self, host: &str, port: u16) -> Result<()> {
        if port == 0 {
            bail!("Enter a valid local helper port.");
        }
        self.ensure(host, Service::Keys(port))
    }

    fn ensure(&self, host: &str, service: Service) -> Result<()> {
        if host.parse::<Ipv4Addr>().is_err() {
            bail!("Enter the jailbroken PS5 IPv4 address for local save processing.");
        }
        self.running()?;
        let lock = self.hosts.lock().unwrap().entry(host.into()).or_default().clone();
        let mut ready_until = lock.lock().unwrap();
        self.running()?;
        self.start(host, service, &mut ready_until)
    }

    fn running(&self) -> Result<()> {
        if self.cancel.stopped() {
            bail!("Local save helper has stopped.");
        }
        Ok(())
    }

    fn start(&self, host: &str, service: Service, ready_until: &mut Option<Instant>) -> Result<()> {
        let (port, name) = match service { Service::Saves => (SAVE_PORT, "Save helper"), Service::Keys(port) => (port, "Transfer helper") };
        let first = self.probe(host, service);
        if first.ready {
            self.remember(host, service, first);
            return Ok(());
        }
        self.running()?;
        let occupied = service == Service::Saves && first.connected;
        let mut until = match *ready_until {
            Some(until) if until > Instant::now() => until,
            _ if occupied => {
                (self.log)(&format!("[local] Waiting for the save helper at {host}:{port}"));
                Instant::now() + READY
            }
            _ => {
                let sent = self.deploy(host, port);
                // Another copy of the app may have started it meanwhile.
                if sent.is_err() && !self.probe(host, service).ready {
                    return sent;
                }
                self.deployed.lock().unwrap().insert(host.into());
                Instant::now() + READY
            }
        };
        loop {
            let probe = self.probe(host, service);
            if probe.ready {
                self.remember(host, service, probe);
                until = Instant::now() + READY;
                *ready_until = Some(until);
                (self.log)(&format!("[local] {name} ready at {host}:{port}"));
                return Ok(());
            }
            self.running()?;
            if Instant::now() >= until {
                if occupied {
                    bail!("The PS5 helper port {host}:{port} is open, but no compatible save helper answered. Wait for the current PS5 operation to finish and retry.");
                }
                let expected = if service == Service::Saves { "compatible save helper" } else { "transfer key listener" };
                bail!("Helper was sent to {host}:{LOADER_PORT}, but no {expected} answered on {host}:{port}. Check the PS5 payload log and try loading the helper manually.");
            }
            self.cancel.sleep(Duration::from_millis(150));
        }
    }

    /// Sends the helper to the ELF loader of the console.
    fn deploy(&self, host: &str, port: u16) -> Result<()> {
        let loader = format!("{host}:{LOADER_PORT}");
        (self.log)(&format!("[local] Connecting to PS5 payload listener {loader}"));
        let mut socket = connect(host, LOADER_PORT, Duration::from_secs(10)).map_err(|error| Error::new(match error.kind() {
            std::io::ErrorKind::TimedOut => format!("Could not connect to the PS5 payload listener at {loader} within 10000 ms. Start the console's ELF payload listener and check the address/network."),
            _ => format!("Could not connect to the PS5 payload listener at {loader}: {}. Start the console's ELF payload listener and check the address/network.", Error::from(error)),
        }))?;
        let copy = socket.try_clone()?;
        self.cancel.on_stop(move || { let _ = copy.shutdown(Shutdown::Both); });
        socket.set_write_timeout(Some(Duration::from_secs(30)))?;
        (self.log)(&format!("[local] Connected; sending save helper to {loader}"));
        let mut sent = 0;
        for chunk in ELF.chunks(64 * 1024) {
            if let Err(error) = socket.write_all(chunk) {
                self.running()?;
                if matches!(error.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) {
                    bail!("Timed out uploading the local save helper to {loader} ({sent} bytes written). The listener accepted the connection but did not finish receiving the ELF.");
                }
                bail!("Could not send the local save helper to {loader} ({sent} bytes written): {}", Error::from(error));
            }
            sent += chunk.len();
        }
        let _ = socket.shutdown(Shutdown::Write);
        (self.log)(&format!("[local] Helper sent ({sent} bytes written); waiting for {host}:{port}"));
        // What the loader answers goes to the activity log.
        let log = self.log.clone();
        std::thread::spawn(move || {
            let _ = socket.set_read_timeout(Some(Duration::from_secs(20)));
            let mut data = [0; 4096];
            while let Ok(size @ 1..) = socket.read(&mut data) {
                log(String::from_utf8_lossy(&data[..size]).trim());
            }
        });
        Ok(())
    }

    /// Stops the helpers this launch started or used; called once, at the end.
    pub fn close(&self) {
        self.cancel.stop();
        for host in std::mem::take(&mut *self.deployed.lock().unwrap()) {
            let until = Instant::now() + READY;
            while !self.used.lock().unwrap().contains_key(&host) && Instant::now() < until {
                let probe = self.probe(&host, Service::Saves);
                let ready = probe.ready;
                self.remember(&host, Service::Saves, probe);
                if ready {
                    break;
                }
                std::thread::sleep(Duration::from_millis(150));
            }
        }
        for (host, instance) in std::mem::take(&mut *self.used.lock().unwrap()) {
            (self.log)(&match shut_down(&host, &instance) {
                Ok(()) => format!("[local] Shutdown requested for GarlicWorker.elf at {host}; it will stop after save cleanup."),
                Err(error) => format!("[local] Could not stop GarlicWorker.elf at {host}: {error}"),
            });
        }
    }

    /// Settings → "Set up a jailbroken PS5": helper, keys, saves.
    pub fn check_oracle(&self, host: &str) -> Result {
        let host = host.trim();
        if host.parse::<Ipv4Addr>().is_err() {
            bail!("Type the IPv4 address of the jailbroken PS5, for example 192.168.1.30.");
        }
        let step = |id: &str, result: Result<String>| match result {
            Ok(detail) => json!({ "id": id, "state": "ok", "detail": detail }),
            Err(error) => json!({ "id": id, "state": "fail", "detail": error.message }),
        };
        let helper = step("helper", self.ensure_keys(host, KEYS_PORT).map(|()| String::new()));
        if helper["state"] != "ok" {
            return Ok(json!({ "host": host, "ok": false, "steps": [helper,
                { "id": "keys", "state": "skip", "detail": "" }, { "id": "saves", "state": "skip", "detail": "" }] }));
        }
        let keys = step("keys", try_keys(host).map(|size| format!("{size} bytes")));
        let saves = step("saves", self.ensure_saves(host).map(|()| String::new()));
        Ok(json!({ "host": host, "ok": keys["state"] == "ok", "steps": [helper, keys, saves] }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    /// A PS5 helper that sends the ZIP back with one more byte.
    fn helper(failure: Option<&'static str>) -> u16 {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            let (mut socket, _) = listener.accept().unwrap();
            send_message(&mut socket, &json!({ "type": "hello", "protocol": "garlic-local-v1", "platform": "ps5", "capabilities": ["ps4"] })).unwrap();
            let job = read_message(&mut socket).unwrap();
            let id = job["id"].clone();
            if let Some(error) = failure {
                send_message(&mut socket, &json!({ "type": "status", "job_id": id, "status": "failed", "error": error })).unwrap();
                return;
            }
            send_message(&mut socket, &json!({ "type": "log", "job_id": id, "msg": "working" })).unwrap();
            send_message(&mut socket, &json!({ "type": "file_request", "job_id": id })).unwrap();
            let mut data = vec![0; read_message(&mut socket).unwrap()["size"].as_u64().unwrap() as usize];
            socket.read_exact(&mut data).unwrap();
            data.push(9);
            send_message(&mut socket, &json!({ "type": "result_start", "job_id": id, "size": data.len() })).unwrap();
            socket.write_all(&data).unwrap();
            assert_eq!(read_message(&mut socket).unwrap()["type"], "result_ok");
            send_message(&mut socket, &json!({ "type": "status", "job_id": id, "status": "done" })).unwrap();
        });
        port
    }

    #[test]
    fn exchanges_a_save_with_the_helper() {
        let folder = files::temporary_folder(&std::env::temp_dir(), "garlic-worker-").unwrap();
        let (input, result) = (folder.join("in.zip"), folder.join("out.zip"));
        std::fs::write(&input, [1, 2, 3]).unwrap();
        let job = Job { host: "127.0.0.1", operation: "decrypt", platform: "ps4", params: json!({}), input: &input, result: &result };
        let lines = Mutex::new(Vec::new());
        run_job_at(&job, helper(None), &Cancel::default(), &|line| lines.lock().unwrap().push(line.to_string()), &|_| {}).unwrap();
        assert_eq!(std::fs::read(&result).unwrap(), [1, 2, 3, 9]);
        assert_eq!(*lines.lock().unwrap(), ["working"]);
        let error = run_job_at(&job, helper(Some("bad save")), &Cancel::default(), &|_| {}, &|_| {}).unwrap_err();
        assert_eq!(error.message, "bad save");
        assert_eq!(files::entries(&folder).unwrap().len(), 2);
        files::remove_tree(&folder).unwrap();
    }
}
