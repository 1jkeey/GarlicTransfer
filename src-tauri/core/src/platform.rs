//! What a save file is: a PS5 image, a PS4 image with its .bin key, a ZIP.
use crate::cancel::Cancel;
use crate::error::{Error, Result};
use crate::files;
use crate::js::{list, Js};
use crate::python::Python;
use crate::bail;
use serde_json::{json, Value};
use std::collections::HashSet;
use std::io::Read;
use std::path::{Path, PathBuf};

const MAGIC: &[u8] = b"pfsSKKey";

pub fn title_platform(title: &str) -> Option<&'static str> {
    files::title_folder(title).then(|| if title.to_uppercase().starts_with("CUSA") { "ps4" } else { "ps5" })
}

/// The start of a save file, enough to recognize it.
pub struct Header { size: u64, bytes: Vec<u8> }

pub fn header(file: &Path) -> Result<Header> {
    if !files::is_file(file) {
        bail!("Choose a regular save file: {}", file.display());
    }
    let opened = std::fs::File::open(file)?;
    let size = opened.metadata()?.len();
    let mut bytes = Vec::new();
    opened.take(0x860).read_to_end(&mut bytes)?;
    Ok(Header { size, bytes })
}

impl Header {
    /// The .bin file next to a PS4 save.
    pub fn sealed_key(&self) -> bool {
        self.size == 96 && self.bytes.starts_with(MAGIC)
    }

    pub fn ps4_image(&self) -> bool {
        self.bytes.first() == Some(&1)
    }

    /// The platform, for an image recognized by its first bytes.
    pub fn detected(&self) -> Option<&'static str> {
        if self.ps4_image() { Some("ps4") } else if self.ps5_image() { Some("ps5") } else { None }
    }

    fn ps5_image(&self) -> bool {
        self.bytes.get(0x800..0x808) == Some(MAGIC)
    }
}

/// The names the .bin key of a PS4 save may have, in lower case.
pub fn key_names(name: &str) -> Vec<String> {
    let lower = name.to_lowercase();
    let mut names = vec![format!("{lower}.bin")];
    if let Some(plain) = lower.strip_prefix("sdimg_") {
        names.push(format!("{plain}.bin"));
    }
    names
}

/// The one .bin key of a PS4 save, among the names of its folder.
pub fn ps4_key(name: &str, siblings: &[(String, bool)]) -> Result<String> {
    let lower = name.to_lowercase();
    let find = |wanted: &str| siblings.iter().filter(|(name, _)| name.to_lowercase() == wanted).collect::<Vec<_>>();
    if find(&lower).len() != 1 {
        bail!("The selected save has conflicting filenames.");
    }
    let keys: Vec<_> = key_names(name).iter().flat_map(|name| find(name)).collect();
    let [(key, _)] = keys[..] else { bail!("The PS4 save needs one matching .bin companion: {name}") };
    let stem = key[..key.len() - 4].to_lowercase();
    let owners: Vec<_> = [stem.clone(), format!("sdimg_{stem}")].iter().flat_map(|name| find(name)).filter(|(_, folder)| !folder).collect();
    if owners.len() != 1 || owners[0].0.to_lowercase() != lower {
        bail!("PS4 save images cannot share a matching .bin companion.");
    }
    Ok(key.clone())
}

pub fn siblings(file: &Path) -> Result<Vec<(String, bool)>> {
    Ok(files::entries(file.parent().unwrap_or(Path::new("")))?.into_iter().map(|entry| (entry.name, entry.folder)).collect())
}

/// What is inside save ZIPs, read by the Python backend in one go.
pub fn inspect_archives(python: &Python, archives: &[PathBuf], cancel: &Cancel) -> Result<Vec<Value>> {
    if archives.is_empty() {
        return Ok(Vec::new());
    }
    let names = json!(archives.iter().map(files::text).collect::<Vec<_>>()).to_string();
    let answer = python.run("dt_save_editor", &["inspect-inputs", "--batch"], Some(&names), cancel, "Could not inspect the selected save ZIPs.")?;
    let results = list(answer.key("results"));
    if results.len() != archives.len() {
        bail!("Could not inspect the selected save ZIPs.");
    }
    Ok(results.to_vec())
}

#[derive(Debug, Default, Clone)]
pub struct Inspection {
    pub platform: Option<&'static str>,
    /// The chosen files, and the keys found next to them.
    pub inputs: Vec<PathBuf>,
    pub names: Vec<String>,
}

pub fn inspect(python: &Python, chosen: &[PathBuf], cancel: &Cancel) -> Result<Inspection> {
    let mut result = Inspection::default();
    for file in chosen.iter().map(files::resolve) {
        if !result.inputs.contains(&file) {
            result.inputs.push(file);
        }
    }
    let mut platforms = HashSet::new();
    let mut keys_only = !result.inputs.is_empty();
    for file in result.inputs.clone() {
        cancel.check()?;
        let start = header(&file)?;
        let name = files::name_of(&file);
        if name.to_lowercase().ends_with(".zip") {
            keys_only = false;
            let found = &inspect_archives(python, std::slice::from_ref(&file), cancel)?[0];
            if found.key("error").truthy() {
                return Err(Error::new(found["error"].string()));
            }
            match found.key("platform").text() { "ps4" => { platforms.insert("ps4"); } "ps5" => { platforms.insert("ps5"); } _ => {} }
            result.names.extend(list(found.key("saveNames")).iter().map(Js::string));
        } else if start.sealed_key() {
        } else if start.ps4_image() {
            keys_only = false;
            let key_name = ps4_key(&name, &siblings(&file)?)?;
            let key = file.with_file_name(&key_name);
            if !header(&key)?.sealed_key() {
                bail!("The PS4 companion must be a 96-byte pfsSKKey file: {key_name}");
            }
            if !result.inputs.contains(&key) {
                result.inputs.push(key);
            }
            platforms.insert("ps4");
            result.names.push(name);
        } else {
            keys_only = false;
            if start.ps5_image() {
                platforms.insert("ps5");
                result.names.push(name);
            }
        }
    }
    if platforms.len() > 1 {
        bail!("This selection mixes PS4 and PS5 saves. Process each platform separately.");
    }
    if keys_only {
        bail!("Choose the encrypted save image together with its .bin companion.");
    }
    result.platform = platforms.into_iter().next();
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pairs_a_ps4_save_with_its_key() {
        let names = |names: &[&str]| names.iter().map(|name| (name.to_string(), false)).collect::<Vec<_>>();
        assert_eq!(ps4_key("sdimg_A", &names(&["sdimg_A", "A.bin"])).unwrap(), "A.bin");
        assert_eq!(ps4_key("A", &names(&["A", "A.BIN"])).unwrap(), "A.BIN");
        assert!(ps4_key("A", &names(&["A"])).is_err());
        assert!(ps4_key("A", &names(&["A", "sdimg_A", "A.bin"])).is_err());
        assert!(ps4_key("sdimg_A", &names(&["sdimg_A", "A.bin", "sdimg_A.bin"])).is_err());
    }
}
