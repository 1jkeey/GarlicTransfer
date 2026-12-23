//! Names, repository and links of GarlicTransfer.
use serde_json::{json, Value};

pub const PRODUCT: &str = "GarlicTransfer";
pub const REPOSITORY: &str = "earthonion/GarlicTransfer";
pub const NEW_ISSUE: &str = "https://github.com/earthonion/GarlicTransfer/issues/new";
pub const STATISTICS: &str = "https://garlicsaves.com/stats";

/// Settings → Support the project: (id, label, detail, address).
const SUPPORT: [(&str, &str, &str, &str); 3] = [
    ("earthonion", "earthonion on Ko-fi", "GarlicTransfer and GarlicSaves hosting", "https://ko-fi.com/earthonion"),
    ("rival960", "Rival960 on Ko-fi", "GarlicTransfer contributor", "https://ko-fi.com/rival960"),
    ("repository", "Source code and releases", REPOSITORY, "https://github.com/earthonion/GarlicTransfer"),
];

pub fn support_link(id: &str) -> Option<&'static str> {
    SUPPORT.iter().find(|link| link.0 == id).map(|link| link.3)
}

pub fn support_links() -> Value {
    SUPPORT.iter().map(|(id, label, detail, _)| json!({ "id": id, "label": label, "detail": detail })).collect()
}
