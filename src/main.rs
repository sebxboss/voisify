#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! VOISIFY: one window drawn by VOISIFY itself, Spotify's Web API for everything you see, Spotify's Soloist for the sound.
mod app; mod color; mod engine; mod fonts; mod images; mod login; mod find;
mod lyrics; mod discord; mod media; mod pages; mod panels; mod phone; mod player; mod raster; #[cfg_attr(not(windows), allow(dead_code))] mod sound; mod side; mod spotify; mod store; mod ui;
#[cfg_attr(windows, path = "os_windows.rs")]
#[cfg_attr(not(windows), path = "os_stub.rs")]
mod os;
#[cfg_attr(windows, path = "os_sound.rs")]
#[cfg_attr(not(windows), path = "os_sound_stub.rs")]
mod os_sound;

use app::{App, Source, Win};
use std::{io::{BufRead, BufReader, Read, Write}, net::{TcpListener, TcpStream}, num::NonZeroU32, sync::Arc, time::{Duration, Instant}};
use winit::{application::ApplicationHandler, dpi::{LogicalSize, PhysicalPosition, PhysicalSize}, event::{ElementState, MouseButton, WindowEvent}, event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy}, window::{CursorIcon, Fullscreen, ResizeDirection, Window, WindowId, WindowLevel}};

#[derive(Debug)]
enum Call { Wake, Show, Song(String), Act(&'static str), Fullscreen(bool) }
type Surface = softbuffer::Surface<Arc<Window>, Arc<Window>>;

struct Shell {
    proxy: EventLoopProxy<Call>, hidden: bool, app: Option<App>, win: Option<Arc<Window>>, surface: Option<Surface>, egui: Option<egui_winit::State>, raster: raster::Raster,
    back: Vec<u32>, back_for: Option<(images::Look, bool, usize, usize)>, old: Option<(Vec<u32>, Instant)>, cover: usize, fresh: bool, handed: Instant, float: Vec<u32>, asked: Option<Instant>, untidy: bool, before: Option<(PhysicalPosition<i32>, PhysicalSize<u32>)>,
    normal: Option<(PhysicalPosition<i32>, PhysicalSize<u32>, bool)>, next: Option<Instant>, edge: Option<ResizeDirection>, fonts: u32, tidy: Instant, #[cfg(windows)] tray: Option<tray::Tray>, quit: bool,
}

fn hwnd(_w: &Window) -> isize {
    #[cfg(windows)]
    { use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle}; if let Ok(RawWindowHandle::Win32(h)) = _w.window_handle().map(|h| h.as_raw()) { return h.hwnd.get(); } }
    0
}
fn port() -> u16 { if cfg!(debug_assertions) { if let Some(p) = std::env::var("VOISIFY_TEST_PORT").ok().and_then(|p| p.parse().ok()) { return p; } } 43128 }
const LEAST: LogicalSize<f64> = LogicalSize::new(900., 600.);
/// The song that a link such as voisify://track/4uLU6hMCjMI75M1A2tKUQC means. It can come from any web page, so nothing else in it counts.
fn linked(t: &str) -> Option<String> {
    let id = t.strip_prefix("voisify://track/")?.trim_end_matches('/');
    (!id.is_empty() && id.len() <= 32 && id.bytes().all(|b| b.is_ascii_alphanumeric())).then(|| id.into())
}
/// Only one VOISIFY at a time: a second start brings the first one to the front.
fn alone(proxy: EventLoopProxy<Call>, song: &Option<String>) -> bool {
    if let Ok(l) = TcpListener::bind(("127.0.0.1", port())) {
        std::thread::spawn(move || for mut s in l.incoming().flatten() {
            let _ = s.set_read_timeout(Some(Duration::from_millis(500)));
            let mut t = String::new();
            if BufReader::new(&s).take(99).read_line(&mut t).is_err() { continue; }
            if let Some(t) = t.strip_prefix("VOISIFY show") { let _ = s.write_all(b"ok"); let _ = proxy.send_event(linked(t.trim()).map_or(Call::Show, Call::Song)); }
        });
        return true;
    }
    let ask = || -> Option<bool> {
        let mut s = TcpStream::connect(("127.0.0.1", port())).ok()?;
        s.set_read_timeout(Some(Duration::from_secs(2))).ok()?;
        s.write_all(format!("VOISIFY show {}\n", song.as_ref().map_or(String::new(), |s| discord::link(s))).as_bytes()).ok()?;
        let mut b = [0; 2];
        s.read_exact(&mut b).ok()?;
        Some(&b == b"ok")
    };
    ask() != Some(true)
}

fn main() {
    let events = EventLoop::<Call>::with_user_event().build().expect("no display");
    let proxy = events.create_proxy();
    let song = std::env::args().find_map(|a| linked(&a));
    if !alone(proxy.clone(), &song) { return; }
    if let Some(s) = song { let _ = proxy.send_event(Call::Song(s)); } // waits until the window is there
    let p = proxy.clone();
    std::thread::spawn(move || { let mut was = false; loop { std::thread::sleep(Duration::from_secs(3)); let now = os::fullscreen_app_in_front(); if now != was { was = now; if p.send_event(Call::Fullscreen(now)).is_err() { return; } } } });
    let hidden = std::env::args().any(|a| a == "--tray");
    let mut s = Shell { proxy, hidden, app: None, win: None, surface: None, egui: None, raster: Default::default(), back: vec![], back_for: None, old: None, cover: 0, fresh: true, float: vec![], asked: None, untidy: false, before: None, handed: Instant::now(), normal: None, next: None, edge: None, fonts: 0, tidy: Instant::now(), #[cfg(windows)] tray: None, quit: false };
    let _ = events.run_app(&mut s);
    if let Some(a) = &mut s.app { a.sound.end(); a.remember(); a.set.save(); }
}

impl Shell {
    fn act(&mut self, what: &str) {
        let Some(a) = &mut self.app else { return };
        match what { "toggle" => a.toggle(), "next" => a.skip(true), "previous" => a.skip(false), "gaming" => { let g = !a.gaming; a.gaming(g, false); } "open" => self.show(), "quit" => self.quit = true, _ => {} }
        self.redraw();
    }
    fn redraw(&mut self) { if let (Some(w), false) = (&self.win, self.hidden) { self.asked.get_or_insert_with(Instant::now); w.request_redraw(); } }
    fn show(&mut self) {
        let Some(w) = &self.win else { return };
        self.hidden = false;
        self.fresh = true;
        if self.surface.is_none() { self.surface = softbuffer::Context::new(w.clone()).ok().and_then(|c| softbuffer::Surface::new(&c, w.clone()).ok()); }
        w.set_minimized(false);
        w.set_visible(true);
        w.focus_window();
        if let Some(a) = &mut self.app { a.seen(true); }
        w.request_redraw();
    }
    /// Without a window only the player and a few MB stay.
    fn hide(&mut self) {
        self.hidden = true;
        if let Some(w) = &self.win { w.set_visible(false); }
        (self.surface, self.back, self.back_for, self.old) = (None, vec![], None, None);
        self.raster.only_letters();
        if let Some(st) = &mut self.egui { st.egui_input_mut().events.push(egui::Event::PointerGone); }
        if let Some(a) = &mut self.app { a.seen(false); a.drop_faces(); a.tidy(); }
        os::rest();
    }
    fn close(&mut self) { if self.app.as_ref().is_some_and(|a| a.set.close_to_tray && a.set.signed_in) { self.hide(); } else { self.quit = true; } }

    fn frame(&mut self) {
        let (Some(win), Some(app), Some(st)) = (self.win.clone(), &mut self.app, &mut self.egui) else { return };
        if self.hidden || win.is_minimized() == Some(true) { return; }
        let size = win.inner_size();
        let (Some(w), Some(h)) = (NonZeroU32::new(size.width), NonZeroU32::new(size.height)) else { return };
        let Some(surface) = &mut self.surface else { return };
        #[cfg(debug_assertions)]
        let begun = Instant::now();
        app.tick();
        let ctx = app.ctx.clone();
        let input = st.take_egui_input(&win);
        app.maximized = win.is_maximized();
        let out = ctx.run_ui(input, |ui| app.draw(ui));
        st.handle_platform_output(&win, out.platform_output);
        let ppp = out.pixels_per_point;
        let prims = ctx.tessellate(out.shapes, ppp);
        let gone = self.raster.update(out.textures_delta);

        // the background: one still picture per song, faded from the one before; blurred, so half the size is enough
        let (uw, uh) = (size.width as usize, size.height as usize);
        let cover = app.cover.as_ref().map_or(0, |c| (c.accent.hue.to_bits() ^ c.accent.force.to_bits()) as usize | 1);
        let key = (app.look_now(), app.cover.is_some(), uw, uh);
        if self.back_for.as_ref() != Some(&key) || self.cover != cover {
            let new = images::backdrop(app.cover.as_ref(), &key.0, uw.div_ceil(2), uh.div_ceil(2));
            let song = self.cover != cover && self.back.len() == new.len();
            let before = std::mem::replace(&mut self.back, new);
            self.old = (song && app.moving()).then(|| (before, Instant::now()));
            (self.back_for, self.cover) = (Some(key), cover);
            self.fresh = true;
        }
        // the small window is drawn aside and then handed over with round corners
        let small = app.small;
        if small && self.float.len() != uw * uh { self.float = vec![0; uw * uh]; self.fresh = true; } else if !small && !self.float.is_empty() { self.float = vec![]; self.fresh = true; }
        let mut buf = if small { None } else { if surface.resize(w, h).is_err() { return; } let Ok(b) = surface.buffer_mut() else { return }; Some(b) };
        let lost = buf.as_ref().is_some_and(|b| b.age() == 0); // the last picture is not in it any more
        let fade = self.old.as_ref().map(|o| (o.1.elapsed().as_secs_f32() / 0.4 * 256.) as u32).filter(|t| *t < 256);
        if self.old.is_some() { self.fresh = true; }
        if fade.is_none() { self.old = None; }
        let half = uw.div_ceil(2);
        let (new, old) = (&self.back, self.old.as_ref().map(|o| &o.0).zip(fade));
        let back = |part: &mut [u32], top: usize, l: usize, r: usize| for (y, two) in part.chunks_mut(uw * 2).enumerate() {
            let at = (top / 2 + y) * half + l / 2;
            let (row, below) = two.split_at_mut(uw);
            let row = &mut row[l..r];
            match old {
                Some((o, t)) => for ((d, a), b) in row.chunks_mut(2).zip(&o[at..]).zip(&new[at..]) { d.fill(raster::mix(*a, *b, t)); },
                None => for (d, b) in row.chunks_mut(2).zip(&new[at..]) { d.fill(*b); },
            }
            if !below.is_empty() { below[l..r].copy_from_slice(row); }
        };
        let to = match &mut buf { Some(b) => &mut b[..], None => &mut self.float[..] };
        let parts = self.raster.draw(to, uw, uh, ppp, &prims, self.fresh || lost, &back);
        self.fresh = false;
        self.raster.free(&gone);
        win.pre_present_notify();
        let parts: Vec<softbuffer::Rect> = parts.into_iter().filter_map(|(l, t, r, b)| Some(softbuffer::Rect { x: l as u32, y: t as u32, width: NonZeroU32::new((r - l) as u32)?, height: NonZeroU32::new((b - t) as u32)? })).collect();
        // now and then all of it: Windows can lose parts of a window without a word
        let all = self.handed.elapsed() > Duration::from_secs(3);
        if all { self.handed = Instant::now(); }
        if let Some(buf) = buf { if all { let _ = buf.present(); } else if !parts.is_empty() { let _ = buf.present_with_damage(&parts); } }
        else if all || !parts.is_empty() {
            let px = raster::rounded(&self.float, uw, (panels::SMALL_ROUND * app.set.corners as f32 / 100.).max(8.) * ppp);
            if !os::float(hwnd(&win), &px, uw) && surface.resize(w, h).is_ok() { if let Ok(mut b) = surface.buffer_mut() { b.copy_from_slice(&px); let _ = b.present(); } }
        }
        #[cfg(debug_assertions)]
        let took = begun.elapsed().as_micros();

        let delay = out.viewport_output.values().map(|v| v.repaint_delay).min().unwrap_or(Duration::MAX);
        let now = fade.is_some() || delay.is_zero();
        if now { os::wait_for_refresh(); self.asked = Some(Instant::now()); win.request_redraw(); self.next = None; } else { self.next = Instant::now().checked_add(delay.min(Duration::from_secs(3600))); }

        let title = if app.now.source == Source::None { "VOISIFY".to_string() } else { format!("{} · VOISIFY", app.now.item.name) };
        if win.title() != title { win.set_title(&title); }
        #[cfg(windows)]
        if let Some(t) = &mut self.tray { t.update(app); }
        for a in std::mem::take(&mut app.wins) {
            match a {
                Win::Drag => { let _ = win.drag_window(); }
                Win::Minimize => win.set_minimized(true),
                Win::Maximize => win.set_maximized(!win.is_maximized()),
                Win::Close => { self.close(); return; }
                Win::Small => {
                    let was = (win.outer_position().unwrap_or_default(), win.inner_size());
                    let mut now = was.0;
                    app.small ^= true;
                    if app.small {
                        self.normal = Some((win.outer_position().unwrap_or_default(), win.inner_size(), win.is_maximized()));
                        if app.view == app::View::Big { app.back(); }
                        win.set_fullscreen(None);
                        win.set_maximized(false);
                        let k = win.scale_factor() * app.set.zoom as f64 / 100.;
                        let size = PhysicalSize::new((panels::SMALL[0] as f64 * k) as u32, (panels::SMALL[1] as f64 * k) as u32);
                        win.set_min_inner_size(Some(size));
                        let _ = win.request_inner_size(size);
                        if let Some(m) = win.current_monitor() { let (a, b) = (m.position(), m.size()); now = PhysicalPosition::new(a.x + b.width as i32 - size.width as i32 - (24. * k) as i32, a.y + b.height as i32 - size.height as i32 - (72. * k) as i32); win.set_outer_position(now); }
                        win.set_window_level(WindowLevel::AlwaysOnTop);
                    } else {
                        win.set_window_level(WindowLevel::Normal);
                        win.set_min_inner_size(Some(LEAST));
                        if let Some((at, size, max)) = self.normal.take() { now = if max { win.current_monitor().map_or(at, |m| m.position()) } else { at }; let _ = win.request_inner_size(size); win.set_outer_position(at); win.set_maximized(max); }
                    }
                    os::dress(hwnd(&win), app.small);
                    app.take_off((was.0.x - now.x, was.0.y - now.y), was.1.into());
                    app.drop_faces();
                    win.focus_window(); // changing the kind of window can take the keyboard away
                    win.request_redraw();
                }
                Win::Full(on) => {
                    let was = (win.outer_position().unwrap_or_default(), win.inner_size());
                    let now = if on { self.before = Some(was); win.current_monitor().map_or(was.0, |m| m.position()) } else { self.before.take().map_or(was.0, |b| b.0) };
                    app.take_off((was.0.x - now.x, was.0.y - now.y), was.1.into());
                    win.set_fullscreen(on.then_some(Fullscreen::Borderless(None)));
                    win.focus_window();
                }
                Win::Zoom => { let z = app.set.zoom as f32 / 100.; if (ctx.zoom_factor() - z).abs() > 0.001 { ctx.set_zoom_factor(z); app.drop_faces(); win.request_redraw(); } }
            }
        }
        if fonts::wanted() != self.fonts { self.fonts = fonts::wanted(); ctx.set_fonts(fonts::build(self.fonts)); win.request_redraw(); }
        self.untidy = true;
        #[cfg(debug_assertions)]
        if let Some(f) = std::env::var_os("VOISIFY_TEST_FRAMES") { use std::fs::OpenOptions; if let Ok(mut f) = OpenOptions::new().append(true).create(true).open(f) { let _ = writeln!(f, "{took}"); } }
    }
    fn side(&self, p: PhysicalPosition<f64>) -> Option<ResizeDirection> {
        let w = self.win.as_ref()?;
        if w.is_maximized() || w.fullscreen().is_some() || self.app.as_ref().is_some_and(|a| a.small) { return None; }
        let (s, e) = (w.inner_size(), 6. * w.scale_factor());
        let (l, r, t, b) = (p.x < e, p.x > s.width as f64 - e, p.y < e, p.y > s.height as f64 - e);
        use ResizeDirection::*;
        Some(match (l, r, t, b) { (true, _, true, _) => NorthWest, (_, true, true, _) => NorthEast, (true, _, _, true) => SouthWest, (_, true, _, true) => SouthEast, (true, ..) => West, (_, true, ..) => East, (_, _, true, _) => North, (.., true) => South, _ => return None })
    }
}

impl ApplicationHandler<Call> for Shell {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.win.is_some() { return; }
        let ctx = egui::Context::default();
        ctx.set_fonts(fonts::build(0));
        ctx.options_mut(|o| { o.zoom_with_keyboard = false; });
        let p = self.proxy.clone();
        let app = App::new(ctx.clone(), Arc::new(move || { let _ = p.send_event(Call::Wake); }));
        ctx.set_zoom_factor(app.set.zoom as f32 / 100.);
        let icon = image::load_from_memory(include_bytes!("../assets/tray.png")).ok().map(|i| i.into_rgba8()).and_then(|i| { let (w, h) = i.dimensions(); winit::window::Icon::from_rgba(i.into_raw(), w, h).ok() });
        let at = Window::default_attributes().with_title("VOISIFY").with_decorations(false).with_visible(false).with_window_icon(icon).with_min_inner_size(LEAST).with_inner_size(LogicalSize::new(app.set.size[0].max(900), app.set.size[1].max(600)));
        #[cfg(windows)]
        let at = { use winit::platform::windows::{IconExtWindows, WindowAttributesExtWindows}; at.with_undecorated_shadow(true).with_window_icon(winit::window::Icon::from_resource(1, None).ok()) };
        let win = Arc::new(el.create_window(at).expect("no window"));
        if let Some(m) = win.current_monitor().or_else(|| win.primary_monitor()) {
            let (a, b, c) = (m.position(), m.size(), win.outer_size());
            win.set_outer_position(PhysicalPosition::new(a.x + (b.width as i32 - c.width as i32) / 2, a.y + ((b.height as i32 - c.height as i32) / 2).max(0)));
        }
        self.egui = Some(egui_winit::State::new(ctx, egui::ViewportId::ROOT, &win, Some(win.scale_factor() as f32), None, Some(2048)));
        #[cfg(windows)]
        {
            os::dress(hwnd(&win), false);
            let p = self.proxy.clone();
            media::start(hwnd(&win), move |a| { let _ = p.send_event(Call::Act(a)); });
            self.tray = tray::Tray::new(self.proxy.clone());
        }
        #[cfg(not(windows))]
        media::start(0, |_| {});
        let hidden = self.hidden && app.set.signed_in;
        self.app = Some(app);
        self.win = Some(win);
        if hidden { self.hide(); } else { self.show(); }
    }
    fn user_event(&mut self, el: &ActiveEventLoop, c: Call) {
        match c {
            Call::Wake => { if self.hidden { if let Some(a) = &mut self.app { a.tick(); } } self.redraw(); }
            Call::Show => self.show(),
            Call::Song(id) => { self.show(); if let Some(a) = &mut self.app { a.linked(id); } }
            Call::Act(a) => self.act(a),
            Call::Fullscreen(on) => { if let Some(a) = &mut self.app { a.fullscreen(on); } self.redraw(); }
        }
        if self.quit { el.exit(); }
    }
    fn window_event(&mut self, el: &ActiveEventLoop, _: WindowId, e: WindowEvent) {
        let Some(win) = self.win.clone() else { return };
        match &e {
            WindowEvent::RedrawRequested => { self.asked = None; self.frame(); if self.quit { el.exit(); } return; }
            WindowEvent::CloseRequested => { self.close(); if self.quit { el.exit(); } return; }
            WindowEvent::CursorMoved { position, .. } => {
                let side = self.side(*position);
                if side != self.edge { self.edge = side; if let Some(d) = side { win.set_cursor(CursorIcon::from(d)); } else { win.set_cursor(CursorIcon::Default); } }
                if side.is_some() { return; }
            }
            WindowEvent::MouseInput { state: ElementState::Pressed, button: MouseButton::Left, .. } if self.edge.is_some() => { let _ = win.drag_resize_window(self.edge.unwrap()); return; }
            WindowEvent::Occluded(false) | WindowEvent::ScaleFactorChanged { .. } => { self.fresh = true; win.request_redraw(); }
            WindowEvent::Focused(on) => { if let Some(a) = &mut self.app { a.focus(*on); if *on && a.wants_id() { if let Some(c) = self.egui.as_mut().and_then(|e| e.clipboard_text()) { a.offer_id(&c); } } } win.request_redraw(); }
            WindowEvent::Resized(s) => {
                if let Some(a) = &mut self.app {
                    let shown = s.width > 0 && !win.is_minimized().unwrap_or(false);
                    if shown != a.visible && !self.hidden { a.seen(shown); if !shown { a.drop_faces(); self.back = vec![]; self.back_for = None; self.old = None; } }
                    if shown && !win.is_maximized() && !a.small && a.view != app::View::Big { let l = s.to_logical::<u32>(win.scale_factor()); if a.set.size != [l.width, l.height] { a.set.size = [l.width, l.height]; a.changed(); } }
                }
                win.request_redraw();
            }
            _ => {}
        }
        if let Some(st) = &mut self.egui { if st.on_window_event(&win, &e).repaint { self.asked.get_or_insert_with(Instant::now); win.request_redraw(); } }
    }
    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        if self.quit { el.exit(); return; }
        let mut until = self.next;
        if let Some(a) = &mut self.app {
            let t = Instant::now() + a.tick();
            until = Some(until.map_or(t, |u| u.min(t)));
        }
        if let Some(t) = self.next { if t <= Instant::now() { self.next = None; self.redraw(); } }
        if self.app.as_ref().is_some_and(|a| a.small) { if let Some(t) = self.asked { let t = t + Duration::from_millis(24); if t <= Instant::now() { self.asked = None; self.frame(); if self.quit { el.exit(); return; } } else { until = Some(until.map_or(t, |u| u.min(t))); } } }
        // after something was drawn: every few seconds, and once when it gets still
        if self.untidy {
            let t = self.tidy + Duration::from_secs(5);
            if t <= Instant::now() { (self.tidy, self.untidy) = (Instant::now(), false); if let Some(a) = &mut self.app { a.tidy(); } } else { until = Some(until.map_or(t, |u| u.min(t))); }
        }
        el.set_control_flow(until.map_or(ControlFlow::Wait, |t| ControlFlow::WaitUntil(t.max(Instant::now() + Duration::from_millis(4)))));
    }
}

#[cfg(windows)]
mod tray {
    use super::*;
    use tray_icon::{menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem}, Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
    pub struct Tray { icon: TrayIcon, gaming: CheckMenuItem, tip: String }
    impl Tray {
        pub fn new(proxy: EventLoopProxy<Call>) -> Option<Self> {
            let i = image::load_from_memory(include_bytes!("../assets/tray.png")).ok()?.into_rgba8();
            let (w, h) = i.dimensions();
            let item = |id: &str, t: &str| MenuItem::with_id(id, t, true, None);
            let gaming = CheckMenuItem::with_id("gaming", "Gaming Mode", true, false, None);
            let m = Menu::new();
            m.append_items(&[&item("open", "Open VOISIFY"), &PredefinedMenuItem::separator(), &item("toggle", "Play / Pause"), &item("next", "Next"), &item("previous", "Previous"), &PredefinedMenuItem::separator(), &gaming, &item("quit", "Quit")]).ok()?;
            let p = proxy.clone();
            MenuEvent::set_event_handler(Some(Arc::new(move |e: MenuEvent| { let a = match e.id.0.as_str() { "open" => "open", "toggle" => "toggle", "next" => "next", "previous" => "previous", "gaming" => "gaming", _ => "quit" }; let _ = p.send_event(Call::Act(a)); })));
            TrayIconEvent::set_event_handler(Some(move |e: TrayIconEvent| if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e { let _ = proxy.send_event(Call::Show); }));
            let icon = TrayIconBuilder::new().with_menu(Box::new(m)).with_menu_on_left_click(false).with_tooltip("VOISIFY").with_icon(Icon::from_rgba(i.into_raw(), w, h).ok()?).build().ok()?;
            Some(Tray { icon, gaming, tip: String::new() })
        }
        pub fn update(&mut self, a: &App) {
            if self.gaming.is_checked() != a.gaming { self.gaming.set_checked(a.gaming); }
            let tip: String = if a.now.source == Source::None { "VOISIFY".into() } else { format!("{} · {}", a.now.item.name, a.now.item.by()).chars().take(60).collect() };
            if tip != self.tip { let _ = self.icon.set_tooltip(Some(&tip)); self.tip = tip; }
        }
    }
}
