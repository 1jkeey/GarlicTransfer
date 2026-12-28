//! Temporary files: everything of one launch is in one folder, removed when
//! the app closes; what an earlier launch left is removed at the next start.
use crate::error::Result;
use crate::files;
use crate::js::Js;
use crate::project::PRODUCT;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

const HOUR: f64 = 3_600_000.0;
const OLD: f64 = 6.0 * HOUR;
const VERY_OLD: f64 = 72.0 * HOUR;

pub struct Temp {
    base: PathBuf,
    app: PathBuf,
    pub root: PathBuf,
    created: AtomicBool,
}

fn alive(pid: f64) -> bool {
    if pid.is_nan() || pid <= 0.0 {
        return false;
    }
    #[cfg(unix)]
    {
        let result = unsafe { libc::kill(pid as i32, 0) };
        result == 0 || std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
    }
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ACCESS_DENIED};
        use windows_sys::Win32::System::Threading::{GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid as u32);
        if process.is_null() {
            return GetLastError() == ERROR_ACCESS_DENIED;
        }
        let mut code = 0;
        GetExitCodeProcess(process, &mut code);
        CloseHandle(process);
        code == 259 // still active
    }
}

fn age(path: &Path) -> f64 {
    files::stat(path).map_or(0.0, |stat| files::now() - files::modified(&stat))
}

impl Temp {
    pub fn new(base: PathBuf) -> Self {
        let app = base.join(PRODUCT);
        let root = app.join(format!("session-{}-{:x}", std::process::id(), files::now() as u64));
        Self { base, app, root, created: AtomicBool::new(false) }
    }

    pub fn ensure(&self) -> Result<&Path> {
        if !self.created.load(Ordering::Acquire) || !self.root.exists() {
            files::make_private_folder(&self.root)?;
            let owner = json!({ "pid": std::process::id(), "started": files::now() });
            files::write_private(&self.root.join("owner.json"), owner.to_string().as_bytes())?;
            self.created.store(true, Ordering::Release);
        }
        Ok(&self.root)
    }

    pub fn folder(&self, name: &str) -> Result<PathBuf> {
        let folder = self.ensure()?.join(name);
        files::make_private_folder(&folder)?;
        Ok(folder)
    }

    pub fn update_folder(&self) -> PathBuf {
        self.app.join("update")
    }

    fn leftovers(&self) -> Vec<PathBuf> {
        let mut found = Vec::new();
        for entry in files::entries(&self.app).unwrap_or_default() {
            if entry.path == self.root {
                continue;
            }
            let left = entry.link || if entry.name.starts_with("session-") {
                match files::json(entry.path.join("owner.json")) {
                    Ok(owner) => !alive(owner.key("pid").number()) || files::now() - owner.key("started").number() > VERY_OLD,
                    Err(_) => age(&entry.path) > OLD,
                }
            } else {
                entry.name == "update" && age(&entry.path) > VERY_OLD
            };
            if left {
                found.push(entry.path);
            }
        }
        for entry in files::entries(&self.base).unwrap_or_default() {
            let ours = ["garlic-upload-", "garlic-download-session-", "garlic-pairing-"].iter().any(|start| entry.name.starts_with(start));
            if ours && entry.folder && age(&entry.path) > OLD {
                found.push(entry.path);
            }
        }
        found
    }

    pub fn sweep(&self) -> Value {
        let (mut removed, mut bytes) = (0, 0);
        for path in self.leftovers() {
            let size = files::folder_size(&path);
            if files::remove_tree(&path).is_ok() {
                removed += 1;
                bytes += size;
            }
        }
        json!({ "removed": removed, "bytes": bytes })
    }

    pub fn usage(&self) -> Value {
        let leftovers = self.leftovers();
        json!({ "session": files::folder_size(&self.root), "folders": leftovers.len(), "folder": files::text(&self.app),
            "leftovers": leftovers.iter().map(|path| files::folder_size(path)).sum::<u64>() })
    }

    pub fn close(&self) {
        self.created.store(false, Ordering::Release);
        let _ = files::remove_tree(&self.root);
    }
}

/// Removes the .part files of a stopped download; returns how many.
pub fn remove_partial(root: &Path, depth: usize) -> usize {
    if depth > 8 {
        return 0;
    }
    files::entries(root).unwrap_or_default().iter().map(|entry| {
        if entry.folder {
            remove_partial(&entry.path, depth + 1)
        } else {
            usize::from(entry.file && entry.name.ends_with(".part") && std::fs::remove_file(&entry.path).is_ok())
        }
    }).sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn removes_only_what_nobody_uses() {
        let base = files::temporary_folder(&std::env::temp_dir(), "garlic-temp-").unwrap();
        let temp = Temp::new(base.clone());
        temp.folder("downloads").unwrap();
        let app = base.join(PRODUCT);
        for (name, pid) in [("session-dead", 999_999_999), ("session-alive", std::process::id())] {
            std::fs::create_dir_all(app.join(name)).unwrap();
            std::fs::write(app.join(name).join("owner.json"), json!({ "pid": pid, "started": files::now() }).to_string()).unwrap();
        }
        assert_eq!(temp.usage()["folders"], 1);
        assert_eq!(temp.sweep()["removed"], 1);
        assert!(app.join("session-alive").exists() && temp.root.exists());
        temp.close();
        assert!(!temp.root.exists());
        files::remove_tree(&base).unwrap();
    }
}
