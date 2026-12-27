//! Lets the app run on Linux/macOS while developing.
use std::{fs, path::PathBuf};
use tauri::WebviewWindow;

pub fn fullscreen_app_in_front() -> bool {
    false
}

pub fn efficiency_mode(_: &WebviewWindow, _: bool, _: bool) {}

pub fn set_drawing(_: &WebviewWindow, _: bool) {}

pub fn open(url: &str) -> Result<(), String> {
    std::process::Command::new("xdg-open").arg(url).spawn().map(|_| ()).map_err(|e| e.to_string())
}

fn file() -> PathBuf {
    std::env::temp_dir().join("voisify-dev-token")
}

pub fn secret_get() -> Option<String> {
    fs::read_to_string(file()).ok()
}

pub fn secret_set(v: &str) -> Result<(), String> {
    fs::write(file(), v).map_err(|e| e.to_string())
}

pub fn secret_clear() {
    let _ = fs::remove_file(file());
}
