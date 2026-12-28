//! Where the files of the app are, installed or started from its sources.
use garlic_core::app::Places;
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Manager};

const FOLDER: &str = "garlic-transfer";
const LIBRARY: &str = "GarlicTransfer";

/// `cargo run` works in the sources, with their own settings.
fn sources() -> Option<PathBuf> {
    cfg!(debug_assertions).then(|| Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().to_path_buf()).filter(|root| root.join("poc").is_dir())
}

pub fn find(app: &AppHandle, unpacked: Option<PathBuf>) -> Result<Places, Box<dyn std::error::Error>> {
    let paths = app.path();
    let sources = if std::env::var_os("GARLIC_PACKAGED").is_some() { None } else { sources() };
    // The folder of the versions made with Electron: %APPDATA%\garlic-transfer
    let data = std::env::var_os("GARLIC_DATA").map(PathBuf::from).unwrap_or(paths.config_dir()?.join(FOLDER));
    let documents = paths.document_dir().or_else(|_| paths.home_dir())?;
    let mut places = Places {
        documents: documents.clone(),
        downloads: paths.download_dir().unwrap_or(documents.clone()),
        temp: std::env::temp_dir(),
        version: app.package_info().version.to_string(),
        engine: tauri::webview_version().map(|version| format!("{} {version}", if cfg!(windows) { "WebView2" } else { "WebKit" })).unwrap_or_default(),
        languages: languages(),
        packaged: sources.is_none(),
        config: data.join("config.ini"),
        electron_config: std::env::var_os("GARLIC_ELECTRON_CONFIG").map(PathBuf::from),
        data,
        ..Places::default()
    };
    match sources {
        Some(root) => {
            places.library = root.join("dt_downloads");
            places.config = root.join("config.ini");
            places.skins = root.join("Skins");
            places.resources = root;
        }
        None => {
            places.library = documents.join(LIBRARY);
            // Electron also used the product name for its userData folder.
            if places.electron_config.is_none() {
                places.electron_config = Some(paths.config_dir()?.join(LIBRARY).join("config.ini"));
            }
            // Next to the exe on Windows. Elsewhere that place is inside the
            // package: closed, or replaced by the next update.
            places.skins = if cfg!(windows) { std::env::current_exe()?.parent().unwrap_or(Path::new(".")).join("Skins") } else { places.data.join("Skins") };
            places.resources = match unpacked { Some(folder) => folder, None => paths.resource_dir()? };
        }
    }
    Ok(places)
}

/// The languages of the system, the preferred one first.
#[cfg(windows)]
fn languages() -> Vec<String> {
    use windows_sys::Win32::Globalization::{GetUserPreferredUILanguages, MUI_LANGUAGE_NAME};
    let (mut count, mut size) = (0, 0);
    // SAFETY: the first call gives the size of the buffer the second one fills.
    let mut buffer = unsafe {
        GetUserPreferredUILanguages(MUI_LANGUAGE_NAME, &mut count, std::ptr::null_mut(), &mut size);
        vec![0u16; size as usize]
    };
    if unsafe { GetUserPreferredUILanguages(MUI_LANGUAGE_NAME, &mut count, buffer.as_mut_ptr(), &mut size) } == 0 {
        buffer.clear();
    }
    buffer.split(|unit| *unit == 0).filter(|name| !name.is_empty()).map(String::from_utf16_lossy).collect()
}

#[cfg(target_os = "macos")]
fn languages() -> Vec<String> {
    let answer = std::process::Command::new("defaults").args(["read", "-g", "AppleLanguages"]).output().map(|output| String::from_utf8_lossy(&output.stdout).into_owned());
    answer.unwrap_or_default().lines().map(|line| line.trim().trim_matches([',', '"']).to_string()).filter(|name| name.starts_with(|c: char| c.is_ascii_alphabetic())).collect()
}

#[cfg(not(any(windows, target_os = "macos")))]
fn languages() -> Vec<String> {
    let set = |name| std::env::var(name).unwrap_or_default();
    [set("LANGUAGE"), set("LC_ALL"), set("LC_MESSAGES"), set("LANG")].join(":").split(':')
        .map(|name| name.split(['.', '@']).next().unwrap_or("").replace('_', "-")).filter(|name| name.len() > 1 && name != "POSIX").collect()
}
