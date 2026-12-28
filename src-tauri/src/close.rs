//! Closing: the names being typed are saved first, then the PS5 helper, the
//! transfer and the temporary files are cleaned up, then the app ends.
use crate::shell::Shell;
use crate::window;
use garlic_core::app::App;
use garlic_core::host::{Host, Question};
use garlic_core::i18n::t;
use garlic_core::project;
use serde_json::Value;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tauri::{AppHandle, Manager};

static CLOSING: AtomicBool = AtomicBool::new(false);

pub fn request(handle: &AppHandle) {
    if CLOSING.swap(true, Ordering::SeqCst) {
        return;
    }
    let handle = handle.clone();
    std::thread::spawn(move || {
        let (app, shell) = (handle.state::<Arc<App>>().inner().clone(), handle.state::<Arc<Shell>>().inner().clone());
        if shell.connected() && !names_saved(&shell) {
            shell.emit("accounts:close-cancelled", Value::Null);
            CLOSING.store(false, Ordering::SeqCst);
            return;
        }
        window::save(&handle);
        app.close();
        handle.exit(0);
    });
}

/// false to stay open: a name could not be saved, and the person wants to correct it.
fn names_saved(shell: &Shell) -> bool {
    let error = match shell.flush().recv_timeout(Duration::from_secs(15)) {
        Ok(None) => return true,
        Ok(Some(error)) if !error.is_empty() => error,
        Ok(Some(_)) => "Keep editing to correct the names or retry saving.".into(),
        Err(_) => "Timed out saving account names. The app is still open.".into(),
    };
    shell.ask(Question { kind: "error", title: project::PRODUCT.into(), message: t("Could not save account names."), detail: t(&error),
        cancel: t("Keep editing"), accept: t("Discard unsaved names and close") })
}
