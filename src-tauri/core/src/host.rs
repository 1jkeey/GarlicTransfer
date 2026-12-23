//! What the backend asks of the window: file choices, questions, links,
//! notifications. src-tauri implements it with Tauri, the tests with a list
//! of prepared answers.
use crate::error::Result;
use serde_json::Value;
use std::path::{Path, PathBuf};

#[derive(Debug, Default, Clone)]
pub struct Pick {
    pub title: String,
    pub folder: bool,
    pub multiple: bool,
    /// (name, extensions); an empty list shows every file.
    pub filters: Vec<(String, Vec<&'static str>)>,
    pub start: Option<PathBuf>,
}

#[derive(Debug, Clone)]
pub struct Question {
    pub kind: &'static str,
    pub title: String,
    pub message: String,
    pub detail: String,
    pub cancel: String,
    pub accept: String,
}

pub enum Progress {
    None,
    Unknown,
    /// 0.0 to 1.0
    At(f64),
    Failed,
}

pub trait Host: Send + Sync {
    fn emit(&self, channel: &str, detail: Value);
    fn open_files(&self, pick: Pick) -> Vec<PathBuf>;
    /// `start` is the proposed file, with or without a folder.
    fn save_file(&self, start: &Path, filter: (String, Vec<&'static str>)) -> Option<PathBuf>;
    /// true when the person chose `accept`.
    fn ask(&self, question: Question) -> bool;
    fn open_link(&self, address: &str) -> Result<()>;
    fn open_path(&self, path: &Path) -> Result<()>;
    fn show_in_folder(&self, path: &Path);
    fn notify(&self, title: &str, body: &str);
    fn progress(&self, progress: Progress);
    fn focused(&self) -> bool;
    /// Minimized or hidden: GarlicSaves is asked less often.
    fn hidden(&self) -> bool;
    fn attention(&self);
    /// Loads the interface again, in another language or on another page.
    fn reload(&self, language: &str, page: &str) -> Result<()>;
    /// The GarlicSaves account page in its own window, until it is closed.
    fn priority_window(&self, address: &str, server: &str, proxy: &str) -> Result<()>;
    fn quit(&self);
}
