//! Lets the app run on Linux while developing and testing.
use std::{fs, path::PathBuf, process::{Child, Command}};
pub fn fullscreen_app_in_front() -> bool { false }
pub fn efficiency_mode(_: bool) {}
pub fn wait_for_refresh() { std::thread::sleep(std::time::Duration::from_millis(8)) }
pub fn autostart(_: bool) {}
pub fn background(_: &mut std::process::Command, _: bool) {}
pub fn adopt(_: &Child) {}
pub fn open(url: &str) -> Result<(), String> { Command::new("xdg-open").arg(url).spawn().map(|_| ()).map_err(|e| e.to_string()) }
fn file() -> PathBuf { crate::store::dir().join("dev-token") }
pub fn secret_get() -> Option<String> { fs::read_to_string(file()).ok() }
pub fn secret_set(v: &str) -> Result<(), String> { fs::write(file(), v).map_err(|e| e.to_string()) }
pub fn secret_clear() { let _ = fs::remove_file(file()); }
pub fn trim() { extern "C" { fn malloc_trim(pad: usize) -> i32; } unsafe { malloc_trim(0); } }
pub fn zone() -> i64 { 0 }
pub fn memory() -> u64 { std::fs::read_to_string("/proc/self/smaps_rollup").ok().map_or(0, |t| t.lines().filter(|l| l.starts_with("Private_")).filter_map(|l| l.split_whitespace().nth(1)?.parse::<u64>().ok()).sum::<u64>() * 1024) }
pub fn rest() { trim(); }
pub fn autostarts() -> bool { false }
pub fn dress(_: isize, _: bool) {}
pub fn float(_: isize, _: &[u32], _: usize) -> bool { false }
pub fn rest_player(_: u32) {}
