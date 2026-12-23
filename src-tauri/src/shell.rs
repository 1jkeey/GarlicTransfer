//! What garlic-core asks of the window: dialogs, links, notifications...
use crate::window::{self, MAIN};
use crate::{close, event};
use garlic_core::app::App;
use garlic_core::error::{Error, Result};
use garlic_core::host::{Host, Pick, Progress, Question};
use garlic_core::{garlic, skins};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Mutex;
use std::time::Duration;
use tauri::http::{header, Request, Response, StatusCode};
use tauri::ipc::Channel;
use tauri::window::{ProgressBarState, ProgressBarStatus};
use tauri::{AppHandle, Manager, Url, UserAttentionType, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};
use tauri_plugin_notification::NotificationExt;
use tauri_plugin_opener::OpenerExt;

const PRIORITY: &str = "garlicsaves";

pub struct Shell {
    app: AppHandle,
    events: Mutex<Option<Channel<Value>>>,
    connected: Mutex<bool>,
    flush: Mutex<Option<Sender<Option<String>>>>,
}

fn failed(error: impl ToString) -> Error {
    Error::new(error.to_string())
}

/// Tests of the whole app: the paths of a file answer the system windows.
fn prepared() -> Option<Vec<PathBuf>> {
    let file = std::env::var_os("GARLIC_TEST_ANSWERS").filter(|_| cfg!(debug_assertions))?;
    Some(std::fs::read_to_string(file).ok()?.lines().map(PathBuf::from).collect())
}

impl Shell {
    pub fn new(app: AppHandle) -> Self {
        Self { app, events: Mutex::default(), connected: Mutex::default(), flush: Mutex::default() }
    }

    /// true the first time (and not after the interface is loaded again).
    pub fn connect(&self, events: Channel<Value>) -> bool {
        *self.events.lock().unwrap() = Some(events);
        !std::mem::replace(&mut *self.connected.lock().unwrap(), true)
    }

    pub fn connected(&self) -> bool {
        self.events.lock().unwrap().is_some()
    }

    pub fn main(&self) -> Result<WebviewWindow> {
        self.app.get_webview_window(MAIN).ok_or_else(|| Error::new("The window is closed."))
    }

    /// The window is shown once its skin and language are there.
    pub fn reveal(&self) {
        if let Ok(window) = self.main() {
            if !window.is_visible().unwrap_or(false) {
                window::show(&window);
            }
        }
    }

    /// Shown anyway when the interface cannot say it is ready.
    pub fn reveal_later(self: &std::sync::Arc<Self>) {
        let shell = self.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(10));
            shell.reveal();
        });
    }

    /// Asks the interface to save the account names being typed.
    pub fn flush(&self) -> Receiver<Option<String>> {
        let (sender, answer) = channel();
        *self.flush.lock().unwrap() = Some(sender);
        self.emit("accounts:flush", Value::Null);
        answer
    }

    pub fn flushed(&self, error: Option<String>) {
        if let Some(sender) = self.flush.lock().unwrap().take() {
            let _ = sender.send(error);
        }
    }
}

impl Host for Shell {
    fn emit(&self, channel: &str, detail: Value) {
        if let Some(events) = &*self.events.lock().unwrap() {
            let _ = events.send(event(channel, detail));
        }
    }

    fn open_files(&self, pick: Pick) -> Vec<PathBuf> {
        if let Some(prepared) = prepared() {
            return prepared;
        }
        let mut dialog = self.app.dialog().file();
        if let Ok(window) = self.main() {
            dialog = dialog.set_parent(&window);
        }
        if !pick.title.is_empty() {
            dialog = dialog.set_title(&pick.title);
        }
        if let Some(start) = &pick.start {
            dialog = dialog.set_directory(start);
        }
        for (name, extensions) in &pick.filters {
            dialog = dialog.add_filter(name, if extensions.is_empty() { &["*"] } else { extensions });
        }
        let found = match (pick.folder, pick.multiple) {
            (true, _) => dialog.blocking_pick_folder().map(|folder| vec![folder]),
            (_, true) => dialog.blocking_pick_files(),
            _ => dialog.blocking_pick_file().map(|file| vec![file]),
        };
        found.unwrap_or_default().into_iter().filter_map(|path| path.into_path().ok()).collect()
    }

    fn save_file(&self, start: &Path, (name, extensions): (String, Vec<&'static str>)) -> Option<PathBuf> {
        if let Some(prepared) = prepared() {
            return prepared.into_iter().next();
        }
        let mut dialog = self.app.dialog().file().add_filter(name, if extensions.is_empty() { &["*"] } else { &extensions });
        if let Ok(window) = self.main() {
            dialog = dialog.set_parent(&window);
        }
        if let Some(folder) = start.parent().filter(|folder| folder.is_dir()) {
            dialog = dialog.set_directory(folder);
        }
        if let Some(file) = start.file_name() {
            dialog = dialog.set_file_name(file.to_string_lossy());
        }
        let chosen = dialog.blocking_save_file()?.into_path().ok()?;
        // Some systems leave out the extension of the chosen kind.
        match extensions.first() {
            Some(extension) if chosen.extension().is_none() => Some(chosen.with_extension(extension)),
            _ => Some(chosen),
        }
    }

    fn ask(&self, question: Question) -> bool {
        if prepared().is_some() {
            return true;
        }
        let text = if question.detail.is_empty() { question.message } else { format!("{}\n\n{}", question.message, question.detail) };
        let kind = match question.kind { "error" => MessageDialogKind::Error, "warning" => MessageDialogKind::Warning, _ => MessageDialogKind::Info };
        let buttons = if question.cancel.is_empty() { MessageDialogButtons::OkCustom(question.accept) } else { MessageDialogButtons::OkCancelCustom(question.accept, question.cancel) };
        let mut dialog = self.app.dialog().message(text).title(question.title).kind(kind).buttons(buttons);
        if let Ok(window) = self.main() {
            dialog = dialog.parent(&window);
        }
        dialog.blocking_show()
    }

    fn open_link(&self, address: &str) -> Result<()> {
        self.app.opener().open_url(address, None::<&str>).map_err(failed)
    }

    fn open_path(&self, path: &Path) -> Result<()> {
        self.app.opener().open_path(path.to_string_lossy(), None::<&str>).map_err(failed)
    }

    fn show_in_folder(&self, path: &Path) {
        let _ = self.app.opener().reveal_item_in_dir(path);
    }

    fn notify(&self, title: &str, body: &str) {
        let _ = self.app.notification().builder().title(title).body(body).show();
    }

    fn progress(&self, progress: Progress) {
        let (status, value) = match progress {
            Progress::None => (ProgressBarStatus::None, None),
            Progress::Unknown => (ProgressBarStatus::Indeterminate, None),
            Progress::At(part) => (ProgressBarStatus::Normal, Some((part.clamp(0.0, 1.0) * 100.0) as u64)),
            Progress::Failed => (ProgressBarStatus::Error, Some(100)),
        };
        if let Ok(window) = self.main() {
            let _ = window.set_progress_bar(ProgressBarState { status: Some(status), progress: value });
        }
    }

    fn focused(&self) -> bool {
        self.main().is_ok_and(|window| window.is_focused().unwrap_or(false))
    }

    fn hidden(&self) -> bool {
        self.main().is_ok_and(|window| window.is_minimized().unwrap_or(false) || !window.is_visible().unwrap_or(true))
    }

    fn attention(&self) {
        if let Ok(window) = self.main() {
            let _ = window.request_user_attention(Some(UserAttentionType::Informational));
        }
    }

    fn reload(&self, language: &str, page: &str) -> Result<()> {
        let window = self.main()?;
        let mut address = window.url().map_err(failed)?;
        let privacy = self.app.state::<std::sync::Arc<App>>().load()["youtubeMode"] == true;
        address.set_query(Some(&window::query(language, page, privacy)));
        *self.events.lock().unwrap() = None;
        window.navigate(address).map_err(failed)
    }

    fn priority_window(&self, address: &str, server: &str, proxy: &str) -> Result<()> {
        let address: Url = address.parse().map_err(failed)?;
        if let Some(window) = self.app.get_webview_window(PRIORITY) {
            window.navigate(address).map_err(failed)?;
            let _ = window.set_focus();
            return wait_closed(&window);
        }
        let (server, app) = (server.to_string(), self.app.clone());
        // Another site opens in the browser of the person.
        let allowed = move |address: &Url| {
            let allowed = garlic::priority_allows(address.as_str(), &server);
            if !allowed && address.scheme() == "https" {
                let _ = app.opener().open_url(address.as_str(), None::<&str>);
            }
            allowed || address.as_str() == "about:blank"
        };
        let (opens, app) = (allowed.clone(), self.app.clone());
        let mut window = WebviewWindowBuilder::new(&self.app, PRIORITY, WebviewUrl::External(address))
            .title("GarlicSaves").inner_size(1040.0, 780.0).min_inner_size(420.0, 480.0)
            .data_directory(self.app.path().app_local_data_dir().map_err(failed)?.join("garlicsaves"))
            .on_navigation(allowed)
            .on_new_window(move |address, _| {
                if opens(&address) {
                    if let Some(window) = app.get_webview_window(PRIORITY) {
                        let _ = window.navigate(address);
                    }
                }
                tauri::webview::NewWindowResponse::Deny
            });
        if !proxy.is_empty() {
            window = window.proxy_url(proxy.parse().map_err(failed)?);
        }
        if let Ok(main) = self.main() {
            window = window.parent(&main).map_err(failed)?;
        }
        wait_closed(&window.build().map_err(failed)?)
    }

    fn quit(&self) {
        close::request(&self.app);
    }
}

fn wait_closed(window: &WebviewWindow) -> Result<()> {
    let (sender, closed) = channel();
    window.on_window_event(move |event| if matches!(event, WindowEvent::Destroyed) {
        let _ = sender.send(());
    });
    let _ = closed.recv();
    Ok(())
}

/// A file of a skin: garlic-skin://localhost/<skin>/<file>
pub fn skin_file(app: &App, request: &Request<Vec<u8>>) -> Response<Vec<u8>> {
    let found = skins::theme_file(&app.places.resources.join("data/skins"), &app.places.skins, request.uri().path());
    let (status, kind, data) = match found {
        Ok((kind, data)) => (StatusCode::OK, kind, data),
        Err(_) => (StatusCode::NOT_FOUND, "text/plain", b"Skin asset unavailable".to_vec()),
    };
    Response::builder().status(status).header(header::CONTENT_TYPE, kind).header(header::CACHE_CONTROL, "no-cache").header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")
        .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff").header(header::CONTENT_SECURITY_POLICY, "default-src 'none'; img-src garlic-skin: http://garlic-skin.localhost data:")
        .body(data).unwrap_or_default()
}

/// What the page knows before its first script: see src/bridge.ts.
pub fn start(preferences: Option<Value>) -> String {
    let platform = match std::env::consts::OS { "windows" => "win32", "macos" => "darwin", other => other };
    format!("window.garlicStart = {};", json!({ "platform": platform, "skins": skins::ADDRESS, "preferences": preferences }))
}
