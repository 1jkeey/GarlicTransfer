fn main() {
    // Only the main window may use these commands (capabilities/main.json).
    let commands = tauri_build::AppManifest::new().commands(&["call", "connect", "appearance_ready", "flushed", "start_remote_session", "stop_remote_session"]);
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(commands)).expect("the Tauri project is valid");
}
