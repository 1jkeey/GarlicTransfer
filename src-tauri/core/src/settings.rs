//! config.ini: the settings of the app, in the format of earlier versions.
use crate::console::{firmware_limit, DEFAULT_JB_FIRMWARE};
use crate::error::Result;
use crate::http::proxy_address;
use crate::js::{num, number_or, Js};
use crate::{bail, files, i18n};
use serde_json::{json, Map, Value};
use std::path::{Path, PathBuf};

pub const WORKER_KEY_REVISION: f64 = 2.0;
const FIELDS: [&str; 29] = [
    "useRemoteOracle", "serverUrl", "proxyUrl", "workerKey", "workerKeyRevision", "oracleHost", "oraclePort",
    "interface", "hardware", "output", "metadata", "assets", "userId", "titleId", "entryId", "userName", "sourcePort",
    "dataPort", "discoveryPort", "preferIpv6", "rememberPairing", "uploadDisplayName", "uiLayout", "jbFirmwareLimit",
    "uiLanguage", "installationId", "authorizedUser", "youtubeMode", "storageSelected",
];

pub struct Settings {
    file: PathBuf,
    downloads: PathBuf,
}

/// The name of a skin, "chill" by default.
fn layout(value: &str) -> &str {
    let mut letters = value.bytes();
    let valid = value.len() <= 64 && letters.next().is_some_and(|byte| byte.is_ascii_lowercase())
        && letters.all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-');
    if valid { value } else { "chill" }
}

impl Settings {
    pub fn new(file: PathBuf, downloads: PathBuf) -> Self {
        Self { file, downloads }
    }

    pub fn file(&self) -> &Path {
        &self.file
    }

    fn stored(&self) -> Result<Map<String, Value>> {
        let text = match files::read_text(&self.file) {
            Ok(text) => text,
            Err(error) if error.code == "ENOENT" => return Ok(Map::new()),
            Err(error) => return Err(error),
        };
        let mut result = Map::new();
        for line in text.lines() {
            let line = line.trim();
            if line.starts_with(';') || line.starts_with('#') {
                continue;
            }
            if let Some((key, value)) = line.split_once('=') {
                if FIELDS.contains(&key.trim()) {
                    result.insert(key.trim().into(), value.trim().into());
                }
            }
        }
        Ok(result)
    }

    /// Reuse a separate Electron library only while the starter folder is empty.
    /// A shared config.ini already supplies the correct output through load().
    pub fn inherit_electron_library(&self, legacy: &Path) {
        if legacy == self.file || !files::is_file(legacy) || self.file.is_symlink() {
            return;
        }
        let Ok(current) = self.stored() else { return };
        let output = current.get("output").and_then(Value::as_str);
        if current.get("storageSelected").and_then(Value::as_str) == Some("true")
            || output.is_some_and(|path| files::resolve(path) != self.downloads)
            || !empty_starter_library(&self.downloads) {
            return;
        }
        let old = Settings::new(legacy.to_path_buf(), self.downloads.clone());
        let Ok(stored) = old.stored() else { return };
        let Some(path) = stored.get("output").and_then(Value::as_str) else { return };
        let root = Path::new(path);
        let saves = root.join(crate::layout::SAVES);
        if !root.is_absolute() || !files::is_folder(root) || !files::is_folder(&saves)
            || empty_starter_library(root) || files::resolve(root) == self.downloads {
            return;
        }
        // Import only the folder. Keep this installation's account and preferences.
        let _ = self.change(json!({"output": path, "assets": path, "metadata": ""}));
    }

    pub fn load(&self) -> Result {
        let stored = Value::Object(self.stored()?);
        let downloads = files::text(&self.downloads);
        let worker_key = stored.key("workerKey").text();
        let current_key = stored.key("workerKeyRevision").number() == WORKER_KEY_REVISION && !worker_key.is_empty();
        let text = |name: &str, fallback: &str| {
            Value::from(stored.key(name).as_str().unwrap_or(fallback))
        };
        let number = |name: &str, fallback: f64| {
            let value = stored.key(name);
            num(if value.truthy() { value.number() } else { fallback })
        };
        let credential = |name: &str| if current_key { stored.key(name).text() } else { "" };
        Ok(json!({
            "useRemoteOracle": !stored.key("useRemoteOracle").truthy() || stored.key("useRemoteOracle").text() == "true",
            "serverUrl": text("serverUrl", "https://garlicsaves.com"),
            "proxyUrl": text("proxyUrl", ""),
            "workerKey": credential("workerKey"),
            "workerKeyRevision": num(WORKER_KEY_REVISION),
            "oracleHost": text("oracleHost", "192.168.0.125"),
            "oraclePort": number("oraclePort", 9022.0),
            "interface": text("interface", ""),
            "hardware": number("hardware", 0.0),
            "output": text("output", &downloads),
            "storageSelected": stored.key("storageSelected").text() == "true",
            "metadata": text("metadata", ""),
            "assets": text("assets", &downloads),
            "userId": text("userId", ""),
            "titleId": text("titleId", ""),
            "entryId": number("entryId", 137.0),
            "userName": text("userName", "user"),
            "sourcePort": number("sourcePort", 1004.0),
            "dataPort": number("dataPort", 1005.0),
            "discoveryPort": number("discoveryPort", 1006.0),
            "preferIpv6": "auto",
            "rememberPairing": stored.key("rememberPairing").text() != "false",
            "uploadDisplayName": text("uploadDisplayName", "GarlicTransfer"),
            "uiLayout": layout(stored.key("uiLayout").text()),
            "jbFirmwareLimit": firmware_limit(stored.key("jbFirmwareLimit")).unwrap_or(DEFAULT_JB_FIRMWARE.into()),
            "uiLanguage": i18n::preference(stored.key("uiLanguage").text()),
            "installationId": credential("installationId"),
            "authorizedUser": credential("authorizedUser"),
            "youtubeMode": stored.key("youtubeMode").text() == "true",
        }))
    }

    pub fn save(&self, settings: &Value) -> Result<()> {
        let previous = self.load()?;
        let youtube = match settings.key("youtubeMode") {
            Value::Null => previous["youtubeMode"].clone(),
            Value::Bool(value) => Value::from(*value),
            _ => bail!("Choose whether Privacy mode is enabled."),
        };
        let limit = match settings.key("jbFirmwareLimit") {
            Value::Null => previous["jbFirmwareLimit"].text().to_string(),
            value => match firmware_limit(value) {
                Some(limit) => limit,
                None => bail!("Enter the JB firmware limit as major.minor, for example {DEFAULT_JB_FIRMWARE}."),
            },
        };
        let proxy = match settings.key("proxyUrl") {
            Value::Null => previous["proxyUrl"].text(),
            value => value.text(),
        };
        let proxy = proxy_address(proxy)?;
        let mut lines = vec!["; GarlicTransfer settings".to_string()];
        for field in FIELDS {
            let value = match field {
                "uiLayout" => layout(settings.key(field).text()).to_string(),
                "uiLanguage" => i18n::preference(settings.key(field).text()).to_string(),
                "workerKeyRevision" => "2".into(),
                "storageSelected" => (previous["storageSelected"] == true
                    || settings["output"] != previous["output"]).to_string(),
                "preferIpv6" => "auto".into(),
                "interface" => match settings.key(field) { Value::Null => previous[field].string(), value => value.string() },
                "rememberPairing" => match settings.key(field) {
                    Value::Null => previous[field].string(),
                    value => value.truthy().to_string(),
                },
                "youtubeMode" => youtube.string(),
                "proxyUrl" => proxy.clone(),
                "useRemoteOracle" => settings.key(field).truthy().to_string(),
                "jbFirmwareLimit" => limit.clone(),
                _ => settings.key(field).string(),
            };
            // One line per setting: a pasted line end would add another one.
            lines.push(format!("{field}={}", value.replace(['\r', '\n'], " ")));
        }
        if let Some(folder) = self.file.parent() {
            files::make_folder(folder)?;
        }
        files::write_private(&self.file, format!("{}\n", lines.join("\n")).as_bytes())
    }

    /// `save({ ...load(), ...changes })`
    pub fn change(&self, changes: Value) -> Result<()> {
        self.save(&crate::js::merge(&self.load()?, changes))
    }

    pub fn port(settings: &Value, name: &str, fallback: u16) -> u16 {
        number_or(settings.key(name), f64::from(fallback)) as u16
    }
}

fn empty_starter_library(root: &Path) -> bool {
    if matches!(root.try_exists(), Ok(false)) {
        return true;
    }
    if !files::is_folder(root) {
        return false;
    }
    let Ok(entries) = files::entries(root) else { return false };
    entries.iter().all(|entry| {
        if entry.name == "console-names.json" && entry.file {
            return true;
        }
        if entry.name != crate::layout::SAVES || !entry.folder {
            return false;
        }
        files::entries(&entry.path).is_ok_and(|saves| saves.iter().all(|item| {
            item.name == crate::storage::LOCAL_FOLDER && item.folder
                && files::entries(&item.path).is_ok_and(|local| local.is_empty())
        }))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inherits_only_storage_and_respects_later_choices() {
        let folder = files::temporary_folder(&std::env::temp_dir(), "garlic-upgrade-").unwrap();
        let starter = folder.join("starter");
        let library = folder.join("old library");
        let legacy = folder.join("electron.ini");
        let settings = Settings::new(folder.join("config.ini"), starter.clone());
        files::make_folder(starter.join("Saves/LocalFolder")).unwrap();
        files::make_folder(library.join("Saves/LocalFolder")).unwrap();
        let save = library.join("Saves/LocalFolder/save.zip");
        files::write_private(&save, b"save").unwrap();
        let ini = format!("output={}\nworkerKey=old\nworkerKeyRevision=2\n", library.display());
        files::write_private(&legacy, ini.as_bytes()).unwrap();
        settings.change(json!({"workerKey": "current"})).unwrap();
        settings.inherit_electron_library(&legacy);
        let loaded = settings.load().unwrap();
        assert_eq!(loaded["output"], files::text(&library));
        assert_eq!(loaded["assets"], loaded["output"]);
        assert_eq!(loaded["workerKey"], "current");
        assert_eq!(files::read_text(&legacy).unwrap(), ini);
        assert_eq!(files::read_text(&save).unwrap(), "save");
        settings.change(json!({"output": starter, "assets": starter})).unwrap();
        settings.inherit_electron_library(&legacy);
        assert_eq!(settings.load().unwrap()["output"], files::text(&starter));
        files::remove_tree(&folder).unwrap();
    }

    #[test]
    fn keeps_populated_or_custom_libraries() {
        let folder = files::temporary_folder(&std::env::temp_dir(), "garlic-library-").unwrap();
        let starter = folder.join("starter");
        let library = folder.join("old");
        let legacy = folder.join("electron.ini");
        let settings = Settings::new(folder.join("config.ini"), starter.clone());
        files::make_folder(library.join("Saves/account")).unwrap();
        files::write_private(&legacy, format!("output={}\n", library.display()).as_bytes()).unwrap();
        files::make_folder(starter.join("Guided Backups")).unwrap();
        settings.inherit_electron_library(&legacy);
        assert_eq!(settings.load().unwrap()["output"], files::text(&starter));
        files::remove_tree(&starter).unwrap();
        let custom = folder.join("custom");
        files::write_private(settings.file(), format!("output={}\n", custom.display()).as_bytes()).unwrap();
        settings.inherit_electron_library(&legacy);
        assert_eq!(settings.load().unwrap()["output"], files::text(&custom));
        files::remove_tree(&folder).unwrap();
    }

    #[test]
    fn keeps_what_was_saved() {
        let folder = files::temporary_folder(&std::env::temp_dir(), "garlic-settings-").unwrap();
        let settings = Settings::new(folder.join("config.ini"), folder.join("saves"));
        let first = settings.load().unwrap();
        assert_eq!(first["sourcePort"], 1004);
        assert_eq!(first["useRemoteOracle"], true);
        settings.change(json!({ "workerKey": "key", "installationId": "one", "useRemoteOracle": false, "oraclePort": 9100,
            "proxyUrl": "127.0.0.1:7890", "uiLanguage": "zh-CN", "uiLayout": "Not A Skin" })).unwrap();
        let saved = settings.load().unwrap();
        assert_eq!(saved["workerKey"], "key");
        assert_eq!(saved["installationId"], "one");
        assert_eq!(saved["useRemoteOracle"], false);
        assert_eq!(saved["oraclePort"], 9100);
        assert_eq!(saved["proxyUrl"], "http://127.0.0.1:7890");
        assert_eq!(saved["uiLanguage"], "zh-CN");
        assert_eq!(saved["uiLayout"], "chill");
        assert!(settings.change(json!({ "jbFirmwareLimit": "13" })).is_err());
        assert!(settings.change(json!({ "youtubeMode": "yes" })).is_err());
        files::remove_tree(&folder).unwrap();
    }
}
