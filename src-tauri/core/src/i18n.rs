//! Interface languages known by the backend, and the few sentences it shows
//! itself (system windows and notifications). The table is made from
//! src/locales by scripts/backend-texts.cjs.
use serde_json::Value;
use std::sync::{Mutex, OnceLock};

static LANGUAGE: Mutex<String> = Mutex::new(String::new());

fn table() -> &'static Value {
    static TABLE: OnceLock<Value> = OnceLock::new();
    TABLE.get_or_init(|| serde_json::from_str(include_str!("../data/texts.json")).expect("texts.json is valid"))
}

fn known(language: &str) -> bool {
    language == "en" || table().get(language).is_some()
}

pub fn preference(value: &str) -> &str {
    if known(value) { value } else { "auto" }
}

fn alias(tag: &str) -> Option<&'static str> {
    Some(match tag {
        "no" | "nn" | "nb-no" => "nb",
        "in" => "id",
        "zh-hant" | "zh-hk" | "zh-mo" => "zh-TW",
        "zh-hans" | "zh-sg" => "zh-CN",
        _ => return None,
    })
}

pub fn resolve(value: &str, system: &[String]) -> String {
    if known(value) {
        return value.into();
    }
    let mut supported = vec!["en"];
    supported.extend(table().as_object().into_iter().flat_map(|table| table.keys().map(String::as_str)));
    for candidate in system {
        let mut locale = candidate.to_lowercase().replace('_', "-");
        let base = locale.split('-').next().unwrap_or("").to_string();
        let two = locale.split('-').take(2).collect::<Vec<_>>().join("-");
        if let Some(found) = alias(&locale).or_else(|| alias(&two)).or_else(|| alias(&base)) {
            locale = found.to_lowercase();
        }
        let base = locale.split('-').next().unwrap_or("");
        let find = |test: &dyn Fn(&str) -> bool| supported.iter().find(|key| test(&key.to_lowercase())).copied();
        if let Some(found) = find(&|key| key == locale).or_else(|| find(&|key| key == base))
            .or_else(|| find(&|key| key.split('-').next() == Some(base))) {
            return found.into();
        }
    }
    "en".into()
}

pub fn set_language(language: &str) {
    *LANGUAGE.lock().unwrap() = language.into();
}

pub fn language() -> String {
    let language = LANGUAGE.lock().unwrap().clone();
    if language.is_empty() { "en".into() } else { language }
}

pub fn t(source: &str) -> String {
    table().get(language()).and_then(|texts| texts.get(source)).and_then(Value::as_str).unwrap_or(source).to_string()
}
