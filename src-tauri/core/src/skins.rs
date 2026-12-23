//! Skins: the ones of the app, and those of the "Skins" folder next to it
//! (their name starts with "ext-"). See docs/SKINS.md.
use crate::error::{Error, Result};
use crate::files;
use crate::js::Js;
use crate::bail;
use base64::Engine;
use serde_json::{json, Map, Value};
use std::path::{Path, PathBuf};

const MIB: u64 = 1024 * 1024;
/// Windows shows the files of a protocol of the app as those of a local site.
pub const ADDRESS: &str = if cfg!(windows) { "http://garlic-skin.localhost/" } else { "garlic-skin://localhost/" };

fn folder_name(name: &str) -> bool {
    name.len() <= 48 && name.starts_with(|c: char| c.is_ascii_lowercase()) && name.bytes().all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
}

fn skin_folder(bundled: &Path, external: &Path, id: &str) -> Result<PathBuf> {
    let (root, name) = match id.strip_prefix("ext-") { Some(name) => (external, name), None => (bundled, id) };
    if !folder_name(name) {
        bail!("Invalid skin ID");
    }
    let folder = root.join(name);
    if !files::is_folder(&folder) {
        bail!("Invalid skin folder");
    }
    Ok(folder)
}

/// A file of a skin, never outside its folder.
fn asset(folder: &Path, name: &str, limit: u64) -> Result<PathBuf> {
    let parts: Vec<&str> = name.split('/').collect();
    if name.contains('\\') || parts.iter().any(|part| *part == "." || *part == ".." || !crate::layout::safe_name(part)) {
        bail!("Use a relative filename inside the theme folder");
    }
    let mut path = files::real_path(folder)?;
    for (index, part) in parts.iter().enumerate() {
        path.push(part);
        let last = index == parts.len() - 1;
        if if last { !files::is_file(&path) } else { !files::is_folder(&path) } {
            bail!("Theme assets must be regular files without linked paths");
        }
    }
    if files::stat(&path).is_none_or(|stat| stat.len() > limit) {
        bail!("Theme asset is too large: {name}");
    }
    Ok(path)
}

fn revision(path: &Path) -> String {
    files::stat(path).map_or(String::new(), |stat| format!("{}|{}|{}", path.display(), stat.len(), files::modified(&stat)))
}

fn luminance(color: &str) -> f64 {
    let part = |at: usize| {
        let value = f64::from(u8::from_str_radix(color.get(at..at + 2).unwrap_or("0"), 16).unwrap_or(0)) / 255.0;
        if value <= 0.04045 { value / 12.92 } else { ((value + 0.055) / 1.055).powf(2.4) }
    };
    part(1) * 0.2126 + part(3) * 0.7152 + part(5) * 0.0722
}

fn contrast(a: &str, b: &str) -> f64 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// Colors, with the standard ones where the text would be hard to read.
fn colors(raw: &Value, mode: &str, name: &str, warnings: &mut Vec<String>) -> Result<Map<String, Value>> {
    static DEFAULTS: std::sync::OnceLock<Value> = std::sync::OnceLock::new();
    let standard = DEFAULTS.get_or_init(|| serde_json::from_str(include_str!("../data/skin_defaults.json")).unwrap())[mode].as_object().unwrap().clone();
    const TEXTS: [(&str, &str, &str); 4] = [("primary-text", "primary", "#ffffff"), ("primary-hover-text", "primary-hover", "#ffffff"),
        ("skin-hover-text", "skin-hover", ""), ("skin-selected-text", "skin-selected", "")];
    let mut colors = standard.clone();
    for (key, value) in raw.key("colors").as_object().into_iter().flatten() {
        if !colors.contains_key(key) && !TEXTS.iter().any(|text| text.0 == key) {
            continue;
        }
        if !value.text().strip_prefix('#').is_some_and(|hex| files::hex_name(hex, 6)) {
            bail!("Invalid color: {key}; use #RRGGBB");
        }
        colors.insert(key.clone(), value.clone());
    }
    let get = |colors: &Map<String, Value>, name: &str| colors[name].string();
    let pairs = [("text", "bg-main"), ("text", "bg-card"), ("text-2", "bg-card"), ("text", "bg-input"), ("text", "bg-sidebar"), ("text", "skin-panel"),
        ("skin-text", "skin-input"), ("skin-muted", "skin-input"), ("skin-link", "skin-input")];
    if pairs.iter().any(|(front, back)| contrast(&get(&colors, front), &get(&colors, back)) < 4.5) {
        colors.extend(standard);
        warnings.push(format!("{name}: low-contrast colors replaced with readable {mode} defaults."));
    }
    for (key, back, preferred) in TEXTS {
        let back = get(&colors, back);
        let wanted = colors.get(key).map_or_else(|| if preferred.is_empty() { get(&colors, "skin-text") } else { preferred.into() }, Js::string);
        let readable = contrast(&wanted, &back) >= 4.5;
        if !readable && raw.key("colors").get(key).is_some() {
            warnings.push(format!("{name}: {key} adjusted for readability."));
        }
        let best = if contrast("#ffffff", &back) >= contrast("#000000", &back) { "#ffffff" } else { "#000000" };
        colors.insert(key.into(), if readable { wanted } else { best.into() }.into());
    }
    Ok(colors)
}

struct Skin { public: Value, image: Option<PathBuf>, theme: Value }

fn read(folder: &Path, id: &str, warnings: &mut Vec<String>, with_theme: bool) -> Result<Skin> {
    let raw = files::json(asset(folder, "skin.json", 65536)?)?;
    if !raw.is_object() {
        bail!("Skin metadata must be a JSON object");
    }
    let full = raw.key("name").text().trim();
    if !(raw["version"] == 1 || raw["version"] == 2) || full.is_empty() {
        bail!("Expected version 1 or 2 and a non-empty name");
    }
    let name = if full.chars().count() > 40 {
        warnings.push("Skin name exceeds 40 characters; displaying NAME-TO-LONG.".into());
        "NAME-TO-LONG"
    } else {
        full
    };
    let mode = match raw.key("mode") { Value::Null => "dark", mode => mode.text() };
    if !["light", "dark"].contains(&mode) {
        bail!("Mode must be light or dark");
    }
    let mut public = json!({ "id": id, "name": name, "mode": mode, "colors": colors(&raw, mode, name, warnings)? });
    let mut theme = Value::Null;
    if raw["version"] == 2 {
        if with_theme {
            theme = read_theme(folder, id, &raw, name).unwrap_or_else(|error| {
                warnings.push(format!("{name}: {error}; using the standard layout."));
                Value::Null
            });
        }
        let base = if theme.is_null() { if raw.key("baseLayout") == "classic" { "classic".into() } else { "tree".into() } } else { theme["baseLayout"].clone() };
        let pages = raw.key("pages").as_object().is_some_and(|pages| !pages.is_empty());
        public = crate::js::merge(&public, json!({ "version": 2, "baseLayout": base, "hasTheme": !theme.is_null(), "themeRevision": theme.key("revision").string(),
            "isMod": raw.get("layout").is_some() || raw.get("stylesheet").is_some() || pages }));
    }
    let mut image = None;
    if raw["version"] == 1 || raw.get("mascot").is_some() {
        let mascot = raw.key("mascot").text();
        let found = if [".png", ".webp"].contains(&files::extension(mascot).as_str()) { asset(folder, mascot, 4 * MIB) } else { Err(Error::new("Mascot must be PNG or WebP")) };
        match found {
            Ok(file) => image = Some(file),
            Err(error) => warnings.push(format!("{name}: {error}; using default mascot.")),
        }
    }
    Ok(Skin { public, image, theme })
}

pub fn list(bundled: &Path, external: &Path) -> Value {
    let (mut found, mut warnings) = (Vec::new(), Vec::new());
    for (root, prefix) in [(bundled, ""), (external, "ext-")] {
        let entries = match files::entries(root) {
            Ok(entries) => entries,
            Err(error) => {
                if error.code != "ENOENT" {
                    warnings.push(format!("Cannot read skin folder: {error}"));
                }
                continue;
            }
        };
        for entry in entries.iter().filter(|entry| entry.folder && folder_name(&entry.name)) {
            match read(&entry.path, &format!("{prefix}{}", entry.name), &mut warnings, true) {
                Ok(skin) => found.push(skin),
                Err(error) => warnings.push(format!("{}: {error}", entry.name)),
            }
        }
    }
    let key = |skin: &Skin| (skin.public["name"].text().to_lowercase(), skin.public["id"].string());
    found.sort_by_key(key);
    let standard = found.iter().find(|skin| skin.public["id"] == "cmp").and_then(|skin| skin.image.as_deref()).map_or("none".into(), revision);
    let skins: Vec<Value> = found.iter().map(|skin| {
        let own = skin.image.as_deref().map_or("fallback".into(), revision);
        crate::js::merge(&skin.public, json!({ "mascotRevision": format!("{own}|{standard}") }))
    }).collect();
    json!({ "skins": skins, "warnings": warnings, "folder": files::text(external) })
}

fn image_data(file: &Path) -> Result<String> {
    let data = files::read(file)?;
    let kind = if data.starts_with(b"\x89PNG\r\n\x1a\n") { "png" } else if data.starts_with(b"RIFF") && data.get(8..12) == Some(b"WEBP") { "webp" }
        else { bail!("{}", if files::extension(&files::name_of(file)) == ".webp" { "Invalid WebP" } else { "Invalid PNG" }) };
    Ok(format!("data:image/{kind};base64,{}", base64::engine::general_purpose::STANDARD.encode(data)))
}

pub fn mascot(bundled: &Path, external: &Path, id: &str) -> Value {
    let mut warnings = Vec::new();
    let mut notes = Vec::new();
    match skin_folder(bundled, external, id).and_then(|folder| read(&folder, id, &mut notes, false)) {
        Ok(Skin { image: Some(image), public, .. }) => match image_data(&image) {
            Ok(data) => return json!({ "mascot": data, "warnings": warnings, "revision": revision(&image) }),
            Err(error) => warnings.push(format!("{}: {error}; using default mascot.", public["name"].text())),
        },
        Ok(_) => warnings.extend(notes.into_iter().filter(|note: &String| note.contains("using default mascot"))),
        Err(error) => warnings.push(format!("Selected skin unavailable: {error}; using default mascot.")),
    }
    let standard = read(&bundled.join("cmp"), "cmp", &mut Vec::new(), false)
        .and_then(|skin| skin.image.ok_or_else(|| Error::new("Default mascot unavailable")))
        .and_then(|image| Ok((image_data(&image)?, revision(&image))));
    match standard {
        Ok((data, revision)) => json!({ "mascot": data, "warnings": warnings, "revision": format!("fallback|{revision}") }),
        Err(error) => {
            warnings.push(format!("Default mascot unavailable: {error}"));
            json!({ "warnings": warnings, "revision": "none" })
        }
    }
}

// ---- Themes: a layout and a stylesheet of their own ----

fn format(name: &str) -> Option<(&'static str, u64)> {
    Some(match files::extension(name).as_str() {
        ".css" => ("text/css; charset=utf-8", MIB),
        ".png" => ("image/png", 4 * MIB),
        ".svg" => ("image/svg+xml", 4 * MIB),
        ".jpg" | ".jpeg" => ("image/jpeg", 4 * MIB),
        ".webp" => ("image/webp", 4 * MIB),
        ".gif" => ("image/gif", 4 * MIB),
        ".avif" => ("image/avif", 4 * MIB),
        ".woff" => ("font/woff", 8 * MIB),
        ".woff2" => ("font/woff2", 8 * MIB),
        ".ttf" => ("font/ttf", 8 * MIB),
        ".otf" => ("font/otf", 8 * MIB),
        _ => return None,
    })
}

/// Changes whenever a file of the theme changes.
fn theme_revision(folder: &Path, raw: &Value) -> Result<String> {
    let mut text = raw.to_string();
    let mut pending = vec![(folder.to_path_buf(), 0)];
    let mut visited = 0;
    while let Some((path, depth)) = pending.pop() {
        for entry in files::entries(&path)? {
            visited += 1;
            if visited > 4096 || depth > 16 {
                bail!("Theme folder has too many files or folders");
            }
            if entry.folder {
                pending.push((entry.path, depth + 1));
            } else if entry.file && (format(&entry.name).is_some() || [".html", ".htm"].contains(&files::extension(&entry.name).as_str())) {
                text += &revision(&entry.path);
            }
        }
    }
    Ok(files::sha256(text.as_bytes())[..24].into())
}

fn read_theme(folder: &Path, id: &str, raw: &Value, name: &str) -> Result {
    let text = |file: &Value, extensions: &[&str]| -> Result<String> {
        if file.is_null() {
            return Ok(String::new());
        }
        if !extensions.contains(&files::extension(file.text()).as_str()) {
            bail!("Theme layout must be HTML and stylesheet must be CSS");
        }
        files::read_text(asset(folder, file.text(), MIB)?)
    };
    let base = match raw.key("baseLayout") { Value::Null => "tree", base => base.text() };
    if !["classic", "tree"].contains(&base) {
        bail!("Base layout must be classic or tree");
    }
    let html = [".html", ".htm"];
    let layout = text(raw.key("layout"), &html)?;
    text(raw.key("stylesheet"), &[".css"])?;
    if !matches!(raw.key("pages"), Value::Null | Value::Object(_)) {
        bail!("Theme pages must be an object");
    }
    let mut pages = json!({});
    for (page, file) in raw.key("pages").as_object().into_iter().flatten() {
        if page != "console" {
            bail!("Unsupported theme page: {page}");
        }
        pages[page] = text(file, &html)?.into();
    }
    if !matches!(raw.key("brand"), Value::Null | Value::Object(_)) {
        bail!("Theme brand must be an object");
    }
    let brand = match raw.key("brand").key("name") { Value::Null => name, brand => brand.text().trim() };
    if brand.is_empty() || brand.chars().count() > 40 {
        bail!("Theme brand name must contain 1 to 40 characters");
    }
    let logo = raw.key("brand").key("logo").text();
    if !raw.key("brand").key("logo").is_null() {
        let Some((_, limit)) = format(logo).filter(|(kind, _)| kind.starts_with("image/")) else { bail!("Theme logo must be an image") };
        asset(folder, logo, limit)?;
    }
    let revision = theme_revision(folder, raw)?;
    let address = |file: &str| {
        if file.is_empty() {
            return String::new();
        }
        let mut url = url::Url::parse(ADDRESS).unwrap();
        url.path_segments_mut().unwrap().clear().push(id).extend(file.split('/'));
        format!("{url}?v={revision}")
    };
    Ok(json!({ "layout": layout, "pages": pages, "stylesheet": address(raw.key("stylesheet").text()), "baseLayout": base, "brandName": brand,
        "logo": address(logo), "revision": revision }))
}

pub fn theme(bundled: &Path, external: &Path, id: &str) -> Value {
    let mut warnings = Vec::new();
    let mut result = json!({ "layout": "", "pages": {}, "stylesheet": "", "baseLayout": "tree", "brandName": "", "logo": "", "revision": "" });
    match skin_folder(bundled, external, id).and_then(|folder| read(&folder, id, &mut warnings, true)) {
        Ok(skin) if !skin.theme.is_null() => result = skin.theme,
        Ok(skin) => {
            result["baseLayout"] = skin.public.get("baseLayout").cloned().unwrap_or("tree".into());
            result["brandName"] = skin.public["name"].clone();
        }
        Err(error) => warnings.push(format!("Selected theme unavailable: {error}; using the standard layout.")),
    }
    result["warnings"] = warnings.into();
    result
}

/// "/<skin>/<file>" → (type, data)
pub fn theme_file(bundled: &Path, external: &Path, address: &str) -> Result<(&'static str, Vec<u8>)> {
    let (id, file) = address.trim_start_matches('/').split_once('/').ok_or_else(|| Error::new("Invalid theme asset URL"))?;
    let folder = skin_folder(bundled, external, id)?;
    if files::json(folder.join("skin.json"))?["version"] != 2 {
        bail!("Theme assets require a version 2 skin");
    }
    let mut name = Vec::new();
    let mut rest = file.as_bytes();
    while let [first, after @ ..] = rest {
        if *first == b'%' && after.len() >= 2 {
            name.push(u8::from_str_radix(&String::from_utf8_lossy(&after[..2]), 16).map_err(|_| Error::new("Invalid theme asset URL"))?);
            rest = &after[2..];
        } else {
            name.push(*first);
            rest = after;
        }
    }
    let name = String::from_utf8(name).map_err(|_| Error::new("Invalid theme asset URL"))?;
    let (kind, limit) = format(&name).ok_or_else(|| Error::new("Unsupported theme asset type"))?;
    Ok((kind, files::read(asset(&folder, &name, limit)?)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_skins_of_the_app_and_of_the_person() {
        let bundled = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/skins");
        let external = files::temporary_folder(&std::env::temp_dir(), "garlic-skins-").unwrap();
        let mine = external.join("mine");
        std::fs::create_dir_all(mine.join("art")).unwrap();
        std::fs::write(mine.join("skin.json"), json!({ "version": 2, "name": "Mine", "layout": "a.html", "stylesheet": "art/a b.css",
            "colors": { "text": "#0a1117" }, "brand": { "name": "Me" } }).to_string()).unwrap();
        std::fs::write(mine.join("a.html"), "<main></main>").unwrap();
        std::fs::write(mine.join("art/a b.css"), "body{}").unwrap();
        let listed = list(&bundled, &external);
        assert_eq!(listed["skins"].as_array().unwrap().len(), 6);
        assert_eq!(listed["warnings"], json!(["Mine: low-contrast colors replaced with readable dark defaults."]));
        let theme = theme(&bundled, &external, "ext-mine");
        assert_eq!((&theme["brandName"], &theme["layout"]), (&json!("Me"), &json!("<main></main>")));
        assert_eq!(theme_file(&bundled, &external, url::Url::parse(theme["stylesheet"].text()).unwrap().path()).unwrap(), ("text/css; charset=utf-8", b"body{}".to_vec()));
        assert!(theme_file(&bundled, &external, "/ext-mine/..%2Fsecret.css").is_err());
        assert!(mascot(&bundled, &external, "halo")["mascot"].text().starts_with("data:image/png;base64,"));
        assert!(mascot(&bundled, &external, "nope")["warnings"][0].text().starts_with("Selected skin unavailable"));
        files::remove_tree(&external).unwrap();
    }
}
