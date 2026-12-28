//! The portable exe carries its files (Python backend, skins...) and unpacks
//! them once for each version, in %LOCALAPPDATA%\GarlicTransfer-portable.
use garlic_core::files;
use std::io::Read;
use std::path::{Path, PathBuf};

static FILES: &[u8] = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../dist/resources.pack"));
const READY: &str = "ready";

pub fn unpack() -> Option<PathBuf> {
    // Updates replace this file (see garlic_core::updates).
    if let Ok(exe) = std::env::current_exe() {
        std::env::set_var("PORTABLE_EXECUTABLE_FILE", exe);
    }
    let base = std::env::var_os("LOCALAPPDATA").map_or_else(std::env::temp_dir, PathBuf::from).join("GarlicTransfer-portable");
    let name = format!("{}-{}", env!("CARGO_PKG_VERSION"), &files::sha256(FILES)[..12]);
    let folder = base.join(&name);
    if !folder.join(READY).is_file() {
        let _ = files::remove_tree(&folder);
        if let Err(error) = extract(&folder) {
            eprintln!("Could not unpack the files of the app: {error}");
            return None;
        }
    }
    // The files of the versions before this one.
    std::thread::spawn(move || {
        for old in files::entries(&base).unwrap_or_default().iter().filter(|entry| entry.folder && entry.name != name) {
            let _ = files::remove_tree(&old.path);
        }
    });
    Some(folder)
}

/// The pack of scripts/build-resources.mjs: the size of the list, the list
/// ([[path, size]...]), then the files.
fn extract(folder: &Path) -> Result<(), Box<dyn std::error::Error>> {
    let mut pack = Vec::new();
    brotli::Decompressor::new(FILES, 64 * 1024).read_to_end(&mut pack)?;
    let (size, rest) = pack.split_at_checked(4).ok_or("the pack is empty")?;
    let (list, mut data) = rest.split_at_checked(u32::from_le_bytes(size.try_into()?) as usize).ok_or("the pack is cut")?;
    for (name, size) in serde_json::from_slice::<Vec<(String, usize)>>(list)? {
        let (file, rest) = data.split_at_checked(size).ok_or("the pack is cut")?;
        data = rest;
        let target = folder.join(name);
        std::fs::create_dir_all(target.parent().unwrap_or(folder))?;
        std::fs::write(target, file)?;
    }
    Ok(std::fs::write(folder.join(READY), "")?)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `node scripts/build-resources.mjs --windows --pack`, then `cargo test --features portable`.
    #[test]
    fn unpacks_every_file_as_it_was() {
        let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../dist/resources");
        let folder = files::temporary_folder(&std::env::temp_dir(), "garlic-portable-").unwrap();
        extract(&folder).unwrap();
        fn compare(source: &Path, copy: &Path) -> usize {
            files::entries(source).unwrap().iter().map(|entry| {
                let copy = copy.join(&entry.name);
                if entry.folder { return compare(&entry.path, &copy); }
                assert_eq!(std::fs::read(&entry.path).unwrap(), std::fs::read(&copy).unwrap(), "{}", copy.display());
                1
            }).sum()
        }
        assert!(compare(&source, &folder) > 100 && folder.join(READY).is_file());
        files::remove_tree(&folder).unwrap();
    }
}
