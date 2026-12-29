use axum::{
    extract::{Query, State},
    http::StatusCode,
    response::{Html, IntoResponse, Json},
    routing::{get, post},
    Router,
};
use garlic_core::app::App;
use local_ip_address::{list_afinet_netifas, local_ip};
use rand::{distributions::Alphanumeric, Rng};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    fs,
    net::IpAddr,
    path::Path,
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::{
    net::TcpListener,
    sync::{oneshot, Mutex},
};

#[derive(Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct RemoteInitPayload {
    #[serde(default)]
    pub upload_options: Value,
}

#[derive(Clone)]
struct RemoteState {
    token: String,
    started_at: Instant,
    expires_sec: u64,
    fallback_options: Arc<Mutex<Value>>,
    shutdown_tx: Arc<Mutex<Option<oneshot::Sender<()>>>>,
    app: Arc<App>,
}

#[derive(Deserialize)]
struct AuthQuery {
    token: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ActionBody {
    entry_id: Option<String>,
    host_id: Option<String>,
    client_host: Option<String>,
    system_version: Option<String>,
    user_id: Option<String>,
    user_name: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteSessionInfo {
    pub url: String,
    pub ip: String,
    pub expires_in_sec: u64,
}

pub struct RemoteController {
    pub shutdown_tx: Arc<Mutex<Option<Arc<Mutex<Option<oneshot::Sender<()>>>>>>>,
}

impl RemoteController {
    pub fn new() -> Self {
        Self {
            shutdown_tx: Arc::new(Mutex::new(None)),
        }
    }

    pub async fn stop(&self) {
        if let Some(arc_tx) = self.shutdown_tx.lock().await.take() {
            if let Some(tx) = arc_tx.lock().await.take() {
                let _ = tx.send(());
            }
        }
    }
}

fn find_best_lan_ip() -> Result<IpAddr, String> {
    let bad = [
        "radmin", "zerotier", "hamachi", "tailscale", "vmware", "virtualbox",
        "vbox", "vethernet", "wsl", "docker", "loopback", "tunnel", "wireguard",
    ];
    if let Ok(ifas) = list_afinet_netifas() {
        let mut fallback_10: Option<IpAddr> = None;
        for (name, ip) in ifas {
            let IpAddr::V4(v4) = ip else { continue };
            if v4.is_loopback() || v4.is_link_local() {
                continue;
            }
            let lower = name.to_lowercase();
            if bad.iter().any(|b| lower.contains(b)) {
                continue;
            }
            let o = v4.octets();
            if o[0] == 192 && o[1] == 168 {
                return Ok(IpAddr::V4(v4));
            }
            if o[0] == 10 && fallback_10.is_none() {
                fallback_10 = Some(IpAddr::V4(v4));
            }
        }
        if let Some(ip) = fallback_10 {
            return Ok(ip);
        }
    }
    local_ip().map_err(|e| format!("Не удалось определить локальный IP: {e}"))
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> std::io::Result<()> {
    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let target = dst.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_dir_recursive(&entry.path(), &target)?;
        } else {
            fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

fn create_quick_backup(app: &App, entry_id: Option<&str>) -> Result<String, String> {
    let library = app.library().map_err(|e| e.message)?;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let backup_dir = library.root.join("Backups").join(format!("RemoteBackup-{stamp}"));
    if let Some(id) = entry_id.filter(|s| !s.trim().is_empty()) {
        let candidate = library.saves.join(id);
        if candidate.is_dir() {
            copy_dir_recursive(&candidate, &backup_dir.join(id)).map_err(|e| e.to_string())?;
            return Ok(backup_dir.display().to_string());
        }
    }
    if library.saves.is_dir() {
        copy_dir_recursive(&library.saves, &backup_dir).map_err(|e| e.to_string())?;
    }
    Ok(backup_dir.display().to_string())
}

#[tauri::command]
pub async fn start_remote_session(
    app: tauri::State<'_, Arc<App>>,
    controller: tauri::State<'_, RemoteController>,
    payload: Option<RemoteInitPayload>,
) -> Result<RemoteSessionInfo, String> {
    controller.stop().await;

    let ip = find_best_lan_ip()?;
    let token: String = rand::thread_rng()
        .sample_iter(&Alphanumeric)
        .take(18)
        .map(char::from)
        .collect();

    let listener = TcpListener::bind("0.0.0.0:0")
        .await
        .map_err(|e| format!("Ошибка открытия локального порта: {e}"))?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();

    let (tx, rx) = oneshot::channel::<()>();
    let tx_arc = Arc::new(Mutex::new(Some(tx)));
    *controller.shutdown_tx.lock().await = Some(tx_arc.clone());

    let expires_sec = 300;
    let state = RemoteState {
        token: token.clone(),
        started_at: Instant::now(),
        expires_sec,
        fallback_options: Arc::new(Mutex::new(payload.map(|p| p.upload_options).unwrap_or(Value::Null))),
        shutdown_tx: tx_arc.clone(),
        app: app.inner().clone(),
    };

    let router = Router::new()
        .route("/", get(serve_mobile_ui))
        .route("/api/state", get(get_state))
        .route("/api/discover", post(discover_ps5))
        .route("/api/backup", post(trigger_backup))
        .route("/api/push", post(trigger_push))
        .route("/api/progress", get(get_progress))
        .route("/api/close", post(close_now))
        .with_state(state);

    tokio::spawn(async move {
        let server = axum::serve(listener, router).with_graceful_shutdown(async {
            let _ = rx.await;
        });
        let _ = server.await;
    });

    let timeout_tx = tx_arc.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_secs(expires_sec)).await;
        if let Some(sender) = timeout_tx.lock().await.take() {
            let _ = sender.send(());
        }
    });

    Ok(RemoteSessionInfo {
        url: format!("http://{ip}:{port}/?token={token}"),
        ip: ip.to_string(),
        expires_in_sec: expires_sec,
    })
}

#[tauri::command]
pub async fn stop_remote_session(controller: tauri::State<'_, RemoteController>) -> Result<(), String> {
    controller.stop().await;
    Ok(())
}
async fn serve_mobile_ui(
    Query(auth): Query<AuthQuery>,
    State(state): State<RemoteState>,
) -> impl IntoResponse {
    if auth.token.as_deref() != Some(&state.token) {
        return (StatusCode::FORBIDDEN, Html("<h1>403 Доступ запрещен</h1>".to_string()));
    }
    (StatusCode::OK, Html(include_str!("remote.html").to_string()))
}

async fn get_state(
    Query(auth): Query<AuthQuery>,
    State(state): State<RemoteState>,
) -> impl IntoResponse {
    if auth.token.as_deref() != Some(&state.token) {
        return (StatusCode::FORBIDDEN, Json(json!({ "error": "forbidden" })));
    }
    let left = state.expires_sec.saturating_sub(state.started_at.elapsed().as_secs());
    let app = state.app.clone();
    let data = tauri::async_runtime::spawn_blocking(move || {
        let consoles = app.call("transfer:discover", &[json!({})]).unwrap_or(json!([]));
        let inv = app.storage_inventory().unwrap_or(json!({ "entries": [], "users": [] }));
        let accounts = app.accounts.state();
        json!({
            "consoles": consoles,
            "entries": inv["entries"],
            "users": inv["users"],
            "accounts": accounts["accounts"]
        })
    })
    .await
    .unwrap_or_default();

    (
        StatusCode::OK,
        Json(json!({
            "expiresInSec": left,
            "consoles": data["consoles"],
            "entries": data["entries"],
            "users": data["users"],
            "accounts": data["accounts"]
        })),
    )
}

async fn discover_ps5(
    Query(auth): Query<AuthQuery>,
    State(state): State<RemoteState>,
) -> impl IntoResponse {
    if auth.token.as_deref() != Some(&state.token) {
        return (StatusCode::FORBIDDEN, Json(json!({ "error": "forbidden" })));
    }
    let app = state.app.clone();
    let res = tauri::async_runtime::spawn_blocking(move || app.call("transfer:discover", &[json!({})]))
        .await
        .map_err(|e| e.to_string())
        .and_then(|r| r.map_err(|e| e.message));

    match res {
        Ok(consoles) => (StatusCode::OK, Json(json!({ "consoles": consoles }))),
        Err(error) => (StatusCode::BAD_REQUEST, Json(json!({ "error": error }))),
    }
}

async fn trigger_backup(
    Query(auth): Query<AuthQuery>,
    State(state): State<RemoteState>,
    Json(body): Json<ActionBody>,
) -> impl IntoResponse {
    if auth.token.as_deref() != Some(&state.token) {
        return (StatusCode::FORBIDDEN, Json(json!({ "error": "forbidden" })));
    }
    let app = state.app.clone();
    let entry_id = body.entry_id.clone();
    let res = tauri::async_runtime::spawn_blocking(move || {
        create_quick_backup(&app, entry_id.as_deref())
    })
    .await
    .map_err(|e| e.to_string())
    .and_then(|r| r);

    match res {
        Ok(path) => (StatusCode::OK, Json(json!({ "ok": true, "path": path }))),
        Err(error) => (StatusCode::BAD_REQUEST, Json(json!({ "error": error }))),
    }
}

async fn trigger_push(
    Query(auth): Query<AuthQuery>,
    State(state): State<RemoteState>,
    Json(body): Json<ActionBody>,
) -> impl IntoResponse {
    if auth.token.as_deref() != Some(&state.token) {
        return (StatusCode::FORBIDDEN, Json(json!({ "error": "forbidden" })));
    }

    let entry_id = body.entry_id.filter(|s| !s.trim().is_empty());
    let Some(id) = entry_id.clone() else {
        return (StatusCode::BAD_REQUEST, Json(json!({ "error": "Выберите сохранение из списка." })));
    };

    let app_prep = state.app.clone();
    let fallback = state.fallback_options.lock().await.clone();
    let prep = tauri::async_runtime::spawn_blocking(move || -> Result<Value, String> {
        let _ = create_quick_backup(&app_prep, Some(&id));
        let library = app_prep.library().map_err(|e| e.message)?;
        let settings = app_prep.load();

        let mut opts = if fallback.is_object() { fallback } else { json!({}) };
        opts["storage"] = json!(true);
        opts["libraryRoot"] = json!(library.root.to_string_lossy().to_string());
        opts["storageRoot"] = json!(library.saves.to_string_lossy().to_string());
        opts["assets"] = json!(library.saves.to_string_lossy().to_string());
        opts["output"] = json!(library.root.to_string_lossy().to_string());
        opts["entryIds"] = json!([id]);
        opts["useRemoteOracle"] = settings["useRemoteOracle"].clone();
        opts["serverUrl"] = settings["serverUrl"].clone();
        opts["workerKey"] = settings["workerKey"].clone();
        opts["proxyUrl"] = settings["proxyUrl"].clone();
        opts["oracleHost"] = settings["oracleHost"].clone();
        opts["oraclePort"] = settings["oraclePort"].clone();

        if let Some(h) = body.host_id.filter(|s| !s.is_empty()) {
            opts["hostId"] = json!(h);
        }
        if let Some(ip) = body.client_host.filter(|s| !s.is_empty()) {
            opts["clientHost"] = json!(ip);
        }
        if let Some(ver) = body.system_version.filter(|s| !s.is_empty()) {
            opts["systemVersion"] = json!(ver);
        }
        if let Some(uid) = body.user_id.filter(|s| !s.is_empty()) {
            opts["userId"] = json!(uid);
        }
        if let Some(uname) = body.user_name.filter(|s| !s.is_empty()) {
            opts["userName"] = json!(uname);
        }
        Ok(opts)
    })
    .await
    .map_err(|e| e.to_string())
    .and_then(|r| r);

    let opts = match prep {
        Ok(o) => o,
        Err(e) => return (StatusCode::BAD_REQUEST, Json(json!({ "error": e }))),
    };

    let app_upload = state.app.clone();
    let res = tauri::async_runtime::spawn_blocking(move || app_upload.call("transfer:upload", &[opts]))
        .await
        .map_err(|e| e.to_string())
        .and_then(|r| r.map_err(|e| e.message));

    match res {
        Ok(_) => (StatusCode::OK, Json(json!({ "ok": true }))),
        Err(error) => (StatusCode::BAD_REQUEST, Json(json!({ "error": error }))),
    }
}

async fn get_progress(
    Query(auth): Query<AuthQuery>,
    State(state): State<RemoteState>,
) -> impl IntoResponse {
    if auth.token.as_deref() != Some(&state.token) {
        return (StatusCode::FORBIDDEN, Json(json!({ "error": "forbidden" })));
    }
    let active = state.app.idle().is_err();
    let msg = if active {
        "Идёт отправка сохранения на PS5... Подтвердите перенос на экране консоли.".to_string()
    } else {
        "Передача завершена!".to_string()
    };
    (StatusCode::OK, Json(json!({ "active": active, "message": msg })))
}

async fn close_now(
    Query(auth): Query<AuthQuery>,
    State(state): State<RemoteState>,
) -> impl IntoResponse {
    if auth.token.as_deref() != Some(&state.token) {
        return StatusCode::FORBIDDEN;
    }
    if let Some(sender) = state.shutdown_tx.lock().await.take() {
        let _ = sender.send(());
    }
    StatusCode::OK
}
