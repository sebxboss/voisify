#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod login;
#[cfg_attr(windows, path = "os_windows.rs")]
#[cfg_attr(not(windows), path = "os_stub.rs")]
mod os;

use std::{
    sync::{
        atomic::{AtomicBool, Ordering::Relaxed},
        Mutex,
    },
    time::{Duration, Instant},
};
use tauri::{
    menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Emitter, Manager, RunEvent, State, WebviewWindow, WebviewWindowBuilder, WindowEvent, Wry,
};

/// The page is the player. This is what the native side needs to know about it.
#[derive(Default)]
struct Shared {
    close_to_tray: AtomicBool,
    minimized: AtomicBool,
    /// Closed to the tray with a song loaded: the page lives on without a window.
    hidden: AtomicBool,
    /// The page has a song loaded, and it is playing right now.
    loaded: AtomicBool,
    playing: AtomicBool,
    /// A tray button pressed while there was no page to answer it.
    pending: Mutex<Option<String>>,
    /// None until the page has restored the saved choice.
    gaming: Mutex<Option<bool>>,
    gaming_item: Mutex<Option<CheckMenuItem<Wry>>>,
}

#[tauri::command]
fn set_close_to_tray(s: State<Shared>, on: bool) {
    s.close_to_tray.store(on, Relaxed);
}

#[tauri::command]
fn gaming_state(s: State<Shared>) -> Option<bool> {
    *s.gaming.lock().unwrap()
}

#[tauri::command]
fn set_gaming(window: WebviewWindow, s: State<Shared>, on: bool) {
    *s.gaming.lock().unwrap() = Some(on);
    if let Some(item) = &*s.gaming_item.lock().unwrap() {
        let _ = item.set_checked(on);
    }
    slow_down(&window, &s);
}

/// Gaming Mode gives the CPU to the game, but never at the price of stuttering music.
fn slow_down(window: &WebviewWindow, s: &Shared) {
    let idle_in_game = s.gaming.lock().unwrap().unwrap_or(false) && !s.playing.load(Relaxed);
    // Nobody looks at a hidden window: the browser engine may drop everything it only keeps for drawing.
    let unseen = s.hidden.load(Relaxed) || s.minimized.load(Relaxed);
    os::efficiency_mode(window, idle_in_game, idle_in_game || unseen);
}

#[tauri::command]
fn pending_action(s: State<Shared>) -> Option<String> {
    s.pending.lock().unwrap().take()
}

#[tauri::command]
fn player_here(window: WebviewWindow, s: State<Shared>, title: Option<String>, playing: bool) {
    s.loaded.store(title.is_some(), Relaxed);
    if s.playing.swap(playing, Relaxed) != playing {
        slow_down(&window, &s);
    }
    tooltip(window.app_handle(), title);
}

fn tooltip(app: &AppHandle, text: Option<String>) {
    if let Some(tray) = app.tray_by_id("main") {
        // Windows cuts tray tooltips at 127 UTF-16 units
        let _ = tray.set_tooltip(Some(text.map_or("VOISIFY".into(), |t| t.chars().take(60).collect::<String>())));
    }
}

/// Tray buttons go to the page. If it was unloaded, it opens again and carries on.
fn control(app: &AppHandle, action: &str) {
    if app.get_webview_window("main").is_some() {
        let _ = app.emit("control", action);
    } else {
        *app.state::<Shared>().pending.lock().unwrap() = Some(action.into());
        show(app);
    }
}

/// Every three seconds: does a fullscreen game want the PC, and has a page without a window been silent for long enough?
fn watch(app: AppHandle) {
    let (mut fullscreen, mut silent) = (false, Instant::now());
    loop {
        std::thread::sleep(Duration::from_secs(3));
        let now = os::fullscreen_app_in_front();
        if now != fullscreen {
            fullscreen = now;
            let _ = app.emit("fullscreen", now);
        }
        let s = app.state::<Shared>();
        if !s.hidden.load(Relaxed) || s.playing.load(Relaxed) {
            silent = Instant::now();
        } else if silent.elapsed() > UNLOAD_AFTER {
            s.hidden.store(false, Relaxed);
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.destroy();
            }
        }
    }
}
const UNLOAD_AFTER: Duration = Duration::from_secs(if cfg!(debug_assertions) { 6 } else { 600 });

#[tauri::command]
fn open_link(url: String) -> Result<(), String> {
    // Only the pages needed to sign in; music never leaves the app.
    let ok = ["https://developer.spotify.com/", "https://accounts.spotify.com/login"];
    if !ok.iter().any(|p| url.starts_with(p)) || url.contains(['"', ' ']) {
        return Err("blocked link".into());
    }
    os::open(&url)
}

#[tauri::command]
fn secret_get() -> Option<String> {
    os::secret_get()
}

#[tauri::command]
fn secret_set(value: String) -> Result<(), String> {
    os::secret_set(&value)
}

#[tauri::command]
fn secret_clear() {
    os::secret_clear()
}

/// Without site isolation Spotify's hidden player shares one process with the interface. Both only ever load Spotify and our own files.
const BROWSER: &str = "--js-flags=--expose-gc --disable-site-isolation-trials --enable-smooth-scrolling --autoplay-policy=no-user-gesture-required \
    --disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection,IntensiveWakeUpThrottling,SpareRendererForSitePerProcess,IsolateOrigins,site-per-process";

fn saver_file(app: &AppHandle) -> Option<std::path::PathBuf> {
    app.path().app_local_data_dir().ok().map(|d| d.join("memory-saver"))
}

/// A file, because the browser engine takes this choice only when it starts, before any page can be asked.
#[tauri::command]
fn memory_saver(app: AppHandle) -> bool {
    saver_file(&app).is_some_and(|f| f.exists())
}

#[tauri::command]
fn set_memory_saver(app: AppHandle, on: bool) -> Result<(), String> {
    let f = saver_file(&app).ok_or("no data folder")?;
    let done = if on {
        std::fs::create_dir_all(f.parent().unwrap()).and_then(|_| std::fs::write(&f, ""))
    } else {
        std::fs::remove_file(&f)
    };
    done.map_err(|e| e.to_string())?;
    app.restart();
}

fn build_window(app: &AppHandle) -> tauri::Result<WebviewWindow> {
    let gpu = if memory_saver(app.clone()) { " --disable-gpu" } else { "" };
    let cfg = &app.config().app.windows[0];
    WebviewWindowBuilder::from_config(app, cfg)?.additional_browser_args(&format!("{BROWSER}{gpu}")).build()
}

fn show(app: &AppHandle) {
    let s = app.state::<Shared>();
    if let Some(w) = app.get_webview_window("main") {
        if s.hidden.swap(false, Relaxed) {
            os::set_drawing(&w, true);
            slow_down(&w, &s);
        }
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
        return;
    }
    s.minimized.store(false, Relaxed);
    // Building a webview inside an event handler deadlocks on Windows, hence the thread.
    let app = app.clone();
    std::thread::spawn(move || {
        if let Ok(w) = build_window(&app) {
            let _ = w.set_focus();
        }
    });
}

fn build_tray(app: &AppHandle) -> tauri::Result<()> {
    let item = |id: &str, text: &str| MenuItem::with_id(app, id, text, true, None::<&str>);
    let gaming = CheckMenuItem::with_id(app, "gaming", "Gaming Mode", true, false, None::<&str>)?;
    let menu = Menu::with_items(
        app,
        &[
            &item("open", "Open VOISIFY")?,
            &PredefinedMenuItem::separator(app)?,
            &item("toggle", "Play / Pause")?,
            &item("next", "Next")?,
            &item("previous", "Previous")?,
            &PredefinedMenuItem::separator(app)?,
            &gaming,
            &item("quit", "Quit")?,
        ],
    )?;
    *app.state::<Shared>().gaming_item.lock().unwrap() = Some(gaming);

    TrayIconBuilder::with_id("main")
        .icon(tauri::include_image!("icons/tray.png"))
        .tooltip("VOISIFY")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, e| {
            let s = app.state::<Shared>();
            match e.id().as_ref() {
                "open" => show(app),
                "quit" => app.exit(0),
                "gaming" => {
                    // With no window open there is nothing to slow down; the page reads this when it opens.
                    let on = !s.gaming.lock().unwrap().unwrap_or(false);
                    *s.gaming.lock().unwrap() = Some(on);
                    let _ = app.emit("gaming", on);
                }
                action => control(app, action),
            }
        })
        .on_tray_icon_event(|tray, e| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e {
                show(tray.app_handle());
            }
        })
        .build(app)?;
    Ok(())
}

fn main() {
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| show(app)))
        .manage(Shared { close_to_tray: AtomicBool::new(true), ..Default::default() })
        .invoke_handler(tauri::generate_handler![
            player_here, pending_action, memory_saver, set_memory_saver, set_close_to_tray, gaming_state, set_gaming, open_link,
            secret_get, secret_set, secret_clear, login::login
        ])
        .on_window_event(|window, event| {
            let s = window.state::<Shared>();
            let draw = |on| {
                if let Some(w) = window.get_webview_window(window.label()) {
                    os::set_drawing(&w, on);
                    slow_down(&w, &s);
                }
            };
            match event {
                // Closing normally unloads the page, and with it the music.
                WindowEvent::CloseRequested { api, .. } if s.close_to_tray.load(Relaxed) && s.loaded.load(Relaxed) => {
                    api.prevent_close();
                    s.hidden.store(true, Relaxed);
                    draw(false);
                    let _ = window.hide();
                }
                WindowEvent::Destroyed => {
                    s.loaded.store(false, Relaxed);
                    s.playing.store(false, Relaxed);
                    tooltip(window.app_handle(), None);
                }
                // The webview is never told about minimizing. Hiding it stops all drawing; music goes on.
                WindowEvent::Resized(_) | WindowEvent::Focused(_) if !s.hidden.load(Relaxed) => {
                    let now = window.is_minimized().unwrap_or(false);
                    if s.minimized.swap(now, Relaxed) != now {
                        draw(!now);
                    }
                }
                _ => {}
            }
        })
        .setup(|app| {
            build_tray(app.handle())?;
            build_window(app.handle())?;
            let app = app.handle().clone();
            std::thread::spawn(move || watch(app));
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("VOISIFY could not start");

    app.run(|app, event| {
        // The last window closing unloads the whole browser engine; only the tray icon stays.
        if let RunEvent::ExitRequested { code: None, api, .. } = event {
            if app.state::<Shared>().close_to_tray.load(Relaxed) {
                api.prevent_exit();
            }
        }
    });
}
