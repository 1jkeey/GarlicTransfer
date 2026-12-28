//! Save storage: <library>/Saves/<account>/<title>/<files>, and the free
//! LocalFolder next to the accounts. Reading, backups, exports, replacing a
//! save and importing resigned ones, always with a way back.
use crate::cancel::Cancel;
use crate::error::{Error, Result};
use crate::files::{self, Entry};
use crate::js::{list, locale_cmp, Js};
use crate::layout::{save_name, stray_note};
use crate::platform::{self, header, key_names, ps4_key, title_platform};
use crate::python::Python;
use crate::bail;
use serde_json::{json, Value};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::fs::Metadata;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

pub const LOCAL_FOLDER: &str = "LocalFolder";
pub type Warn<'a> = &'a dyn Fn(String);

/// A chosen save, with its key for a PS4 save.
#[derive(Debug, Clone)]
pub struct Selection {
    pub title: String,
    pub selected: PathBuf,
    pub inputs: Vec<PathBuf>,
    pub ps4: bool,
}

pub struct Import {
    pub source: PathBuf,
    pub title: String,
    pub account: String,
    pub name: String,
    /// The .bin key of a PS4 save: (file, name).
    pub key: Option<(PathBuf, String)>,
}

pub fn account_name(name: &str) -> bool {
    files::hex_name(name, 16) && name.bytes().any(|byte| byte != b'0')
}

/// A file or folder under `root`, with no link on the way.
fn checked(root: &Path, selected: &Path, folder: bool) -> Result<(PathBuf, Metadata)> {
    if selected != root && files::inside(root, selected).is_none() {
        bail!("The selected save is outside the Local PC folder.");
    }
    for part in selected.ancestors().take_while(|part| part.starts_with(root)) {
        let stat = std::fs::symlink_metadata(part)?;
        if files::is_link(&stat) {
            bail!("Linked save paths are not supported.");
        }
        if part == selected && if folder { !stat.is_dir() } else { !stat.is_file() } {
            bail!("{}", if folder { "The save folder is unavailable." } else { "The save file is missing or empty." });
        }
    }
    let real = files::real_path(selected)?;
    if !real.starts_with(root) {
        bail!("The selected save leaves the Local PC folder.");
    }
    let stat = std::fs::symlink_metadata(selected)?;
    Ok((real, stat))
}

fn sorted(folder: &Path) -> Result<Vec<Entry>> {
    let mut entries = files::entries(folder)?;
    entries.sort_by(|a, b| locale_cmp(&a.name, &b.name));
    Ok(entries)
}

fn slashes(path: &Path) -> String {
    path.components().map(|part| part.as_os_str().to_string_lossy().into_owned()).collect::<Vec<_>>().join("/")
}

struct Title { entry: Value, folder: PathBuf, conflicts: HashSet<String> }

fn read_title(root: &Path, owner: &str, folder: &Path, warnings: &mut Vec<String>) -> Result<Option<Title>> {
    let (folder, _) = checked(root, folder, true)?;
    let title = files::name_of(&folder).to_uppercase();
    let id = slashes(folder.strip_prefix(root).unwrap_or(&folder));
    let children = sorted(&folder)?;
    let (mut found, mut ignored): (Vec<(String, Metadata)>, _) = (Vec::new(), 0);
    for entry in &children {
        let known = entry.file && save_name(&entry.name) && !stray_note(&entry.name, children.iter().map(|child| child.name.as_str()));
        match known.then(|| checked(root, &entry.path, false)).transpose()? {
            Some((_, stat)) if stat.len() > 0 => found.push((entry.name.clone(), stat)),
            _ => ignored += 1,
        }
    }
    let mut counts: HashMap<String, u32> = HashMap::new();
    for (name, _) in &found {
        *counts.entry(name.to_lowercase()).or_default() += 1;
    }
    let conflicts: HashSet<String> = counts.into_iter().filter(|(_, count)| *count > 1).map(|(name, _)| name).collect();
    if !conflicts.is_empty() {
        warnings.push(format!("Skipped case-conflicting save names in {id}."));
        found.retain(|(name, _)| !conflicts.contains(&name.to_lowercase()));
    }
    let names: HashSet<String> = found.iter().map(|(name, _)| name.to_lowercase()).collect();
    // The key of a PS4 save is not a save of its own.
    let key_of_a_save = |name: &str| title.starts_with("CUSA") && name.to_lowercase().strip_suffix(".bin")
        .is_some_and(|image| names.contains(image) || names.contains(&format!("sdimg_{image}")));
    let list: Vec<Value> = found.iter().filter(|(name, _)| !key_of_a_save(name)).map(|(name, stat)| {
        json!({ "file": name, "path": format!("{id}/{name}"), "size": stat.len(), "modifiedAt": files::modified(stat), "sha256": "" })
    }).collect();
    if ignored > 0 {
        warnings.push(format!("Skipped {ignored} unsupported file(s) or subfolder(s) in {id}."));
    }
    if list.is_empty() {
        return Ok(None);
    }
    let entry = json!({ "id": id, "title": title, "owner": owner.to_lowercase(), "localSource": "pc", "files": list });
    Ok(Some(Title { entry, folder, conflicts }))
}

/// Every save of every account.
pub fn inventory(root: &Path) -> Value {
    let (mut entries, mut warnings): (Vec<Value>, _) = (Vec::new(), Vec::new());
    let mut scan = |warnings: &mut Vec<String>| -> Result<()> {
        for account in sorted(root)? {
            if account.link {
                warnings.push(format!("Skipped linked folder or file: {}", account.name));
            }
            if !account.folder || !account_name(&account.name) {
                continue;
            }
            let titles = match sorted(&account.path) {
                Ok(titles) => titles,
                Err(error) => { warnings.push(format!("Skipped {}: {error}", account.name)); continue; }
            };
            for title in titles {
                if title.link {
                    warnings.push(format!("Skipped linked path: {}/{}", account.name, title.name));
                } else if title.folder && files::title_folder(&title.name) {
                    match read_title(root, &account.name, &title.path, warnings) {
                        Ok(title) => entries.extend(title.map(|title| title.entry)),
                        Err(error) => warnings.push(format!("Skipped {}: {error}", title.name.to_uppercase())),
                    }
                }
            }
        }
        Ok(())
    };
    if let Err(error) = scan(&mut warnings) {
        warnings.push(format!("The Local PC folder is unavailable: {error}"));
    }
    let key = |entry: &Value| (entry["owner"].string(), entry["title"].string(), entry["id"].string());
    entries.sort_by_key(key);
    let owners: BTreeSet<String> = entries.iter().map(|entry| entry["owner"].string()).collect();
    json!({ "root": files::text(root), "active": true, "warnings": warnings, "entries": entries,
        "users": owners.iter().map(|id| json!({ "id": id, "name": id })).collect::<Vec<_>>() })
}

fn selected_title(root: &Path, id: &str) -> Result<Title> {
    let gone = || Error::new("The selected Local PC save is no longer available. Refresh the folder.");
    let (account, title) = id.split_once('/').ok_or_else(gone)?;
    if !account_name(account) || !files::title_folder(title) || !files::is_folder(root.join(account).join(title)) {
        return Err(gone());
    }
    read_title(root, account, &root.join(account).join(title), &mut Vec::new())?.filter(|found| found.entry["id"] == id).ok_or_else(gone)
}

/// The entry of one title folder, as in the inventory.
pub fn title_entry(root: &Path, id: &str) -> Result {
    selected_title(root, id).map(|title| title.entry)
}

pub fn selection(root: &Path, id: &str, name: &str) -> Result<Selection> {
    let title = selected_title(root, id)?;
    if !list(&title.entry["files"]).iter().any(|file| file["file"] == name) {
        bail!("Choose a save file listed in the Local PC folder.");
    }
    if key_names(name).iter().any(|name| title.conflicts.contains(name)) {
        bail!("The selected save has ambiguous sidecar names.");
    }
    let selected = checked(root, &title.folder.join(name), false)?.0;
    let mut inputs = vec![selected.clone()];
    let title_id = title.entry["title"].string();
    let siblings = platform::siblings(&selected)?;
    let ps4 = title_id.starts_with("CUSA") && (!name.to_lowercase().ends_with(".bin")
        || siblings.iter().any(|(sibling, folder)| !folder && key_names(name).contains(&sibling.to_lowercase())));
    if ps4 {
        inputs.push(checked(root, &title.folder.join(ps4_key(name, &siblings)?), false)?.0);
    }
    Ok(Selection { title: title_id, selected, inputs, ps4 })
}

// ---- Copies ----

fn copy_synced(from: &Path, to: &Path) -> Result<()> {
    files::copy_new(from, to)?;
    std::fs::File::options().write(true).open(to)?.sync_all()?;
    Ok(())
}

fn same_content(file: &Path, size: u64, hash: &str) -> bool {
    files::is_file(file) && files::stat(file).is_some_and(|stat| stat.len() == size) && files::sha256_file(file).is_ok_and(|found| found == hash)
}

fn identical(a: &Path, b: &Path) -> bool {
    files::stat(b).is_some_and(|stat| files::sha256_file(b).is_ok_and(|hash| same_content(a, stat.len(), &hash)))
}

/// Copies a save and its key to the backups; returns the copy of the save.
pub fn backup(backups: &Path, selection: &Selection) -> Result<PathBuf> {
    let folder = files::temporary_folder(backups, &format!("{}-{}-", selection.title, files::now()))?;
    for input in &selection.inputs {
        if let Err(error) = copy_synced(input, &folder.join(files::name_of(input))) {
            let _ = files::remove_tree(&folder);
            return Err(error);
        }
    }
    Ok(folder.join(files::name_of(&selection.selected)))
}

pub fn export(selection: &Selection, destination: &Path) -> Result {
    let folder = files::real_path(destination)?;
    if !folder.is_dir() {
        bail!("Choose an export folder.");
    }
    let targets: Vec<PathBuf> = selection.inputs.iter().map(|file| folder.join(files::name_of(file))).collect();
    if let Some(taken) = targets.iter().find(|file| files::stat(file).is_some()) {
        bail!("The export file already exists: {}", files::name_of(taken));
    }
    for (index, target) in targets.iter().enumerate() {
        if let Err(error) = copy_synced(&selection.inputs[index], target) {
            for file in &targets[..index] {
                let _ = std::fs::remove_file(file);
            }
            return Err(error);
        }
    }
    Ok(json!({ "destination": files::text(&targets[0]), "files": targets.iter().map(files::text).collect::<Vec<_>>() }))
}

/// Puts another encrypted file in place of a save, after a backup.
pub fn replace(backups: &Path, selection: &Selection, source: &Path, warn: Warn) -> Result {
    let source = files::resolve(source);
    let usable = |file: &Path| files::is_file(file) && files::stat(file).is_some_and(|stat| stat.len() > 0);
    if !usable(&source) {
        bail!("Choose a nonempty encrypted replacement file.");
    }
    if files::real_path(&source)? == selection.selected {
        bail!("The replacement is the same as the selected save.");
    }
    let (mut sources, mut targets) = (vec![source.clone()], selection.inputs.clone());
    if selection.ps4 {
        let key = source.with_file_name(ps4_key(&files::name_of(&source), &platform::siblings(&source)?)?);
        if !usable(&key) {
            bail!("The replacement sidecar is missing or empty.");
        }
        sources.push(key);
        if targets.len() == 1 {
            let name = files::name_of(&selection.selected);
            let plain = if name.to_lowercase().starts_with("sdimg_") { &name[6..] } else { &name };
            targets.push(selection.selected.with_file_name(format!("{plain}.bin")));
        }
    }
    let kept = backup(backups, selection)?;
    let staged: Vec<PathBuf> = targets.iter().map(|file| file.with_file_name(format!(".garlic-pc-{}.tmp", files::uuid()))).collect();
    let mut done = 0;
    let mut publish = || -> Result<()> {
        for (source, staged) in sources.iter().zip(&staged) {
            copy_synced(source, staged)?;
        }
        for (index, target) in targets.iter().enumerate() {
            let stat = files::stat_checked(target)?;
            if stat.as_ref().is_some_and(|stat| !stat.is_file() || files::is_link(stat)) {
                bail!("The selected save path changed. Refresh the folder.");
            }
            if index >= selection.inputs.len() && stat.is_some() {
                bail!("A sidecar appeared while replacing the save. Refresh the folder.");
            }
            files::rename_patiently(&staged[index], target)?;
            done = index + 1;
        }
        Ok(())
    };
    let result = publish();
    if result.is_err() {
        for (index, target) in targets[..done].iter().enumerate() {
            let restored = files::remove_tree(target).and_then(|()| {
                if index < selection.inputs.len() { copy_synced(&kept.with_file_name(files::name_of(target)), target) } else { Ok(()) }
            });
            if let Err(error) = restored {
                warn(format!("Could not restore {}: {error} Backup retained at {}.", target.display(), kept.parent().unwrap().display()));
            }
        }
    }
    for file in &staged {
        let _ = files::remove_tree(file);
    }
    result?;
    Ok(json!({ "destination": files::text(&selection.selected), "backup": files::text(&kept), "files": targets.iter().map(files::text).collect::<Vec<_>>() }))
}

// ---- Import of resigned saves ----

struct Plan { source: PathBuf, target: PathBuf, title: String, replace: bool, identical: bool }

fn reserved(name: &str) -> bool {
    static NAMES: OnceLock<regex::Regex> = OnceLock::new();
    NAMES.get_or_init(|| regex::Regex::new(r"(?i)^(?:aux|con|prn|nul|com[1-9]|lpt[1-9])(?:\.|$)").unwrap()).is_match(name)
}

/// The folder or file with this name, whatever its case.
fn existing(folder: &Path, name: &str) -> Result<PathBuf> {
    let matches: Vec<Entry> = if folder.exists() { files::entries(folder)? } else { Vec::new() }.into_iter()
        .filter(|entry| entry.name.to_lowercase() == name.to_lowercase()).collect();
    match &matches[..] {
        [] => Ok(folder.join(name)),
        [entry] => Ok(entry.path.clone()),
        _ => bail!("Case-conflicting Local PC folder: {name}"),
    }
}

/// Where each save goes; refuses to touch an existing one without `replace`.
pub fn plan_import(root: &Path, saves: &[Import], replace: bool) -> Result<()> {
    plan(root, saves, replace).map(drop)
}

fn plan(root: &Path, saves: &[Import], replace: bool) -> Result<Vec<Plan>> {
    if saves.is_empty() {
        bail!("There are no encrypted saves to import.");
    }
    let mut plans: Vec<Plan> = Vec::new();
    for save in saves {
        if !account_name(&save.account) || !files::title_folder(&save.title) || !save_name(&save.name) || reserved(&save.name) {
            bail!("Invalid encrypted save name, title or account ID.");
        }
        if save.key.as_ref().is_some_and(|(_, name)| !save.title.to_uppercase().starts_with("CUSA") || !key_names(&save.name).contains(&name.to_lowercase())) {
            bail!("Choose the PS4 save with its matching .bin companion.");
        }
        let account = existing(root, &save.account.to_lowercase())?;
        let folder = existing(&account, &save.title.to_uppercase())?;
        for part in [&account, &folder] {
            if files::stat(part).is_some() {
                checked(root, part, true)?;
            }
        }
        let names: Vec<String> = if folder.exists() { files::entries(&folder)?.iter().map(|entry| entry.name.to_lowercase()).collect() } else { Vec::new() };
        let mut pairs = vec![(&save.source, existing(&folder, &save.name)?)];
        if let Some((source, name)) = &save.key {
            pairs.push((source, existing(&folder, name)?));
        }
        let exists: Vec<bool> = pairs.iter().map(|(_, target)| files::stat(target).is_some()).collect();
        let lower = save.name.to_lowercase();
        // Another save of the folder owns the same .bin key.
        let related = save.title.to_uppercase().starts_with("CUSA") && (key_names(&save.name).iter().any(|name| names.contains(name))
            || lower.strip_suffix(".bin").is_some_and(|image| names.contains(&image.to_string()) || names.contains(&format!("sdimg_{image}"))));
        let planned = pairs.iter().any(|(_, target)| plans.iter().any(|plan| files::text(&plan.target).to_lowercase() == files::text(target).to_lowercase()));
        let all = exists.iter().all(|exists| *exists);
        let same = all && !planned && pairs.iter().all(|(source, target)| identical(target, source));
        if !same && (planned || exists.contains(&true) || related) && (!replace || !all || planned) {
            return Err(Error::coded("GARLIC_SAVE_EXISTS", format!("An encrypted save with this name already exists: {}", pairs[0].1.display())));
        }
        for ((source, target), exists) in pairs.into_iter().zip(exists) {
            plans.push(Plan { source: source.clone(), target, title: save.title.to_uppercase(), replace: exists, identical: same });
        }
    }
    Ok(plans)
}

/// Imports resigned saves, all or none; returns their files.
pub fn import(root: &Path, backups: &Path, saves: &[Import], replace: bool, cancel: &Cancel, warn: Warn) -> Result<Vec<PathBuf>> {
    cancel.check()?;
    let plans = plan(root, saves, replace)?;
    let temporary = files::temporary_folder(root, ".garlic-import-")?;
    let mut undo = Undo::default();
    let result = publish(root, backups, &plans, &temporary, cancel, &mut undo);
    if let Err(error) = files::remove_tree(&temporary) {
        warn(format!("Could not remove temporary save folder {}: {error}", temporary.display()));
    }
    match result {
        Ok(()) => {
            if let Some(folder) = undo.backup {
                warn(format!("Replaced {} file(s). The previous files are kept in {}.", undo.replaced.len(), folder.display()));
            }
            Ok(plans.into_iter().map(|plan| plan.target).collect())
        }
        Err(error) => {
            for (target, size, hash) in undo.written.iter().rev() {
                if same_content(target, *size, hash) {
                    let _ = std::fs::remove_file(target);
                }
            }
            for (target, kept) in undo.replaced.iter().rev() {
                if files::stat(target).is_none() {
                    if let Err(failure) = copy_synced(kept, target) {
                        warn(format!("Could not restore {}: {failure} Backup retained at {}.", target.display(), kept.parent().unwrap().display()));
                    }
                }
            }
            for folder in undo.folders.iter().rev() {
                let _ = std::fs::remove_dir(folder);
            }
            Err(error)
        }
    }
}

#[derive(Default)]
struct Undo {
    folders: Vec<PathBuf>,
    written: Vec<(PathBuf, u64, String)>,
    replaced: Vec<(PathBuf, PathBuf)>,
    backup: Option<PathBuf>,
}

fn publish(root: &Path, backups: &Path, plans: &[Plan], temporary: &Path, cancel: &Cancel, undo: &mut Undo) -> Result<()> {
    let mut staged = Vec::new();
    for (index, plan) in plans.iter().enumerate().filter(|(_, plan)| !plan.identical) {
        cancel.check()?;
        if !files::is_file(&plan.source) || files::stat(&plan.source).is_none_or(|stat| stat.len() == 0) {
            bail!("The encrypted save is missing, linked or empty.");
        }
        let file = temporary.join(index.to_string());
        copy_synced(&plan.source, &file)?;
        staged.push((plan, file));
    }
    for (plan, file) in &staged {
        cancel.check()?;
        let folder = plan.target.parent().unwrap();
        for part in [folder.parent().unwrap(), folder] {
            if files::stat(part).is_none() {
                files::make_private_folder(part)?;
                undo.folders.push(part.to_path_buf());
            }
            checked(root, part, true)?;
        }
        if plan.replace {
            let backup = match &undo.backup {
                Some(folder) => folder.clone(),
                None => undo.backup.insert(files::temporary_folder(backups, &format!("{}-{}-", plan.title, files::now()))?).clone(),
            };
            // Two saves may have the same name in two accounts.
            let mut kept = backup.join(files::name_of(&plan.target));
            for number in 2.. {
                if !kept.exists() {
                    break;
                }
                kept = backup.join(format!("{number}-{}", files::name_of(&plan.target)));
            }
            copy_synced(&plan.target, &kept)?;
            std::fs::remove_file(&plan.target)?;
            undo.replaced.push((plan.target.clone(), kept));
        }
        let (size, hash) = (files::stat(file).map_or(0, |stat| stat.len()), files::sha256_file(file)?);
        // A copy on FAT32 and exFAT, which have no hard links.
        if std::fs::hard_link(file, &plan.target).is_err() {
            copy_synced(file, &plan.target)?;
        }
        undo.written.push((plan.target.clone(), size, hash));
    }
    cancel.check()
}

// ---- LocalFolder: any save, in any folder ----

fn local_name(name: &str) -> bool {
    crate::layout::safe_name(name) && !name.starts_with('.') && !reserved(name)
}

fn local_save(name: &str) -> bool {
    local_name(name) && (save_name(name) || name.to_lowercase().ends_with(".zip"))
}

/// The PPSA or CUSA in the closest folder or file name.
fn game_id(relative: &str) -> String {
    static TITLE: OnceLock<regex::Regex> = OnceLock::new();
    let pattern = TITLE.get_or_init(|| regex::Regex::new(r"(?i)(?:^|[^a-z0-9])((?:PPSA|CUSA)\d{5})(?:$|[^a-z0-9])").unwrap());
    relative.split('/').rev().find_map(|name| pattern.captures(name).map(|found| found[1].to_uppercase())).unwrap_or_default()
}

/// The LocalFolder of a library, made when it is missing.
pub fn local_folder(library: &Path) -> Result<PathBuf> {
    files::make_folder(library)?;
    let mut folder = files::real_path(library)?;
    for name in [crate::layout::SAVES, LOCAL_FOLDER] {
        folder.push(name);
        files::make_folder(&folder)?;
        if !files::is_folder(&folder) {
            bail!("Linked or special LocalFolder paths are not supported.");
        }
    }
    Ok(folder)
}

struct Local { path: PathBuf, relative: String, name: String, stat: Metadata }

fn local_files(root: &Path, folder: &Path, relative: &str, depth: usize, found: &mut Vec<Local>, warnings: &mut Vec<String>) -> Result<()> {
    if depth > 16 {
        warnings.push(format!("Skipped deeply nested LocalFolder: {relative}"));
        return Ok(());
    }
    checked(root, folder, true)?;
    let children = sorted(folder)?;
    for entry in &children {
        let known = local_name(&entry.name) && (entry.folder || local_save(&entry.name)
            && !stray_note(&entry.name, children.iter().map(|child| child.name.as_str())));
        if !known {
            continue;
        }
        let name = if relative.is_empty() { entry.name.clone() } else { format!("{relative}/{}", entry.name) };
        if children.iter().filter(|other| other.name.to_lowercase() == entry.name.to_lowercase()).count() > 1 {
            warnings.push(format!("Skipped case-conflicting LocalFolder item: {name}"));
            continue;
        }
        let result = if entry.link {
            Err(Error::new("Linked save paths are not supported."))
        } else if entry.folder {
            local_files(root, &entry.path, &name, depth + 1, found, warnings)
        } else {
            checked(root, &entry.path, false).and_then(|(path, stat)| {
                if stat.len() == 0 {
                    bail!("The save file is missing or empty.");
                }
                found.push(Local { path, relative: name.clone(), name: entry.name.clone(), stat });
                Ok(())
            })
        };
        if let Err(error) = result {
            warnings.push(format!("Skipped {name}: {error}"));
        }
    }
    Ok(())
}

pub fn local_inventory(root: &Path, python: &Python, cancel: &Cancel) -> Result {
    let (mut found, mut warnings, mut entries) = (Vec::new(), Vec::new(), Vec::new());
    local_files(root, root, "", 0, &mut found, &mut warnings)?;
    let zips: Vec<PathBuf> = found.iter().filter(|item| item.name.to_lowercase().ends_with(".zip")).map(|item| item.path.clone()).collect();
    let archives: HashMap<PathBuf, Value> = match platform::inspect_archives(python, &zips, cancel) {
        Ok(results) => zips.into_iter().zip(results).collect(),
        Err(error) => { cancel.check()?; zips.into_iter().map(|path| (path, json!({ "error": error.message }))).collect() }
    };
    for item in &found {
        cancel.check()?;
        match local_entry(item, &found, archives.get(&item.path)) {
            Ok(entry) => entries.extend(entry),
            Err(error) => warnings.push(format!("Skipped {}: {error}", item.relative)),
        }
    }
    Ok(json!({ "root": files::text(root), "entries": entries, "warnings": warnings, "users": [{ "id": "localfolder", "name": LOCAL_FOLDER }] }))
}

fn local_entry(item: &Local, all: &[Local], archive: Option<&Value>) -> Result<Option<Value>> {
    let lower = item.name.to_lowercase();
    let found_title = game_id(&item.relative);
    let start = if archive.is_none() { Some(header(&item.path)?) } else { None };
    let orphan = start.as_ref().is_some_and(|start| lower.ends_with(".bin") && start.sealed_key());
    if orphan {
        let folder = item.path.parent();
        let image = &lower[..lower.len() - 4];
        let owner = all.iter().find(|other| other.path.parent() == folder && [image.to_string(), format!("sdimg_{image}")].contains(&other.name.to_lowercase()));
        // The key of a PS4 save shown with its image.
        if owner.is_some_and(|owner| header(&owner.path).is_ok_and(|start| start.ps4_image())) {
            return Ok(None);
        }
    }
    let title = if orphan && found_title.starts_with("PPSA") { String::new() } else { found_title };
    let detected = match archive {
        Some(archive) if archive.key("error").truthy() => return Err(Error::new(archive["error"].string())),
        Some(archive) => match archive.key("platform").text() { "ps4" => Some("ps4"), "ps5" => Some("ps5"), _ => None },
        None if orphan => Some("ps4"),
        None => {
            let start = start.as_ref().unwrap();
            if start.ps4_image() {
                let key = ps4_key(&item.name, &platform::siblings(&item.path)?)?;
                if !header(&item.path.with_file_name(&key))?.sealed_key() {
                    bail!("The PS4 companion must be a 96-byte pfsSKKey file: {key}");
                }
            } else if start.sealed_key() {
                bail!("Choose the encrypted save image together with its .bin companion.");
            }
            start.detected()
        }
    };
    let expected = title_platform(&title);
    if expected.is_some() && detected.is_some() && expected != detected {
        bail!("The save header does not match its PPSA/CUSA Game ID.");
    }
    let shown = if title.is_empty() { "Unknown game" } else { &title };
    Ok(Some(json!({ "id": format!("{LOCAL_FOLDER}/{}", item.relative), "owner": "localfolder", "name": shown, "orphanCompanion": orphan,
        "title": shown, "titleId": title, "platform": detected.or(expected), "localSource": "localfolder", "storage": false, "kind": "save", "downloaded": true,
        "files": [{ "file": item.name, "path": item.relative, "size": item.stat.len(), "modifiedAt": files::modified(&item.stat), "sha256": "",
            "archive": lower.ends_with(".zip") }] })))
}

pub fn local_selection(root: &Path, id: &str, name: &str) -> Result<Selection> {
    let gone = || Error::new("The selected LocalFolder save is unavailable. Refresh the library.");
    let relative = id.strip_prefix("LocalFolder/").ok_or_else(|| Error::new("Choose a save from LocalFolder."))?;
    let parts: Vec<&str> = relative.split('/').collect();
    if !parts.iter().all(|part| local_name(part)) || !local_save(name) || parts.last() != Some(&name) {
        return Err(gone());
    }
    let (selected, _) = checked(root, &parts.iter().fold(root.to_path_buf(), |path, part| path.join(part)), false)?;
    let siblings = platform::siblings(&selected)?;
    if siblings.iter().filter(|(sibling, _)| sibling.to_lowercase() == name.to_lowercase()).count() != 1 {
        bail!("The selected LocalFolder save has conflicting names.");
    }
    let title = game_id(relative);
    let start = header(&selected)?;
    let ps4 = !name.to_lowercase().ends_with(".zip") && !start.sealed_key() && (title.starts_with("CUSA") || start.ps4_image());
    let mut inputs = vec![selected.clone()];
    if ps4 {
        inputs.push(checked(root, &selected.with_file_name(ps4_key(name, &siblings)?), false)?.0);
    }
    Ok(Selection { title: if title.is_empty() { LOCAL_FOLDER.into() } else { title }, selected, inputs, ps4 })
}

#[cfg(test)]
mod tests {
    use super::*;

    const ACCOUNT: &str = "0011223344556677";

    fn library() -> (PathBuf, PathBuf) {
        let base = files::real_path(files::temporary_folder(&std::env::temp_dir(), "garlic-storage-").unwrap()).unwrap();
        let folder = base.join("Saves").join(ACCOUNT).join("PPSA01234");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("sdimg_SAVE"), "old").unwrap();
        std::fs::write(folder.join("readme.md"), "x").unwrap();
        (base.clone(), base.join("Saves"))
    }

    #[test]
    fn lists_exports_and_replaces() {
        let (base, root) = library();
        let id = format!("{ACCOUNT}/PPSA01234");
        let listed = inventory(&root);
        assert_eq!((&listed["entries"][0]["id"], &listed["users"][0]["id"]), (&json!(id), &json!(ACCOUNT)));
        assert_eq!(listed["warnings"], json!([format!("Skipped 1 unsupported file(s) or subfolder(s) in {id}.")]));
        assert!(selection(&root, &id, "readme.md").is_err() && selection(&root, "../x", "a").is_err());
        let chosen = selection(&root, &id, "sdimg_SAVE").unwrap();
        std::fs::create_dir(base.join("out")).unwrap();
        export(&chosen, &base.join("out")).unwrap();
        assert!(export(&chosen, &base.join("out")).is_err());
        std::fs::write(base.join("new"), "new").unwrap();
        let result = replace(&base.join("backups"), &chosen, &base.join("new"), &|_| {}).unwrap();
        assert_eq!(files::read_text(&chosen.selected).unwrap(), "new");
        assert_eq!(files::read_text(result["backup"].text()).unwrap(), "old");
        assert_eq!(files::entries(chosen.selected.parent().unwrap()).unwrap().len(), 2);
        files::remove_tree(&base).unwrap();
    }

    #[test]
    fn imports_all_or_nothing() {
        let (base, root) = library();
        std::fs::write(base.join("a"), "one").unwrap();
        std::fs::write(base.join("k"), "key").unwrap();
        let save = |title: &str, name: &str, key: bool| Import { source: base.join("a"), title: title.into(), account: ACCOUNT.into(), name: name.into(),
            key: key.then(|| (base.join("k"), "SAVE.bin".to_string())) };
        let run = |saves: &[Import], replace| import(&root, &base.join("backups"), saves, replace, &Cancel::default(), &|_| {});
        let ps4 = [save("CUSA00207", "sdimg_SAVE", true)];
        assert_eq!(run(&ps4, false).unwrap().len(), 2);
        assert_eq!(run(&ps4, false).unwrap().len(), 2, "the same save again is not an error");
        let taken = run(&[save("PPSA09999", "NEW", false), save("PPSA01234", "sdimg_SAVE", false)], false).unwrap_err();
        assert_eq!(taken.code, "GARLIC_SAVE_EXISTS");
        assert!(!root.join(ACCOUNT).join("PPSA09999").exists());
        run(&[save("PPSA01234", "sdimg_SAVE", false)], true).unwrap();
        assert_eq!(files::read_text(root.join(ACCOUNT).join("PPSA01234/sdimg_SAVE")).unwrap(), "one");
        let kept = files::entries(base.join("backups")).unwrap();
        assert_eq!(files::read_text(kept[0].path.join("sdimg_SAVE")).unwrap(), "old");
        assert!(files::entries(&root).unwrap().iter().all(|entry| !entry.name.starts_with(".garlic")));
        let missing = Import { source: base.join("nope"), ..save("PPSA05555", "X", false) };
        assert!(run(&[save("PPSA04444", "X", false), missing], false).is_err());
        assert!(!root.join(ACCOUNT).join("PPSA04444").exists());
        files::remove_tree(&base).unwrap();
    }

    #[test]
    fn finds_the_game_of_a_local_file() {
        assert_eq!(game_id("Backups/cusa00207-x/save"), "CUSA00207");
        assert_eq!(game_id("CUSA00207/PPSA01234.zip"), "PPSA01234");
        assert_eq!(game_id("XCUSA002070/a"), "");
    }
}
