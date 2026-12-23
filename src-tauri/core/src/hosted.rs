//! Save jobs on the volunteer workers of GarlicSaves: send the files, follow
//! the job, download the result.
use crate::cancel::Cancel;
use crate::error::{Error, Result};
use crate::files;
use crate::http::{form, Body, Request, Response};
use crate::js::{list, Js};
use crate::{bail, queue};
use serde_json::{json, Value};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const CHUNK: u64 = 10 * 1024 * 1024;
pub type Emit<'a> = &'a dyn Fn(&str, Value);

#[derive(Clone)]
pub struct Server { pub address: String, pub key: String, pub proxy: String }

pub struct Order<'a> {
    pub operation: &'a str,
    pub platform: &'a str,
    /// "" to decrypt.
    pub account: String,
    pub inputs: &'a [PathBuf],
}

pub struct Job { pub id: String, token: String }

/// Work that must end within an hour.
struct Limit<'a> { cancel: &'a Cancel, end: Instant, operation: &'a str }

impl Limit<'_> {
    fn check(&self) -> Result<()> {
        self.cancel.check()?;
        if Instant::now() >= self.end {
            return Err(Error::coded("ETIMEDOUT", format!("{} timed out after 60 minutes", self.operation)));
        }
        Ok(())
    }

    fn sleep(&self, time: Duration) -> Result<()> {
        self.cancel.sleep(time.min(self.end.saturating_duration_since(Instant::now())));
        self.check()
    }
}

impl Server {
    fn origin(&self) -> Result<String> {
        let origin = self.address.trim().trim_end_matches('/');
        let lower = origin.to_lowercase();
        if !lower.starts_with("http://") && !lower.starts_with("https://") {
            bail!("enter a valid GarlicSaves server URL in Settings");
        }
        Ok(origin.into())
    }

    /// One request; the token is that of a job.
    fn ask(&self, limit: &Limit, path: &str, method: &'static str, token: &str, kind: &str, body: Body, seconds: u64) -> Result<Response> {
        limit.check()?;
        let (address, server, token, kind) = (format!("{}{path}", self.origin()?), self.clone(), token.to_string(), kind.to_string());
        limit.cancel.wait(move || {
            let mut request = Request { url: &address, method, headers: Vec::new(), body, timeout: Duration::from_secs(seconds), proxy: &server.proxy }
                .header("X-Worker-Key", server.key.as_str()).header("X-Job-Token", token);
            if !kind.is_empty() {
                request = request.header("Content-Type", kind);
            }
            request.send()
        })
    }

    /// Runs a whole job and writes its result to `output`.
    pub fn run(&self, order: &Order, output: &Path, cancel: &Cancel, emit: Emit) -> Result<String> {
        let limit = Limit { cancel, end: Instant::now() + Duration::from_secs(3600), operation: order.operation };
        let job = self.create(order, &limit)?;
        emit("job", json!({ "jobId": job.id, "operation": order.operation }));
        self.follow(&job, &limit, emit)?;
        emit("status", json!({ "message": "Downloading the result…" }));
        self.download(&job, output, &limit)?;
        Ok(job.id)
    }

    fn create(&self, order: &Order, limit: &Limit) -> Result<Job> {
        let total: u64 = order.inputs.iter().map(|file| files::stat(file).map_or(0, |stat| stat.len())).sum();
        // A large body is cut by the proxies in front of GarlicSaves.
        let mut uploads = Vec::new();
        if total > CHUNK {
            for input in order.inputs {
                uploads.push(self.upload(input, limit)?);
            }
        }
        let uploads = json!(uploads).to_string();
        let mut fields = vec![("operation", order.operation)];
        match order.operation { "decrypt" => fields.push(("include_sce_sys", "true")), _ => fields.push(("account_id", &order.account)) }
        fields.push(("platform", order.platform));
        if total > CHUNK {
            fields.push(("upload_ids", &uploads));
        }
        let sent: Vec<(&str, &Path)> = if total > CHUNK { Vec::new() } else { order.inputs.iter().map(|file| ("files", file.as_path())).collect() };
        let (kind, body) = form(&fields, &sent)?;
        let result = answer(self.ask(limit, "/api/v1/jobs", "POST", "", &kind, body, 300)?)?;
        let id = result.key("job_id").string();
        if id.is_empty() {
            bail!("GarlicSaves did not return a job ID. Check the dashboard before retrying.");
        }
        Ok(Job { id, token: result.key("job_token").string() })
    }

    fn upload(&self, file: &Path, limit: &Limit) -> Result<String> {
        let name = files::name_of(file).replace(['"', '\r', '\n'], "_");
        let mut source = std::fs::File::open(file)?;
        let size = source.metadata()?.len();
        let start = json!({ "filename": name, "total_size": size, "chunk_size": CHUNK }).to_string();
        let created = answer(self.ask(limit, "/api/upload/init", "POST", "", "application/json", Body::Bytes(start.into_bytes()), 60)?)?;
        let id = created.key("upload_id").string();
        for index in 0..size.div_ceil(CHUNK) {
            source.seek(SeekFrom::Start(index * CHUNK))?;
            let mut data = Vec::new();
            (&mut source).take(CHUNK).read_to_end(&mut data)?;
            if data.len() as u64 != CHUNK.min(size - index * CHUNK) {
                bail!("{name} changed while it was being uploaded");
            }
            let path = format!("/api/upload/{id}/chunk/{index}");
            for attempt in 0.. {
                let mut pause = Duration::from_secs(1 << attempt);
                let error = match self.ask(limit, &path, "POST", "", "application/octet-stream", Body::Bytes(data.clone()), 300) {
                    Ok(response) if response.ok() => break,
                    Ok(response) => {
                        if response.status == 429 {
                            pause = Duration::from_secs(response.header("retry-after").parse().unwrap_or(60).clamp(3, 600));
                        }
                        refusal(response)
                    }
                    Err(error) => error,
                };
                limit.check()?;
                if attempt == 2 {
                    return Err(error);
                }
                limit.sleep(pause)?;
            }
        }
        answer(self.ask(limit, &format!("/api/upload/{id}/complete"), "POST", "", "", Body::Empty, 60)?)?;
        Ok(id)
    }

    /// A job that runs for minutes: a gateway error must not lose it.
    fn status(&self, job: &Job, limit: &Limit, emit: Emit) -> Result {
        let pauses = [2, 5, 10, 20, 30, 30];
        for attempt in 0.. {
            let answered = self.ask(limit, &format!("/api/v1/jobs/{}", job.id), "GET", &job.token, "", Body::Empty, 30);
            let reason = match answered {
                Ok(response) if response.ok() => match serde_json::from_str(&response.text(CHUNK)?) {
                    Ok(status) => return Ok(status),
                    Err(_) => "network error".into(),
                },
                Ok(response) if response.status == 429 || response.status >= 500 => format!("HTTP {}", response.status),
                Ok(response) => return Err(refusal(response)),
                Err(error) => { limit.check()?; if error.code == "TIMEOUT" { "timeout".to_string() } else { "network error".into() } }
            };
            let Some(pause) = pauses.get(attempt) else {
                bail!("GarlicSaves stopped answering about this job ({reason}). Nothing was changed on this PC; try again in a few minutes.");
            };
            emit("log", json!({ "message": format!("[oracle] GarlicSaves job status: {reason}, retrying in {pause} s ({}/{})", attempt + 1, pauses.len()) }));
            limit.sleep(Duration::from_secs(*pause))?;
        }
        unreachable!()
    }

    fn follow(&self, job: &Job, limit: &Limit, emit: Emit) -> Result<()> {
        let operation = limit.operation;
        let (mut logs, mut previous, mut position) = (0, String::new(), 0);
        let (mut since, mut shown) = (Instant::now(), 0);
        let mut estimate = queue::Estimate::default();
        let say = |message: String| emit("status", json!({ "message": message }));
        loop {
            let answer = self.status(job, limit, emit)?;
            let status = answer.key("status").string();
            let entries = list(answer.key("logs"));
            for entry in entries.iter().skip(logs).filter(|entry| entry.key("msg").truthy()) {
                emit("log", json!({ "message": entry["msg"] }));
            }
            logs = entries.len();
            let now_at = answer.key("queue_position").as_u64().unwrap_or(0);
            let moved = status == "queued" && now_at > 0 && now_at != position;
            if moved {
                position = now_at;
                let left = estimate.update(position).map_or(String::new(), |minutes| format!(", about {minutes} min left"));
                say(format!("{operation}: queued at position {position} of {}{left}", answer.key("queue_total").string()));
            } else if status != previous {
                say(format!("{operation}: {status}"));
            } else {
                let minutes = since.elapsed().as_secs() / 60;
                if minutes > shown {
                    shown = minutes;
                    say(format!("{operation}: {status} for {minutes} min"));
                    if status == "running" && minutes % 10 == 0 {
                        emit("log", json!({ "message": format!("GarlicSaves has been working on this save for {minutes} min. Large saves can take a while; Cancel stops waiting.") }));
                    }
                }
            }
            if status != previous {
                (since, shown) = (Instant::now(), 0);
            }
            match status.as_str() {
                "done" => return Ok(()),
                "failed" => return Err(Error::new(if answer.key("error").truthy() { answer["error"].string() } else { format!("{operation} failed") })),
                "queued" | "running" => {}
                other => bail!("unexpected job status: {other}"),
            }
            limit.sleep(Duration::from_secs(if status == "queued" { 10 } else { 3 }))?;
            previous = status;
        }
    }

    fn download(&self, job: &Job, output: &Path, limit: &Limit) -> Result<()> {
        let response = self.ask(limit, &format!("/api/v1/jobs/{}/result", job.id), "GET", &job.token, "", Body::Empty, 120)?;
        if !response.ok() {
            return Err(refusal(response));
        }
        let folder = output.parent().unwrap_or(Path::new(""));
        files::make_folder(folder)?;
        let temporary = folder.join(format!("{}.download-{}", files::name_of(output), files::uuid()));
        let mut file = files::create_private(&temporary)?;
        let expected: Option<u64> = response.header("content-length").parse().ok();
        let result = limit.cancel.wait(move || Ok(std::io::copy(&mut response.reader(), &mut file)?)).and_then(|size| {
            if size == 0 || expected.is_some_and(|expected| expected != size) {
                bail!("GarlicSaves returned an empty result");
            }
            files::rename_patiently(&temporary, output)
        });
        if result.is_err() {
            let _ = std::fs::remove_file(&temporary);
        }
        result
    }
}

fn refusal(response: Response) -> Error {
    let status = response.status;
    let text = response.text(1024 * 1024).unwrap_or_default();
    let message = serde_json::from_str::<Value>(&text).ok().map(|data| data.key("error").string()).filter(|error| !error.is_empty())
        .unwrap_or_else(|| crate::oracle::page_text(&text));
    Error::new(format!("GarlicSaves returned HTTP {status}: {}", crate::js::cut(&message, 300)))
}

fn answer(response: Response) -> Result {
    if !response.ok() {
        return Err(refusal(response));
    }
    let status = response.status;
    serde_json::from_str(&response.text(CHUNK)?).map_err(|_| Error::new(format!("GarlicSaves returned an invalid response (HTTP {status})")))
}

/// PS5 workers read the account in the byte order of param.sfo.
pub fn worker_account(account: &str, platform: &str) -> String {
    let mut bytes = hex::decode(account).unwrap_or_default();
    if platform != "ps5" {
        return account.into();
    }
    bytes.reverse();
    hex::encode(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::net::TcpListener;

    /// A GarlicSaves that answers each request in turn; returns the requests.
    fn server(answers: Vec<(u16, &'static str)>) -> (Server, std::thread::JoinHandle<Vec<String>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        let thread = std::thread::spawn(move || answers.into_iter().map(|(status, body)| {
            let (mut socket, _) = listener.accept().unwrap();
            let (mut request, mut buffer) = (Vec::new(), [0; 65536]);
            loop {
                let size = socket.read(&mut buffer).unwrap();
                request.extend(&buffer[..size]);
                let text = String::from_utf8_lossy(&request).to_string();
                let Some((head, sent)) = text.split_once("\r\n\r\n") else { continue };
                let length = head.to_lowercase().lines().find_map(|line| line.strip_prefix("content-length: ").map(|size| size.parse::<usize>().unwrap())).unwrap_or(0);
                if sent.len() >= length || size == 0 {
                    write!(socket, "HTTP/1.1 {status} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
                    return text;
                }
            }
        }).collect());
        (Server { address, key: "key".into(), proxy: String::new() }, thread)
    }

    #[test]
    fn runs_a_job() {
        let folder = files::temporary_folder(&std::env::temp_dir(), "garlic-hosted-").unwrap();
        std::fs::write(folder.join("save"), "encrypted").unwrap();
        let (server, requests) = server(vec![(200, r#"{"job_id":"j1","job_token":"t1"}"#),
            (200, r#"{"status":"done","logs":[{"msg":"working"}]}"#), (200, "ZIP")]);
        let lines = std::sync::Mutex::new(Vec::new());
        let order = Order { operation: "decrypt", platform: "ps5", account: String::new(), inputs: &[folder.join("save")] };
        let id = server.run(&order, &folder.join("out.zip"), &Cancel::default(), &|kind, detail| {
            lines.lock().unwrap().push(format!("{kind} {}", detail.key("message").text()));
        }).unwrap();
        assert_eq!((id.as_str(), files::read_text(folder.join("out.zip")).unwrap().as_str()), ("j1", "ZIP"));
        assert_eq!(*lines.lock().unwrap(), ["job ", "log working", "status decrypt: done", "status Downloading the result…"]);
        let requests = requests.join().unwrap();
        assert!(requests[0].contains("name=\"files\"; filename=\"save\"") && requests[0].contains("encrypted\r\n--") && requests[0].contains("include_sce_sys"));
        assert!(requests[1].to_lowercase().contains("x-job-token: t1"));
        files::remove_tree(&folder).unwrap();
    }

    #[test]
    fn says_why_a_job_is_refused() {
        let (server, _) = server(vec![(403, r#"{"error":"bad key"}"#)]);
        let order = Order { operation: "resign", platform: "ps4", account: "00".into(), inputs: &[] };
        assert_eq!(server.run(&order, Path::new("x"), &Cancel::default(), &|_, _| {}).unwrap_err().message, "GarlicSaves returned HTTP 403: bad key");
        assert_eq!(worker_account("0011223344556677", "ps5"), "7766554433221100");
    }
}
