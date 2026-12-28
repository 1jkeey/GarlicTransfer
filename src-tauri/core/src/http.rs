//! Requests to GarlicSaves and GitHub, through the proxy of the settings.
use crate::error::{Error, Result};
use crate::js::{num, Js};
use crate::bail;
use serde_json::{json, Value};
use std::io::Read;
use std::time::{Duration, Instant};
use ureq::http;

pub struct Request<'a> {
    pub url: &'a str,
    pub method: &'a str,
    pub headers: Vec<(&'a str, String)>,
    pub body: Body,
    pub timeout: Duration,
    pub proxy: &'a str,
}

pub enum Body {
    Empty,
    Bytes(Vec<u8>),
    /// Known size, read while it is sent.
    Stream(Box<dyn Read + Send + Sync>, u64),
}

pub struct Response {
    pub status: u16,
    pub headers: http::HeaderMap,
    body: ureq::Body,
}

impl Response {
    pub fn ok(&self) -> bool {
        (200..300).contains(&self.status)
    }

    pub fn header(&self, name: &str) -> &str {
        self.headers.get(name).and_then(|value| value.to_str().ok()).unwrap_or("")
    }

    pub fn reader(self) -> impl Read {
        self.body.into_reader()
    }

    /// The text of the answer, refused beyond `limit` bytes.
    pub fn text(self, limit: u64) -> Result<String> {
        let mut data = Vec::new();
        self.body.into_reader().take(limit + 1).read_to_end(&mut data).map_err(|error| network_error(ureq::Error::Io(error)))?;
        if data.len() as u64 > limit {
            return Err(Error::coded("TOO_LARGE", "The server sent an answer that is too large."));
        }
        Ok(String::from_utf8_lossy(&data).into_owned())
    }
}

/// Errors before any answer; the code tells whether the request was sent.
fn network_error(error: ureq::Error) -> Error {
    let code = match &error {
        ureq::Error::Timeout(_) => "TIMEOUT",
        ureq::Error::HostNotFound => "ENOTFOUND",
        ureq::Error::ConnectionFailed => "ECONNREFUSED",
        ureq::Error::Io(error) => match crate::error::io_code(error) {
            "ETIMEDOUT" => "TIMEOUT",
            "" => "NETWORK",
            code => code,
        },
        _ => "NETWORK",
    };
    if code == "TIMEOUT" {
        return Error::coded(code, "The server did not answer in time.");
    }
    Error::coded(code, format!("Could not reach the server: {error}"))
}

/// The request certainly never reached the server: safe to send again.
pub fn never_sent(error: &Error) -> bool {
    matches!(error.code.as_str(), "ECONNREFUSED" | "ENOTFOUND" | "ENETUNREACH" | "EHOSTUNREACH")
}

impl<'a> Request<'a> {
    pub fn get(url: &'a str, proxy: &'a str, seconds: u64) -> Self {
        Self { url, method: "GET", headers: Vec::new(), body: Body::Empty, timeout: Duration::from_secs(seconds), proxy }
    }

    pub fn header(mut self, name: &'a str, value: impl Into<String>) -> Self {
        self.headers.push((name, value.into()));
        self
    }

    pub fn post_json(url: &'a str, proxy: &'a str, seconds: u64, body: &Value) -> Self {
        Self { method: "POST", body: Body::Bytes(body.to_string().into_bytes()), ..Self::get(url, proxy, seconds) }
            .header("Content-Type", "application/json").header("Accept", "application/json")
    }

    pub fn send(self) -> Result<Response> {
        self.send_with_redirects(true)
    }

    pub fn send_without_redirect(self) -> Result<Response> {
        self.send_with_redirects(false)
    }

    fn send_with_redirects(self, follow: bool) -> Result<Response> {
        let proxy = match proxy_address(self.proxy)?.as_str() {
            "" => None,
            address => Some(ureq::Proxy::new(address).map_err(network_error)?),
        };
        // `timeout` covers the wait for the answer; a body that keeps coming
        // is never cut (downloads are large).
        let config = ureq::Agent::config_builder();
        let config = if follow { config } else { config.max_redirects(0) };
        let agent: ureq::Agent = config
            // The certificates of the system: an antivirus or a company can add its own.
            .tls_config(ureq::tls::TlsConfig::builder().root_certs(ureq::tls::RootCerts::PlatformVerifier).build())
            .proxy(proxy).http_status_as_error(false).user_agent("GarlicTransfer")
            .timeout_connect(Some(self.timeout.min(Duration::from_secs(30))))
            .timeout_recv_response(Some(self.timeout)).timeout_recv_body(Some(Duration::from_secs(4 * 3600)))
            .build().into();
        let mut request = http::Request::builder().method(self.method).uri(self.url);
        for (name, value) in &self.headers {
            request = request.header(*name, value);
        }
        let wrong = |error: http::Error| Error::new(format!("Invalid request: {error}"));
        let response = match self.body {
            Body::Empty if self.method == "GET" => agent.run(request.body(()).map_err(wrong)?),
            Body::Empty => agent.run(request.body(&[][..]).map_err(wrong)?),
            Body::Bytes(data) => agent.run(request.body(&data[..]).map_err(wrong)?),
            Body::Stream(reader, size) => {
                let body = ureq::SendBody::from_owned_reader(reader);
                agent.run(request.header("Content-Length", size.to_string()).body(body).map_err(wrong)?)
            }
        }.map_err(network_error)?;
        let (parts, body) = response.into_parts();
        Ok(Response { status: parts.status.as_u16(), headers: parts.headers, body })
    }
}

/// multipart/form-data; the files are read while they are sent.
pub fn form(fields: &[(&str, &str)], files: &[(&str, &std::path::Path)]) -> Result<(String, Body)> {
    let boundary = format!("----GarlicTransfer{}", crate::files::uuid().replace('-', ""));
    let mut head = String::new();
    for (name, value) in fields {
        head += &format!("--{boundary}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n");
    }
    let kind = format!("multipart/form-data; boundary={boundary}");
    let mut size = 0;
    let mut reader: Box<dyn Read + Send + Sync> = Box::new(std::io::empty());
    for (name, path) in files {
        let safe = crate::files::name_of(path).replace(['"', '\r', '\n'], "_");
        head += &format!("--{boundary}\r\nContent-Disposition: form-data; name=\"{name}\"; filename=\"{safe}\"\r\n\
            Content-Type: application/octet-stream\r\n\r\n");
        let file = std::fs::File::open(path)?;
        size += head.len() as u64 + file.metadata()?.len();
        reader = Box::new(reader.chain(std::io::Cursor::new(std::mem::take(&mut head).into_bytes())).chain(file));
        head = "\r\n".into();
    }
    head += &format!("--{boundary}--\r\n");
    if files.is_empty() {
        return Ok((kind, Body::Bytes(head.into_bytes())));
    }
    size += head.len() as u64;
    Ok((kind, Body::Stream(Box::new(reader.chain(std::io::Cursor::new(head.into_bytes()))), size)))
}

/// "127.0.0.1:7890" → "http://127.0.0.1:7890"; "" without a proxy.
pub fn proxy_address(value: &str) -> Result<String> {
    let input = value.trim();
    if input.is_empty() {
        return Ok(String::new());
    }
    let invalid = || Error::new("Enter a proxy address such as http://127.0.0.1:7890 or socks5://127.0.0.1:1080.");
    if input.chars().any(|c| c.is_whitespace() || "\\;,|=".contains(c)) {
        return Err(invalid());
    }
    let full = if input.contains("://") { input.to_string() } else { format!("http://{input}") };
    let url = url::Url::parse(&full).map_err(|_| invalid())?;
    let port = match url.scheme() { "http" => 80, "https" => 443, "socks5" => 1080, _ => return Err(invalid()) };
    let host = url.host_str().filter(|host| !host.is_empty()).ok_or_else(invalid)?;
    if !["", "/"].contains(&url.path()) || url.query().is_some() || url.fragment().is_some() || url.port() == Some(0) {
        return Err(invalid());
    }
    if !url.username().is_empty() || url.password().is_some() {
        bail!("Use a proxy address without a username or password.");
    }
    Ok(format!("{}://{host}:{}", url.scheme(), url.port().unwrap_or(port)))
}

pub fn test_proxy(options: &Value) -> Result {
    let proxy = proxy_address(options.key("proxyUrl").text())?;
    if proxy.is_empty() {
        bail!("Enter a proxy address before testing.");
    }
    let target = url::Url::parse(options.key("serverUrl").text()).ok()
        .filter(|url| ["http", "https"].contains(&url.scheme()) && url.username().is_empty() && url.password().is_none())
        .ok_or_else(|| Error::new("Enter a valid server URL before testing the proxy."))?;
    let started = Instant::now();
    let response = Request::get(target.as_str(), &proxy, 10).header("Cache-Control", "no-store").send()?;
    if !response.ok() {
        bail!("HTTP {}", response.status);
    }
    Ok(json!({ "proxyUrl": proxy, "target": target.origin().ascii_serialization(), "status": response.status,
        "elapsedMs": num(started.elapsed().as_millis() as f64) }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_proxy_addresses() {
        assert_eq!(proxy_address("127.0.0.1:7890").unwrap(), "http://127.0.0.1:7890");
        assert_eq!(proxy_address(" socks5://localhost ").unwrap(), "socks5://localhost:1080");
        assert_eq!(proxy_address("").unwrap(), "");
        for wrong in ["ftp://a", "http://a/b", "http://u:p@a", "a b", "http://a:0", "http://a?x"] {
            assert!(proxy_address(wrong).is_err(), "{wrong}");
        }
    }

    #[test]
    fn builds_a_form() {
        let (kind, body) = form(&[("operation", "decrypt")], &[]).unwrap();
        let Body::Bytes(data) = body else { panic!() };
        let boundary = kind.split("boundary=").nth(1).unwrap();
        assert_eq!(String::from_utf8(data).unwrap(),
            format!("--{boundary}\r\nContent-Disposition: form-data; name=\"operation\"\r\n\r\ndecrypt\r\n--{boundary}--\r\n"));
    }
}
