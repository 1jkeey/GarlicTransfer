//! account-list.json: the Account IDs of the person and their names.
use crate::error::{Error, Result};
use crate::files;
use crate::js::{list, Js};
use crate::bail;
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::Mutex;

const MAX_NAME: usize = 64;

struct State {
    list: Value,
    warning: String,
    /// The unreadable list, kept aside before the first change.
    damaged: Option<Vec<u8>>,
    recovery: Option<PathBuf>,
}

pub struct Accounts {
    file: PathBuf,
    state: Mutex<State>,
}

pub fn account_id(value: &Value) -> Result<String> {
    let id = value.text().trim();
    if !files::hex_name(id, 16) {
        bail!("Enter a 16-character hexadecimal Account ID.");
    }
    Ok(id.to_lowercase())
}

fn account_name(value: &Value) -> Result<String> {
    let Some(name) = value.as_str().filter(|name| !name.chars().any(char::is_control)) else {
        bail!("Account names cannot contain control characters.");
    };
    let name = name.trim();
    if name.encode_utf16().count() > MAX_NAME {
        bail!("Account names can contain up to {MAX_NAME} characters.");
    }
    Ok(name.into())
}

fn check_name(accounts: &Value, id: &str, name: &str) -> Result<()> {
    let taken = |account: &Value| account["id"] != id && account["name"].text().trim().to_lowercase() == name.to_lowercase();
    if !name.is_empty() && list(accounts).iter().any(taken) {
        bail!("Name already in use.");
    }
    Ok(())
}

fn read_state(value: &Value) -> Result {
    if !value.is_object() || !value.key("accounts").is_array() || !(value.key("version").is_null() || value["version"] == 1) {
        bail!("Invalid saved account list.");
    }
    let mut accounts: Vec<Value> = Vec::new();
    for account in list(&value["accounts"]) {
        let id = account_id(account.key("id"))?;
        if accounts.iter().any(|known| known["id"] == id) {
            bail!("Duplicate saved Account ID.");
        }
        accounts.push(json!({ "id": id, "name": account_name(account.key("name"))? }));
    }
    let selected = match value.key("selectedId") {
        Value::Null => String::new(),
        Value::String(id) if id.is_empty() => String::new(),
        id @ Value::String(_) => account_id(id)?,
        _ => bail!("Invalid selected account."),
    };
    if !selected.is_empty() && !accounts.iter().any(|account| account["id"] == selected) {
        bail!("The selected account is missing.");
    }
    let mode = match value.key("displayMode") { Value::Null => "name", mode => mode.text() };
    if !["name", "id"].contains(&mode) {
        bail!("Invalid account display mode.");
    }
    if !matches!(value.key("useCurrent"), Value::Null | Value::Bool(_)) {
        bail!("Invalid current account setting.");
    }
    Ok(json!({ "accounts": accounts, "selectedId": selected, "displayMode": mode,
        "useCurrent": value.key("useCurrent").as_bool().unwrap_or(true) }))
}

impl Accounts {
    pub fn new(file: PathBuf) -> Self {
        let empty = json!({ "accounts": [], "selectedId": "", "displayMode": "name", "useCurrent": true });
        let mut state = State { list: empty, warning: String::new(), damaged: None, recovery: None };
        match files::read(&file) {
            Ok(data) => match serde_json::from_slice(&data).map_err(Error::from).and_then(|value| read_state(&value)) {
                Ok(list) => state.list = list,
                Err(error) => {
                    state.warning = format!("Saved accounts could not be loaded: {error}");
                    state.damaged = Some(data);
                }
            },
            Err(error) if error.code == "ENOENT" => {}
            Err(error) => {
                state.warning = format!("Saved accounts could not be loaded: {error}");
                state.damaged = Some(Vec::new());
            }
        }
        Self { file, state: Mutex::new(state) }
    }

    fn snapshot(state: &State) -> Value {
        let mut result = state.list.clone();
        if !state.warning.is_empty() {
            result["warning"] = state.warning.clone().into();
        }
        result
    }

    pub fn state(&self) -> Value {
        Self::snapshot(&self.state.lock().unwrap())
    }

    fn update(&self, change: impl FnOnce(&mut Value) -> Result<()>) -> Result {
        let mut state = self.state.lock().unwrap();
        let mut next = state.list.clone();
        change(&mut next)?;
        if next != state.list {
            self.preserve(&mut state)?;
            let mut saved = json!({ "version": 1 });
            saved = crate::js::merge(&saved, next.clone());
            files::write_atomic(&self.file, format!("{saved}\n").as_bytes())?;
            *state = State { list: next, warning: String::new(), damaged: None, recovery: None };
        }
        Ok(Self::snapshot(&state))
    }

    /// Keeps a copy of a list that could not be read before writing a new one.
    fn preserve(&self, state: &mut State) -> Result<()> {
        if state.damaged.is_none() {
            return Ok(());
        }
        let data = files::read(&self.file)?;
        if state.recovery.is_none() {
            let copy = PathBuf::from(format!("{}.recovery-{}.bak", files::text(&self.file), files::uuid()));
            files::copy_new(&self.file, &copy)?;
            state.warning += &format!(" Recovery copy: {}", copy.display());
            state.recovery = Some(copy);
            state.damaged = Some(data);
        } else if state.damaged.as_ref() != Some(&data) {
            bail!("The account list changed after recovery. Restart GarlicTransfer to reload it before saving.");
        }
        Ok(())
    }

    pub fn add(&self, id: &Value, name: &Value) -> Result {
        self.update(|state| {
            let id = account_id(id)?;
            let name = if name.is_null() { String::new() } else { account_name(name)? };
            if !list(&state["accounts"]).iter().any(|account| account["id"] == id) {
                check_name(&state["accounts"], &id, &name)?;
                state["accounts"].as_array_mut().unwrap().push(json!({ "id": id, "name": name }));
            }
            Ok(())
        })
    }

    pub fn rename(&self, id: &Value, name: &Value) -> Result {
        self.update(|state| {
            let id = account_id(id)?;
            let Some(index) = list(&state["accounts"]).iter().position(|account| account["id"] == id) else {
                bail!("The saved account is missing.");
            };
            let name = account_name(name)?;
            check_name(&state["accounts"], &id, &name)?;
            state["accounts"][index]["name"] = name.into();
            Ok(())
        })
    }

    pub fn remove(&self, id: &Value) -> Result {
        self.update(|state| {
            let id = account_id(id)?;
            state["accounts"].as_array_mut().unwrap().retain(|account| account["id"] != id);
            if state["selectedId"] == id {
                state["selectedId"] = "".into();
                state["useCurrent"] = true.into();
            }
            Ok(())
        })
    }

    pub fn select(&self, id: &Value) -> Result {
        self.update(|state| {
            if id.as_str() == Some("") {
                state["selectedId"] = "".into();
                return Ok(());
            }
            let id = account_id(id)?;
            if !list(&state["accounts"]).iter().any(|account| account["id"] == id) {
                bail!("The saved account is missing.");
            }
            state["selectedId"] = id.into();
            state["useCurrent"] = false.into();
            Ok(())
        })
    }

    pub fn display_mode(&self, mode: &Value) -> Result {
        if !["name", "id"].contains(&mode.text()) {
            bail!("Choose Display name or Account ID.");
        }
        self.update(|state| { state["displayMode"] = mode.clone(); Ok(()) })
    }

    pub fn use_current(&self, value: &Value) -> Result {
        if !value.is_boolean() {
            bail!("Choose whether to use the current Account ID.");
        }
        self.update(|state| { state["useCurrent"] = value.clone(); Ok(()) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_accounts_and_a_damaged_list() {
        let folder = files::temporary_folder(&std::env::temp_dir(), "garlic-accounts-").unwrap();
        let file = folder.join("account-list.json");
        let id = json!("0011223344556677");
        let accounts = Accounts::new(file.clone());
        accounts.add(&json!(" 0011223344556677 "), &json!("Main")).unwrap();
        assert!(accounts.add(&json!("8899aabbccddeeff"), &json!("main")).is_err());
        assert_eq!(accounts.select(&id).unwrap()["useCurrent"], false);
        assert_eq!(Accounts::new(file.clone()).state()["accounts"][0]["name"], "Main");
        assert_eq!(accounts.remove(&id).unwrap()["selectedId"], "");
        std::fs::write(&file, "{ broken").unwrap();
        let damaged = Accounts::new(file.clone());
        assert!(damaged.state()["warning"].text().starts_with("Saved accounts could not be loaded"));
        assert!(damaged.add(&id, &json!("Main")).unwrap().get("warning").is_none());
        let kept = files::entries(&folder).unwrap().into_iter().find(|entry| entry.name.ends_with(".bak")).unwrap();
        assert_eq!(files::read_text(kept.path).unwrap(), "{ broken");
        files::remove_tree(&folder).unwrap();
    }
}
