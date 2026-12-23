//! One error type for every command: the sentence shown to the person, and a
//! short code when something in the app reacts to it.
use std::fmt;

#[derive(Debug, Clone, PartialEq)]
pub struct Error {
    pub message: String,
    pub code: String,
}

pub type Result<T = serde_json::Value> = std::result::Result<T, Error>;

impl Error {
    pub fn new(message: impl Into<String>) -> Self {
        Self { message: message.into(), code: String::new() }
    }

    pub fn coded(code: &str, message: impl Into<String>) -> Self {
        Self { message: message.into(), code: code.into() }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for Error {}

/// The error names of Node, which the interface already translates.
pub fn io_code(error: &std::io::Error) -> &'static str {
    use std::io::ErrorKind::*;
    match error.kind() {
        NotFound => "ENOENT",
        PermissionDenied => "EACCES",
        AlreadyExists => "EEXIST",
        NotADirectory => "ENOTDIR",
        IsADirectory => "EISDIR",
        DirectoryNotEmpty => "ENOTEMPTY",
        StorageFull => "ENOSPC",
        ReadOnlyFilesystem => "EROFS",
        ResourceBusy => "EBUSY",
        CrossesDevices => "EXDEV",
        ConnectionRefused => "ECONNREFUSED",
        ConnectionReset => "ECONNRESET",
        TimedOut => "ETIMEDOUT",
        HostUnreachable => "EHOSTUNREACH",
        NetworkUnreachable => "ENETUNREACH",
        AddrInUse => "EADDRINUSE",
        _ => match error.raw_os_error() {
            Some(32) if cfg!(windows) => "EBUSY",
            _ => "",
        },
    }
}

fn io_text(code: &str, error: &std::io::Error) -> String {
    let known = match code {
        "ENOENT" => "no such file or directory",
        "EACCES" => "permission denied",
        "EEXIST" => "file already exists",
        "ENOTDIR" => "not a directory",
        "EISDIR" => "illegal operation on a directory",
        "ENOTEMPTY" => "directory not empty",
        "ENOSPC" => "no space left on device",
        "EROFS" => "read-only file system",
        "EBUSY" => "resource busy or locked",
        "EXDEV" => "cross-device link not permitted",
        "ECONNREFUSED" => "connection refused",
        "ECONNRESET" => "connection reset",
        "ETIMEDOUT" => "connection timed out",
        "EHOSTUNREACH" => "host is unreachable",
        "ENETUNREACH" => "network is unreachable",
        "EADDRINUSE" => "address already in use",
        _ => return error.to_string(),
    };
    format!("{code}: {known}")
}

impl From<std::io::Error> for Error {
    fn from(error: std::io::Error) -> Self {
        let code = io_code(&error);
        Self { message: io_text(code, &error), code: code.into() }
    }
}

impl From<serde_json::Error> for Error {
    fn from(error: serde_json::Error) -> Self {
        Self::new(error.to_string())
    }
}

impl From<zip::result::ZipError> for Error {
    fn from(error: zip::result::ZipError) -> Self {
        Self::new(format!("Could not read this ZIP: {error}"))
    }
}

/// Names the file in the message of an input/output error.
pub trait At<T> {
    fn at(self, action: &str, path: &std::path::Path) -> Result<T>;
}

impl<T> At<T> for std::io::Result<T> {
    fn at(self, action: &str, path: &std::path::Path) -> Result<T> {
        self.map_err(|error| {
            let mut result = Error::from(error);
            result.message = format!("{}, {action} '{}'", result.message, path.display());
            result
        })
    }
}

#[macro_export]
macro_rules! bail {
    ($($part:tt)*) => { return Err($crate::error::Error::new(format!($($part)*))) };
}
