//! Where saves and metadata live in the saves folder (the "library").
//!
//!   Transfer-Metadata/<console>/manifest.json   one profile per PS5
//!   Saves/<account or user>/<title>/<files>     the saves themselves
//!   Other Needed Data/                          files prepared for an upload
use crate::error::{Error, Result};
use crate::files::{self, Entry};
use crate::js::{list, Js};
use crate::bail;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

pub const METADATA: &str = "Transfer-Metadata";
pub const SAVES: &str = "Saves";
pub const OTHER: &str = "Other Needed Data";

/// The library of a folder that may be its metadata folder.
pub fn profile_root(folder: &Path) -> PathBuf {
    let folder = files::resolve(folder);
    if files::name_of(&folder) == METADATA { folder.parent().map(Path::to_path_buf).unwrap_or(folder) } else { folder }
}

pub fn metadata_path(folder: &Path) -> PathBuf {
    profile_root(folder).join(METADATA)
}

pub fn console_profile(folder: &Path, console: &Value) -> Result<PathBuf> {
    if !crate::console::valid_id(console) {
        bail!("Choose a discovered PS5 console ID.");
    }
    Ok(metadata_path(folder).join(console.text().to_uppercase()))
}

/// The library of any folder inside it, a console profile included.
pub fn library_root(folder: &Path) -> PathBuf {
    let folder = files::resolve(folder);
    match folder.parent() {
        Some(parent) if files::hex_name(&files::name_of(&folder), 12) && files::name_of(parent) == METADATA => {
            profile_root(parent)
        }
        _ => profile_root(&folder),
    }
}

pub fn other_data(folder: &Path, name: &str) -> PathBuf {
    library_root(folder).join(OTHER).join(name)
}

pub struct Manifest {
    pub root: PathBuf,
    pub path: PathBuf,
    pub document: Value,
}

/// The profile a PS5 left in the library, if this folder holds one.
pub fn console_manifest(folder: &Path) -> Result<Option<Manifest>> {
    if folder.as_os_str().is_empty() {
        return Ok(None);
    }
    let input = files::resolve(folder);
    let path = if files::name_of(&input) == "manifest.json" { input } else { input.join("manifest.json") };
    if !path.exists() {
        return Ok(None);
    }
    if files::stat(&path).is_some_and(|stat| files::is_link(&stat)) {
        bail!("Library links are not supported.");
    }
    let handle = path.parent().unwrap_or(Path::new("")).to_path_buf();
    let metadata = handle.parent().unwrap_or(Path::new("")).to_path_buf();
    let expected = files::name_of(&metadata) == METADATA && files::hex_name(&files::name_of(&handle), 12);
    let document = match files::json(&path) {
        Ok(document) => document,
        Err(error) if expected => bail!("Could not read console manifest: {error}"),
        Err(_) => return Ok(None),
    };
    if document.key("format") != "garlic-console-manifest" {
        return Ok(None);
    }
    let console = document.key("consoleId").text();
    if !(document["version"] == 1 || document["version"] == 2) || !files::hex_name(console, 12) {
        bail!("Unsupported console manifest.");
    }
    if files::name_of(&metadata) != METADATA || files::name_of(&handle).to_uppercase() != console.to_uppercase() {
        bail!("Console manifest folder does not match its console ID.");
    }
    if !document.key("users").is_object() || !document.key("deviceInfo").is_array() {
        bail!("Invalid console manifest.");
    }
    let root = metadata.parent().unwrap_or(Path::new("")).to_path_buf();
    library_file(&root, &path, true)?;
    let document = json!({ "format": document["format"], "version": 2, "consoleId": document["consoleId"],
        "deviceInfo": document["deviceInfo"], "users": document["users"] });
    Ok(Some(Manifest { root, path, document }))
}

/// Checks that no part of a library path is a link.
fn library_file(root: &Path, file: &Path, must_be_file: bool) -> Result<PathBuf> {
    let Some(relative) = files::inside(root, file) else { bail!("Invalid library file path.") };
    if files::stat(root).is_some_and(|stat| files::is_link(&stat)) {
        bail!("Library links are not supported.");
    }
    let parts: Vec<_> = relative.components().collect();
    let mut selected = root.to_path_buf();
    for (index, part) in parts.iter().enumerate() {
        selected.push(part);
        let stat = std::fs::symlink_metadata(&selected)?;
        let last = index == parts.len() - 1;
        if files::is_link(&stat) || !last && !stat.is_dir() {
            bail!("Library links are not supported.");
        }
        if last && must_be_file && !stat.is_file() {
            bail!("The library file is missing.");
        }
    }
    Ok(selected)
}

// ---- Names of save files ----

const NOT_SAVE: [&str; 27] = [".md", ".html", ".htm", ".pdf", ".png", ".jpg", ".jpeg", ".gif", ".webp", ".bmp", ".ico",
    ".zip", ".7z", ".rar", ".gz", ".tar", ".exe", ".dll", ".lnk", ".url", ".ds_store", ".py", ".js", ".bat", ".ps1", ".sh", ".part"];
const SYSTEM_FILES: [&str; 8] = ["desktop.ini", "thumbs.db", ".ds_store", "manifest.json",
    "metadata.db", "metadata.db-journal", "metadata.db-wal", "metadata.db-shm"];

pub fn safe_name(name: &str) -> bool {
    !name.is_empty() && name.encode_utf16().count() <= 200 && name != "." && name != ".."
        && !name.chars().any(|c| "\\/:*?\"<>|".contains(c) || (c as u32) < 0x20) && !name.ends_with(['.', ' '])
}

/// Could this file be a save? (Everything but documents, archives, leftovers.)
pub fn save_name(name: &str) -> bool {
    let lower = name.to_lowercase();
    if !safe_name(name) || lower.starts_with('.') || SYSTEM_FILES.contains(&lower.as_str()) {
        return false;
    }
    let leftover = [".backup", ".bak", ".part", ".tmp", ".temp"].iter().any(|mark| {
        lower.match_indices(mark).any(|(index, _)| matches!(lower[index + mark.len()..].chars().next(), None | Some('-' | '.')))
    });
    !leftover && (lower.starts_with("sdimg_") || !NOT_SAVE.contains(&files::extension(&lower).as_str()))
}

/// A note.txt next to saves: only a save when its .bin key is there too.
pub fn stray_note<'a>(name: &str, siblings: impl IntoIterator<Item = &'a str>) -> bool {
    let lower = name.to_lowercase();
    lower.ends_with(".txt") && !lower.starts_with("sdimg_")
        && !siblings.into_iter().any(|sibling| sibling.to_lowercase() == format!("{lower}.bin"))
}

/// The save files of a folder (no notes, archives, leftovers or links).
pub fn save_files(entries: &[Entry]) -> Vec<&Entry> {
    entries.iter().filter(|entry| entry.file && save_name(&entry.name)
        && !stray_note(&entry.name, entries.iter().map(|entry| entry.name.as_str()))).collect()
}

/// Every PS4 image has its .bin key, and every key its image.
pub fn companions_complete<'a>(names: impl IntoIterator<Item = &'a str>) -> bool {
    let names: HashSet<String> = names.into_iter().map(str::to_lowercase).collect();
    names.iter().any(|name| !name.ends_with(".bin")) && names.iter().all(|name| match name.strip_suffix(".bin") {
        Some(image) => names.contains(image) || names.contains(&format!("sdimg_{image}")),
        None => names.contains(&format!("{name}.bin"))
            || names.contains(&format!("{}.bin", name.strip_prefix("sdimg_").unwrap_or(name))),
    })
}

// ---- Saves of a console profile ----

fn save_type(title: &str) -> &'static str {
    if title.starts_with("PPSA") { "savedata_prospero" } else { "savedata" }
}

/// The number that names one save (account + title) in the interface.
pub fn save_id(account: &str, title: &str) -> u32 {
    use sha2::Digest;
    let hash = sha2::Sha256::digest(format!("{account}:{title}:{}", save_type(title)));
    (u32::from_le_bytes([hash[0], hash[1], hash[2], hash[3]]) & 0x7fff_ffff).max(1)
}

fn known_accounts(manifest: &Manifest) -> HashMap<String, Vec<String>> {
    let mut accounts: HashMap<String, Vec<String>> = HashMap::new();
    for (user, profile) in manifest.document["users"].as_object().into_iter().flatten() {
        let account = profile.key("accountId").text();
        let lower = |text: &str| !text.bytes().any(|byte| byte.is_ascii_uppercase());
        if files::hex_name(user, 8) && lower(user) && files::hex_name(account, 16) && lower(account)
            && account.bytes().any(|byte| byte != b'0') {
            accounts.entry(account.into()).or_default().push(user.clone());
        }
    }
    accounts
}

fn console_save(manifest: &Manifest, entry_id: u32) -> Result {
    let saves = manifest.root.join(SAVES);
    let accounts = known_accounts(manifest);
    let mut selected = Value::Null;
    let folders = if files::is_folder(&saves) { files::entries(&saves)? } else { Vec::new() };
    for (account, users) in &accounts {
        let matching: Vec<&Entry> = folders.iter().filter(|folder| folder.name.to_lowercase() == *account).collect();
        let [folder] = matching[..] else { continue };
        if !folder.folder || users.len() != 1 {
            continue;
        }
        let titles = files::entries(&folder.path)?;
        for title in &titles {
            let same = titles.iter().filter(|other| other.name.eq_ignore_ascii_case(&title.name)).count();
            if !files::title_folder(&title.name) || !title.folder || same != 1 {
                continue;
            }
            let title_id = title.name.to_uppercase();
            if save_id(account, &title_id) != entry_id {
                continue;
            }
            let listed = files::entries(&title.path)?;
            let mut names = HashSet::new();
            let candidates = save_files(&listed);
            if candidates.iter().any(|file| !names.insert(file.name.to_lowercase())) {
                continue;
            }
            let found: Vec<(&str, u64)> = candidates.iter()
                .map(|file| (file.name.as_str(), files::stat(&file.path).map_or(0, |stat| stat.len())))
                .filter(|(_, size)| *size > 0).collect();
            if found.is_empty() || title_id.starts_with("CUSA") && !companions_complete(found.iter().map(|file| file.0)) {
                continue;
            }
            if !selected.is_null() {
                bail!("Ready saves have a conflicting library ID.");
            }
            let list: Vec<Value> = found.iter().map(|(name, size)| json!({ "file": name, "size": size, "sha256": "",
                "relativePath": format!("{SAVES}/{}/{}/{name}", folder.name, title.name) })).collect();
            selected = json!({ "id": entry_id, "userId": users[0], "accountId": account, "titleId": title_id,
                "saveType": save_type(&title_id), "complete": true, "files": list });
        }
    }
    if selected.is_null() {
        bail!("The selected save is incomplete or missing.");
    }
    Ok(selected)
}

/// The folder of a save of a console profile, even an incomplete one.
pub fn console_save_folder(folder: &Path, entry_id: u32) -> Result<Option<PathBuf>> {
    let Some(manifest) = console_manifest(folder)? else { return Ok(None) };
    let saves = manifest.root.join(SAVES);
    if !files::is_folder(&saves) {
        return Ok(None);
    }
    let known: HashSet<String> = manifest.document["users"].as_object().into_iter().flatten()
        .map(|(_, profile)| profile.key("accountId").text().to_lowercase())
        .filter(|account| files::hex_name(account, 16) && account.bytes().any(|byte| byte != b'0')).collect();
    for account in files::entries(&saves)? {
        let id = account.name.to_lowercase();
        if !known.contains(&id) || !account.folder {
            continue;
        }
        for title in files::entries(&account.path)? {
            if files::title_folder(&title.name) && title.folder && save_id(&id, &title.name.to_uppercase()) == entry_id {
                return library_file(&manifest.root, &title.path, false).map(Some);
            }
        }
    }
    Ok(None)
}

// ---- Older libraries: metadata.db and manifest.json by entry number ----

fn profile_metadata(folder: &Path) -> Result<PathBuf> {
    if let Some(manifest) = console_manifest(folder)? {
        return Ok(manifest.path);
    }
    let root = profile_root(folder);
    let (organized, legacy) = (metadata_path(&root).join("metadata.db"), root.join("metadata.db"));
    Ok(if organized.exists() || !legacy.exists() { organized } else { legacy })
}

/// The metadata to use: the file chosen, or the one of its folder.
pub fn resolve_metadata(selected: &str, output: &str) -> Result<PathBuf> {
    let path = Path::new(selected);
    if !selected.is_empty() && (path.exists() || files::name_of(path) != "metadata.db") {
        return Ok(path.to_path_buf());
    }
    profile_metadata(if selected.is_empty() { Path::new(output) } else { path.parent().unwrap_or(path) })
}

fn manifest_candidates(folder: &Path, entry_id: u32) -> [PathBuf; 4] {
    let root = profile_root(folder);
    let (metadata, id) = (metadata_path(&root), entry_id.to_string());
    [metadata.join("manifest.json"), metadata.join(&id).join("manifest.json"), root.join("manifest.json"),
        root.join(id).join("manifest.json")]
}

pub fn manifest_entry(folder: &Path, entry_id: u32) -> Result {
    if let Some(manifest) = console_manifest(folder)? {
        return console_save(&manifest, entry_id);
    }
    let id = entry_id.to_string();
    let mut first_error = String::new();
    for path in manifest_candidates(folder, entry_id).into_iter().filter(|path| path.exists()) {
        let entry = files::json(&path).and_then(|document| {
            if !document.is_object() {
                bail!("manifest must be an object");
            }
            Ok(match document.get(&id) {
                Some(entry) => entry.clone(),
                None if document.key("entry_id").string() == id => document,
                None => Value::Null,
            })
        });
        match entry {
            Ok(entry) if !list(entry.key("files")).is_empty() => return Ok(entry),
            Err(error) if first_error.is_empty() => first_error = format!(" ({error})"),
            _ => {}
        }
    }
    bail!("save manifest for entry {id} contains no files{first_error}");
}

fn payload_folder(folder: &Path, entry_id: u32, source: &str) -> Result<PathBuf> {
    static PATTERN: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    let pattern = PATTERN.get_or_init(|| regex::Regex::new(
        r"^/user/home/([0-9a-fA-F]{8})/(?:savedata_prospero|savedata)/(PPSA[0-9]{5}|CUSA[0-9]{5})(?:/|$)").unwrap());
    let root = profile_root(folder);
    let Some(found) = pattern.captures(source) else { return Ok(other_data(&root, &entry_id.to_string())) };
    let relative = &source[found[0].len()..];
    let mut target = root.join(SAVES).join(&found[1]).join(&found[2]);
    if let Some((folders, _)) = relative.rsplit_once('/') {
        for part in folders.split('/') {
            if part.is_empty() || part == ".." || part.contains(['\\', ':']) {
                bail!("invalid save subdirectory");
            }
            target.push(part);
        }
    }
    Ok(target)
}

/// One file of a downloaded save, on this PC.
pub fn local_save_file(folder: &Path, entry_id: u32, name: &str) -> Result<PathBuf> {
    if name.is_empty() || name == "." || name == ".." || name.contains(['\\', '/', ':']) {
        bail!("invalid save entry or filename");
    }
    let find = |entry: &Value| list(entry.key("files")).iter().find(|file| file.key("file") == name).cloned();
    if let Some(manifest) = console_manifest(folder)? {
        let Some(item) = find(&console_save(&manifest, entry_id)?) else {
            bail!("The selected file is not listed in the console manifest.");
        };
        let file = item["relativePath"].text().split('/').fold(manifest.root.clone(), |path, part| path.join(part));
        return library_file(&manifest.root, &file, true);
    }
    let root = profile_root(folder);
    let item = match manifest_entry(&root, entry_id) {
        Ok(entry) => find(&entry).ok_or_else(|| Error::new("the selected file is not listed in the save manifest"))?,
        Err(error) if manifest_candidates(&root, entry_id).iter().any(|path| path.exists()) => return Err(error),
        Err(_) => json!({ "file": name, "path": "" }),
    };
    let candidates = [payload_folder(&root, entry_id, item.key("path").text())?.join(name),
        root.join(entry_id.to_string()).join(name), root.join(name)];
    candidates.into_iter().find(|path| path.is_file())
        .ok_or_else(|| Error::new("the downloaded save file no longer exists"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_the_names_of_saves() {
        for name in ["sdimg_SAVE", "SAVEDATA00", "SAVEDATA00.bin", "note.txt", "slot.dat", "sdimg_a.png", "ue4.sav"] {
            assert!(save_name(name), "{name}");
        }
        for name in ["", ".hidden", "a.zip", "metadata.db", "save.bak", "save.backup-1", "save.part", "a:b", "ends.", "Thumbs.db"] {
            assert!(!save_name(name), "{name}");
        }
        assert!(stray_note("note.txt", ["note.txt", "SAVE"]));
        assert!(!stray_note("note.txt", ["note.txt", "note.txt.bin"]));
        assert!(companions_complete(["sdimg_A", "A.bin"]) && companions_complete(["A", "a.bin"]));
        assert!(!companions_complete(["A"]) && !companions_complete(["A.bin"]));
    }

    #[test]
    fn finds_the_library_of_a_folder() {
        let root = Path::new(if cfg!(windows) { r"C:\Saves lib" } else { "/lib" });
        assert_eq!(library_root(&root.join(METADATA).join("0123456789AB")), root);
        assert_eq!(profile_root(&root.join(METADATA)), root);
        assert_eq!(other_data(root, "x"), root.join(OTHER).join("x"));
    }

    #[test]
    fn opens_a_save_of_a_console_profile() {
        let root = files::real_path(files::temporary_folder(&std::env::temp_dir(), "garlic-layout-").unwrap()).unwrap();
        let profile = root.join(METADATA).join("0123456789AB");
        std::fs::create_dir_all(&profile).unwrap();
        std::fs::write(profile.join("manifest.json"), json!({ "format": "garlic-console-manifest", "version": 2,
            "consoleId": "0123456789AB", "deviceInfo": [], "users": { "10000000": { "accountId": "0011223344556677" } } }).to_string()).unwrap();
        let save = root.join(SAVES).join("0011223344556677").join("PPSA01234");
        std::fs::create_dir_all(&save).unwrap();
        std::fs::write(save.join("sdimg_SAVE"), "data").unwrap();
        let id = save_id("0011223344556677", "PPSA01234");
        assert_eq!(manifest_entry(&profile, id).unwrap()["files"][0]["file"], "sdimg_SAVE");
        assert_eq!(local_save_file(&profile, id, "sdimg_SAVE").unwrap(), save.join("sdimg_SAVE"));
        assert_eq!(console_save_folder(&profile, id).unwrap(), Some(save));
        assert!(manifest_entry(&profile, id ^ 1).is_err());
        files::remove_tree(&root).unwrap();
    }
}
