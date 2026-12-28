//! The main window: its size and place from the last start.
use crate::{preferences, shell};
use garlic_core::app::App;
use garlic_core::{files, i18n, project};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::window::Color;
use tauri::{AppHandle, Manager, Monitor, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

pub const MAIN: &str = "main";
const SMALLEST: (f64, f64) = (1000.0, 680.0);

/// Logical pixels, as in the versions made with Electron.
#[derive(Clone, Copy)]
struct Shape { x: Option<f64>, y: Option<f64>, width: f64, height: f64, maximized: bool }

static SHAPE: Mutex<Shape> = Mutex::new(Shape { x: None, y: None, width: 1380.0, height: 900.0, maximized: false });
static WAITING: AtomicBool = AtomicBool::new(false);

pub fn query(language: &str, page: &str, privacy: bool) -> String {
    let page = if page.is_empty() { String::new() } else { format!("&page={page}") };
    format!("language={language}{page}&youtubeMode={}", u8::from(privacy))
}

fn file(handle: &AppHandle) -> PathBuf {
    handle.state::<Arc<App>>().places.data.join("window-state.json")
}

/// (left, top, width, height) of a screen, without its scale.
fn area(monitor: &Monitor) -> (f64, f64, f64, f64) {
    let (area, scale) = (monitor.work_area(), monitor.scale_factor());
    (area.position.x as f64 / scale, area.position.y as f64 / scale, f64::from(area.size.width) / scale, f64::from(area.size.height) / scale)
}

fn read(saved: &Value, screens: &[(f64, f64, f64, f64)]) -> Shape {
    let whole = |name: &str| saved[name].as_f64().filter(|value| value.abs() < 100_000.0).map(f64::round);
    let largest = screens.iter().copied().max_by(|a, b| (a.2 * a.3).total_cmp(&(b.2 * b.3)));
    let fit = |wanted: f64, smallest: f64, screen: Option<f64>| screen.map_or(wanted, |screen| wanted.min(screen)).max(smallest);
    let width = fit(whole("width").unwrap_or(1380.0), SMALLEST.0, largest.map(|screen| screen.2));
    let height = fit(whole("height").unwrap_or(900.0), SMALLEST.1, largest.map(|screen| screen.3));
    // On a screen that is still there, with enough of its title to move it.
    let shown = |x: f64, y: f64| screens.iter().any(|(left, top, wide, high)| (x + width).min(left + wide) - x.max(*left) >= 120.0 && y >= *top && y < top + high - 40.0);
    let place = whole("x").zip(whole("y")).filter(|(x, y)| shown(*x, *y));
    Shape { x: place.map(|place| place.0), y: place.map(|place| place.1), width, height, maximized: saved["maximized"] == true }
}

pub fn open(handle: &AppHandle, app: &App) -> tauri::Result<()> {
    let screens: Vec<_> = handle.available_monitors().unwrap_or_default().iter().map(area).collect();
    let shape = read(&files::json(file(handle)).unwrap_or_default(), &screens);
    *SHAPE.lock().unwrap() = shape;
    let page = format!("index.html?{}", query(&i18n::language(), "", app.load()["youtubeMode"] == true));
    let mut window = WebviewWindowBuilder::new(handle, MAIN, WebviewUrl::App(page.into()))
        .title(project::PRODUCT).visible(false).background_color(Color(0x11, 0x15, 0x1b, 0xff))
        .inner_size(shape.width, shape.height).min_inner_size(SMALLEST.0, SMALLEST.1).zoom_hotkeys_enabled(true)
        .initialization_script(shell::start(preferences::import(&app.places.data)))
        // The interface never leaves its own page; links open in the browser.
        .on_navigation(|address| matches!(address.scheme(), "tauri" | "http" | "https") && address.host_str().is_some_and(|host| host == "localhost" || host == "tauri.localhost"));
    window = match shape.x.zip(shape.y) { Some((x, y)) => window.position(x, y), None => window.center() };
    window.build().map(drop)
}

pub fn show(window: &WebviewWindow) {
    let _ = window.show();
    if SHAPE.lock().unwrap().maximized {
        let _ = window.maximize();
    }
    let _ = window.set_focus();
}

/// Kept a second after the last move, and when the app closes.
pub fn moved(handle: &AppHandle) {
    if WAITING.swap(true, Ordering::SeqCst) {
        return;
    }
    let handle = handle.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(1));
        WAITING.store(false, Ordering::SeqCst);
        save(&handle);
    });
}

pub fn save(handle: &AppHandle) {
    let Some(window) = handle.get_webview_window(MAIN).filter(|window| window.is_visible().unwrap_or(false)) else { return };
    let mut shape = *SHAPE.lock().unwrap();
    let state = |state: tauri::Result<bool>| state.unwrap_or(false);
    shape.maximized = state(window.is_maximized());
    if !shape.maximized && !state(window.is_minimized()) && !state(window.is_fullscreen()) {
        if let (Ok(scale), Ok(place), Ok(size)) = (window.scale_factor(), window.outer_position(), window.inner_size()) {
            let (place, size) = (place.to_logical::<f64>(scale), size.to_logical::<f64>(scale));
            (shape.x, shape.y, shape.width, shape.height) = (Some(place.x), Some(place.y), size.width, size.height);
        }
    }
    *SHAPE.lock().unwrap() = shape;
    let text = json!({ "x": shape.x, "y": shape.y, "width": shape.width, "height": shape.height, "maximized": shape.maximized });
    let _ = files::write_atomic(&file(handle), format!("{text}\n").as_bytes());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_comes_back_where_it_was_if_its_screen_is_there() {
        let screens = [(0.0, 0.0, 1920.0, 1040.0)];
        let saved = json!({ "x": 100, "y": 50, "width": 1500, "height": 950, "maximized": true });
        let shape = read(&saved, &screens);
        assert_eq!((shape.x, shape.width, shape.maximized), (Some(100.0), 1500.0, true));
        assert_eq!(read(&json!({ "x": 5000, "y": 50 }), &screens).x, None);
        assert_eq!(read(&json!({ "width": 9000 }), &screens).width, 1920.0);
        assert_eq!(read(&Value::Null, &[]).height, 900.0);
    }
}
