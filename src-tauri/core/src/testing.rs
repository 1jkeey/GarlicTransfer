//! A window for the tests: it answers what was prepared and keeps the calls.
use crate::error::Result;
use crate::host::{Host, Pick, Progress, Question};
use serde_json::{json, Value};
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

#[derive(Default)]
pub struct TestHost {
    pub files: Mutex<VecDeque<Vec<PathBuf>>>,
    pub answers: Mutex<VecDeque<bool>>,
    calls: Mutex<Vec<(String, Value)>>,
}

impl TestHost {
    fn call(&self, name: &str, value: Value) {
        self.calls.lock().unwrap().push((name.into(), value));
    }

    pub fn calls(&self, name: &str) -> Vec<Value> {
        self.calls.lock().unwrap().iter().filter(|call| call.0 == name).map(|call| call.1.clone()).collect()
    }

    pub fn answer_files(&self, files: &[&Path]) {
        self.files.lock().unwrap().push_back(files.iter().map(|file| file.to_path_buf()).collect());
    }
}

impl Host for TestHost {
    fn emit(&self, channel: &str, detail: Value) {
        self.call(channel, detail);
    }
    fn open_files(&self, pick: Pick) -> Vec<PathBuf> {
        self.call("open", json!({ "title": pick.title, "folder": pick.folder, "multiple": pick.multiple, "start": pick.start }));
        self.files.lock().unwrap().pop_front().unwrap_or_default()
    }
    fn save_file(&self, start: &Path, _filter: (String, Vec<&'static str>)) -> Option<PathBuf> {
        self.call("save", json!(start));
        self.files.lock().unwrap().pop_front().and_then(|files| files.into_iter().next())
    }
    fn ask(&self, question: Question) -> bool {
        self.call("ask", json!(question.message));
        self.answers.lock().unwrap().pop_front().unwrap_or(false)
    }
    fn open_link(&self, address: &str) -> Result<()> {
        self.call("link", json!(address));
        Ok(())
    }
    fn open_path(&self, path: &Path) -> Result<()> {
        self.call("path", json!(path));
        Ok(())
    }
    fn show_in_folder(&self, path: &Path) {
        self.call("show", json!(path));
    }
    fn notify(&self, title: &str, body: &str) {
        self.call("notify", json!([title, body]));
    }
    fn progress(&self, _progress: Progress) {}
    fn focused(&self) -> bool {
        false
    }
    fn hidden(&self) -> bool {
        false
    }
    fn attention(&self) {}
    fn reload(&self, language: &str, page: &str) -> Result<()> {
        self.call("reload", json!([language, page]));
        Ok(())
    }
    fn priority_window(&self, address: &str, _server: &str, _proxy: &str) -> Result<()> {
        self.call("priority", json!(address));
        Ok(())
    }
    fn quit(&self) {
        self.call("quit", Value::Null);
    }
}
