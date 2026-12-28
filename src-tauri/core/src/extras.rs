//! External saves: a save and its .bin key, one item dropped on the page.
use crate::error::Result;
use crate::files;
use crate::bail;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// The .bin key of a save, or the save of a key.
fn companions(name: &str) -> Vec<String> {
    let lower = name.to_lowercase();
    if lower.ends_with(".bin") {
        let base = &name[..name.len() - 4];
        return vec![base.into(), format!("sdimg_{base}")];
    }
    let mut names = vec![format!("{name}.bin")];
    if lower.starts_with("sdimg_") {
        names.push(format!("{}.bin", &name[6..]));
    }
    names
}

/// The chosen files, plus the key (or the save) next to each of them.
pub fn paired_files(selected: &[PathBuf]) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = Vec::new();
    let mut add = |path: PathBuf| {
        let name = files::name_of(&path).to_lowercase();
        if !found.iter().any(|known| files::name_of(known).to_lowercase() == name) {
            found.push(path);
        }
    };
    for file in selected.iter().filter(|file| file.is_absolute()) {
        add(file.clone());
        let siblings = file.parent().and_then(|folder| files::entries(folder).ok()).unwrap_or_default();
        for wanted in companions(&files::name_of(file)) {
            if let Some(sibling) = siblings.iter().find(|entry| entry.name.to_lowercase() == wanted.to_lowercase() && entry.path.is_file()) {
                add(sibling.path.clone());
            }
        }
    }
    found
}

/// One file stays where it is; a save with its key goes to one folder.
pub fn stage_external(selected: &[PathBuf], output: &str) -> Result<Option<PathBuf>> {
    static TITLE: OnceLock<regex::Regex> = OnceLock::new();
    let chosen = paired_files(selected);
    if chosen.len() < 2 {
        return Ok(chosen.into_iter().next());
    }
    if output.trim().is_empty() {
        bail!("Choose a saves folder in Settings first.");
    }
    let title = chosen.iter().find_map(|file| TITLE.get_or_init(|| regex::Regex::new(r"(?:PPSA|CUSA)\d{5}").unwrap())
        .find(&files::text(file).to_uppercase()).map(|found| format!("-{}", found.as_str())));
    let save = chosen.iter().find(|file| !files::name_of(file).to_lowercase().ends_with(".bin")).unwrap_or(&chosen[0]);
    let name = format!("external-files-{}{}", files::now(), title.unwrap_or_default());
    let folder = crate::layout::other_data(Path::new(output), &name).join(files::name_of(save));
    files::make_folder(&folder)?;
    for file in &chosen {
        std::fs::copy(file, folder.join(files::name_of(file)))?;
    }
    Ok(Some(folder))
}

/// Names and sizes of an external save, for the Upload page.
pub fn external_info(image: &str) -> Value {
    if image.trim().is_empty() {
        return Value::Null;
    }
    let target = files::resolve(image);
    let Ok(stat) = std::fs::metadata(&target) else { return Value::Null };
    let paths: Vec<PathBuf> = if stat.is_dir() {
        files::entries(&target).unwrap_or_default().into_iter().filter(|entry| entry.file).take(500).map(|entry| entry.path).collect()
    } else {
        vec![target]
    };
    let mut found: Vec<(String, u64, f64)> = paths.iter().filter_map(|path| {
        std::fs::metadata(path).ok().filter(|stat| stat.is_file()).map(|stat| (files::name_of(path), stat.len(), files::modified(&stat)))
    }).collect();
    found.sort_by(|a, b| crate::js::locale_cmp(&a.0, &b.0));
    json!({ "bytes": found.iter().map(|file| file.1).sum::<u64>(),
        "files": found.iter().map(|(file, size, time)| json!({ "file": file, "size": size, "modifiedAt": time })).collect::<Vec<_>>() })
}

/// "save", "folder" or "zip", for an item dropped on the Upload page.
pub fn dropped_item(path: &str) -> Result<&'static str> {
    let not_local = "Drop a save file, save folder or save ZIP from your file manager.";
    if path.trim().is_empty() || !Path::new(path).is_absolute() {
        bail!("{not_local}");
    }
    let Ok(stat) = std::fs::metadata(path) else { bail!("The dropped item no longer exists.") };
    match stat.is_dir() {
        true => Ok("folder"),
        false if !stat.is_file() => bail!("{not_local}"),
        false if path.to_lowercase().ends_with(".zip") => Ok("zip"),
        false => Ok("save"),
    }
}

pub fn copy_folder(from: &Path, to: &Path) -> Result<()> {
    files::make_folder(to)?;
    for entry in files::entries(from)? {
        let target = to.join(&entry.name);
        if entry.folder {
            copy_folder(&entry.path, &target)?;
        } else if entry.file {
            std::fs::copy(&entry.path, target)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn takes_a_save_with_its_key() {
        let folder = files::temporary_folder(&std::env::temp_dir(), "garlic-external-").unwrap();
        let source = folder.join("CUSA00207");
        std::fs::create_dir_all(&source).unwrap();
        for name in ["sdimg_SAVE", "SAVE.bin", "other"] {
            std::fs::write(source.join(name), name).unwrap();
        }
        assert_eq!(paired_files(&[source.join("SAVE.bin")]), [source.join("SAVE.bin"), source.join("sdimg_SAVE")]);
        assert_eq!(stage_external(&[source.join("other")], "").unwrap(), Some(source.join("other")));
        assert!(stage_external(&[source.join("SAVE.bin")], "").is_err());
        let staged = stage_external(&[source.join("SAVE.bin")], &files::text(folder.join("lib"))).unwrap().unwrap();
        assert!(files::text(&staged).contains("-CUSA00207") && staged.ends_with("sdimg_SAVE"));
        assert_eq!(external_info(&files::text(&staged))["bytes"], 18);
        assert_eq!(dropped_item(&files::text(&source)).unwrap(), "folder");
        files::remove_tree(&folder).unwrap();
    }
}
