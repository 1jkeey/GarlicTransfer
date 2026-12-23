//! Updates from the GitHub releases of the project: find the right file,
//! download it, check it, install it.
use crate::error::{Error, Result};
use crate::files;
use crate::http::Request;
use crate::js::{list, Js};
use crate::project::{PRODUCT, REPOSITORY};
use crate::bail;
use serde_json::{json, Value};
use std::cmp::Ordering;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

fn version(text: &str) -> Result<([u32; 3], String)> {
    let wrong = || Error::new(format!("Invalid application version: {text}"));
    let clean = text.trim().trim_start_matches('v');
    let (numbers, pre) = clean.split_once('-').unwrap_or((clean, ""));
    let parts: Vec<u32> = numbers.split('.').map(str::parse).collect::<std::result::Result<_, _>>().map_err(|_| wrong())?;
    let parts: [u32; 3] = parts.try_into().map_err(|_| wrong())?;
    if clean.ends_with('-') || !pre.bytes().all(|byte| byte.is_ascii_alphanumeric() || b".-".contains(&byte)) {
        return Err(wrong());
    }
    Ok((parts, pre.into()))
}

pub fn compare(left: &str, right: &str) -> Result<Ordering> {
    let (a, b) = (version(left)?, version(right)?);
    Ok(a.0.cmp(&b.0).then_with(|| match (a.1.is_empty(), b.1.is_empty()) {
        (true, false) => Ordering::Greater,
        (false, true) => Ordering::Less,
        _ => a.1.cmp(&b.1),
    }))
}

/// A release page or a release file of this project: (tag, file name).
fn location(address: &str) -> Option<(String, Option<String>)> {
    if address.bytes().any(|byte| byte <= 0x20 || byte == 0x7f || b"?#\\".contains(&byte)) {
        return None;
    }
    let path = address.strip_prefix(&format!("https://github.com/{REPOSITORY}/releases/"))?;
    let parts: Vec<String> = path.split('/').map(decode).collect::<Option<_>>()?;
    if parts.iter().any(|part| part.is_empty() || part.contains(['/', '\\']) || part.chars().any(char::is_control)) {
        return None;
    }
    let (tag, file) = match &parts[..] {
        [kind, tag] if kind == "tag" => (tag, None),
        [kind, tag, file] if kind == "download" => (tag, Some(file.clone())),
        _ => return None,
    };
    version(tag).ok()?;
    Some((tag.clone(), file))
}

fn decode(text: &str) -> Option<String> {
    let mut bytes = Vec::new();
    let mut rest = text.as_bytes();
    while let [first, after @ ..] = rest {
        if *first == b'%' {
            bytes.push(u8::from_str_radix(std::str::from_utf8(after.get(..2)?).ok()?, 16).ok()?);
            rest = &after[2..];
        } else {
            bytes.push(*first);
            rest = after;
        }
    }
    String::from_utf8(bytes).ok()
}

pub fn is_update_url(address: &str) -> bool {
    location(address).is_some()
}

#[derive(Clone, Copy, PartialEq)]
pub enum System { Windows, Mac, Linux }

impl System {
    pub fn current() -> Self {
        if cfg!(windows) { Self::Windows } else if cfg!(target_os = "macos") { Self::Mac } else { Self::Linux }
    }

    /// The name Node gives this system, which the interface expects.
    pub fn id(self) -> &'static str {
        match self { Self::Windows => "win32", Self::Mac => "darwin", Self::Linux => "linux" }
    }

    fn label(self) -> &'static str {
        match self { Self::Windows => "Windows", Self::Mac => "macOS", Self::Linux => "Linux" }
    }

    fn words(self) -> &'static [&'static str] {
        match self { Self::Windows => &["win", "win32", "windows"], Self::Mac => &["mac", "macos", "darwin"], Self::Linux => &["linux"] }
    }

    fn formats(self, kind: &str) -> &'static [&'static str] {
        match self {
            Self::Windows => &[".exe", ".msi", ".zip"],
            Self::Mac => &[".dmg", ".pkg", ".zip"],
            Self::Linux if kind == "deb" => &[".deb", ".appimage"],
            Self::Linux => &[".appimage", ".tar.gz", ".zip"],
        }
    }
}

/// "x64", "arm64" or "ia32", as the file names say it.
pub fn arch() -> &'static str {
    match std::env::consts::ARCH { "x86_64" => "x64", "aarch64" => "arm64", "x86" => "ia32", other => other }
}

/// The words of a file name ("x86_64" stays one word).
fn words(name: &str) -> Vec<String> {
    name.to_lowercase().replace("x86_64", "x64").split(['-', '_', '.', ' ']).map(str::to_string).collect()
}

fn architecture(word: &str) -> Option<&'static str> {
    Some(match word {
        "x64" | "amd64" => "x64",
        "arm64" | "aarch64" => "arm64",
        "ia32" | "x86" | "i386" | "i686" => "ia32",
        "universal" => "universal",
        _ => return None,
    })
}

fn versions_in(name: &str) -> Vec<String> {
    static PATTERN: OnceLock<regex::Regex> = OnceLock::new();
    PATTERN.get_or_init(|| regex::Regex::new(r"(?:^|[-_. ])v?(\d+\.\d+\.\d+)(?:$|[-_. ])").unwrap())
        .captures_iter(name).map(|found| found[1].to_string()).collect()
}

fn release_asset<'a>(release: &'a Value, system: System, arch: &str, latest: &str, kind: &str) -> Option<&'a Value> {
    let mut found: Vec<((u8, u8, usize, String), &Value)> = Vec::new();
    for asset in list(release.key("assets")) {
        let name = asset.key("name").text();
        let lower = name.to_lowercase();
        let own = lower.replace(['-', '.', '_', ' '], "").starts_with(&PRODUCT.to_lowercase());
        let expected = Some((release["tag_name"].text().to_string(), Some(name.to_string())));
        if !own || location(asset.key("browser_download_url").text()) != expected {
            continue;
        }
        let Some(format) = system.formats(kind).iter().position(|format| lower.ends_with(format)) else { continue };
        let words = words(name);
        let has = |wanted: &[&str]| words.iter().any(|word| wanted.contains(&word.as_str()));
        let others = [System::Windows, System::Mac, System::Linux].into_iter().filter(|other| *other != system);
        if has(&["source", "sources", "src", "symbols", "debug", "resources", "patch", "update", "updates"])
            || others.into_iter().any(|other| has(other.words()))
            || versions_in(name).iter().any(|version| version != latest.split('-').next().unwrap_or(latest))
            || (lower.ends_with(".zip") || lower.ends_with(".tar.gz")) && !has(system.words()) {
            continue;
        }
        let mut kinds: Vec<&str> = words.iter().filter_map(|word| architecture(word)).collect();
        kinds.dedup();
        let rank = match &kinds[..] {
            ["universal"] if system == System::Mac => 1,
            [kind] if *kind == arch => 0,
            _ => continue,
        };
        let flavour = u8::from(system == System::Windows && has(&["portable"]) != (kind == "portable"));
        found.push(((rank, flavour, format, lower), asset));
    }
    found.sort_by(|a, b| a.0.cmp(&b.0));
    found.first().map(|(_, asset)| *asset)
}

fn digest(asset: Option<&Value>) -> String {
    let digest = asset.map_or("", |asset| asset.key("digest").text()).to_lowercase();
    if digest.strip_prefix("sha256:").is_some_and(|hash| files::hex_name(hash, 64)) { digest } else { String::new() }
}

pub fn check(current: &str, proxy: &str, kind: &str) -> Result {
    let address = format!("https://api.github.com/repos/{REPOSITORY}/releases/latest");
    let response = Request::get(&address, proxy, 10).header("Accept", "application/vnd.github+json").send()?;
    if !response.ok() {
        bail!("GitHub returned HTTP {}", response.status);
    }
    let release = serde_json::from_str(&response.text(8 * 1024 * 1024)?).map_err(|_| Error::new("GitHub returned an invalid release"))?;
    describe(&release, current, System::current(), arch(), kind)
}

fn describe(release: &Value, current: &str, system: System, arch: &str, kind: &str) -> Result {
    if release.key("draft").truthy() || release.key("prerelease").truthy() {
        bail!("The latest release is not stable");
    }
    let (page, tag) = (release.key("html_url").text(), release.key("tag_name").text());
    if location(page) != Some((tag.to_string(), None)) {
        bail!("GitHub returned an invalid release");
    }
    let latest = tag.trim_start_matches('v');
    let asset = release_asset(release, system, arch, latest, kind);
    let text = |name: &str| asset.map_or("", |asset| asset.key(name).text());
    Ok(json!({
        "currentVersion": current.trim_start_matches('v'),
        "latestVersion": latest,
        "updateAvailable": compare(current, latest)? == Ordering::Less,
        "downloadUrl": if asset.is_some() { text("browser_download_url") } else { page },
        "releaseUrl": page,
        "releaseNotes": release.key("body").text(),
        "assetName": text("name"),
        "assetSize": asset.and_then(|asset| asset.key("size").as_u64()).unwrap_or(0),
        "assetDigest": digest(asset),
        "systemLabel": format!("{} {}", system.label(), match arch { "arm64" => "ARM64", "ia32" => "x86", other => other }),
        "downloadMatched": asset.is_some(),
    }))
}

/// The file of the portable exe, given by its first start (see portable.rs).
pub fn portable_file() -> Option<PathBuf> {
    std::env::var_os("PORTABLE_EXECUTABLE_FILE").map(PathBuf::from)
}

/// Kept by dpkg for an installed package.
const DEB_FILES: &str = "/var/lib/dpkg/info/garlic-transfer.list";

/// GarlicTransfer.app, when this person can replace it: not from the
/// opened DMG, and not from the hidden copy macOS runs before the app is moved.
fn app_bundle() -> Option<PathBuf> {
    let bundle = std::env::current_exe().ok()?.ancestors().nth(3)?.to_path_buf();
    let own = bundle.extension().is_some_and(|extension| extension == "app") && !files::text(&bundle).contains("/AppTranslocation/");
    let probe = bundle.parent()?.join(format!(".garlic-update-{}", std::process::id()));
    let writable = std::fs::create_dir(&probe).and_then(|()| std::fs::remove_dir(&probe)).is_ok();
    (own && writable).then_some(bundle)
}

pub fn install_kind(packaged: bool) -> &'static str {
    match System::current() {
        _ if !packaged => "manual",
        System::Windows if portable_file().is_some() => "portable",
        System::Windows => "installer",
        System::Linux if std::env::var_os("APPIMAGE").is_some() => "appimage",
        System::Linux if Path::new(DEB_FILES).is_file() && std::env::current_exe().is_ok_and(|exe| exe.starts_with("/usr")) => "deb",
        System::Mac if app_bundle().is_some() => "app",
        _ => "manual",
    }
}

fn asset_kind(name: &str) -> &'static str {
    let lower = name.to_lowercase();
    if lower.ends_with(".appimage") {
        "appimage"
    } else if lower.ends_with(".exe") {
        if words(name).iter().any(|word| word == "portable") { "portable" } else { "installer" }
    } else if lower.ends_with(".dmg") {
        "app"
    } else if lower.ends_with(".deb") {
        "deb"
    } else {
        "manual"
    }
}

pub fn can_install(update: &Value, kind: &str) -> bool {
    let name = update.key("assetName").text();
    update.key("updateAvailable").truthy() && update.key("downloadMatched").truthy() && !name.is_empty() && kind != "manual"
        && asset_kind(name) == kind
        && location(update.key("downloadUrl").text()).is_some_and(|(_, file)| file.as_deref() == Some(name))
        && update.key("assetDigest").truthy()
}

pub fn download(update: &Value, proxy: &str, folder: &Path) -> Result<PathBuf> {
    use sha2::Digest;
    let name = update.key("assetName").text();
    let address = update.key("downloadUrl").text();
    if location(address).is_none_or(|(_, file)| file.as_deref() != Some(name)) {
        bail!("Invalid update download URL");
    }
    files::make_private_folder(folder)?;
    let target = folder.join(name);
    let partial = folder.join(format!("{name}.partial"));
    let _ = std::fs::remove_file(&partial);
    let response = Request::get(address, proxy, 30).send()?;
    if !response.ok() {
        bail!("GitHub returned HTTP {}", response.status);
    }
    let mut sha256 = sha2::Sha256::new();
    let save = || -> Result<()> {
        let mut output = std::fs::File::create(&partial)?;
        let mut reader = response.reader();
        let mut chunk = vec![0; 256 * 1024];
        loop {
            let size = reader.read(&mut chunk)?;
            if size == 0 {
                break;
            }
            sha256.update(&chunk[..size]);
            output.write_all(&chunk[..size])?;
        }
        Ok(output.sync_all()?)
    };
    if let Err(error) = save() {
        let _ = std::fs::remove_file(&partial);
        return Err(error);
    }
    if update["assetDigest"] != format!("sha256:{}", hex::encode(sha256.finalize())) {
        let _ = std::fs::remove_file(&partial);
        bail!("The downloaded update is damaged (wrong checksum). Try again.");
    }
    let _ = std::fs::remove_file(&target);
    files::rename_patiently(&partial, &target)?;
    Ok(target)
}

/// Waits for the app to close, replaces the portable exe, starts it again.
fn portable_script(source: &str, target: &str) -> Result<String> {
    if format!("{source}{target}").contains(['"', '%', '^', '&', '|', '<', '>', '\r', '\n']) {
        bail!("The portable exe path contains characters that cannot be updated automatically.");
    }
    Ok(format!("@echo off\r\nsetlocal\r\nset \"SRC={source}\"\r\nset \"DST={target}\"\r\nfor /L %%i in (1,1,90) do (\r\n  \
        copy /Y \"%SRC%\" \"%DST%\" >nul 2>&1 && goto installed\r\n  ping -n 2 127.0.0.1 >nul\r\n)\r\nexit /b 1\r\n:installed\r\n\
        del \"%SRC%\" >nul 2>&1\r\nstart \"\" \"%DST%\"\r\n(goto) 2>nul & del \"%~f0\"\r\n"))
}

/// Each script waits for the app to close ($1), installs the file ($2) and
/// starts the app again ($3), the old one if something failed.
const WAIT: &str = "n=0; while kill -0 \"$1\" 2>/dev/null && [ $n -lt 120 ]; do sleep 0.5; n=$((n+1)); done\n";

/// The new app is checked and copied next to the old one, then takes its place.
const APP_SCRIPT: &str = r#"
at=$(mktemp -d)
if hdiutil attach "$2" -mountpoint "$at" -nobrowse -readonly -noautoopen -quiet; then
  new=$(find "$at" -maxdepth 1 -name '*.app' | head -n 1)
  rm -rf "$3.update" "$3.old"
  if [ -n "$new" ] && ditto "$new" "$3.update" && codesign --verify --deep "$3.update" && mv "$3" "$3.old"; then
    if mv "$3.update" "$3"; then rm -rf "$3.old"; else mv "$3.old" "$3"; fi
  fi
  rm -rf "$3.update"
  hdiutil detach "$at" -quiet || hdiutil detach "$at" -force -quiet
fi
rmdir "$at"
rm -f "$2"
open "$3"
"#;

/// Without a password where sudo has none (Linux on a Chromebook), else with
/// the window of the system that asks for it.
const DEB_SCRIPT: &str = r#"
if sudo -n true 2>/dev/null; then as="sudo -n"; else as=pkexec; fi
$as apt-get install -y "$2" && rm -f "$2"
exec "$3"
"#;

fn after_closing(script: &str, file: &Path, target: &Path) -> Result<()> {
    let script = format!("{WAIT}{script}");
    let (process, file, target) = (std::process::id().to_string(), files::text(file), files::text(target));
    crate::process::detached(Path::new("/bin/sh"), &["-c", &script, "update", &process, &file, &target])?;
    Ok(())
}

pub fn install(file: &Path, kind: &str) -> Result<()> {
    if !file.exists() {
        bail!("Download the update first.");
    }
    match kind {
        // --force-run starts the app again (build/windows/installer.nsh).
        "installer" => { crate::process::detached(file, &["/S", "/UPDATE", "--force-run"])?; }
        "portable" => {
            let Some(target) = portable_file() else { bail!("The portable exe was not found.") };
            let script = file.with_file_name("install-portable-update.cmd");
            std::fs::write(&script, portable_script(&files::text(file), &files::text(target))?)?;
            crate::process::detached(Path::new("cmd.exe"), &["/d", "/c", &files::text(script)])?;
        }
        "appimage" => {
            let Some(target) = std::env::var_os("APPIMAGE").map(PathBuf::from) else { bail!("The AppImage was not found.") };
            let staged = PathBuf::from(format!("{}.update", target.display()));
            std::fs::copy(file, &staged)?;
            #[cfg(unix)]
            std::fs::set_permissions(&staged, std::os::unix::fs::PermissionsExt::from_mode(0o755))?;
            std::fs::rename(&staged, &target)?;
            let _ = std::fs::remove_file(file);
            crate::process::detached(Path::new("/bin/sh"), &["-c", "sleep 2; exec \"$0\"", &files::text(target)])?;
        }
        "app" => {
            let Some(target) = app_bundle() else { bail!("The app cannot replace itself in this folder. Move it to Applications.") };
            after_closing(APP_SCRIPT, file, &target)?;
        }
        "deb" => after_closing(DEB_SCRIPT, file, &std::env::current_exe()?)?,
        _ => bail!("This copy cannot install updates by itself. Download the update from the release page."),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release(names: &[&str]) -> Value {
        let base = format!("https://github.com/{REPOSITORY}/releases");
        json!({ "tag_name": "v0.6.0", "html_url": format!("{base}/tag/v0.6.0"), "body": "notes",
            "assets": names.iter().map(|name| json!({ "name": name, "size": 5, "digest": format!("sha256:{}", "a".repeat(64)),
                "browser_download_url": format!("{base}/download/v0.6.0/{name}") })).collect::<Vec<_>>() })
    }

    #[test]
    fn orders_versions() {
        assert_eq!(compare("0.5.6", "v0.6.0").unwrap(), Ordering::Less);
        assert_eq!(compare("0.6.0-test3", "0.6.0").unwrap(), Ordering::Less);
        assert_eq!(compare("0.6.0", "0.6.0").unwrap(), Ordering::Equal);
        assert!(compare("0.6", "0.6.0").is_err());
    }

    #[test]
    fn picks_the_file_of_this_system() {
        let names = ["GarlicTransfer-Setup-0.6.0-x64.exe", "GarlicTransfer-Portable-0.6.0-x64.exe", "GarlicTransfer-0.6.0-universal.dmg",
            "GarlicTransfer-0.6.0-x86_64.AppImage", "garlic-transfer_0.6.0_amd64.deb", "GarlicTransfer-0.6.0.apk", "GarlicTransfer-iOS-0.6.0.ipa"];
        let pick = |system, kind| describe(&release(&names), "0.5.6", system, "x64", kind).unwrap()["assetName"].clone();
        assert_eq!(pick(System::Windows, "installer"), names[0]);
        assert_eq!(pick(System::Windows, "portable"), names[1]);
        assert_eq!(pick(System::Mac, "app"), names[2]);
        assert_eq!(pick(System::Linux, "deb"), names[4]);
        assert_eq!(pick(System::Linux, "appimage"), names[3]);
        let update = describe(&release(&names), "0.5.6", System::Windows, "x64", "portable").unwrap();
        assert!(can_install(&update, "portable") && !can_install(&update, "installer"));
        assert_eq!(describe(&release(&names), "0.5.6", System::Windows, "arm64", "portable").unwrap()["downloadMatched"], false);
    }

    /// With the real tools on macOS, with small stand-ins for them elsewhere.
    #[cfg(unix)]
    #[test]
    fn replaces_an_app_with_the_one_of_the_dmg() {
        use std::os::unix::fs::PermissionsExt;
        let folder = files::temporary_folder(&std::env::temp_dir(), "garlic-app-").unwrap();
        let app = |place: &Path, text: &str| {
            std::fs::create_dir_all(place.join("Contents/MacOS")).unwrap();
            std::fs::write(place.join("Contents/MacOS/Test"), format!("#!/bin/sh\necho {text}\n")).unwrap();
            std::fs::set_permissions(place.join("Contents/MacOS/Test"), std::fs::Permissions::from_mode(0o755)).unwrap();
            std::fs::write(place.join("Contents/Info.plist"), "<plist version=\"1.0\"><dict><key>CFBundleExecutable</key><string>Test</string>\
                <key>CFBundleIdentifier</key><string>com.earthonion.test</string><key>CFBundlePackageType</key><string>APPL</string></dict></plist>").unwrap();
        };
        let (installed, disk, dmg, tools) = (folder.join("My App.app"), folder.join("disk"), folder.join("new version.dmg"), folder.join("tools"));
        app(&installed, "old");
        app(&disk.join("Test.app"), "new");
        std::fs::create_dir_all(&tools).unwrap();
        let tool = |name: &str, script: &str| {
            std::fs::write(tools.join(name), format!("#!/bin/sh\n{script}\n")).unwrap();
            std::fs::set_permissions(tools.join(name), std::fs::Permissions::from_mode(0o755)).unwrap();
        };
        tool("open", &format!("echo \"$1\" > '{}'", folder.join("opened").display()));
        if cfg!(target_os = "macos") {
            let run = |program: &str, args: &[&str]| assert!(crate::process::command(program).args(args).status().unwrap().success(), "{program}");
            run("codesign", &["--force", "--sign", "-", &files::text(disk.join("Test.app"))]);
            run("hdiutil", &["create", "-quiet", "-volname", "Test", "-srcfolder", &files::text(&disk), &files::text(&dmg)]);
        } else {
            std::fs::write(&dmg, "").unwrap();
            tool("hdiutil", &format!("[ \"$1\" = attach ] && cp -r '{}'/. \"$4\" || rm -rf \"$2\"/*", disk.display()));
            tool("ditto", "cp -R \"$1\" \"$2\"");
            tool("codesign", "exit 0");
        }
        let path = format!("{}:{}", tools.display(), std::env::var("PATH").unwrap());
        let status = crate::process::command("/bin/sh").env("PATH", path)
            .args(["-c", &format!("{WAIT}{APP_SCRIPT}"), "update", "999999", &files::text(&dmg), &files::text(&installed)]).status().unwrap();
        assert!(status.success());
        let now = crate::process::command(installed.join("Contents/MacOS/Test")).output().unwrap();
        assert_eq!(String::from_utf8_lossy(&now.stdout).trim(), "new");
        assert_eq!(std::fs::read_to_string(folder.join("opened")).unwrap().trim(), files::text(&installed));
        assert!(!dmg.exists() && files::entries(&folder).unwrap().iter().all(|entry| !entry.name.contains(".app.")));
        files::remove_tree(&folder).unwrap();
    }

    #[test]
    fn opens_only_its_own_releases() {
        assert!(is_update_url(&format!("https://github.com/{REPOSITORY}/releases/tag/v0.6.0")));
        for wrong in ["https://github.com/other/app/releases/tag/v1.0.0".to_string(),
            format!("https://github.com/{REPOSITORY}/releases/tag/v0.6.0?x"), format!("https://github.com/{REPOSITORY}/releases/download/v0.6.0/a%2Fb")] {
            assert!(!is_update_url(&wrong), "{wrong}");
        }
        assert!(portable_script("a", "b&c").is_err());
    }
}
