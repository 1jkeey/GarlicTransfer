//! PS5 consoles: identity, names kept in the saves folder, and where to look
//! for them on the network.
use crate::error::Result;
use crate::files;
use crate::js::Js;
use serde_json::{json, Map, Value};
use std::collections::HashSet;
use std::net::{IpAddr, Ipv4Addr};
use std::path::Path;
use std::sync::Mutex;

pub const DEFAULT_JB_FIRMWARE: &str = "13.60";
/// The ID this app announces while it plays a console: never a real PS5.
const EMULATED: &str = "020000000001";

/// "13.6" is refused, "13.60" kept: the limit of jailbreakable firmware.
pub fn firmware_limit(value: &Value) -> Option<String> {
    let (major, minor) = value.as_str()?.trim().split_once('.')?;
    let digits = |text: &str| !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit());
    if !digits(major) || !digits(minor) || minor.len() != 2 {
        return None;
    }
    let major: u32 = major.parse().ok().filter(|major| *major > 0)?;
    Some(format!("{major}.{minor}"))
}

pub fn valid_id(value: &Value) -> bool {
    files::hex_name(value.text(), 12)
}

pub fn valid_firmware(value: &Value) -> bool {
    files::hex_name(value.text(), 8)
}

pub fn emulated(console: &Value) -> bool {
    console.key("hostId").text().trim() == EMULATED
}

pub fn ipv4(value: &str) -> Option<Ipv4Addr> {
    value.parse().ok()
}

fn cards() -> Vec<(Ipv4Addr, Ipv4Addr)> {
    if_addrs::get_if_addrs().unwrap_or_default().into_iter().filter(|card| !card.is_loopback()).filter_map(|card| {
        match card.addr {
            if_addrs::IfAddr::V4(address) => Some((address.ip, address.netmask)),
            if_addrs::IfAddr::V6(_) => None,
        }
    }).collect()
}

fn broadcast(address: Ipv4Addr, mask: Ipv4Addr) -> Ipv4Addr {
    Ipv4Addr::from(u32::from(address) | !u32::from(mask))
}

pub fn discovery_routes() -> Value {
    routes(&cards())
}

fn routes(cards: &[(Ipv4Addr, Ipv4Addr)]) -> Value {
    let mut seen = HashSet::new();
    let found: Vec<Value> = cards.iter().filter(|card| seen.insert(**card)).map(|(address, mask)| {
        json!({ "bind": address.to_string(), "target": broadcast(*address, *mask).to_string() })
    }).collect();
    if found.is_empty() { json!([{ "bind": "", "target": "255.255.255.255" }]) } else { found.into() }
}

/// Every address of this PC, for the reports: (card, address, loopback).
pub fn addresses() -> Vec<(String, IpAddr, bool)> {
    if_addrs::get_if_addrs().unwrap_or_default().into_iter()
        .map(|card| { let (ip, loopback) = (card.ip(), card.is_loopback()); (card.name, ip, loopback) }).collect()
}

static NAMES: Mutex<()> = Mutex::new(());

/// console-names.json in the saves folder: { "<id>": { name, firmware } }.
pub fn record_names(root: &Path, consoles: &[Value]) -> Result<bool> {
    let _one_at_a_time = NAMES.lock().unwrap();
    let mut found = Map::new();
    for console in consoles {
        let profile = console.key("profileId").as_str().unwrap_or(console.key("hostId").text()).trim();
        let name = console.key("name").text();
        if !profile.is_empty() && !name.trim().is_empty() {
            found.insert(profile.into(), json!({ "name": name, "firmware": console.key("firmware").text() }));
        }
    }
    if found.is_empty() {
        return Ok(false);
    }
    let file = files::resolve(root).join("console-names.json");
    let mut names = match files::read(&file) {
        Ok(data) => serde_json::from_slice::<Value>(&data).ok().and_then(|value| value.as_object().cloned()).unwrap_or_default(),
        Err(error) if error.code == "ENOENT" => Map::new(),
        Err(error) => return Err(error),
    };
    let before = names.clone();
    names.extend(found);
    if names == before {
        return Ok(false);
    }
    files::write_atomic(&file, format!("{}\n", serde_json::to_string_pretty(&Value::Object(names))?).as_bytes())?;
    Ok(true)
}

/// Linux on a Chromebook: the PS5 cannot reach that virtual machine.
pub fn chromeos() -> bool {
    if !cfg!(target_os = "linux") {
        return false;
    }
    if Path::new("/dev/.cros_milestone").exists() || Path::new("/opt/google/cros-containers").exists() {
        return true;
    }
    let addresses = addresses();
    addresses.iter().any(|(_, address, loopback)| !loopback && address.to_string().starts_with("100.115.92."))
        || (files::read_text("/etc/hostname").unwrap_or_default().trim() == "penguin"
            && addresses.iter().any(|(_, address, _)| address.to_string().starts_with("100.115.")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asks_each_network_once() {
        let card = ("192.168.1.20".parse().unwrap(), "255.255.255.0".parse().unwrap());
        assert_eq!(routes(&[card, card]), json!([{ "bind": "192.168.1.20", "target": "192.168.1.255" }]));
        assert_eq!(routes(&[]), json!([{ "bind": "", "target": "255.255.255.255" }]));
    }

    #[test]
    fn checks_the_firmware_limit() {
        assert_eq!(firmware_limit(&json!(" 13.60 ")), Some("13.60".into()));
        for wrong in [json!("13.6"), json!("0.60"), json!("13"), json!(13.6), json!("1x.60")] {
            assert_eq!(firmware_limit(&wrong), None);
        }
    }

    #[test]
    fn keeps_the_names_of_consoles() {
        let folder = files::temporary_folder(&std::env::temp_dir(), "garlic-names-").unwrap();
        let ps5 = json!({ "hostId": "0123456789AB", "name": "Living room", "firmware": "12.00" });
        assert!(record_names(&folder, std::slice::from_ref(&ps5)).unwrap());
        assert!(!record_names(&folder, &[ps5]).unwrap());
        assert_eq!(files::json(folder.join("console-names.json")).unwrap()["0123456789AB"]["name"], "Living room");
        files::remove_tree(&folder).unwrap();
    }
}
