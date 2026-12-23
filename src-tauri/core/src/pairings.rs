//! Saved pairings: <data>/pairings/<console>-<firmware>/pairing-prefix.bin.
use crate::console::{valid_firmware, valid_id};
use crate::error::Result;
use crate::files::{self, Entry};
use crate::js::Js;
use crate::{bail};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

const FILE: &str = "pairing-prefix.bin";

/// "<12 hex>-<8 hex>" → (console, firmware), in capitals.
fn folder_identity(name: &str) -> Option<(String, String)> {
    let (host, firmware) = name.split_once('-')?;
    (files::hex_name(host, 12) && files::hex_name(firmware, 8)).then(|| (host.to_uppercase(), firmware.to_uppercase()))
}

pub fn prefix_path(root: &Path, identity: &Value) -> Result<PathBuf> {
    if !valid_id(identity.key("hostId")) {
        bail!("Discover a console with a valid host ID before pairing");
    }
    if !valid_firmware(identity.key("systemVersion")) {
        bail!("Discover the console firmware before pairing");
    }
    let name = format!("{}-{}", identity["hostId"].text(), identity["systemVersion"].text()).to_uppercase();
    Ok(root.join("pairings").join(name).join(FILE))
}

pub fn existing(root: &Path, identity: &Value) -> Result<Option<PathBuf>> {
    let file = prefix_path(root, identity)?;
    Ok(files::stat_checked(&file)?.filter(|stat| stat.is_file() && stat.len() == 32).map(|_| file))
}

/// A pairing the PS5 refused is kept under another name, so it is not used again.
pub fn set_aside(file: &Path) -> Option<PathBuf> {
    if files::name_of(file) != FILE || !files::is_file(file) {
        return None;
    }
    let target = file.with_file_name(format!("pairing-prefix.refused-{}.bin", files::file_stamp()));
    std::fs::rename(file, &target).ok().map(|()| target)
}

/// A real folder really inside `root`.
fn folder(root: &Path, selected: &Path) -> Option<PathBuf> {
    if !files::is_folder(selected) {
        return None;
    }
    files::real_path(selected).ok().filter(|actual| files::inside(root, actual).is_some())
}

fn has_prefix(folder: &Path) -> bool {
    let file = folder.join(FILE);
    files::stat(&file).is_some_and(|stat| stat.is_file() && !files::is_link(&stat) && stat.len() == 32)
        && files::real_path(&file).is_ok_and(|actual| files::inside(folder, &actual).is_some())
}

/// "paired", "previous" (paired with another firmware), "unpaired" or "unknown".
fn status(root: &Path, identity: &Value) -> &'static str {
    if !valid_id(identity.key("hostId")) || !valid_firmware(identity.key("systemVersion")) {
        return "unknown";
    }
    let (host, firmware) = (identity["hostId"].text().to_uppercase(), identity["systemVersion"].text().to_uppercase());
    let Ok(base) = files::real_path(root) else { return "unpaired" };
    let Some(pairings) = folder(&base, &root.join("pairings")) else { return "unpaired" };
    if folder(&pairings, &pairings.join(format!("{host}-{firmware}"))).is_some_and(|current| has_prefix(&current)) {
        return "paired";
    }
    let earlier = files::entries(&pairings).unwrap_or_default().into_iter().any(|entry| {
        folder_identity(&entry.name).is_some_and(|(other, version)| other == host && version != firmware)
            && folder(&pairings, &entry.path).is_some_and(|found| has_prefix(&found))
    });
    if earlier { "previous" } else { "unpaired" }
}

pub fn info(root: &Path, identity: &Value) -> Value {
    json!({ "status": status(root, identity) })
}

pub fn infos(root: &Path, identities: &Value) -> Result {
    let Some(list) = identities.as_array() else { bail!("Pass an array of console identities.") };
    if list.len() > 256 {
        bail!("Check no more than 256 consoles at once.");
    }
    Ok(list.iter().map(|identity| info(root, identity)).collect())
}

/// Forgets every firmware of one console; returns the pairings removed.
pub fn forget(root: &Path, identity: &Value) -> Result<usize> {
    prefix_path(root, identity)?;
    let Some(base) = normal_folder(None, root)? else { return Ok(0) };
    let Some(pairings) = normal_folder(Some(&base), &base.join("pairings"))? else { return Ok(0) };
    let host = identity["hostId"].text().to_uppercase();
    let mut targets = Vec::new();
    for Entry { name, path, .. } in files::entries(&pairings)? {
        if folder_identity(&name).is_none_or(|(other, _)| other != host) {
            continue;
        }
        let Some(folder) = normal_folder(Some(&pairings), &path)? else { continue };
        let file = folder.join(FILE);
        if files::stat_checked(&file)?.is_none() {
            continue;
        }
        if !files::is_file(&file) || files::inside(&folder, &files::real_path(&file)?).is_none() {
            bail!("Pairing prefix is not a normal file.");
        }
        targets.push(file);
    }
    for file in &targets {
        files::remove_tree(file)?;
    }
    Ok(targets.len())
}

fn normal_folder(root: Option<&Path>, selected: &Path) -> Result<Option<PathBuf>> {
    let Some(stat) = files::stat_checked(selected)? else { return Ok(None) };
    if !stat.is_dir() || files::is_link(&stat) {
        bail!("Pairing storage is not a normal folder.");
    }
    let actual = files::real_path(selected)?;
    if root.is_some_and(|root| files::inside(root, &actual).is_none()) {
        bail!("Pairing storage is outside its folder.");
    }
    Ok(Some(actual))
}

/// Copies the pairings that are missing in `to`; returns how many.
pub fn copy_missing(from: &Path, to: &Path) -> Result<usize> {
    if !files::is_folder(from) {
        return Ok(0);
    }
    let mut copied = 0;
    for entry in files::entries(from)? {
        let (file, target) = (entry.path.join(FILE), to.join(&entry.name).join(FILE));
        if !entry.folder || folder_identity(&entry.name).is_none() || !files::is_file(&file)
            || files::stat(&file).is_none_or(|stat| stat.len() != 32) || target.exists() {
            continue;
        }
        files::make_private_folder(target.parent().unwrap())?;
        files::copy_new(&file, &target)?;
        copied += 1;
    }
    Ok(copied)
}

/// Removes every saved pairing; returns the number of consoles.
pub fn forget_all(root: &Path) -> Result<usize> {
    let folder = root.join("pairings");
    if !files::is_folder(&folder) {
        return Ok(0);
    }
    let count = files::entries(&folder)?.iter().filter(|entry| folder_identity(&entry.name).is_some()).count();
    files::remove_tree(&folder)?;
    Ok(count)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pair(root: &Path, name: &str) {
        std::fs::create_dir_all(root.join("pairings").join(name)).unwrap();
        std::fs::write(root.join("pairings").join(name).join(FILE), [7; 32]).unwrap();
    }

    #[test]
    fn follows_the_pairings_of_a_console() {
        let root = files::real_path(files::temporary_folder(&std::env::temp_dir(), "garlic-pair-").unwrap()).unwrap();
        let ps5 = json!({ "hostId": "0123456789ab", "systemVersion": "12000000" });
        assert_eq!(info(&root, &ps5)["status"], "unpaired");
        pair(&root, "0123456789AB-11000000");
        assert_eq!(info(&root, &ps5)["status"], "previous");
        pair(&root, "0123456789AB-12000000");
        assert_eq!(info(&root, &ps5)["status"], "paired");
        let file = existing(&root, &ps5).unwrap().unwrap();
        assert!(set_aside(&file).unwrap().exists());
        assert_eq!(info(&root, &ps5)["status"], "previous");
        assert_eq!(forget(&root, &ps5).unwrap(), 1);
        assert_eq!(info(&root, &ps5)["status"], "unpaired");
        assert_eq!(info(&root, &json!({}))["status"], "unknown");
        pair(&root, "0123456789AB-12000000");
        let other = root.join("other");
        assert_eq!(copy_missing(&root.join("pairings"), &other.join("pairings")).unwrap(), 1);
        assert_eq!(copy_missing(&root.join("pairings"), &other.join("pairings")).unwrap(), 0);
        assert_eq!(forget_all(&other).unwrap(), 1);
        files::remove_tree(&root).unwrap();
    }
}
