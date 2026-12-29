//! GarlicTransfer: starts the window and hands every command of the
//! interface to garlic-core.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod remote;
mod close;
mod places;
#[cfg(feature = "portable")]
mod portable;
mod preferences;
mod shell;
mod window;

use garlic_core::app::App;
use garlic_core::host::Host;
use serde_json::{json, Value};
use shell::Shell;
use std::sync::Arc;
use tauri::ipc::Channel;
use tauri::{DragDropEvent, Manager, State, WindowEvent};

/// Every command of the interface: `call("transfer:download", [options])`.
#[tauri::command]
async fn call(app: State<'_, Arc<App>>, command: String, args: Vec<Value>) -> Result<Value, String> {
    let app = app.inner().clone();
    // Its own thread: a command can wait for a dialog or for the PS5.
    let result = tauri::async_runtime::spawn_blocking(move || app.call(&command, &args)).await;
    result.map_err(|error| error.to_string())?.map_err(|error| error.message)
}

/// The interface is loaded: events go to it from now on.
#[tauri::command]
fn connect(app: State<Arc<App>>, shell: State<Arc<Shell>>, events: Channel<Value>) {
    if shell.connect(events) {
        app.ready();
    }
}

/// The skin and the language of the interface are there. With
/// GARLIC_SMOKE_TEST (build.yml) the app then closes: exit code 0.
#[tauri::command]
fn appearance_ready(app: tauri::AppHandle, shell: State<Arc<Shell>>) {
    shell.reveal();
    if std::env::var_os("GARLIC_SMOKE_TEST").is_some() {
        close::request(&app);
    }
}

/// The account names were saved (or not) before closing.
#[tauri::command]
fn flushed(shell: State<Arc<Shell>>, error: Option<String>) {
    shell.flushed(error);
}

/// The portable exe cannot install WebView2, which draws the window (the setup
/// can): says where to get it instead of closing without a word.
#[cfg(windows)]
fn needs_webview() -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{MessageBoxW, IDOK, MB_ICONINFORMATION, MB_OKCANCEL};
    if tauri::webview_version().is_ok() {
        return false;
    }
    let wide = |text: &str| text.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (title, text) = (wide(garlic_core::project::PRODUCT), wide("This app needs Microsoft Edge WebView2, which is missing on this PC.\n\nOK opens its download page at Microsoft."));
    // SAFETY: both texts end with a zero and outlive the call.
    if unsafe { MessageBoxW(std::ptr::null_mut(), text.as_ptr(), title.as_ptr(), MB_OKCANCEL | MB_ICONINFORMATION) } == IDOK {
        let _ = garlic_core::process::command("explorer.exe").arg("https://developer.microsoft.com/microsoft-edge/webview2/").spawn();
    }
    true
}

fn main() {
    #[cfg(windows)]
    if needs_webview() {
        return;
    }
    // WebKit shows an empty window with the NVIDIA driver without this.
    #[cfg(target_os = "linux")]
    if std::path::Path::new("/proc/driver/nvidia").exists() && std::env::var_os("WEBKIT_DISABLE_DMABUF_RENDERER").is_none() {
        std::env::set_var("WEBKIT_DISABLE_DMABUF_RENDERER", "1");
    }
    #[cfg(feature = "portable")]
    let unpacked = portable::unpack();
    #[cfg(not(feature = "portable"))]
    let unpacked = None;

    let result = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_opener::init())
        .register_asynchronous_uri_scheme_protocol("garlic-skin", |context, request, responder| {
            let app = context.app_handle().state::<Arc<App>>().inner().clone();
            std::thread::spawn(move || responder.respond(shell::skin_file(&app, &request)));
        })
        .invoke_handler(tauri::generate_handler![call, connect, appearance_ready, flushed, remote::start_remote_session,
    remote::stop_remote_session])
        .setup(move |tauri| {
            let handle = tauri.handle().clone();
            let shell = Arc::new(Shell::new(handle.clone()));
            let app = App::new(places::find(&handle, unpacked)?, shell.clone());
            tauri.manage(shell.clone());
            tauri.manage(app.clone());
            tauri.manage(remote::RemoteController::new());
            window::open(&handle, &app)?;
            shell.reveal_later();
            Ok(())
        })
        .on_window_event(|window, event| {
            if window.label() != window::MAIN {
                return;
            }
            match event {
                WindowEvent::CloseRequested { api, .. } => {
                    api.prevent_close();
                    let remote = window.state::<remote::RemoteController>();
                    tauri::async_runtime::block_on(remote.stop());
                    close::request(window.app_handle());
                }
                WindowEvent::DragDrop(drag) => {
                    let (kind, paths, at) = match drag {
                        DragDropEvent::Enter { paths, position } => ("dragenter", paths.as_slice(), *position),
                        DragDropEvent::Over { position } => ("dragover", &[][..], *position),
                        DragDropEvent::Drop { paths, position } => ("drop", paths.as_slice(), *position),
                        _ => ("dragleave", &[][..], Default::default()),
                    };
                    let detail = json!({ "type": kind, "paths": paths, "x": at.x, "y": at.y });
                    window.state::<Arc<Shell>>().emit("app:drag", detail);
                }
                WindowEvent::Moved(_) | WindowEvent::Resized(_) => window::moved(window.app_handle()),
                _ => {}
            }
        })
        .run(tauri::generate_context!());
    if let Err(error) = result {
        eprintln!("Could not start GarlicTransfer: {error}");
        std::process::exit(1);
    }
}

/// An event for the interface.
fn event(name: &str, detail: Value) -> Value {
    json!({ "name": name, "detail": detail })
}
