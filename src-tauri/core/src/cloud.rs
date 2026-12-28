//! GarlicSaves cloud backups. The installation credential stays in the core.
//! GS1 bundles are shared with the Electron client and the metadata worker.
use crate::cancel::Cancel;
use crate::error::{Error, Result};
use crate::http::{Body, Request};
use crate::js::Js;
use crate::storage::Import;
use crate::{bail, files, layout, platform, storage};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use url::Url;

const MAX: u64 = 25_000_000_000;
const PART: u64 = 32 * 1024 * 1024;
const STORAGE: &str = "https://garlicsaves-backups-test.us-iad-18.linodeobjects.com";
const MAX_HEADER: usize = 1024 * 1024;

#[derive(Serialize, Deserialize)]
struct Manifest {
    title: String,
    owner: String,
    files: Vec<Slot>,
}

#[derive(Serialize, Deserialize)]
struct Slot {
    name: String,
    size: u64,
}

fn owner(account: &str) -> String {
    hex::encode(Sha256::digest(account.to_ascii_lowercase()))
}

fn validate(manifest: &Manifest) -> Result<u64> {
    let mut names = HashSet::new();
    let mut size = 0;
    if manifest.files.is_empty() || manifest.files.len() > 2048 {
        bail!("Invalid number of backup files.");
    }
    for file in &manifest.files {
        if !layout::save_name(&file.name) || !names.insert(file.name.to_lowercase())
            || file.size == 0 || file.size > MAX - size {
            bail!("Invalid backup name or size.");
        }
        size += file.size;
    }
    Ok(size)
}

fn copy_exact(input: &mut impl Read, output: &mut impl Write, length: u64, hash: &mut Sha256, cancel: &Cancel) -> Result<()> {
    let mut block = vec![0; 256 * 1024];
    let mut left = length;
    while left > 0 {
        cancel.check()?;
        let count = left.min(block.len() as u64) as usize;
        input.read_exact(&mut block[..count])?;
        output.write_all(&block[..count])?;
        hash.update(&block[..count]);
        left -= count as u64;
    }
    Ok(())
}

pub fn pack(account: &str, title: &str, files: &[PathBuf], destination: &Path, cancel: &Cancel) -> Result<()> {
    if !storage::account_name(account) || platform::title_platform(title).is_none() {
        bail!("Select saves from a recognized account and game.");
    }
    let manifest = Manifest {
        title: title.into(),
        owner: owner(account),
        files: files.iter().map(|path| Ok(Slot {
            name: files::name_of(path), size: std::fs::symlink_metadata(path)?.len(),
        })).collect::<Result<_>>()?,
    };
    let size = validate(&manifest)?;
    let data = serde_json::to_vec(&manifest)?;
    if data.len() > MAX_HEADER || size + data.len() as u64 + 40 > MAX {
        bail!("This backup exceeds the 25 GB limit.");
    }
    let mut output = File::create_new(destination)?;
    let mut hash = Sha256::new();
    let mut prefix = *b"GS1!\0\0\0\0";
    prefix[4..].copy_from_slice(&(data.len() as u32).to_be_bytes());
    for bytes in [&prefix[..], &data] {
        hash.update(bytes);
        output.write_all(bytes)?;
    }
    for (path, slot) in files.iter().zip(&manifest.files) {
        if !files::is_file(path) {
            bail!("Choose a regular save file.");
        }
        copy_exact(&mut File::open(path)?, &mut output, slot.size, &mut hash, cancel)?;
    }
    output.write_all(&hash.finalize())?;
    Ok(())
}

fn unpack(account: &str, title: &str, file: &Path, folder: &Path, cancel: &Cancel) -> Result<Vec<Import>> {
    let mut input = File::open(file)?;
    let mut prefix = [0; 8];
    input.read_exact(&mut prefix)?;
    let length = u32::from_be_bytes(prefix[4..].try_into().unwrap()) as usize;
    if !prefix.starts_with(b"GS1!") || length == 0 || length > MAX_HEADER {
        bail!("This file is not a GarlicTransfer backup.");
    }
    let mut data = vec![0; length];
    input.read_exact(&mut data)?;
    let manifest: Manifest = serde_json::from_slice(&data)?;
    if manifest.title != title || manifest.owner != owner(account) {
        bail!("This backup belongs to another game or PS5 account.");
    }
    if validate(&manifest)? + length as u64 + 40 != input.metadata()?.len() {
        bail!("Incorrect backup length.");
    }
    let mut hash = Sha256::new();
    hash.update(prefix);
    hash.update(data);
    for slot in &manifest.files {
        let mut output = File::create_new(folder.join(&slot.name))?;
        copy_exact(&mut input, &mut output, slot.size, &mut hash, cancel)?;
    }
    let mut checksum = [0; 32];
    input.read_exact(&mut checksum)?;
    if hash.finalize()[..] != checksum {
        bail!("Backup integrity check failed.");
    }
    let platform = platform::title_platform(title).ok_or_else(|| Error::new("Invalid game ID."))?;
    let names: Vec<_> = manifest.files.iter().map(|slot| (slot.name.clone(), false)).collect();
    let mut imports = Vec::new();
    let mut used = HashSet::new();
    for slot in &manifest.files {
        let source = folder.join(&slot.name);
        let header = platform::header(&source)?;
        if platform == "ps4" && header.sealed_key() {
            continue;
        }
        if header.detected().is_some_and(|kind| kind != platform) {
            bail!("The backup contains a save for a different platform.");
        }
        let key = if platform == "ps4" {
            let name = platform::ps4_key(&slot.name, &names)?;
            let path = folder.join(&name);
            if !platform::header(&path)?.sealed_key() || !used.insert(name.clone()) {
                bail!("Invalid or repeated PS4 companion.");
            }
            Some((path, name))
        } else { None };
        used.insert(slot.name.clone());
        imports.push(Import { source, name: slot.name.clone(), title: title.into(), account: account.into(), key });
    }
    if imports.is_empty() || used.len() != manifest.files.len() {
        bail!("The backup contains unmatched save files.");
    }
    Ok(imports)
}

pub struct Client {
    origin: String,
    key: String,
    proxy: String,
}

impl Client {
    pub fn new(settings: &Value) -> Option<Self> {
        let server = Url::parse(settings.key("serverUrl").text()).ok()?;
        let origin = server.origin().ascii_serialization();
        let key = settings.key("workerKey").text().trim();
        if !matches!(origin.as_str(), "https://garlicsaves.com" | "https://supporter.garlicsaves.com")
            || !server.username().is_empty() || server.password().is_some()
            || key.is_empty() || settings.key("installationId").text().trim().is_empty() {
            return None;
        }
        Some(Self { origin, key: key.into(), proxy: settings.key("proxyUrl").string() })
    }

    fn request(&self, action: &str, body: Option<&Value>) -> Result {
        let url = format!("{}/api/v1/cloud/{action}", self.origin);
        let request = match body {
            Some(data) => Request::post_json(&url, &self.proxy, 45, data),
            None => Request::get(&url, &self.proxy, 15),
        };
        let response = request.header("X-Worker-Key", &self.key).header("Cache-Control", "no-store")
            .send_without_redirect().map_err(|_| Error::new("Could not reach GarlicSaves."))?;
        if response.status == 404 && body.is_none() {
            return Ok(Value::Null);
        }
        let ok = response.ok();
        let data: Value = serde_json::from_str(&response.text(2 * 1024 * 1024)?)?;
        if !ok {
            let message = data.key("error").text();
            bail!("{}", if message.is_empty() { "Cloud backup unavailable." } else { message });
        }
        Ok(data)
    }

    pub fn list(&self) -> Result {
        self.request("list", None)
    }

    pub fn upload(&self, file: &Path, name: &str, title: &str, cancel: &Cancel, progress: impl Fn(u64)) -> Result {
        let mut stream = File::open(file)?;
        let size = stream.metadata()?.len();
        if size == 0 || size > MAX {
            bail!("Choose a backup between 1 byte and 25 GB.");
        }
        cancel.check()?;
        let plan = self.request("start", Some(&json!({
            "name": name, "title_id": (!title.is_empty()).then_some(title), "size": size,
        })))?;
        let id = plan.key("id").text();
        if !files::hex_name(id, 32) {
            bail!("Invalid cloud upload ID.");
        }
        let result = (|| -> Result {
            let urls = plan.key("urls").as_array().ok_or_else(|| Error::new("Invalid upload plan."))?;
            if plan.key("part_size").as_u64() != Some(PART) || urls.len() as u64 != size.div_ceil(PART) {
                bail!("Invalid upload plan.");
            }
            let mut sent = 0;
            for link in urls {
                cancel.check()?;
                let address = storage_url(link.text(), id)?;
                let mut bytes = vec![0; (size - sent).min(PART) as usize];
                stream.read_exact(&mut bytes)?;
                let count = bytes.len() as u64;
                for attempt in 1..=3 {
                    cancel.check()?;
                    let mut put = Request::get(address, &self.proxy, 300);
                    put.method = "PUT";
                    put.body = Body::Bytes(bytes.clone());
                    if put.send_without_redirect().is_ok_and(|response| response.ok()) {
                        break;
                    }
                    if attempt == 3 {
                        bail!("Could not upload this backup. Check your connection and try again.");
                    }
                }
                sent += count;
                progress(sent * 100 / size);
            }
            cancel.check()?;
            self.request("finish", Some(&json!({"id": id})))?;
            Ok(json!({"id": id, "size": size}))
        })();
        if result.is_err() {
            let _ = self.request("delete", Some(&json!({"id": id})));
        }
        result
    }

    pub fn restore(&self, id: &str, account: &str, title: &str, folder: &Path, cancel: &Cancel, progress: impl Fn(u64)) -> Result<Vec<Import>> {
        if !files::hex_name(id, 32) {
            bail!("Choose a backup first.");
        }
        let list = self.list()?;
        let item = crate::js::list(list.key("backups")).iter().find(|item| {
            item.key("id").text() == id && item.key("title_id").text() == title
                && item.key("state").text() == "ready" && item.key("name").text().ends_with(".gsbackup")
        }).ok_or_else(|| Error::new("This backup is unavailable for this game."))?;
        let size = item.key("size_bytes").as_u64().filter(|size| (1..=MAX).contains(size))
            .ok_or_else(|| Error::new("Invalid backup size."))?;
        cancel.check()?;
        let data = self.request("download", Some(&json!({"id": id})))?;
        let address = storage_url(data.key("url").text(), id)?;
        let response = Request::get(address, &self.proxy, 60).send_without_redirect()
            .map_err(|_| Error::new("Could not download the cloud backup."))?;
        if !response.ok() {
            bail!("Could not download the cloud backup.");
        }
        let path = folder.join("download.gsbackup");
        let mut output = File::create_new(&path)?;
        let mut stream = response.reader().take(size + 1);
        let mut block = vec![0; 256 * 1024];
        let mut received = 0;
        let mut percent = 0;
        loop {
            cancel.check()?;
            let count = stream.read(&mut block)?;
            if count == 0 { break; }
            received += count as u64;
            if received > size { bail!("Unexpected cloud backup size."); }
            output.write_all(&block[..count])?;
            let current = received * 100 / size;
            if current != percent {
                progress(current);
                percent = current;
            }
        }
        if received != size { bail!("Incomplete cloud backup."); }
        drop(output);
        let images = folder.join("images");
        std::fs::create_dir(&images)?;
        unpack(account, title, &path, &images, cancel)
    }
}

fn storage_url<'a>(address: &'a str, id: &str) -> Result<&'a str> {
    let url = Url::parse(address).map_err(|_| Error::new("Invalid cloud storage address."))?;
    if url.origin().ascii_serialization() != STORAGE || url.path() != format!("/pilot/{id}")
        || !url.username().is_empty() || url.password().is_some() {
        bail!("Invalid cloud storage address.");
    }
    Ok(address)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ACCOUNT: &str = "0102030405060708";

    fn temp() -> PathBuf {
        let path = std::env::temp_dir().join(files::uuid());
        std::fs::create_dir(&path).unwrap();
        path
    }

    #[test]
    fn cloud_backups_preserve_slots_and_reject_a_different_game_or_account() {
        let root = temp();
        let cancel = Cancel::default();
        let files = [root.join("sdimg_first"), root.join("sdimg_second")];
        for path in &files {
            std::fs::write(path, files::name_of(path)).unwrap();
        }
        let archive = root.join("backup.gsbackup");
        pack(ACCOUNT, "PPSA12345", &files, &archive, &cancel).unwrap();
        let data = std::fs::read(&archive).unwrap();
        assert_eq!(&data[..4], b"GS1!");
        let length = u32::from_be_bytes(data[4..8].try_into().unwrap()) as usize;
        let header: Value = serde_json::from_slice(&data[8..8 + length]).unwrap();
        assert_eq!(header["owner"], owner(ACCOUNT));
        assert_eq!(header["files"][0]["name"], "sdimg_first");
        assert!(!std::str::from_utf8(&data[8..8 + length]).unwrap().contains(ACCOUNT));
        let images = root.join("images");
        std::fs::create_dir(&images).unwrap();
        assert!(unpack(ACCOUNT, "PPSA00000", &archive, &images, &cancel).is_err());
        assert!(unpack("0807060504030201", "PPSA12345", &archive, &images, &cancel).is_err());
        assert_eq!(std::fs::read_dir(&images).unwrap().count(), 0);
        let result = unpack(ACCOUNT, "PPSA12345", &archive, &images, &cancel).unwrap();
        assert_eq!(result.len(), 2);
        for (save, original) in result.iter().zip(&files) {
            assert_eq!(std::fs::read(&save.source).unwrap(), std::fs::read(original).unwrap());
        }
        std::fs::remove_dir_all(&images).unwrap();
        std::fs::create_dir(&images).unwrap();
        let mut damaged = data;
        damaged[8 + length] ^= 1;
        std::fs::write(&archive, damaged).unwrap();
        assert!(unpack(ACCOUNT, "PPSA12345", &archive, &images, &cancel).is_err());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn ps4_companion_round_trips_and_canceled_upload_stops() {
        let root = temp();
        let cancel = Cancel::default();
        let image = root.join("sdimg_slot");
        let key = root.join("slot.bin");
        std::fs::write(&image, [1_u8; 128]).unwrap();
        let mut bytes = [0; 96];
        bytes[..8].copy_from_slice(b"pfsSKKey");
        std::fs::write(&key, bytes).unwrap();
        let archive = root.join("backup.gsbackup");
        let files = [image, key];
        pack(ACCOUNT, "CUSA12345", &files, &archive, &cancel).unwrap();
        let images = root.join("images");
        std::fs::create_dir(&images).unwrap();
        let saves = unpack(ACCOUNT, "CUSA12345", &archive, &images, &cancel).unwrap();
        assert_eq!(saves.len(), 1);
        let (path, name) = saves[0].key.as_ref().unwrap();
        assert_eq!(name, "slot.bin");
        assert_eq!(std::fs::read(path).unwrap(), bytes);
        cancel.stop();
        assert!(pack(ACCOUNT, "CUSA12345", &files, &root.join("other"), &cancel).is_err());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn cloud_refuses_modified_endpoints_and_unsafe_filenames() {
        let id = "0".repeat(32);
        assert!(storage_url(&format!("{STORAGE}/pilot/{id}?partNumber=1"), &id).is_ok());
        assert!(storage_url(&format!("https://example.org/pilot/{id}"), &id).is_err());
        assert!(storage_url(&format!("{STORAGE}/pilot/other"), &id).is_err());
        let settings = json!({"serverUrl": "https://example.org", "workerKey": "fixture", "installationId": "test"});
        assert!(Client::new(&settings).is_none());
        let manifest = Manifest { title: "PPSA12345".into(), owner: owner(ACCOUNT),
            files: vec![Slot { name: "../escape".into(), size: 1 }] };
        assert!(validate(&manifest).is_err());
    }
}
