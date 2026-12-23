//! The preferences the interface keeps in localStorage (filters, open
//! panels, choices of the pages...). The versions made with
//! Electron kept them in <data>/Local Storage; they are read once, given to the
//! new interface, and the old files are left as they are.
use garlic_core::files;
use rusty_leveldb::{LdbIterator, Options, DB};
use serde_json::{Map, Value};
use std::path::Path;

const DONE: &str = "electron-preferences-imported";
/// "_file://", a zero, then the kind of text of the key.
const ORIGIN: &[u8] = b"_file://\0";

/// Chromium writes 1 before a Latin-1 text and 0 before a UTF-16 one.
fn text(raw: &[u8]) -> Option<String> {
    match raw.split_first()? {
        (1, latin) => Some(latin.iter().map(|byte| char::from(*byte)).collect()),
        (0, wide) => String::from_utf16(&wide.as_chunks().0.iter().map(|unit| u16::from_le_bytes(*unit)).collect::<Vec<_>>()).ok(),
        _ => None,
    }
}

fn read(folder: &Path) -> Option<Map<String, Value>> {
    let options = Options { create_if_missing: false, ..Options::default() };
    let mut found = Map::new();
    let mut database = DB::open(folder, options).ok()?;
    let mut rows = database.new_iter().ok()?;
    while let Some((key, value)) = rows.next() {
        if let Some((key, value)) = key.strip_prefix(ORIGIN).and_then(text).zip(text(&value)) {
            found.insert(key, value.into());
        }
    }
    Some(found)
}

/// The old preferences, the first time only.
pub fn import(data: &Path) -> Option<Value> {
    let old = data.join("Local Storage").join("leveldb");
    if data.join(DONE).exists() || !old.is_dir() {
        return None;
    }
    // Opening a database writes in its folder: a copy is read instead.
    let copy = files::temporary_folder(&std::env::temp_dir(), "garlic-preferences-").ok()?;
    let files_of = files::entries(&old).ok()?;
    let copied = files_of.iter().filter(|entry| entry.file && entry.name != "LOCK").all(|entry| std::fs::copy(&entry.path, copy.join(&entry.name)).is_ok());
    let found = if copied { read(&copy) } else { None };
    let _ = files::remove_tree(&copy);
    let _ = std::fs::write(data.join(DONE), "");
    found.filter(|found| !found.is_empty()).map(Value::Object)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_preferences_of_electron_once() {
        let data = files::temporary_folder(&std::env::temp_dir(), "garlic-preferences-test-").unwrap();
        let folder = data.join("Local Storage").join("leveldb");
        std::fs::create_dir_all(&folder).unwrap();
        let mut database = DB::open(&folder, Options::default()).unwrap();
        database.put(b"VERSION", b"1").unwrap();
        database.put(b"_file://\0\x01garlic.download-later", b"\x011").unwrap();
        let wide: Vec<u8> = std::iter::once(0).chain("{\"é\":\"★\"}".encode_utf16().flat_map(u16::to_le_bytes)).collect();
        database.put(b"_file://\0\x01garlic.names", &wide).unwrap();
        let _ = database.close();
        drop(database);
        let found = import(&data).unwrap();
        assert_eq!((found["garlic.download-later"].as_str(), found["garlic.names"].as_str()), (Some("1"), Some("{\"é\":\"★\"}")));
        assert!(import(&data).is_none());
        files::remove_tree(&data).unwrap();
    }
}
