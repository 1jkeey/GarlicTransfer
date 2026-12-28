//! File helpers shared by the modules: link checks, safe writes, names, dates.
use crate::error::{At, Error, Result};
use std::fs::{self, File, Metadata, OpenOptions};
use std::io::Write;
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// `path.resolve`: absolute, without "." and "..", links left as they are.
pub fn resolve(path: impl AsRef<Path>) -> PathBuf {
    let path = path.as_ref();
    let full = if path.is_absolute() { path.to_path_buf() } else { std::env::current_dir().unwrap_or_default().join(path) };
    let mut result = PathBuf::new();
    for part in full.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => { result.pop(); }
            other => result.push(other),
        }
    }
    result
}

/// `fs.realpath`, without the `\\?\` prefix Windows adds.
pub fn real_path(path: impl AsRef<Path>) -> std::io::Result<PathBuf> {
    fs::canonicalize(path).map(plain_path)
}

pub fn plain_path(path: PathBuf) -> PathBuf {
    if cfg!(windows) {
        let text = path.to_string_lossy();
        if let Some(share) = text.strip_prefix(r"\\?\UNC\") {
            return PathBuf::from(format!(r"\\{share}"));
        }
        if let Some(plain) = text.strip_prefix(r"\\?\") {
            return PathBuf::from(plain.to_string());
        }
    }
    path
}

/// The path of `inside` under `root`, when it is really under it.
pub fn inside<'a>(root: &Path, inside: &'a Path) -> Option<&'a Path> {
    inside.strip_prefix(root).ok().filter(|relative| !relative.as_os_str().is_empty())
}

pub fn text(path: impl AsRef<Path>) -> String {
    path.as_ref().to_string_lossy().into_owned()
}

pub fn name_of(path: impl AsRef<Path>) -> String {
    path.as_ref().file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default()
}

/// `path.extname`, in lower case: ".zip", or "" (a leading dot is a name).
pub fn extension(name: &str) -> String {
    match name.rfind('.') {
        Some(index) if index > 0 => name[index..].to_lowercase(),
        _ => String::new(),
    }
}

/// Information of the file itself, never of what a link points to.
pub fn stat(path: impl AsRef<Path>) -> Option<Metadata> {
    fs::symlink_metadata(path).ok()
}

/// As `stat`, but only "not found" is None.
pub fn stat_checked(path: &Path) -> Result<Option<Metadata>> {
    match fs::symlink_metadata(path) {
        Ok(stat) => Ok(Some(stat)),
        Err(error) if matches!(error.kind(), std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory) => Ok(None),
        Err(error) => Err(error).at("lstat", path),
    }
}

/// Symbolic links, and the junctions of Windows.
pub fn is_link(stat: &Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        stat.file_type().is_symlink() || stat.file_attributes() & 0x400 != 0 && stat.is_dir()
    }
    #[cfg(not(windows))]
    stat.file_type().is_symlink()
}

pub fn is_folder(path: impl AsRef<Path>) -> bool {
    stat(path).is_some_and(|stat| stat.is_dir() && !is_link(&stat))
}

pub fn is_file(path: impl AsRef<Path>) -> bool {
    stat(path).is_some_and(|stat| stat.is_file() && !is_link(&stat))
}

pub struct Entry {
    pub name: String,
    pub path: PathBuf,
    pub folder: bool,
    pub file: bool,
    pub link: bool,
}

/// The names of a folder, sorted (the order of Windows and of the tests).
pub fn entries(folder: impl AsRef<Path>) -> Result<Vec<Entry>> {
    let folder = folder.as_ref();
    let mut found = Vec::new();
    for entry in fs::read_dir(folder).at("scandir", folder)? {
        let entry = entry?;
        let Some(stat) = stat(entry.path()) else { continue };
        let link = is_link(&stat);
        found.push(Entry { name: entry.file_name().to_string_lossy().into_owned(), path: entry.path(),
            folder: stat.is_dir() && !link, file: stat.is_file() && !link, link });
    }
    found.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(found)
}

pub fn make_folder(path: impl AsRef<Path>) -> Result<()> {
    let path = path.as_ref();
    fs::create_dir_all(path).at("mkdir", path)
}

pub fn make_private_folder(path: impl AsRef<Path>) -> Result<()> {
    let path = path.as_ref();
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.create(path).at("mkdir", path)
}

/// A new file only its owner can read.
pub fn create_private(path: &Path) -> std::io::Result<File> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(path)
}

pub fn read(path: impl AsRef<Path>) -> Result<Vec<u8>> {
    let path = path.as_ref();
    fs::read(path).at("open", path)
}

pub fn read_text(path: impl AsRef<Path>) -> Result<String> {
    Ok(String::from_utf8_lossy(&read(path)?).into_owned())
}

pub fn write_private(path: &Path, data: &[u8]) -> Result<()> {
    let mut options = OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(path).and_then(|mut file| file.write_all(data)).at("open", path)
}

/// Written next to the file, then moved onto it: never half a file.
pub fn write_atomic(path: &Path, data: &[u8]) -> Result<()> {
    if let Some(folder) = path.parent() {
        make_folder(folder)?;
    }
    let temporary = PathBuf::from(format!("{}.{}.tmp", text(path), uuid()));
    let result = create_private(&temporary)
        .and_then(|mut file| { file.write_all(data)?; file.sync_all() })
        .at("open", &temporary)
        .and_then(|()| rename_patiently(&temporary, path));
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result
}

/// Windows refuses for a moment to replace a file an antivirus is reading.
pub fn rename_patiently(from: &Path, to: &Path) -> Result<()> {
    for wait in [50, 100, 200] {
        match fs::rename(from, to) {
            Ok(()) => return Ok(()),
            Err(error) if matches!(crate::error::io_code(&error), "EACCES" | "EBUSY") => std::thread::sleep(Duration::from_millis(wait)),
            Err(error) => return Err(error).at("rename", from),
        }
    }
    fs::rename(from, to).at("rename", from)
}

/// Copies to a name that must not exist yet.
pub fn copy_new(from: &Path, to: &Path) -> Result<u64> {
    let mut source = File::open(from).at("open", from)?;
    let mut target = create_private(to).at("open", to)?;
    let copied = std::io::copy(&mut source, &mut target);
    if copied.is_err() {
        drop(target);
        let _ = fs::remove_file(to);
    }
    copied.at("copyfile", from)
}

pub fn remove_tree(path: &Path) -> Result<()> {
    let Some(stat) = stat_checked(path)? else { return Ok(()) };
    let mut last = Ok(());
    for wait in [0, 50, 150, 300] {
        std::thread::sleep(Duration::from_millis(wait));
        last = if is_link(&stat) && stat.is_dir() { fs::remove_dir(path) }
            else if stat.is_dir() && !is_link(&stat) { fs::remove_dir_all(path) }
            else { fs::remove_file(path) };
        match &last {
            Ok(()) => return Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(_) => {}
        }
    }
    last.at("rm", path)
}

/// Bytes in a folder, links not followed.
pub fn folder_size(path: &Path) -> u64 {
    let Some(stat) = stat(path) else { return 0 };
    if is_link(&stat) {
        0
    } else if stat.is_dir() {
        fs::read_dir(path).map_or(0, |list| list.flatten().map(|entry| folder_size(&entry.path())).sum())
    } else {
        stat.len()
    }
}

/// A new folder with a random end, as `fs.mkdtemp`.
pub fn temporary_folder(base: &Path, prefix: &str) -> Result<PathBuf> {
    make_private_folder(base)?;
    let folder = base.join(format!("{prefix}{}", &uuid()[..8]));
    make_private_folder(&folder)?;
    Ok(folder)
}

pub fn random<const N: usize>() -> [u8; N] {
    let mut bytes = [0; N];
    getrandom::fill(&mut bytes).expect("the system gives random numbers");
    bytes
}

pub fn uuid() -> String {
    let mut bytes: [u8; 16] = random();
    bytes[6] = bytes[6] & 0x0f | 0x40;
    bytes[8] = bytes[8] & 0x3f | 0x80;
    let text = hex::encode(bytes);
    format!("{}-{}-{}-{}-{}", &text[..8], &text[8..12], &text[12..16], &text[16..20], &text[20..])
}

pub fn milliseconds(time: SystemTime) -> f64 {
    time.duration_since(UNIX_EPOCH).map_or(0.0, |time| time.as_secs_f64() * 1000.0)
}

pub fn modified(stat: &Metadata) -> f64 {
    stat.modified().map_or(0.0, milliseconds)
}

pub fn now() -> f64 {
    milliseconds(SystemTime::now()).floor()
}

/// `new Date().toISOString()`
pub fn iso_now() -> String {
    chrono::Utc::now().format("%Y-%m-%dT%H:%M:%S%.3fZ").to_string()
}

pub fn iso(ms: f64) -> String {
    chrono::DateTime::from_timestamp_millis(ms as i64).unwrap_or_default().format("%Y-%m-%dT%H:%M:%S%.3fZ").to_string()
}

pub fn file_stamp() -> String {
    iso_now().replace([':', '.'], "-")
}

pub fn sha256(data: &[u8]) -> String {
    use sha2::Digest;
    hex::encode(sha2::Sha256::digest(data))
}

pub fn sha256_file(path: &Path) -> Result<String> {
    use sha2::Digest;
    let mut file = File::open(path).at("open", path)?;
    let mut hash = sha2::Sha256::new();
    std::io::copy(&mut file, &mut hash).at("read", path)?;
    Ok(hex::encode(hash.finalize()))
}

pub fn json(path: impl AsRef<Path>) -> Result {
    serde_json::from_slice(&read(path)?).map_err(|error| Error::new(error.to_string()))
}

pub fn hex_name(text: &str, length: usize) -> bool {
    text.len() == length && text.bytes().all(|byte| byte.is_ascii_hexdigit())
}

/// PPSA01234 or CUSA01234, any case.
pub fn title_folder(name: &str) -> bool {
    name.len() == 9 && name.is_char_boundary(4) && matches!(name[..4].to_ascii_uppercase().as_str(), "PPSA" | "CUSA")
        && name[4..].bytes().all(|byte| byte.is_ascii_digit())
}
