//! The pages, laid out like VOISIFY 1.x.
use crate::{app::*, color::{Accent, Lch, Pal, PURPLE}, engine::{self, Status}, os, panels::PANEL, spotify::{ago, Edit, Item, Kind, What}, store::{Back, Tone, ROWS}, ui::*};
use egui::{pos2, vec2, Align2, Color32, Id, Key, Mesh, Rect, Sense, Stroke, StrokeKind, Ui, Vec2};
use std::{rc::Rc, time::{Duration, Instant}};

const DOCK: [(View, &str, &str); 5] = [(View::Home, "Home", "house"), (View::Discover, "Discover", "compass"), (View::Library, "Library", "library"), (View::Liked, "Liked Songs", "heart"), (View::Search, "Search", "search")];
const MOODS: [&str; 14] = ["phonk", "drum and bass", "synthwave", "metal", "hyperpop", "techno", "lo-fi", "dubstep", "hip hop", "ambient", "trap", "house", "indie rock", "jazz"];
const TOP: f32 = 78.;
const DISCORD: &str = "https://discord.gg/qf75pp4BBE";

fn songs(items: &[Item], from: usize) -> Play { Play::songs(items, from) }
fn plural(n: u32, w: &str) -> String { let s = n.to_string(); let t: String = s.chars().rev().collect::<Vec<_>>().chunks(3).map(|c| c.iter().collect::<String>()).collect::<Vec<_>>().join(",").chars().rev().collect(); format!("{t} {w}{}", if n == 1 { "" } else { "s" }) }
/// A shortcut, judged by the modifiers at the moment of the press: a quick tap is over before the picture is drawn.
fn tap(i: &egui::InputState, k: Key, with: impl Fn(&egui::Modifiers) -> bool) -> bool { i.events.iter().any(|e| matches!(e, egui::Event::Key { key, pressed: true, modifiers, .. } if *key == k && with(modifiers))) }
#[derive(Clone, Copy, PartialEq)]
enum Style { Cards(f32), Stack, Portraits, Ranks }

impl App {
    pub fn over(&self, ui: &Ui, r: Rect) -> bool {
        let Some(p) = ui.input(|i| i.pointer.hover_pos()) else { return false };
        let s = ui.max_rect();
        let bar = p.y < 70. && r.max.y > 74. && r.min.y != 0.;
        let mini = self.mini_shown() && self.mini_rect(s).contains(p) && !self.mini_rect(s).contains(r.center());
        let queue = self.queue && p.x > s.max.x - PANEL && r.min.x < s.max.x - PANEL;
        let eq = self.eq_rect.is_some_and(|e| e.contains(p) && !e.contains(r.center()));
        let side = self.side_rect(s).is_some_and(|e| e.contains(p) && !e.contains(r.center()));
        !(self.palette.is_some() || self.menu.is_some() || bar || mini || queue || eq || side) && r.contains(p) && ui.clip_rect().contains(p)
    }
    fn gated(&self) -> bool { !self.set.signed_in }

    pub fn draw(&mut self, ui: &mut Ui) {
        self.frame += 1;
        self.face = None;
        let s = ui.max_rect();
        if self.recolor() { ui.ctx().request_repaint(); }
        self.keys(ui);
        if self.small { self.small_window(ui, s); self.fly(ui); return; }
        if self.view == View::Big { self.wheel(ui, s); self.glide(ui); self.big(ui, s); self.menu(ui, s); self.toast(ui, s); self.draw_tip(ui); self.beat(ui); self.fly(ui); return; }
        let free = self.free(s);
        let l = self.side_end(s);
        let side = if free - l <= 1240. { 40. } else { ((free - l) / 2. - 720.).max(56.) };
        let room = Room { w: free - 10., h: s.height(), side, l, x: l + if l > 0. && side == 40. { 28. } else { side } };
        if self.palette.is_none() { self.wheel(ui, s); }
        self.glide(ui);
        // a new page rises into place
        let t = if self.moving() { (self.entered.elapsed().as_secs_f32() / 0.2).min(1.) } else { 1. };
        let t = 1. - (1. - t).powi(3);
        if t < 1. { ui.set_opacity(t); ui.ctx().request_repaint(); }
        let y = TOP - self.scroll.at.round() + (1. - t) * 16.;
        ui.set_clip_rect(Rect::from_min_max(s.min, pos2(s.max.x - 10., s.max.y)));
        self.spare = 0;
        let end = match self.view.clone() {
            View::Home => self.home(ui, room, y),
            View::Discover => self.discover(ui, room, y),
            View::Library => self.library(ui, room, y),
            View::Liked => self.liked_page(ui, room, y),
            View::Search => self.search_page(ui, room, y),
            View::Settings => self.settings(ui, room, y),
            View::Login => self.login_page(ui, room, y),
            View::Player => self.player_page(ui, room, y),
            View::List(k, id) => self.list(ui, room, y, k, id),
            View::Lyrics => { self.lyrics(ui, Rect::from_min_max(pos2(room.x, 88.), pos2(room.w - room.side, room.h - 128.))); y }
            View::Big => y,
        };
        ui.set_clip_rect(s);
        ui.set_opacity(1.);
        self.scroll.max = (end + if self.gated() { 20. } else { 130. } - y + TOP - room.h).max(0.);
        if self.scroll.to > self.scroll.max { self.scroll.to = self.scroll.max; self.scroll.at = self.scroll.at.min(self.scroll.max); }
        if !self.queue { self.scrollbar(ui, s); }
        self.side(ui, s);
        self.bar(ui, s);
        if self.mini_shown() { self.mini_player(ui, s); }
        if !self.gated() { self.queue_panel(ui, s); self.device_panel(ui, s); self.equalizer(ui, s); }
        if self.palette.is_some() { self.palette(ui, s); }
        self.menu(ui, s);
        self.toast(ui, s);
        self.draw_tip(ui);
        self.beat(ui);
        self.fly(ui);
    }
    /// Keeps the clock going while something plays.
    fn beat(&self, ui: &Ui) { if self.now.playing && self.visible { ui.ctx().request_repaint_after(Duration::from_millis(if self.saving() { 2000 } else if self.view == View::Lyrics || self.big_words { 250 } else { 500 })); } }

    // ---------- scrolling ----------
    fn wheel(&mut self, ui: &Ui, s: Rect) {
        let (mut x, mut y) = (0., 0.);
        if self.eq_rect.is_some_and(|e| ui.input(|i| i.pointer.hover_pos()).is_some_and(|p| e.contains(p))) { return; }
        // over the volume bar the wheel means volume
        let vol = self.mini_shown() && self.set.wheel_volume && ui.input(|i| i.pointer.hover_pos()).is_some_and(|p| { let m = self.mini_rect(s); m.contains(p) && p.x > m.max.x - 160. });
        if vol { return; }
        ui.input(|i| for e in &i.events { if let egui::Event::MouseWheel { unit, delta, modifiers, .. } = e {
            let k = match unit { egui::MouseWheelUnit::Point => 1., egui::MouseWheelUnit::Line => 40., egui::MouseWheelUnit::Page => s.height() * 0.9 };
            if modifiers.shift { x += (delta.x + delta.y) * k; } else { x += delta.x * k; y += delta.y * k; }
        } });
        if (x != 0. || y != 0.) && self.menu.is_some() { self.menu = None; }
        let k = self.set.scroll_speed as f32 / 100. * 2.;
        if self.queue && ui.input(|i| i.pointer.hover_pos()).is_some_and(|p| p.x > s.max.x - PANEL && p.y > 70.) { let to = self.queue_at.to - y * k; self.queue_at.go(to); return; }
        if self.side_rect(s).is_some_and(|e| ui.input(|i| i.pointer.hover_pos()).is_some_and(|p| e.contains(p))) { let to = self.side.at.to - y * k; self.side.at.go(to); return; }
        if self.volume_under_pointer(ui) { return; }
        if self.view == View::Lyrics || self.view == View::Big && self.big_words { if y != 0. { let to = self.words_at.to - y * k; self.words_at.go(to); self.words_free = Some(Instant::now()); } return; }
        if y != 0. { let to = self.scroll.to - y * k; self.scroll.go(to); }
        if x != 0. { if let Some(t) = ui.data(|d| d.get_temp::<String>(Id::unique("track"))) { if let Some(t) = self.tracks.get_mut(&t) { let to = t.to - x * k; t.go(to); } } }
    }
    fn volume_under_pointer(&self, ui: &Ui) -> bool { self.set.wheel_volume && ui.input(|i| i.pointer.hover_pos()).is_some_and(|p| ui.data(|d| d.get_temp::<Rect>(Id::unique("herovol"))).is_some_and(|r| r.contains(p) && self.view == View::Home)) }
    /// Moves everything that scrolls a step closer to where it should be.
    fn glide(&mut self, ui: &Ui) {
        let k = if self.set.smooth_scroll && self.moving() { 1. - (-ui.input(|i| i.stable_dt).min(0.05) * 16.).exp() } else { 1. };
        let mut busy = false;
        for s in [&mut self.scroll, &mut self.queue_at, &mut self.words_at, &mut self.side.at].into_iter().chain(self.tracks.values_mut()) {
            if (s.to - s.at).abs() < 0.4 { s.at = s.to; } else { s.at += (s.to - s.at) * k; busy = true; }
        }
        if busy { ui.ctx().request_repaint(); }
    }
    fn scrollbar(&mut self, ui: &Ui, s: Rect) {
        if self.scroll.max <= 1. || self.palette.is_some() { return; }
        let track = Rect::from_min_max(pos2(s.max.x - 10., 0.), s.max);
        let len = (s.height() * s.height() / (s.height() + self.scroll.max)).max(40.);
        let y = (s.height() - len) * self.scroll.at / self.scroll.max;
        let res = ui.interact(Rect::from_min_max(pos2(track.min.x, 72.), track.max), Id::unique("scrollbar"), Sense::click_and_drag());
        if let Some(p) = res.interact_pointer_pos() { let to = (p.y - len / 2.) / (s.height() - len) * self.scroll.max; self.scroll.go(to); if res.dragged() { self.scroll.at = self.scroll.to; } ui.ctx().request_repaint(); }
        let c = self.pal.lavender.gamma_multiply(if res.hovered() || res.dragged() { 0.32 } else { 0.15 });
        ui.painter().rect_filled(Rect::from_min_size(pos2(track.min.x + 3., y + 3.), vec2(4., len - 6.)), 2, c);
    }
    fn keys(&mut self, ui: &Ui) {
        let typing = ui.ctx().egui_wants_keyboard_input();
        let (k, back, home) = ui.input(|i| (tap(i, Key::K, |m| m.command), tap(i, Key::ArrowLeft, |m| m.alt) || i.pointer.button_pressed(egui::PointerButton::Extra1), i.key_pressed(Key::Escape)));
        if self.gated() { return; }
        if k { if self.palette.is_some() { self.palette = None; } else { self.palette = Some(Search::new()); self.focus = Some(Id::unique("palette")); } return; }
        if home && self.palette.is_some() { self.palette = None; return; }
        if self.palette.is_some() { return; }
        if ui.input(|i| tap(i, Key::M, |m| m.command)) { self.wins.push(Win::Small); return; }
        if ui.input(|i| i.key_pressed(Key::F11)) { self.big_screen(); return; }
        if back { if self.view == View::Big { self.big_screen(); } else { self.back(); } }
        if typing { return; }
        let focus = ui.memory(|m| m.focused().is_some());
        let (space, up, down, m, next, prev, page) = ui.input(|i| (i.key_pressed(Key::Space), i.key_pressed(Key::ArrowUp), i.key_pressed(Key::ArrowDown), i.key_pressed(Key::M), tap(i, Key::ArrowRight, |m| m.command), tap(i, Key::ArrowLeft, |m| m.command), i.key_pressed(Key::PageDown) as i32 - i.key_pressed(Key::PageUp) as i32));
        if space && !focus { self.toggle(); }
        if up || down { let v = self.level() as i32; self.volume((v + if up { if v >= 100 { 10 } else { 5 } } else if v > 100 { -10 } else { -5 }).max(0) as u16); }
        if m { self.mute(); }
        if ui.input(|i| i.key_pressed(Key::Q)) { self.queue ^= true; }
        if ui.input(|i| i.key_pressed(Key::E)) { self.show_eq(); }
        if ui.input(|i| i.key_pressed(Key::D)) { self.eq_open = false; self.show_devices(); }
        if ui.input(|i| i.key_pressed(Key::T)) { if self.view == View::Big { self.big_words ^= true; } else { self.toggle_words(); } }
        if ui.input(|i| i.key_pressed(Key::L)) { if let Some(on) = self.now.liked { let u = self.now.item.uri.clone(); self.like(u, !on); } }
        if next { self.skip(true); }
        if prev { self.skip(false); }
        if page != 0 { let to = self.scroll.to + page as f32 * ui.max_rect().height() * 0.8; self.scroll.go(to); }
    }

    // ---------- the bar on top ----------
    fn bar(&mut self, ui: &Ui, s: Rect) {
        let t = self.fade(ui, "scrolled", self.scroll.at > 6., 0.2);
        if t > 0. {
            let c = |a: f32| self.pal.bg.gamma_multiply(a * t);
            let mut m = Mesh::default();
            for (y, a) in [(0., 0.94), (53., 0.94), (106., 0.)] { m.colored_vertex(pos2(0., y), c(a)); m.colored_vertex(pos2(s.max.x - 10., y), c(a)); }
            for i in [0u32, 2] { m.add_triangle(i, i + 1, i + 2); m.add_triangle(i + 2, i + 1, i + 3); }
            ui.painter().add(m);
        }
        let bar = ui.interact(Rect::from_min_size(s.min, vec2(s.width(), 70.)), Id::unique("bar"), Sense::click_and_drag());
        if bar.double_clicked() { self.wins.push(Win::Maximize); } else if bar.drag_started() { self.wins.push(Win::Drag); }
        let y = 35.;
        // brand
        let narrow = s.width() <= 1040.;
        let brand = Rect::from_min_size(pos2(20., 16.), vec2(if narrow { 38. } else { 134. }, 38.));
        let res = hot(ui, brand, "brand", &self.pal);
        let up = self.fade(ui, "brandh", res.hovered(), 0.2);
        self.logo(ui, Rect::from_min_size(pos2(20., 16. - up), Vec2::splat(38.)).scale_from_center(1. + 0.05 * up));
        if !narrow { spaced(ui, pos2(69., y), Align2::LEFT_CENTER, "VOISIFY", 15., W::S, self.pal.text, 200., 0.17); }
        if res.clicked() && !self.gated() { self.go(View::Home); }
        // window buttons
        let mut x = s.max.x - 12.;
        for (n, name, tip) in [(0, "x", "Close"), (1, if self.maximized { "copy" } else { "square" }, "Maximize"), (2, "minus", "Minimize")] {
            x -= 34.;
            let r = Rect::from_min_size(pos2(x, 17.), vec2(34., 36.));
            let res = hot(ui, r, ("win", n), &self.pal);
            res.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tip));
            let t = self.fade(ui, ("winh", n), res.hovered(), 0.15);
            if t > 0. { ui.painter().rect_filled(r, self.round(12.), if n == 0 { Color32::from_rgb(0xC3, 0x12, 0x1F).gamma_multiply(t) } else { self.pal.lift().gamma_multiply(t) }); }
            self.icon(ui, name, r.center(), 15., lerp(self.pal.muted, if n == 0 { Color32::WHITE } else { self.pal.text }, t));
            if res.clicked() { self.wins.push([Win::Close, Win::Maximize, Win::Minimize][n as usize]); }
        }
        x -= 7.;
        ui.painter().vline(x, 17.0..=53.0, Stroke::new(1., self.pal.line()));
        if self.gated() { return; }
        x -= 6.;
        if let Some(me) = self.me.clone() {
            x -= 34.;
            let r = Rect::from_min_size(pos2(x, 18.), Vec2::splat(34.));
            let res = hot(ui, r, "me", &self.pal);
            if me.images.is_empty() { ui.painter().rect_filled(r, self.round(12.), self.pal.deep); text(ui, r.center(), Align2::CENTER_CENTER, &me.name.chars().next().unwrap_or('?').to_uppercase().to_string(), 14., W::S, self.pal.text, 30.); }
            else { self.art(ui, &me, r, 12., 0.); }
            if res.clicked() { self.go(View::Settings); }
            x -= 8.;
        }
        x -= 36.;
        let on = self.view == View::Settings;
        if self.icon_button(ui, "gear", "settings", "Settings", Rect::from_min_size(pos2(x, 17.), Vec2::splat(36.)), 18., if on { self.pal.lavender } else { self.pal.muted }, true) { if on { self.back(); } else { self.go(View::Settings); } }
        x -= 38.;
        if self.icon_button(ui, "smallwin", "picture-in-picture-2", "Mini window, always on top", Rect::from_min_size(pos2(x, 17.), Vec2::splat(36.)), 18., self.pal.muted, true) { self.wins.push(Win::Small); }
        // Gaming Mode
        let small = s.width() <= 1280.;
        let w = if small { 38. } else { 138. };
        x -= 6. + w;
        let r = Rect::from_min_size(pos2(x, 17.), vec2(w, 36.));
        let res = hot(ui, r, "gaming", &self.pal);
        res.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, self.gaming, "Gaming Mode"));
        let (h, g) = (self.fade(ui, "gamingh", res.hovered(), 0.2), self.fade(ui, "gamingon", self.gaming, 0.2));
        ui.painter().rect(r, self.round(14.), self.pal.lavender.gamma_multiply(g), Stroke::new(1., lerp(self.pal.lavender.gamma_multiply(0.11 + 0.17 * h), self.pal.lavender, g)), StrokeKind::Inside);
        let c = lerp(lerp(self.pal.muted, self.pal.text, h), Color32::from_rgb(0x1B, 0x0F, 0x33), g);
        self.icon(ui, "gamepad-2", pos2(if small { r.center().x } else { x + 21. }, y), 18., c);
        if !small { text(ui, pos2(x + 38., y), Align2::LEFT_CENTER, "Gaming Mode", 13., W::M, c, 120.); }
        if small && res.hovered() { self.tip(ui, &res, "Gaming Mode"); }
        if res.clicked() { let on = !self.gaming; self.gaming(on, false); }
        // dock
        let view = self.view.clone();
        let label = |v: &View| !narrow || *v == view;
        let widths: Vec<f32> = DOCK.iter().map(|(v, n, _)| 38. + if label(v) { 7. + ui.painter().layout_job(job(n, 13.5, W::M, Color32::WHITE, 0., 200., 1, None)).size().x } else { 0. }).collect();
        let total: f32 = widths.iter().sum::<f32>() + 8. + 12.;
        let left = ((s.width() - total) / 2.).min(x - 14. - total).max(brand.max.x + 14.);
        let d = Rect::from_min_size(pos2(left, 11.), vec2(total, 48.));
        self.shadow(ui, d.shrink2(vec2(12., 6.)), 22., 10, 30, 0.8);
        ui.painter().rect(d, self.round(22.), self.pal.bg2.gamma_multiply(0.86), Stroke::new(1., self.pal.line()), StrokeKind::Inside);
        let mut bx = left + 6.;
        for (i, (v, n, ic)) in DOCK.iter().enumerate() {
            let r = Rect::from_min_size(pos2(bx, 17.), vec2(widths[i], 36.));
            let res = hot(ui, r, ("dock", i), &self.pal);
            res.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, *v == self.view, *n));
            let t = self.fade(ui, ("dockh", i), res.hovered(), 0.2);
            let c = if *v == self.view { self.pal.text } else { lerp(self.pal.muted, self.pal.text, t) };
            if t > 0. { ui.painter().rect_filled(r, self.round(17.), self.pal.lift().gamma_multiply(t)); }
            self.icon(ui, ic, pos2(bx + 19., y), 16., c);
            if label(v) { text(ui, pos2(bx + 34., y), Align2::LEFT_CENTER, n, 13.5, W::M, c, 200.); }
            if *v == self.view { let mx = ui.ctx().animate_value_with_time(Id::unique("mark"), r.center().x, if self.moving() { 0.22 } else { 0. }); dip(ui, pos2(mx, d.max.y - 7.5), self.pal.lavender); }
            if res.clicked() { self.go(v.clone()); }
            bx += widths[i] + 2.;
        }
    }
    pub fn logo(&mut self, ui: &Ui, r: Rect) {
        let px = (r.width() * ui.ctx().pixels_per_point()).round() as u32;
        let ctx = ui.ctx().clone();
        let t = self.icons.entry((1000, (px + 2) / 4 * 4)).or_insert_with(|| {
            let i = image::load_from_memory(include_bytes!("../assets/logo.webp")).unwrap().resize(px, px, image::imageops::FilterType::Triangle).into_rgba8();
            ctx.load_texture("", egui::ColorImage::from_rgba_unmultiplied([i.width() as usize, i.height() as usize], &i), egui::TextureOptions::LINEAR)
        });
        ui.painter().image(t.id(), snap(ui, r), Rect::from_min_max(pos2(0., 0.), pos2(1., 1.)), Color32::WHITE);
    }

    fn toast(&mut self, ui: &Ui, s: Rect) {
        let t = self.fade(ui, "toast", self.toast.is_some(), 0.2);
        let key = Id::unique("toasttext");
        if let Some((m, _)) = &self.toast { let m = m.clone(); ui.data_mut(|d| d.insert_temp(key, m)); }
        if t <= 0. { return; }
        let m: String = ui.data(|d| d.get_temp(key)).unwrap_or_default();
        let g = ui.painter().layout_job(job(&m, 14., W::R, self.pal.text.gamma_multiply(t), 0., 520f32.min(s.width() * 0.85), 6, None));
        let r = Rect::from_center_size(pos2(s.center().x, s.max.y - 104. - g.size().y / 2. - 11. + 10. * (1. - t)), g.size() + vec2(36., 22.));
        ui.painter().rect(r, self.round(14.), self.pal.surface.gamma_multiply(t), Stroke::new(1., self.pal.line().gamma_multiply(t)), StrokeKind::Inside);
        ui.painter().galley(r.min + vec2(18., 11.), g, self.pal.text);
    }

    // ---------- Home ----------
    fn home(&mut self, ui: &mut Ui, m: Room, y: f32) -> f32 {
        let tall = (m.h * 0.56).clamp(350., 640.);
        self.hero_end = tall * 0.72;
        if y + tall > 0. { self.hero(ui, m, y, tall); }
        let mut y = y + tall + 34.;
        for (name, on) in self.set.rows.clone() {
            if !on { continue; }
            y = match name.as_str() {
                "Jump Back In" => self.shelf(ui, m, y, &name, "", What::Jump, 2, Style::Cards(200.), ""),
                "Mixes for You" => self.mixes(ui, m, y),
                "Recommended for You" => self.shelf(ui, m, y, &name, "from artists close to the ones you play", What::ForYou, 720, Style::Cards(170.), ""),
                "Recently Played" => self.shelf(ui, m, y, &name, "", What::Recent, 2, Style::Stack, ""),
                "Your Favorite Artists" => self.shelf(ui, m, y, &name, "", What::TopArtists, 60, Style::Portraits, ""),
                "Pinned Playlists" => self.pins(ui, m, y),
                "Most Played" => self.shelf(ui, m, y, &name, "last 4 weeks", What::TopTracks, 60, Style::Ranks, ""),
                _ => self.shelf(ui, m, y, &name, "", What::MadeFor, 5, Style::Cards(160.), ""),
            };
        }
        y
    }
    fn mixes(&mut self, ui: &Ui, m: Room, y: f32) -> f32 {
        const MIX: [(&str, &str, &str, f32); 4] = [("Heavy rotation", "What you play most right now", "flame", 0.), ("Old loves", "Favorites you have not played lately", "history", 38.), ("Liked, shuffled", "A fresh draw from Liked Songs", "heart-fill", -42.), ("Surprise me", "Any of your playlists or albums", "dices", 80.)];
        self.head(ui, m, y, "Mixes for You", "made by VOISIFY from what you listen to", 180.);
        let cols = if m.w - m.l > 1000. { 4 } else { 2 };
        let w = (m.inner() + 16.) / cols as f32 - 16.;
        let top = y + 42.;
        for (n, (name, sub, icon, turn)) in MIX.iter().enumerate() {
            let r = Rect::from_min_size(pos2(m.x + (n % cols) as f32 * (w + 16.), top + (n / cols) as f32 * 142.), vec2(w, 126.));
            let sub = if self.mixing == Some(n) { "Putting it together…" } else { sub };
            if self.tile(ui, &format!("mix{n}"), r, *turn, icon, name, sub) { self.mix(n); }
        }
        top + (4 / cols) as f32 * 142. - 16. + 44.
    }
    /// The stage: what plays, as big as the window allows, and what comes next beside it.
    pub fn hero(&mut self, ui: &mut Ui, m: Room, top: f32, tall: f32) {
        let big = self.view == View::Big;
        let idle = self.now.source == Source::None;
        let i = self.now.item.clone();
        let inner = m.inner();
        let next = !idle && inner > 1080. && self.now.source == Source::Here && !self.player.next.is_empty() && !self.queue;
        let art = (tall - 24.).min(inner * if big { 0.4 } else if next { 0.31 } else { 0.36 }).min(if big { 1200. } else { 500. }) * self.set.cover as f32 / 100.;
        let gap = ((m.w - m.l) * 0.04).clamp(28., 72.);
        let art = art.min(inner - gap - 480. - if next { 324. } else { 0. }).max(170.); // the buttons need their room
        let mid = top + tall / 2.;
        let cover = Rect::from_min_size(pos2(m.x, mid - art / 2.), Vec2::splat(art));
        self.shadow(ui, cover, 22., 26, 60, 0.55);
        if !idle { ui.painter().add(egui::Shadow { offset: [0, 8], blur: 90, spread: 0, color: self.pal.primary.gamma_multiply(0.3) }.as_shape(cover, self.round(22.))); }
        if idle { let blank = Item { name: "V".into(), ..Default::default() }; self.art(ui, &blank, cover, 22., 0.); self.logo(ui, Rect::from_center_size(cover.center(), Vec2::splat(art * 0.58))); }
        else {
            let res = hot(ui, cover, "heroart", &self.pal);
            self.right_click(&res, &i);
            self.face(ui, &i, cover, 22.);
            let t = self.fade(ui, "heroarth", res.hovered() && !big, 0.2);
            if t > 0. {
                let b = Rect::from_min_size(pos2(cover.max.x - 54., cover.min.y + 12.), Vec2::splat(42.));
                ui.painter().rect_filled(b, self.round(14.), Color32::from_black_alpha((165. * t) as u8));
                self.icon(ui, "maximize-2", b.center(), 18., Color32::WHITE.gamma_multiply(t));
            }
            if res.clicked() { self.big_screen(); }
        }
        let x = cover.max.x + gap;
        let width = (m.w - m.side - x - if next { 280. + 44. } else { 0. }).min(if big { 1100. } else { 900. });

        let title = if idle { "Nothing playing" } else { i.name.as_str() };
        let n = title.chars().count();
        let size = if n < 13 { (width * 0.15).clamp(38., 108.) } else if n < 25 { (width * 0.105).clamp(32., 80.) } else if n < 46 { (width * 0.078).clamp(27., 56.) } else { (width * 0.058).clamp(22., 40.) } * if tall < 380. { 0.8 } else { 1. };
        let g = ui.painter().layout_job(job(title, size, W::S, self.pal.text, -0.04, width, if tall < 420. { 2 } else { 3 }, Some(1.04)));
        let th = g.size().y;
        let (said, go) = self.idle();
        let chips = !idle && !big && tall > 420. && width > 400.;
        let below = if idle { 14. + ui.painter().layout_job(job(&said, 16., W::R, Color32::WHITE, 0., width, 6, Some(1.45))).size().y + if go.is_some() { 66. } else { 0. } } else { 14. + 27. + 24. + 22. + 58. + 30. + if chips { 40. } else { 0. } };
        let mut y = mid - (th + below + if idle { 0. } else { 26. }) / 2.;
        if !idle { self.source_line(ui, x, y + 9., width); y += 26. + 6.; }
        ui.painter().galley(pos2(x, y), g, self.pal.text);
        y += th + 14.;
        if idle {
            y += para(ui, pos2(x, y), &said, 16., W::R, self.pal.muted, width, 1.45) + 24.;
            if let Some((label, act)) = go { if self.button(ui, "idle", pos2(x, y), label, None, false).1 { act(self); } }
            return;
        }
        let by = self.artists(ui, "hero", pos2(x, y + 12.), &i, 18., self.pal.text, width * 0.62);
        if !i.album.0.is_empty() && width - by > 90. {
            let at = text(ui, pos2(x + by + 9., y + 12.), Align2::LEFT_CENTER, "·", 18., W::R, self.pal.muted, 20.).max.x + 9.;
            if self.link(ui, "heroalbum", pos2(at, y + 12.5), &i.album.0, 15., W::R, self.pal.muted, x + width - at, false).1 && !i.album.1.is_empty() { self.go(View::List(Kind::Album, i.album.1.clone())); }
        }
        y += 27. + 24.;
        self.timeline(ui, "herotime", x, y, width, 14.);
        y += 22. + 29.;
        let end = self.transport(ui, "hero", x - 9., y, Size::Big);
        let vol = x + width - 6. - 119.;
        self.volume_bar(ui, "herovol", vol, y, 92.);
        ui.data_mut(|d| d.insert_temp(Id::unique("herovol"), Rect::from_min_size(pos2(vol - 6., y - 18.), vec2(128., 36.))));
        let mut bx = vol - 48.;
        let b = |x: f32| Rect::from_min_size(pos2(x, y - 18.), Vec2::splat(36.));
        if !chips { for n in 0..3 { if bx > end + 4. { match n { 0 => self.eq_button(ui, "heroeq", b(bx)), 1 => self.devices_button(ui, "herodev", b(bx)), _ => { let l = big && self.big_words; if self.icon_button(ui, "herowords", "mic-vocal", "Lyrics", b(bx), 17., if l { self.pal.lavender } else { self.pal.muted }, true) { if big { self.big_words = true; } else { self.toggle_words(); } } } } bx -= 38.; } } }
        if bx > end + 4. { self.heart(ui, "heroheart", b(bx)); }
        bx -= 38.;
        if bx > end + 4. && self.icon_button(ui, "heromore", "ellipsis", "More", b(bx), 18., self.pal.muted, true) { self.menu = Some((pos2(bx - 200., y + 22.), i.clone(), self.frame)); }
        if chips {
            let cy = y + 29. + 34.;
            let mut cx = x;
            let eq = self.set.eq_on && self.set.eq != [0; 10];
            let away = self.now.source == Source::Remote;
            let l = [("mic-vocal", "Lyrics".to_string(), false), ("monitor-speaker", if away { self.now.device.clone() } else { "This PC".into() }, away || self.devices_open), ("sliders-vertical", if eq && !self.set.eq_name.is_empty() { self.set.eq_name.clone() } else { "Equalizer".into() }, eq || self.eq_open), ("list-music", "Up next".into(), self.queue)];
            for (n, (icon, label, on)) in l.into_iter().enumerate() {
                if n == 3 && next { break; }
                let w = ui.painter().layout_job(job(&label, 13., W::M, Color32::WHITE, 0., 130., 1, None)).size().x + 48.;
                if cx + w > x + width + 4. { break; }
                let r = Rect::from_min_size(pos2(cx, cy - 18.), vec2(w, 36.));
                let res = hot(ui, r, ("herochip", n), &self.pal);
                res.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, &label));
                let t = self.fade(ui, ("herochiph", n), res.hovered(), 0.15);
                ui.painter().rect(r, self.round(13.), if on { self.pal.primary.gamma_multiply(0.24) } else { self.pal.bg.gamma_multiply(0.35 + 0.2 * t) }, Stroke::new(1., self.pal.lavender.gamma_multiply(if on { 0.35 } else { 0.12 + 0.16 * t })), StrokeKind::Inside);
                let c = if on { self.pal.lavender } else { lerp(self.pal.muted, self.pal.text, 0.35 + 0.65 * t) };
                self.icon(ui, icon, pos2(r.min.x + 20., cy), 15., c);
                text(ui, pos2(r.min.x + 35., cy), Align2::LEFT_CENTER, &label, 13., W::M, c, 130.);
                if res.clicked() { match n { 0 => self.toggle_words(), 1 => { self.eq_open = false; self.show_devices(); } 2 => self.show_eq(), _ => self.queue ^= true } }
                cx += w + 8.;
            }
        }
        if next {
            let nx = m.w - m.side - 280.;
            let rows = (((tall - 60.) / 56.) as usize).min(if big { 8 } else { 5 }).min(self.player.next.len());
            let mut y = mid - (rows as f32 * 56. + 34.) / 2.;
            text(ui, pos2(nx + 8., y + 12.), Align2::LEFT_CENTER, "Up next", 14., W::S, self.pal.text, 200.);
            if !big { let w = ui.painter().layout_job(job("Show all", 13., W::R, Color32::WHITE, 0., 100., 1, None)).size().x; if self.link(ui, "heroall", pos2(m.w - m.side - w - 8., y + 12.), "Show all", 13., W::R, self.pal.muted, 100., false).1 { self.queue = true; } }
            y += 34.;
            let mut jump = None;
            for n in 0..rows { let i = self.player.next[n].0.clone(); if self.queue_row(ui, &format!("hq{n}"), Rect::from_min_size(pos2(nx, y), vec2(280., 56.)), &i, 1.) { jump = Some(n); } y += 56.; }
            if let Some(n) = jump { self.jump(n); }
        }
    }
    /// The small line over the title: trouble with the player, another device, or the list the song comes from.
    fn source_line(&mut self, ui: &Ui, x: f32, y: f32, w: f32) {
        if let Some((t, act)) = self.trouble() {
            let r = text(ui, pos2(x, y), Align2::LEFT_CENTER, &t, 14., W::M, self.pal.lavender, w - 130.);
            if act && self.link(ui, "herofix", pos2(r.max.x + 10., y), if matches!(self.status, Status::Failed(_)) { "Try now" } else { "Set it up" }, 14., W::M, self.pal.text, 120., true).1 { if matches!(self.status, Status::Failed(_)) { self.engine.order(engine::Order::Again); } else { self.go(View::Player); } }
            return;
        }
        if self.now.source == Source::Remote {
            let r = text(ui, pos2(x, y), Align2::LEFT_CENTER, &format!("Playing on {}", self.now.device), 14., W::M, self.pal.lavender, w - 110.);
            if self.link(ui, "herehere", pos2(r.max.x + 10., y), "Play it here", 14., W::M, self.pal.text, 200., true).1 { self.resume(); }
            return;
        }
        let (uri, name) = self.now.context.clone();
        let mut p = uri.split(':').skip(1);
        let to = match (p.next(), p.next()) { (Some("playlist"), Some(i)) => Some(View::List(Kind::Playlist, i.into())), (Some("album"), Some(i)) => Some(View::List(Kind::Album, i.into())), (Some("artist"), Some(i)) => Some(View::List(Kind::Artist, i.into())), _ => None };
        if name.is_empty() || to.is_none() || name == self.now.item.album.0 { text(ui, pos2(x, y), Align2::LEFT_CENTER, if self.now.playing { "Now playing" } else { "Paused" }, 14., W::M, self.pal.muted, w); return; }
        let r = text(ui, pos2(x, y), Align2::LEFT_CENTER, "From", 14., W::M, self.pal.muted, 60.);
        if self.link(ui, "herofrom", pos2(r.max.x + 5., y), &name, 14., W::M, self.pal.lavender, w - 60., false).1 { self.go(to.unwrap()); }
    }
    /// What the player is up to while nothing plays, and the button that helps.
    #[allow(clippy::type_complexity)]
    fn idle(&self) -> (String, Option<(&'static str, fn(&mut App))>) {
        match &self.status {
            Status::Ready => ("Pick something below, or go on with your last song.".into(), Some(("Continue where you left off", |a| a.resume()))),
            Status::NoKey | Status::Pairing => ("One step is left before VOISIFY can play music by itself.".into(), Some(("Set up the player", |a| a.go(View::Player)))),
            Status::Fetching(p) => (format!("Fetching Spotify’s player… {p}%"), None),
            Status::Failed(e) => (format!("{e} Trying again by itself."), Some(("Try now", |a| a.engine.order(engine::Order::Again)))),
            _ => ("Getting the player ready…".into(), None),
        }
    }

    // ---------- rows of covers ----------
    fn head(&mut self, ui: &Ui, m: Room, y: f32, title: &str, note: &str, height: f32) {
        let r = text(ui, pos2(m.x, y + 11.5), Align2::LEFT_CENTER, title, 21., W::S, self.pal.text, 500.);
        if !note.is_empty() { text(ui, pos2(r.max.x + 12., y + 14.), Align2::LEFT_CENTER, note, 12.5, W::R, self.pal.muted, 400.); }
        let whole = Rect::from_min_max(pos2(m.l, y), pos2(m.w, y + height));
        let t = self.tracks.get(title).copied().unwrap_or_default();
        if self.over(ui, whole) {
            ui.data_mut(|d| d.insert_temp(Id::unique("track"), title.to_string()));
            if t.max > 1. {
                for (n, ic, by) in [(0, "chevron-left", -0.8), (1, "chevron-right", 0.8)] {
                    let b = Rect::from_min_size(pos2(m.w - m.side - 64. + n as f32 * 32., y - 4.), Vec2::splat(32.));
                    let ok = if n == 0 { t.to > 1. } else { t.to < t.max - 1. };
                    if self.icon_button(ui, &format!("arrow{title}{n}"), ic, "", b, 18., self.pal.muted, ok) { let t = self.tracks.get_mut(title).unwrap(); let to = t.to + by * (m.w - m.l); t.go(to); }
                }
            }
        }
    }
    #[allow(clippy::too_many_arguments)]
    fn shelf(&mut self, ui: &mut Ui, m: Room, y: f32, title: &str, note: &str, what: What, minutes: u64, style: Style, sub: &str) -> f32 {
        let tall = 23. + 14. + 6. + 10. + match style { Style::Cards(w) => w + 52., Style::Stack => 216., Style::Portraits => 217., Style::Ranks => 96. };
        let seen = Rect::from_min_size(pos2(0., y), vec2(m.w, tall));
        if y > m.h + 300. { return y + tall + 44.; } // fetched when it comes near
        let page = self.need(&what, minutes);
        let (busy, error) = { let s = &self.slots[&what]; (s.busy && page.items.is_empty(), s.error.clone()) };
        if !busy && page.items.is_empty() { return if let Some(e) = error { self.stand_in(ui, m, y, e) } else { y }; } // nothing there: no empty row
        if !ui.is_rect_visible(seen) { return y + tall + 44.; }
        self.shelf_of(ui, m, y, title, note, &page.items, busy, style, sub, tall);
        y + tall + 44.
    }
    /// Takes the place of a row Spotify gives no answer for: lists the player can play without one. Each of them comes once on a page.
    fn stand_in(&mut self, ui: &mut Ui, m: Room, y: f32, why: String) -> f32 {
        let n = self.spare;
        let Some((title, _)) = crate::spotify::READY.get(n) else { return y };
        self.spare += 1;
        let note = match self.api.refused() { _ if n > 0 => String::new(), Some(t) => format!("your own lists are back {}", crate::spotify::clock(t)), None => why };
        self.shelf(ui, m, y, title, &note, What::Ready(n), 1440, Style::Cards(170.), "")
    }
    #[allow(clippy::too_many_arguments)]
    fn shelf_of(&mut self, ui: &mut Ui, m: Room, y: f32, title: &str, note: &str, items: &[Item], busy: bool, style: Style, sub: &str, tall: f32) {
        self.head(ui, m, y, title, note, tall);
        let clip = ui.clip_rect();
        if m.l > 0. { ui.set_clip_rect(Rect::from_min_max(pos2(m.l + 6., clip.min.y), clip.max)); }
        let (top, gap, step) = (y + 43., match style { Style::Portraits => 22., Style::Ranks => 26., Style::Stack => 22., _ => 20. }, match style { Style::Cards(w) => w, Style::Stack => ((m.w - m.l + 10.) * 0.25).clamp(270., 340.), Style::Portraits => 158., Style::Ranks => 296. });
        let cols = if style == Style::Stack { items.len().div_ceil(3) } else { items.len() };
        let t = self.tracks.entry(title.to_string()).or_default();
        t.max = (cols as f32 * (step + gap) - gap - m.inner()).max(0.);
        t.to = t.to.min(t.max);
        let x0 = m.x - t.at.round();
        if busy {
            for n in 0..9 {
                let r = match style { Style::Stack => Rect::from_min_size(pos2(x0 + (n / 3) as f32 * (step + gap), top + (n % 3) as f32 * 74.), vec2(step, 68.)), Style::Ranks => Rect::from_min_size(pos2(x0 + n as f32 * (step + gap), top), vec2(270., 96.)), Style::Portraits => Rect::from_min_size(pos2(x0 + n as f32 * (step + gap), top), vec2(158., 184.)), _ => Rect::from_min_size(pos2(x0 + n as f32 * (step + gap), top), Vec2::splat(step)) };
                ui.painter().rect_filled(r, self.round(14.), self.pal.surface.gamma_multiply(0.55));
            }
            return ui.set_clip_rect(clip);
        }
        for (n, i) in items.iter().enumerate() {
            let x = x0 + (if style == Style::Stack { n / 3 } else { n }) as f32 * (step + gap);
            if x > m.w + 40. { break; }
            if x + step < m.l - 40. { continue; }
            let key = format!("{title}{n}");
            match style {
                Style::Cards(w) => { let s = if !sub.is_empty() { sub.to_string() } else if i.kind == Kind::Playlist { if i.owner.is_empty() { "Playlist".into() } else { i.owner.clone() } } else { i.by() }; if self.card(ui, &key, pos2(x, top), w, i, &s, i.kind == Kind::Playlist) { self.play(songs(items, n)); } }
                Style::Portraits => self.portrait(ui, &key, pos2(x, top), 158., i),
                Style::Stack => { let r = Rect::from_min_size(pos2(x, top + (n % 3) as f32 * 74.), vec2(step, 68.)); if self.mini(ui, &key, r, 56., i, &format!("{} · {}", i.by(), ago(i.played))) { self.play(songs(items, n)); } }
                Style::Ranks => {
                    let g = (n + 1).to_string();
                    let nw = ui.painter().layout_job(job(&g, 104., W::S, Color32::WHITE, -0.07, 400., 1, None)).size().x;
                    let at = pos2(x, top + 48.);
                    let line = self.pal.primary.gamma_multiply(0.16);
                    for k in 0..12 { let a = k as f32 * std::f32::consts::TAU / 12.; spaced(ui, at + vec2(a.cos(), a.sin()) * 1.2, Align2::LEFT_CENTER, &g, 104., W::S, line, 400., -0.07); }
                    spaced(ui, at, Align2::LEFT_CENTER, &g, 104., W::S, self.pal.bg2, 400., -0.07);
                    let l = x + nw + 10. - 20.;
                    if self.mini(ui, &key, Rect::from_min_max(pos2(l, top), pos2(x + 296., top + 96.)), 84., i, &i.by()) { self.play(songs(items, n)); }
                }
            }
            if i.kind == Kind::Track { self.menu_goes_on(i, || songs(items, n)); }
        }
        ui.set_clip_rect(clip);
    }
    pub fn pinned_items(&self) -> Vec<Item> { self.set.pins.iter().map(|p| Item { kind: Kind::Playlist, id: p.id.clone(), uri: p.uri.clone(), name: p.name.clone(), owner: p.owner.clone(), images: vec![(p.image.clone(), 300)], ..Default::default() }).collect() }
    fn pins(&mut self, ui: &mut Ui, m: Room, y: f32) -> f32 {
        let items = self.pinned_items();
        if items.is_empty() {
            self.head(ui, m, y, "Pinned Playlists", "", 80.);
            let r = text(ui, pos2(m.x, y + 61.), Align2::LEFT_CENTER, "Nothing pinned yet. In ", 14., W::R, self.pal.muted, 400.);
            let (l, c) = self.link(ui, "pinlib", pos2(r.max.x + 3., y + 61.), "Library", 14., W::R, self.pal.lavender, 100., true);
            text(ui, pos2(l.max.x, y + 61.), Align2::LEFT_CENTER, ", use the pin on any playlist to keep it here.", 14., W::R, self.pal.muted, 500.);
            if c { self.go(View::Library); }
            return y + 86. + 44.;
        }
        let tall = 53. + 212.;
        if ui.is_rect_visible(Rect::from_min_size(pos2(0., y), vec2(m.w, tall))) { self.shelf_of(ui, m, y, "Pinned Playlists", "", &items, false, Style::Cards(160.), "", tall); }
        y + tall + 44.
    }
    fn title(&self, ui: &Ui, x: f32, y: f32, s: &str) -> Rect { spaced(ui, pos2(x, y + 24.), Align2::LEFT_CENTER, s, 44., W::S, self.pal.text, 900., -0.035) }
    fn hint(&self, ui: &Ui, x: f32, y: f32, s: &str) -> f32 { y + 14. + para(ui, pos2(x, y + 14.), s, 14., W::R, self.pal.muted, 560., 1.45) + 14. }

    // ---------- Discover, Library, Liked Songs ----------
    fn moods(&mut self, ui: &Ui, m: Room, top: f32, rows: usize) -> f32 {
        let own = self.need(&What::Moods, 600);
        let mut l: Vec<String> = own.items.iter().map(|i| i.name.clone()).collect();
        for g in MOODS { if !l.iter().any(|x| x == g) { l.push(g.into()); } }
        let wide = m.inner();
        let cols = ((wide + 14.) / 214.).floor().max(2.) as usize;
        let w = (wide + 14.) / cols as f32 - 14.;
        for (n, g) in l.iter().take(cols * rows).enumerate() {
            let r = Rect::from_min_size(pos2(m.x + (n % cols) as f32 * (w + 14.), top + (n / cols) as f32 * 110.), vec2(w, 96.));
            let mut c = g.chars();
            let label: String = c.next().into_iter().flat_map(char::to_uppercase).chain(c).collect();
            if self.tile(ui, &format!("mood{g}"), r, n as f32 * 47., "", &label, "") { self.find = Search { text: format!("genre:\"{g}\""), ..Search::new() }; self.go(View::Search); }
        }
        top + rows as f32 * 110.
    }
    fn discover(&mut self, ui: &mut Ui, m: Room, y: f32) -> f32 {
        let y = y + 22.;
        self.title(ui, m.x, y, "Discover");
        let mut y = self.moods(ui, m, y + 48.5 + 24., 2) + 34.;
        y = self.shelf(ui, m, y, "Recommended for You", "from artists close to the ones you play", What::ForYou, 720, Style::Cards(170.), "");
        y = self.shelf(ui, m, y, "New from artists you play", "", What::Fresh, 360, Style::Cards(200.), "");
        y = self.shelf(ui, m, y, "Out in the last two weeks", "", What::New, 60, Style::Cards(160.), "");
        self.shelf(ui, m, y, "Barely heard this year", "albums with almost no listeners", What::Hidden, 60, Style::Cards(160.), "")
    }
    fn box_field(&mut self, ui: &mut Ui, id: &str, r: Rect, value: &mut String, hint: &str, size: f32, pad: f32, radius: f32) -> egui::Response {
        let on = ui.memory(|m| m.has_focus(Id::unique(id)));
        ui.painter().rect(r, self.round(radius), self.pal.bg2, Stroke::new(1., if on { self.pal.lavender.gamma_multiply(0.45) } else { self.pal.line() }), StrokeKind::Inside);
        self.field(ui, id, r.shrink2(vec2(pad, 4.)), value, hint, size, W::R, false)
    }
    fn library(&mut self, ui: &mut Ui, m: Room, y: f32) -> f32 {
        let y = y + 22.;
        let t = self.title(ui, m.x, y, "Library");
        let mut x = t.max.x + 34.;
        for (n, name) in ["Playlists", "Albums", "Artists"].iter().enumerate() {
            let on = self.tab == n;
            let (r, c) = self.link(ui, &format!("tab{n}"), pos2(x, y + 29.), name, 15., W::M, if on { self.pal.text } else { self.pal.muted }, 200., false);
            if on { dip(ui, pos2(r.center().x, y + 42.), self.pal.lavender); }
            if c { self.tab = n; }
            x = r.max.x + 22.;
        }
        let mut f = std::mem::take(&mut self.filter);
        self.box_field(ui, "filter", Rect::from_min_size(pos2(m.w - m.side - 184., y + 8.), vec2(184., 40.)), &mut f, "Filter", 14., 15., 14.);
        self.filter = f;
        let y = y + 48.5 + 26.;
        let what = [What::Playlists, What::Albums, What::Artists][self.tab].clone();
        self.again_button(ui, Rect::from_min_size(pos2(m.w - m.side - 184. - 44., y - 48.5 - 26. + 10.), Vec2::splat(36.)), &what);
        let page = self.need(&what, 5);
        let y = self.note(ui, m, y, page.note.as_deref());
        let s = &self.slots[&what];
        if let (true, Some(e)) = (page.items.is_empty(), s.error.clone()) {
            let y = if self.tab == 0 && !self.set.pins.is_empty() { self.pins(ui, m, y) } else { y };
            let y = self.stand_in(ui, m, y, e);
            return self.stand_in(ui, m, y, String::new());
        }
        let busy = s.busy && page.items.is_empty();
        let q = self.filter.trim().to_lowercase();
        let list: Vec<&Item> = page.items.iter().filter(|i| q.is_empty() || i.name.to_lowercase().contains(&q) || i.by().to_lowercase().contains(&q)).collect();
        if !busy && list.is_empty() { let t = if q.is_empty() { "Nothing saved here yet.".into() } else { format!("No match for “{}”.", self.filter) }; return self.hint(ui, m.x, y, &t); }
        let people = self.tab == 2;
        let (least, wide) = (if people { 150. } else { 168. }, m.inner());
        let cols = (((wide + 22.) / (least + 22.)).floor() as usize).max(1);
        let w = (wide + 22.) / cols as f32 - 22.;
        let tall = if people { w / 0.86 + 32. } else { w + 52. } + 26.;
        for n in 0..if busy { 12 } else { list.len() } {
            let at = pos2(m.x + (n % cols) as f32 * (w + 22.), y + (n / cols) as f32 * tall);
            if at.y > m.h || at.y + tall < 0. { continue; }
            if busy { ui.painter().rect_filled(Rect::from_min_size(at, Vec2::splat(w)), self.round(14.), self.pal.surface.gamma_multiply(0.55)); continue; }
            let i = list[n];
            let key = format!("lib{}{n}", self.tab);
            if people { self.portrait(ui, &key, at, w, i); } else { let s = if i.kind == Kind::Playlist { i.owner.clone() } else { i.by() }; self.card(ui, &key, at, w, i, &s, self.tab == 0); }
        }
        y + (if busy { 12 } else { list.len() }).div_ceil(cols) as f32 * tall
    }
    /// Songs one below the other; only those on screen are drawn, and more are fetched near the end.
    fn songs(&mut self, ui: &mut Ui, m: Room, y: f32, what: &What, items: &[Item], order: Option<&[u32]>, plain: bool, liked: bool, moves: bool, play: impl Fn(usize) -> Play) -> f32 {
        let first = ((-y) / 58.).max(0.) as usize;
        let drag = self.dragged(ui, m, y, what, items, moves);
        for n in (first.saturating_sub(1)..items.len()).take((m.h / 58.) as usize + 3) {
            let i = &items[order.map_or(n, |o| o[n] as usize)];
            // the others make room where the dragged one would land
            let (mut aside, mut place) = (0., n + 1);
            if let Some((d, to)) = &drag {
                if n == d.from { continue; }
                aside = if d.from < n && n < *to { -58. } else if *to <= n && n < d.from { 58. } else { 0. };
                place = (place as f32 + aside / 58.) as usize;
                if self.moving() { aside = ui.ctx().animate_value_with_time(Id::unique(("aside", d.born, n)), aside, 0.12); }
            }
            let r = Rect::from_min_size(pos2(m.x, y + n as f32 * 58. + aside), vec2(m.inner(), 58.));
            let id = format!("liked{}", i.uri); // also read by the right-click menu
            let on = liked.then(|| ui.data(|d| d.get_temp::<bool>(Id::unique(&id))).unwrap_or(true));
            let hit = self.row(ui, &format!("row{n}"), r, place, i, plain, on, moves);
            self.menu_goes_on(i, || play(n));
            match hit {
                RowHit::Play => self.play(play(n)),
                RowHit::Heart => { let v = !on.unwrap_or(true); ui.data_mut(|d| d.insert_temp(Id::unique(&id), v)); self.like(i.uri.clone(), v); }
                RowHit::Drag => if let Some(p) = ui.input(|i| i.pointer.press_origin()) { self.drag = Some(Drag { what: what.clone(), from: n, uri: i.uri.clone(), grab: p.y - r.min.y, born: self.frame }); ui.ctx().request_repaint(); },
                RowHit::None => {}
            }
        }
        if let (Some((d, _)), Some(p)) = (&drag, ui.input(|i| i.pointer.latest_pos())) {
            let i = &items[d.from];
            let r = Rect::from_min_size(pos2(m.x, p.y - d.grab), vec2(m.inner(), 58.));
            self.shadow(ui, r, 14., 10, 30, 0.6);
            ui.painter().rect(r, self.round(14.), self.pal.surface, Stroke::new(1., self.pal.lavender.gamma_multiply(0.3)), StrokeKind::Inside);
            self.icon(ui, "list-music", pos2(r.min.x + 23., r.center().y), 16., self.pal.lavender);
            self.art(ui, i, Rect::from_min_size(pos2(r.min.x + 56., r.center().y - 22.), Vec2::splat(44.)), 10., 0.);
            text(ui, pos2(r.min.x + 114., r.center().y - 9.5), Align2::LEFT_CENTER, &i.name, 14., W::M, self.pal.text, r.width() - 180.);
            text(ui, pos2(r.min.x + 114., r.center().y + 9.5), Align2::LEFT_CENTER, &i.by(), 12.5, W::R, self.pal.muted, r.width() - 180.);
        }
        let end = y + items.len() as f32 * 58.;
        if end < m.h + 600. { self.more(what); }
        let s = &self.slots[what];
        if let Some(e) = s.error.clone().filter(|_| !items.is_empty()) { return self.hint(ui, m.x, end, &e); }
        end + if s.page.next.is_some() { 60. } else { 0. }
    }
    /// The song under way and the place it would go to now. Letting go puts it there, Escape puts it back.
    fn dragged(&mut self, ui: &Ui, m: Room, y: f32, what: &What, items: &[Item], moves: bool) -> Option<(Drag, usize)> {
        let d = self.drag.clone().filter(|d| d.what == *what)?;
        let (p, down, esc, dt) = ui.input(|i| (i.pointer.latest_pos(), i.pointer.primary_down(), i.key_pressed(Key::Escape), i.stable_dt.min(0.05)));
        let same = items.get(d.from).is_some_and(|i| i.uri == d.uri); // the list may have changed meanwhile
        let (Some(p), true, false) = (p, moves && same, esc) else { self.drag = None; return None };
        let to = ((p.y - d.grab + 29. - y) / 58.).max(0.) as usize; // the row its middle is over
        let to = if to > d.from { (to + 1).min(items.len()) } else { to };
        if !down {
            self.drag = None;
            if to != d.from && to != d.from + 1 {
                let place = items.get(to).map_or_else(|| items[items.len() - 1].at + 1, |i| i.at);
                if let Some(list) = self.slots.get(what).and_then(|s| s.page.head.clone()) { self.edit(&list, Edit::Move { from: items[d.from].at, to: place }); }
            }
            return None;
        }
        // near the edges the list comes along
        let pull = if p.y < 120. { p.y - 120. } else { (p.y - (m.h - 130.)).max(0.) };
        if pull != 0. { let to = self.scroll.to + pull.clamp(-90., 90.) * 9. * dt; self.scroll.go(to); self.scroll.at = self.scroll.to; }
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        ui.ctx().request_repaint();
        Some((d, to))
    }
    /// How a list is sorted, or `None` for the way it is on Spotify.
    pub fn sort_of(&self, key: &str) -> Option<(u8, bool)> { self.set.sorts.get(key).copied() }
    /// The line above the songs that sorts them. Sorting needs all songs of the list, so the rest is fetched as well.
    fn sorter(&mut self, ui: &Ui, m: Room, y: f32, key: &str, what: &What, page: &crate::spotify::Page, mine: bool) -> (f32, Option<Rc<Vec<u32>>>) {
        let now = self.sort_of(key);
        let right = pos2(m.w - m.side, y + 19.);
        let (by, down) = now.unwrap_or((0, false));
        let mut new = now;
        let wide = 390.; // of the options
        if now.is_some() {
            let r = Rect::from_center_size(pos2(right.x - wide - 22., right.y), Vec2::splat(36.));
            if self.icon_button(ui, "sortway", if down { "arrow-down" } else { "arrow-up" }, "Turn the order around", r, 17., self.pal.lavender, true) { new = Some((by, !down)); }
        }
        if let Some(n) = self.choice(ui, "sort", right, &crate::spotify::SORTS, Some(by as usize)) {
            new = match n as u8 { 0 => None, b if b == by => Some((by, !down)), b => Some((b, b == 4)) }; // what was added last is what one looks for
        }
        if new != now {
            match new { Some(s) => { self.set.sorts.insert(key.into(), s); } None => { self.set.sorts.remove(key); } }
            self.changed();
            ui.ctx().request_repaint();
        }
        if page.next.is_some() && now.is_some() {
            self.more(what);
            let t = format!("{} of {} songs so far", page.items.len(), page.total.unwrap_or(0));
            if self.slots[what].error.is_none() { text(ui, pos2(m.x, right.y), Align2::LEFT_CENTER, &t, 13., W::R, self.pal.muted, right.x - wide - 50. - m.x); }
        }
        else if mine { text(ui, pos2(m.x, right.y), Align2::LEFT_CENTER, if now.is_some() { "Choose List order to move songs" } else { "Drag a song to move it" }, 13., W::R, self.pal.muted, right.x - wide - 50. - m.x); }
        let Some(s) = now else { self.sorted = None; return (y + 52., None) };
        let at = self.slots[what].at;
        if !self.sorted.as_ref().is_some_and(|o| o.0 == *what && o.1 == s && o.2 == page.items.len() && o.3 == at) {
            self.sorted = Some((what.clone(), s, page.items.len(), at, Rc::new(crate::spotify::order(&page.items, s.0, s.1))));
        }
        (y + 52., self.sorted.as_ref().map(|o| o.4.clone()))
    }
    /// Liked Songs as a list of Spotify's, unless Spotify refused to play it as one.
    pub fn liked_list(&self) -> Option<String> { self.me.as_ref().filter(|m| !m.id.is_empty() && !self.no_liked).map(|m| format!("spotify:user:{}:collection", m.id)) }
    fn liked_page(&mut self, ui: &mut Ui, m: Room, y: f32) -> f32 {
        let y = y + 26.;
        let page = self.need(&What::Liked, 60);
        self.watch(ui, &What::Liked);
        let face = Rect::from_min_size(pos2(m.x, y), Vec2::splat(184.));
        self.shadow(ui, face, 22., 18, 44, 0.5);
        self.tile(ui, "likedface", face, 0., "", "", "");
        self.icon(ui, "heart-fill", face.center(), 74., Color32::WHITE);
        let x = face.max.x + 32.;
        spaced(ui, pos2(x, face.max.y - 124.), Align2::LEFT_CENTER, "Liked Songs", ((m.w - m.l + 10.) * 0.046).clamp(38., 64.), W::S, self.pal.text, m.w - m.side - x, -0.035);
        if let Some(n) = page.total { text(ui, pos2(x, face.max.y - 72.), Align2::LEFT_CENTER, &plural(n, "song"), 14., W::R, self.pal.muted, 300.); }
        let (r, hit) = self.button(ui, "likedplay", pos2(x, face.max.y - 44.), "Play", Some("play-fill"), false);
        let play = hit;
        if self.button(ui, "likedmix", pos2(r.max.x + 10., face.max.y - 44.), "Shuffle", Some("shuffle"), true).1 { self.mix(2); }
        self.again_button(ui, Rect::from_min_size(pos2(m.w - m.side - 36., face.max.y - 40.), Vec2::splat(36.)), &What::Liked);
        let y = self.note(ui, m, face.max.y + 30., page.note.as_deref());
        if page.items.is_empty() {
            if play { self.mix(2); }
            let s = &self.slots[&What::Liked];
            if s.busy { return y; }
            let Some(e) = s.error.clone() else { return self.hint(ui, m.x, y, "Songs you heart appear here.") };
            let y = self.stand_in(ui, m, y, e);
            return self.stand_in(ui, m, y, String::new());
        }
        let (y, order) = self.sorter(ui, m, y, "liked", &What::Liked, &page, false);
        // as a list of Spotify's it goes on past what is loaded here
        let all = self.liked_list();
        let from = |n| Play::listed(all.as_deref(), &page.items, order.as_ref().map(|o| &o[..]), n);
        if play { self.play(from(0)); }
        self.songs(ui, m, y, &What::Liked, &page.items, order.as_ref().map(|o| &o[..]), false, true, false, from)
    }

    // ---------- playlist, album, artist ----------
    fn list(&mut self, ui: &mut Ui, m: Room, y: f32, kind: Kind, id: String) -> f32 {
        let from = y;
        let y = y + 8. + 20. + 22.;
        let what = match kind { Kind::Playlist => What::Playlist(id.clone()), Kind::Album => What::Album(id.clone()), _ => What::Artist(id.clone()) };
        let uri = format!("spotify:{}:{id}", match kind { Kind::Playlist => "playlist", Kind::Album => "album", _ => "artist" });
        let mut page = self.need(&what, if kind == Kind::Playlist { 60 } else { 10 });
        if kind == Kind::Playlist { self.watch(ui, &what); }
        let mut whole = kind == Kind::Playlist;
        let mut note = page.note.clone();
        if page.head.is_none() && !self.slots[&what].busy {
            if let Some(i) = self.met(&uri) {
                // Spotify does not answer, but the name is known, playing needs nobody, and the player knows what is in the list it plays
                let mut items = vec![];
                if self.player.context.0 == uri {
                    items.extend(self.player.before.iter().rev().cloned());
                    items.extend(self.player.item.clone());
                    items.extend(self.player.next.iter().filter(|n| n.1 == "context").map(|n| n.0.clone()));
                }
                note = self.slots[&what].error.clone();
                whole = false;
                page = std::rc::Rc::new(crate::spotify::Page { head: Some(Item { total: None, ..i }), items, ..Default::default() });
            }
        }
        if let Some(o) = &page.head { self.glow(ui, m, from, o); }
        self.back_button(ui, m.x, from + 8.);
        let Some(o) = page.head.clone() else {
            if let Some(e) = self.slots[&what].error.clone() { let y = self.hint(ui, m.x, y, &e) + 20.; return self.stand_in(ui, m, y, String::new()); }
            ui.painter().rect_filled(Rect::from_min_size(pos2(m.x, y), Vec2::splat(220.)), self.round(22.), self.pal.surface.gamma_multiply(0.55));
            return y + 254.;
        };
        let art = if kind == Kind::Artist { vec2(220., 255.8) } else { Vec2::splat(220.) };
        self.art(ui, &o, Rect::from_min_size(pos2(m.x, y), art), if kind == Kind::Artist { -1. } else { 22. }, 0.);
        self.right_click(&ui.interact(Rect::from_min_size(pos2(m.x, y), art), Id::unique("mastart"), Sense::click()), &o);
        let (x, bottom) = (m.x + 254., y + art.y);
        let width = m.w - m.side - x;
        let size = ((m.w - m.l + 10.) * 0.046).clamp(34., 64.);
        let g = ui.painter().layout_job(job(&o.name, size, W::S, self.pal.text, -0.035, width, 3, Some(1.1)));
        ui.painter().galley(pos2(x, bottom - 64. - 28.3 - size * 0.08 - g.size().y), g, self.pal.text);
        let ly = bottom - 64. - 10.;
        let muted = self.pal.muted;
        let count = o.total.filter(|n| *n > 0).map(|n| plural(n, "song"));
        match kind {
            Kind::Album => { let w = self.artists(ui, "mast", pos2(x, ly), &o, 14., muted, width * 0.7); text(ui, pos2(x + w, ly), Align2::LEFT_CENTER, &format!(" · {} · {}", o.date.get(..4).unwrap_or(""), count.unwrap_or_default()), 14., W::R, muted, width * 0.3); }
            Kind::Playlist => { text(ui, pos2(x, ly), Align2::LEFT_CENTER, &[Some(o.owner.clone()).filter(|s| !s.is_empty()), count].into_iter().flatten().collect::<Vec<_>>().join(" · "), 14., W::R, muted, width); }
            _ => { text(ui, pos2(x, ly), Align2::LEFT_CENTER, "Artist", 14., W::R, muted, width); }
        }
        let (r, hit) = self.button(ui, "mastplay", pos2(x, bottom - 42.), "Play", Some("play-fill"), false);
        let play = hit;
        let (r, hit) = self.button(ui, "mastshuffle", pos2(r.max.x + 10., bottom - 42.), "Shuffle", Some("shuffle"), true);
        if hit { self.shuffled(Play::all(&o)); }
        let mine = whole && self.may_change(&o);
        if kind == Kind::Playlist {
            let on = self.pinned(&o.uri);
            if self.icon_button(ui, "mastpin", if on { "pin-fill" } else { "pin" }, if on { "Unpin from Home" } else { "Pin to Home" }, Rect::from_min_size(pos2(r.max.x + 10., bottom - 39.), Vec2::splat(36.)), 18., if on { self.pal.lavender } else { muted }, true) { self.pin(&o); }
            if mine && self.button(ui, "mastadd", pos2(r.max.x + 56., bottom - 42.), "Add songs", Some("list-plus"), true).1 { self.pick(Pick::From(o.clone())); }
        }
        let again = Rect::from_min_size(pos2(m.w - m.side - 36., bottom - 39.), Vec2::splat(36.));
        self.again_button(ui, again, &what);
        let y = bottom + 34.;
        let y = self.note(ui, m, y, note.as_deref());
        if play && (!whole || page.items.is_empty() || self.sort_of(&uri).is_none()) { self.play(Play::all(&o)); }
        if kind == Kind::Artist {
            let songs_of = What::ArtistSongs(id.clone(), o.name.clone());
            let top = self.need(&songs_of, 60);
            let y = self.songs(ui, m, y, &songs_of, &top.items, None, false, false, false, |n| songs(&top.items, n)) + if top.items.is_empty() { 0. } else { 30. };
            let y = self.shelf(ui, m, y, "Albums", "", What::ArtistAlbums(id.clone(), "album"), 60, Style::Cards(168.), "");
            let y = self.shelf(ui, m, y, "Singles and EPs", "", What::ArtistAlbums(id.clone(), "single"), 60, Style::Cards(168.), "");
            return self.shelf(ui, m, y, "Appears on", "", What::ArtistAlbums(id, "appears_on"), 60, Style::Cards(168.), "");
        }
        if page.items.is_empty() { return if note.is_some() { self.hint(ui, m.x, y - 16., "Press Play: the songs show up here as soon as the list plays.") } else { self.hint(ui, m.x, y, if page.total == Some(u32::MAX) { "Spotify does not let other apps list the songs in this playlist. Play still works." } else { "Nothing in here yet." }) }; }
        let (y, order) = if whole { self.sorter(ui, m, y, &uri, &what, &page, mine) } else { (y, None) };
        // the servers know only the list's own order, so a sorted one is sent song by song
        let from = |n| Play::listed(Some(&o.uri), &page.items, order.as_ref().map(|o| &o[..]), n);
        if play && order.is_some() { self.play(from(0)); }
        // an album's songs come without the album's name and cover
        self.songs(ui, m, y, &what, &page.items, order.as_ref().map(|o| &o[..]), kind == Kind::Album, false, mine && order.is_none(), from)
    }
    /// Memory in MB, measured every two seconds while somebody looks at it.
    fn memory_now(&self, ui: &Ui) -> u64 {
        let id = Id::unique("memorynow");
        ui.ctx().request_repaint_after(Duration::from_secs(2));
        if let Some((t, mb)) = ui.data(|d| d.get_temp::<(Instant, u64)>(id)) { if t.elapsed() < Duration::from_millis(1900) { return mb; } }
        let mb = (os::memory() + (1 << 19)) >> 20;
        ui.data_mut(|d| d.insert_temp(id, (Instant::now(), mb)));
        mb
    }
    /// Asks Spotify for the newest state of a page.
    fn again_button(&mut self, ui: &Ui, r: Rect, what: &What) {
        let busy = self.slots.get(what).is_some_and(|s| s.busy);
        if self.icon_button(ui, "again", "rotate-ccw", if busy { "Asking Spotify…" } else { "Ask Spotify again" }, r, 16., self.pal.muted, !busy) { self.renew(what); }
    }
    /// Why a page may be older than usual.
    fn note(&mut self, ui: &Ui, m: Room, y: f32, note: Option<&str>) -> f32 {
        let Some(n) = note else { return y };
        self.icon(ui, "clock", pos2(m.x + 9., y + 9.), 15., self.pal.muted);
        y + para(ui, pos2(m.x + 27., y), n, 13., W::R, self.pal.muted, (m.inner() - 30.).min(760.), 1.4) + 18.
    }
    /// The head of a page in the colour of its own cover, fading into the song's.
    fn glow(&mut self, ui: &Ui, m: Room, y: f32, i: &Item) {
        let Some(a) = self.tint(i) else { ui.ctx().request_repaint_after(Duration::from_millis(120)); return };
        let t = self.fade(ui, ("glow", &i.uri), true, 0.35);
        let p = Pal::new(a, true);
        let mut mesh = Mesh::default();
        for (dy, k) in [(-TOP, 0.62), (90., 0.5), (400., 0.)] { mesh.colored_vertex(pos2(0., y + dy), p.deep.gamma_multiply(k * t)); mesh.colored_vertex(pos2(m.w, y + dy), p.deep.gamma_multiply(k * 0.55 * t)); }
        for i in [0u32, 2] { mesh.add_triangle(i, i + 1, i + 2); mesh.add_triangle(i + 2, i + 1, i + 3); }
        ui.painter().add(mesh);
    }
    fn back_button(&mut self, ui: &Ui, x: f32, y: f32) {
        let (r, c) = self.link(ui, "back", pos2(x + 23., y + 10.), "Back", 14., W::R, self.pal.muted, 100., false);
        self.icon(ui, "arrow-left", pos2(x + 8., r.center().y), 16., self.pal.muted);
        if c || hot(ui, Rect::from_min_size(pos2(x, y), vec2(22., 20.)), "backicon", &self.pal).clicked() { self.back(); }
    }

    // ---------- search ----------
    fn asked(&mut self, s: &mut Search, ui: &Ui) -> Option<What> {
        let t = s.text.trim().to_string();
        if t.chars().count() < 2 { s.sent.clear(); return None; }
        if t != s.sent {
            let w = *s.when.get_or_insert_with(Instant::now);
            if w.elapsed() > Duration::from_millis(650) || ui.input(|i| i.key_pressed(Key::Enter)) { s.sent = t; s.when = None; } else { ui.ctx().request_repaint_after(Duration::from_millis(100)); }
        }
        (!s.sent.is_empty()).then(|| What::Search(s.sent.clone(), 10))
    }
    fn search_page(&mut self, ui: &mut Ui, m: Room, y: f32) -> f32 {
        let y = y + 22.;
        let mut s = std::mem::replace(&mut self.find, Search::new());
        let r = Rect::from_min_size(pos2(m.x, y), vec2(m.inner(), 64.));
        if self.box_field(ui, "search", r, &mut s.text, "What do you want to hear?", 22., 22., 22.).changed() { s.when = Some(Instant::now()); }
        let what = self.asked(&mut s, ui);
        self.find = s;
        let y = y + 90.;
        let Some(what) = what else {
            let mut y = y;
            let recent = self.set.searches.clone();
            if !recent.is_empty() {
                text(ui, pos2(m.x, y + 11.5), Align2::LEFT_CENTER, "Searched before", 21., W::S, self.pal.text, 300.);
                if self.link(ui, "searchclear", pos2(m.w - m.side - 34., y + 12.), "Clear", 13., W::R, self.pal.muted, 60., false).1 { self.set.searches.clear(); self.changed(); }
                y += 42.;
                let mut x = m.x;
                for (n, s) in recent.iter().enumerate() {
                    let w = ui.painter().layout_job(job(s, 14., W::M, Color32::WHITE, 0., 260., 1, None)).size().x + 54.;
                    if x + w > m.w - m.side { x = m.x; y += 48.; }
                    let r = Rect::from_min_size(pos2(x, y), vec2(w, 40.));
                    let res = hot(ui, r, ("recent", n), &self.pal);
                    res.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, s));
                    let t = self.fade(ui, ("recenth", n), res.hovered(), 0.15);
                    ui.painter().rect(r, self.round(14.), lerp(self.pal.bg2, self.pal.deep, t * 0.6).gamma_multiply(0.85), Stroke::new(1., self.pal.line()), StrokeKind::Inside);
                    self.icon(ui, "clock", pos2(x + 21., r.center().y), 15., self.pal.muted);
                    text(ui, pos2(x + 38., r.center().y), Align2::LEFT_CENTER, s, 14., W::M, self.pal.text, 260.);
                    if res.clicked() { self.find = Search { text: s.clone(), ..Search::new() }; ui.ctx().request_repaint(); }
                    x += w + 10.;
                }
                y += 40. + 36.;
            }
            text(ui, pos2(m.x, y + 11.5), Align2::LEFT_CENTER, "Or start with a mood", 21., W::S, self.pal.text, 400.);
            return self.moods(ui, m, y + 42., 2);
        };
        let page = self.need(&what, 10);
        self.more(&what);
        let further = page.next.is_some() || self.slots[&what].busy && page.note.is_some();
        let slow = self.slots[&what].error.is_some();
        if page.items.is_empty() {
            if further { 
                let y = self.note(ui, m, y, page.note.as_deref().map(|n| n.replacen("Found", "Searching", 1)).as_deref());
                let y = self.further(ui, m, y, slow);
                if !slow { return y; }
                let y = self.stand_in(ui, m, y + 24., String::new());
                return self.stand_in(ui, m, y, String::new());
            }
            let s = &self.slots[&what];
            if s.busy { return y; }
            let q = &self.find.sent;
            let e = match (s.error.clone(), self.api.refused().filter(|_| page.note.is_some())) {
                (Some(e), _) => e,
                (_, Some(t)) => format!("Nothing found for “{q}” without Spotify’s own search, which answers again {}. A link copied from Spotify works here at any time.", crate::spotify::clock(t)),
                _ => return self.hint(ui, m.x, y, &format!("Spotify found nothing for “{q}”.")),
            };
            let y = self.hint(ui, m.x, y, &e) + 20.;
            let y = self.stand_in(ui, m, y, String::new());
            return self.stand_in(ui, m, y, String::new());
        }
        let y = self.note(ui, m, y, page.note.as_deref());
        let of = |k: Kind| page.items.iter().filter(|i| i.kind == k).cloned().collect::<Vec<_>>();
        let tracks = of(Kind::Track);
        let mut y = self.songs(ui, m, y, &what, &tracks, None, false, false, false, |n| songs(&tracks, n));
        if further { y = self.further(ui, m, y, slow); }
        y += 40.;
        for (t, k, st) in [("Artists", Kind::Artist, Style::Portraits), ("Albums", Kind::Album, Style::Cards(168.)), ("Playlists", Kind::Playlist, Style::Cards(168.))] {
            let l = of(k);
            if l.is_empty() { continue; }
            let tall = 53. + if let Style::Cards(w) = st { w + 52. } else { 217. };
            if y < m.h && y + tall > 0. { self.shelf_of(ui, m, y, t, "", &l, false, st, "", tall); }
            y += tall + 44.;
        }
        if page.note.is_some() && self.find.sent.starts_with("genre:") { y = self.stand_in(ui, m, y, String::new()); }
        y
    }
    /// Songs that are still being looked for.
    fn further(&mut self, ui: &Ui, m: Room, y: f32, slow: bool) -> f32 {
        text(ui, pos2(m.x, y + 20.), Align2::LEFT_CENTER, if slow { "The search outside Spotify does not answer right now. Trying again in a few seconds…" } else { "Looking further. That can take a few seconds…" }, 13., W::R, self.pal.muted, m.inner());
        if slow { return y + 44.; }
        for n in 0..4 { ui.painter().rect_filled(Rect::from_min_size(pos2(m.x, y + 44. + n as f32 * 58.), vec2(m.inner(), 50.)), self.round(14.), self.pal.surface.gamma_multiply(0.4 - 0.09 * n as f32)); }
        y + 44. + 4. * 58.
    }
    pub fn pick(&mut self, p: Pick) { self.palette = Some(Search { pick: Some(p), ..Search::new() }); self.focus = Some(Id::unique("palette")); self.ctx.request_repaint(); }
    fn palette(&mut self, ui: &mut Ui, s: Rect) {
        let Some(mut p) = self.palette.take() else { return };
        ui.painter().rect_filled(s, 0, self.pal.bg.gamma_multiply(0.66));
        let shade = ui.interact(s, Id::unique("shade"), Sense::click());
        let w = 600f32.min(s.width() - 80.);
        let q = p.text.trim().to_lowercase();
        let playing = self.now.playing;
        type Act = Box<dyn FnOnce(&mut App)>;
        let mut hits: Vec<(String, String, Option<Item>, &str, &str, Act)> = vec![];
        let mut own: Vec<(&str, &str, Act)> = DOCK.iter().map(|(v, n, i)| { let v = v.clone(); (*n, *i, Box::new(move |a: &mut App| a.go(v)) as Act) }).collect();
        own.push(("Settings", "settings", Box::new(|a| a.go(View::Settings))));
        own.push((if self.gaming { "Turn Gaming Mode off" } else { "Turn Gaming Mode on" }, "gamepad-2", Box::new(|a| { let g = !a.gaming; a.gaming(g, false) })));
        own.push((if playing { "Pause" } else { "Play" }, if playing { "pause" } else { "play" }, Box::new(|a| a.toggle())));
        own.push(("Next song", "skip-forward", Box::new(|a| a.skip(true))));
        own.push(("Previous song", "skip-back", Box::new(|a| a.skip(false))));
        let pick = p.pick.clone();
        if pick.is_some() { own.clear(); }
        let mut hint = "Search songs, artists, pages…".to_string();
        let what = if matches!(pick, Some(Pick::Into(_))) { None } else { self.asked(&mut p, ui) };
        if let Some(Pick::Into(song)) = &pick {
            hint = format!("Add “{}” to…", song.name);
            let page = self.need(&What::Playlists, 5);
            for l in page.items.iter().filter(|l| self.may_change(l) && l.name.to_lowercase().contains(&q)) {
                let (to, i) = (l.clone(), song.clone());
                hits.push((l.name.clone(), l.total.map_or(String::new(), |n| plural(n, "song")), Some(l.clone()), "", "Add", Box::new(move |a| a.edit(&to, Edit::Add(i)))));
            }
            if hits.is_empty() && !self.slots[&What::Playlists].busy { let t = self.slots[&What::Playlists].error.clone().unwrap_or_else(|| if q.is_empty() { "You have no playlists of your own yet." } else { "None of your playlists has this name." }.into()); hits.push((t, String::new(), None, "list-music", "", Box::new(|_| {}))); }
        } else if let Some(Pick::From(list)) = &pick {
            hint = format!("Find songs for {}", list.name);
            let from = what.clone().unwrap_or(What::Recent); // what was heard last is a good start
            let (page, there) = (self.need(&from, 10), self.need(&What::Playlist(list.id.clone()), 60));
            if what.is_some() { self.more(&from); }
            self.more(&What::Playlist(list.id.clone())); // to know what is in it already
            for i in page.items.iter().filter(|i| i.kind == Kind::Track && !i.uri.is_empty()).take(20) {
                let has = p.added.contains(&i.uri) || there.items.iter().any(|t| t.uri == i.uri);
                let (to, i2) = (list.clone(), i.clone());
                hits.push((i.name.clone(), i.by(), Some(i.clone()), "", if has { "In the list" } else { "Add" }, Box::new(move |a| if !has { a.edit(&to, Edit::Add(i2)) })));
            }
        } else if let Some(what) = &what {
            let page = self.need(what, 10);
            self.more(what);
            let mut n = [0; 4];
            let tracks: Vec<Item> = page.items.iter().filter(|i| i.kind == Kind::Track).cloned().collect();
            for i in &page.items {
                let k = i.kind as usize;
                n[k] += 1;
                if n[k] > if i.kind == Kind::Track { 5 } else { 3 } { continue; }
                let (at, ts, it) = (n[k] - 1, tracks.clone(), i.clone());
                hits.push((i.name.clone(), if i.kind == Kind::Playlist { i.owner.clone() } else { i.by() }, Some(i.clone()), "", ["Play", "Album", "Playlist", "Artist"][k], if i.kind == Kind::Track { Box::new(move |a| a.play(songs(&ts, at))) } else { Box::new(move |a| a.open(&it)) }));
            }
        }
        let mut first = 0;
        for (n, i, f) in own {
            let n_ = n.to_lowercase();
            if !n_.contains(&q) { continue; }
            let h = (n.to_string(), String::new(), None, i, "", f);
            if n_.starts_with(&q) { hits.insert(first, h); first += 1; } else { hits.push(h); } // a page of VOISIFY meant by name comes before songs
        }
        if what.is_some() && pick.is_none() { let t = p.text.trim().to_string(); hits.push((format!("See everything for “{t}”"), String::new(), None, "search", "", Box::new(move |a| { a.find = Search { text: t, ..Search::new() }; a.go(View::Search); }))); }
        let (down, up, enter) = ui.input(|i| (i.key_pressed(Key::ArrowDown), i.key_pressed(Key::ArrowUp), i.key_pressed(Key::Enter)));
        let n = hits.len().max(1);
        if down { p.at = (p.at + 1) % n; }
        if up { p.at = (p.at + n - 1) % n; }
        p.at = p.at.min(n - 1);
        let show = ((440f32.min(s.height() * 0.56) - 16.) / 52.).floor() as usize;
        let from = p.at.saturating_sub(show.saturating_sub(1)).min(n.saturating_sub(show));
        let r = Rect::from_min_size(pos2((s.width() - w) / 2., s.height() * 0.13), vec2(w, 62. + 16. + hits.len().min(show) as f32 * 52.));
        self.shadow(ui, r.shrink(16.), 22., 40, 90, 1.);
        ui.painter().rect(r, self.round(22.), self.pal.bg2, Stroke::new(1., self.pal.lavender.gamma_multiply(0.16)), StrokeKind::Inside);
        ui.interact(r, Id::unique("palettebg"), Sense::click());
        ui.painter().hline(r.x_range(), r.min.y + 62., Stroke::new(1., self.pal.line()));
        self.icon(ui, "search", pos2(r.min.x + 27., r.min.y + 31.), 18., self.pal.muted);
        let esc = Rect::from_min_size(pos2(r.max.x - 18. - 33., r.min.y + 19.), vec2(33., 23.));
        ui.painter().rect_stroke(esc, self.round(7.), Stroke::new(1., self.pal.line()), StrokeKind::Inside);
        text(ui, esc.center(), Align2::CENTER_CENTER, "Esc", 11.5, W::M, self.pal.muted, 40.);
        let f = self.field(ui, "palette", Rect::from_min_max(pos2(r.min.x + 49., r.min.y + 10.), pos2(esc.min.x - 13., r.min.y + 52.)), &mut p.text, &hint, 18., W::R, false);
        if f.changed() { p.at = 0; p.when = Some(Instant::now()); }
        f.request_focus();
        let mut done = shade.clicked().then_some(usize::MAX);
        // Enter in the same frame as the last letters counts for the list those letters lead to
        let enter = std::mem::take(&mut p.enter) || enter;
        if enter && f.changed() { p.enter = true; ui.ctx().request_repaint(); } else if enter && !hits.is_empty() { done = Some(p.at); }
        for (k, h) in hits.iter().enumerate().skip(from).take(show) {
            let l = Rect::from_min_size(pos2(r.min.x + 8., r.min.y + 70. + (k - from) as f32 * 52.), vec2(w - 16., 52.));
            let res = hot(ui, l, ("hit", k), &self.pal);
            if res.hovered() && ui.input(|i| i.pointer.delta() != Vec2::ZERO) { p.at = k; }
            if k == p.at { ui.painter().rect_filled(l, self.round(14.), self.pal.primary.gamma_multiply(0.17)); }
            let ic = Rect::from_min_size(pos2(l.min.x + 8., l.center().y - 19.), Vec2::splat(38.));
            if let Some(i) = &h.2 { self.art(ui, i, ic, 10., 0.); } else { self.icon(ui, h.3, ic.center(), 18., self.pal.muted); }
            let e = text(ui, pos2(l.max.x - 11., l.center().y), Align2::RIGHT_CENTER, h.4, 12., W::R, self.pal.muted, 80.);
            let (tx, tw) = (ic.max.x + 13., e.min.x - ic.max.x - 26.);
            if h.1.is_empty() { text(ui, pos2(tx, l.center().y), Align2::LEFT_CENTER, &h.0, 14., W::M, self.pal.text, tw); }
            else { text(ui, pos2(tx, l.center().y - 9.), Align2::LEFT_CENTER, &h.0, 14., W::M, self.pal.text, tw); text(ui, pos2(tx, l.center().y + 9.5), Align2::LEFT_CENTER, &h.1, 12.5, W::R, self.pal.muted, tw); }
            if res.clicked() { done = Some(k); }
        }
        match done {
            None => self.palette = Some(p),
            Some(k) if k < hits.len() => {
                let h = hits.swap_remove(k);
                // several songs in a row: the box stays until Escape or a click beside it
                if let (Some(Pick::From(_)), Some(i)) = (&pick, &h.2) { p.added.push(i.uri.clone()); self.palette = Some(p); }
                (h.5)(self);
            }
            Some(_) => {}
        }
    }

    // ---------- settings ----------
    fn settings(&mut self, ui: &mut Ui, m: Room, y: f32) -> f32 {
        const PARTS: [(&str, &str); 8] = [("Colors", "palette"), ("Layout", "sliders-horizontal"), ("Movement", "sparkles"), ("Sound", "volume-2"), ("Games and Windows", "gamepad-2"), ("Keys", "keyboard"), ("Account", "user"), ("iPhone remote", "smartphone")];
        let whole = 940f32.min(m.w - m.l - 60.);
        let left = m.l + (m.w - m.l - whole) / 2.;
        let top = y + 22.;
        self.title(ui, left, top, "Settings");
        let nav = top + 48.5 + 26.;
        for (n, (name, icon)) in PARTS.iter().enumerate() {
            let r = Rect::from_min_size(pos2(left - 12., nav + n as f32 * 44.), vec2(208., 40.));
            let res = hot(ui, r, ("part", n), &self.pal);
            res.widget_info(|| egui::WidgetInfo::selected(egui::Role::Tab, true, self.section == n, *name));
            let (on, t) = (self.section == n, self.fade(ui, ("parth", n), res.hovered(), 0.15));
            if on || t > 0. { ui.painter().rect_filled(r, self.round(14.), if on { self.pal.primary.gamma_multiply(0.2) } else { self.pal.lift().gamma_multiply(t) }); }
            self.icon(ui, icon, pos2(r.min.x + 22., r.center().y), 17., if on { self.pal.lavender } else { self.pal.muted });
            text(ui, pos2(r.min.x + 44., r.center().y), Align2::LEFT_CENTER, name, 14., W::M, if on { self.pal.text } else { lerp(self.pal.muted, self.pal.text, t) }, 160.);
            if res.clicked() && !on { self.section = n; self.scroll = Scroll::default(); self.entered = Instant::now(); }
        }
        text(ui, pos2(left + 10., nav + PARTS.len() as f32 * 44. + 22.), Align2::LEFT_CENTER, &format!("VOISIFY {}", env!("CARGO_PKG_VERSION")), 12.5, W::R, self.pal.muted, 200.);
        let (x, end) = (left + 236., left + whole - 20.);
        let w = end - x;
        let mut y = nav;
        let before = self.set.clone();
        // a panel is drawn behind its lines once its height is known
        let mut open: Option<(egui::layers::ShapeIdx, f32)> = None;
        macro_rules! close { () => { if let Some((id, from)) = open.take() {
            ui.painter().set(id, egui::epaint::RectShape::new(Rect::from_min_max(pos2(x - 20., from), pos2(end + 20., y)), self.round(20.), self.pal.bg2.gamma_multiply(0.72), Stroke::new(1., self.pal.line()), StrokeKind::Inside));
            y += 16.;
        } } }
        macro_rules! panel { () => { close!(); open = Some((ui.painter().add(egui::Shape::Noop), y)); } }
        macro_rules! line { ($label:expr, $note:expr, $h:ident, $control:expr) => {{
            if open.is_some_and(|o| o.1 < y) { ui.painter().hline(x..=end, y, Stroke::new(1., self.pal.line().gamma_multiply(0.7))); }
            let note: &str = $note;
            let nw = (w - 270.).max(180.);
            let nh = if note.is_empty() { 0. } else { ui.painter().layout_job(job(note, 12.5, W::R, Color32::WHITE, 0., nw, 6, Some(1.45))).size().y };
            let $h = (20.3 + nh + 26.).max(58.);
            let ty = y + ($h - 20.3 - nh) / 2.;
            text(ui, pos2(x, ty + 10.), Align2::LEFT_CENTER, $label, 14., W::M, self.pal.text, w - 200.);
            if nh > 0. { para(ui, pos2(x, ty + 20.3), note, 12.5, W::R, self.pal.muted, nw, 1.45); }
            $control;
            y += $h;
        }} }
        macro_rules! toggle { ($label:expr, $note:expr, $f:ident) => { line!($label, $note, h, if self.switch(ui, $label, pos2(end, y + h / 2.), self.set.$f) { self.set.$f ^= true; }) } }
        macro_rules! range { ($label:expr, $note:expr, $f:ident, $lo:expr, $hi:expr) => { line!($label, $note, h, {
            let (lo, hi) = ($lo as f32, $hi as f32);
            text(ui, pos2(end - 250., y + h / 2.), Align2::RIGHT_CENTER, &format!("{}%", self.set.$f), 12.5, W::R, self.pal.muted, 60.);
            if let Some((v, _)) = self.slider(ui, $label, Rect::from_min_size(pos2(end - 236., y + h / 2. - 10.), vec2(236., 20.)), (self.set.$f as f32 - lo) / (hi - lo), Knob::Big, true) { self.set.$f = (lo + v * (hi - lo)).round() as u8; }
        }) } }
        macro_rules! pick { ($label:expr, $note:expr, $f:ident, $opts:expr) => { line!($label, $note, h, {
            let opts = $opts;
            let names: Vec<&str> = opts.iter().map(|o| o.1).collect();
            let now = opts.iter().position(|o| self.set.$f == o.0);
            if let Some(n) = self.choice(ui, $label, pos2(end, y + h / 2.), &names, now) { self.set.$f = opts[n].0.clone(); }
        }) } }

        match self.section {
            0 => {
                panel!();
                y += 20.;
                y = self.themes(ui, x, y, w) + 4.;
                line!("Your own color", "Drag to any color you like.", h, {
                    let r = Rect::from_min_size(pos2(end - 236., y + h / 2. - 10.), vec2(236., 20.));
                    let c = self.set.custom;
                    let hue = Lch::from_rgb(c[0], c[1], c[2]).2.rem_euclid(std::f32::consts::TAU) / std::f32::consts::TAU;
                    if let Some(v) = self.rainbow(ui, r, hue, self.set.tone == Tone::Custom) { let c = Lch(0.63, 0.2, v * std::f32::consts::TAU).rgb(); self.set.custom = [c.r(), c.g(), c.b()]; self.set.tone = Tone::Custom; }
                });
                panel!();
                pick!("Background", "", back, [(Back::Artwork, "Cover of the song"), (Back::Haze, "Haze"), (Back::Plain, "Black")]);
                if self.set.back == Back::Artwork {
                    range!("Blur", "", blur, 0, 100);
                    range!("Tint", "How strongly the cover takes the color above.", tint, 0, 100);
                    range!("Brightness", "", brightness, 0, 100);
                }
            }
            1 => {
                panel!();
                range!("Size of everything", "", zoom, 80, 130);
                range!("Cover on Home", "", cover, 60, 120);
                range!("Rounded corners", "", corners, 0, 150);
                panel!();
                pick!("Your library on the left", "The button on top of it folds it out, too.", side, [(1u8, "Covers"), (2, "With names"), (0, "Off")]);
                toggle!("Player bar on Home from the start", "Off: it appears once the big one is out of sight.", mini_on_home);
                toggle!("Volume in the player bar", "", mini_volume);
                toggle!("Show the time that is left", "You can also click the time next to the line.", time_left);
                close!();
                y += 14.;
                text(ui, pos2(x, y + 4.), Align2::LEFT_CENTER, "Rows on Home", 17., W::S, self.pal.text, 300.);
                y += 26.;
                panel!();
                let mut moved = None;
                for n in 0..self.set.rows.len() {
                    let (name, on) = self.set.rows[n].clone();
                    line!(&name, "", h, {
                        if self.switch(ui, &format!("row{name}"), pos2(end, y + h / 2.), on) { self.set.rows[n].1 ^= true; }
                        for (k, ic, ok) in [(0, "arrow-up", n > 0), (1, "arrow-down", n + 1 < ROWS.len())] {
                            let r = Rect::from_min_size(pos2(end - 132. + k as f32 * 34., y + h / 2. - 16.), Vec2::splat(32.));
                            if self.icon_button(ui, &format!("mv{name}{k}"), ic, if k == 0 { "Move up" } else { "Move down" }, r, 16., self.pal.muted, ok) { moved = Some((n, if k == 0 { n - 1 } else { n + 1 })); }
                        }
                    });
                }
                if let Some((a, b)) = moved { self.set.rows.swap(a, b); }
            }
            2 => {
                panel!();
                toggle!("Animations", "Pages rising into place, color changes, hover effects.", animate);
                toggle!("Smooth scrolling", "", smooth_scroll);
                range!("Scroll speed", "", scroll_speed, 40, 250);
                toggle!("Mouse wheel changes the volume", "While the pointer is over a volume bar.", wheel_volume);
            }
            3 => {
                panel!();
                let q = self.now.quality.clone();
                line!("Quality now", "Spotify’s player picks the best your plan and connection allow, up to lossless.", h, { text(ui, pos2(end, y + h / 2.), Align2::RIGHT_CENTER, if q.is_empty() { "Nothing playing" } else { &q }, 14., W::M, if q.is_empty() { self.pal.muted } else { self.pal.lavender }, 220.); });
                pick!("Same loudness", "Quiet and loud songs at one level.", normalize, [("auto".to_string(), "Auto"), ("off".into(), "Off"), ("quiet".into(), "Quiet"), ("normal".into(), "Normal"), ("loud".into(), "Loud")]);
                let name = if !self.set.eq_on { "Off".to_string() } else if self.set.eq_name.is_empty() { "My own".into() } else { self.set.eq_name.clone() };
                line!("Equalizer", &format!("Ten bands, 16 ready-made curves, and volume up to 400 %. Now: {name}."), h, { if self.button(ui, "openeq", pos2(end - 80., y + h / 2. - 21.), "Open", None, true).1 { self.eq_open = true; self.tune(); } });
                toggle!("Exclusive sound", "Hands the sound card to VOISIFY alone for the purest sound. Games and other apps are silent meanwhile, and the equalizer is off.", exclusive);
                toggle!("Lyrics", "From lrclib.net, a free collection. Title, artist, album and length of the song go there, only while you have the lyrics open.", lyrics);
                panel!();
                let left = self.sleep.map(|s| s.1.saturating_duration_since(Instant::now()).as_secs().div_ceil(60));
                line!("Sleep timer", &left.map_or("Pauses the music after a while.".to_string(), |n| format!("The music pauses in {n} min.")), h, {
                    let now = self.sleep.map_or(Some(0), |s| [15, 30, 60, 90].iter().position(|m| *m == s.0).map(|p| p + 1));
                    if let Some(n) = self.choice(ui, "sleep", pos2(end, y + h / 2.), &["Off", "15 min", "30 min", "1 h", "1 h 30"], now) { self.sleep = (n > 0).then(|| { let m = [15, 30, 60, 90][n - 1]; (m, Instant::now() + Duration::from_secs(m as u64 * 60)) }); }
                });
            }
            4 => {
                panel!();
                let mb = self.memory_now(ui);
                let note = match self.gaming_for() { Some(t) => format!("On for {} min. No animations, a plain background, and pictures let go. VOISIFY itself holds {mb} MB of memory now.", t.as_secs() / 60), None => format!("Stops all animation, lets go of pictures, and lets your game go first. VOISIFY itself holds {mb} MB of memory now.") };
                line!("Gaming Mode", &note, h, if self.switch(ui, "gamingswitch", pos2(end, y + h / 2.), self.gaming) { let on = !self.gaming; self.gaming(on, false); });
                toggle!("Gaming Mode by itself", "On while a game or video fills the screen, also in a borderless window, and off again afterwards.", auto_gaming);
                line!("Mini window", "A small player that stays on top of other windows. Ctrl M switches back and forth.", h, { if self.button(ui, "trysmall", pos2(end - 82., y + h / 2. - 21.), "Try it", None, true).1 { self.wins.push(Win::Small); } });
                line!("Big screen", "Only the music, for a second monitor. F11 or a click on the cover.", h, { if self.button(ui, "trybig", pos2(end - 82., y + h / 2. - 21.), "Try it", None, true).1 { self.big_screen(); } });
                panel!();
                toggle!("Show on Discord", "While music plays on this PC, your profile shows the song and its cover, with a button to listen to it on VOISIFY and one to download VOISIFY.", discord);
                if self.set.discord {
                    let good = crate::discord::is_id(&self.set.discord_id);
                    let said = if !good { "17 to 20 digits, from your application on Discord’s page." } else if self.discord.said.is_empty() { "Shows up as soon as a song plays." } else { &self.discord.said }.to_string();
                    line!("Application ID", &said, h, {
                        let r = Rect::from_min_size(pos2(end - 236., y + h / 2. - 20.), vec2(236., 40.));
                        ui.painter().rect(r, self.round(12.), self.pal.bg2, Stroke::new(1., self.pal.line()), StrokeKind::Inside);
                        let mut id = self.set.discord_id.clone();
                        self.field(ui, "discord-id", r.shrink2(vec2(14., 4.)), &mut id, "Paste it here", 13., W::M, false);
                        self.set.discord_id = id.chars().filter(|c| c.is_ascii_digit()).take(20).collect();
                    });
                    if !good { line!("You have none yet?", "On Discord’s page: New Application, call it VOISIFY, then copy its Application ID.", h, { if self.button(ui, "discordpage", pos2(end - 118., y + h / 2. - 21.), "Open page", None, true).1 { if let Err(e) = os::open("https://discord.com/developers/applications") { self.say(e); } } }); }
                }
                panel!();
                toggle!("Keep playing in the tray when closed", "", close_to_tray);
                toggle!("Start with Windows", "Quietly, in the tray.", autostart);
            }
            5 => {
                panel!();
                for (k, what) in [("Space", "Play or pause"), ("Ctrl ← →", "Previous, next song"), ("↑ ↓", "Volume"), ("M", "Mute"), ("L", "Like the song"), ("Q", "Up next"), ("T", "Lyrics"), ("E", "Equalizer"), ("D", "Devices"), ("Ctrl K", "Search from anywhere"), ("Ctrl M", "Mini window"), ("F11", "Big screen"), ("Alt ←", "Back"), ("Right click", "Everything you can do with a song, album or playlist")] {
                    line!(what, "", h, {
                        let g = ui.painter().layout_job(job(k, 12.5, W::M, self.pal.text, 0., 200., 1, None));
                        let r = Rect::from_min_size(pos2(end - g.size().x - 20., y + h / 2. - 14.), vec2(g.size().x + 20., 28.));
                        ui.painter().rect(r, self.round(9.), self.pal.surface, Stroke::new(1., self.pal.lavender.gamma_multiply(0.18)), StrokeKind::Inside);
                        ui.painter().galley(r.center() - g.size() / 2., g, self.pal.text);
                    });
                }
            }
            7 => {
                panel!();
                let on = !self.set.phone.is_empty();
                line!("iPhone remote", "Your iPhone controls the music on this PC while both are in the same Wi-Fi. They talk to each other directly, without a server.", h, if self.switch(ui, "phone", pos2(end, y + h / 2.), on) { self.phone_switch(!on); });
                if let Some(e) = self.phones.trouble.clone().filter(|_| on) { line!("It cannot start", &e, h, { let _ = h; }); }
                else if on {
                    let code = self.phone_code();
                    ui.painter().hline(x..=end, y, Stroke::new(1., self.pal.line().gamma_multiply(0.7)));
                    y += 24.;
                    // black on white with an empty edge, on whole pixels: cameras read nothing else as well
                    let ppp = ui.ctx().pixels_per_point();
                    if let Some(q) = code {
                        let n = q.size() + 8;
                        let dot = (248. * ppp / n as f32).floor().max(2.) / ppp;
                        let r = Rect::from_min_size(pos2((x * ppp).round() / ppp, (y * ppp).round() / ppp), Vec2::splat(dot * n as f32));
                        ui.painter().rect_filled(r, self.round(14.), Color32::WHITE);
                        let mut m = Mesh::default();
                        for v in 0..q.size() { for u in 0..q.size() { if q.get_module(u, v) { m.add_colored_rect(Rect::from_min_size(r.min + vec2((u + 4) as f32 * dot, (v + 4) as f32 * dot), Vec2::splat(dot)), Color32::BLACK); } } }
                        ui.painter().add(m);
                    } else { ui.ctx().request_repaint_after(Duration::from_millis(100)); }
                    let (tx, tw) = (x + 278., w - 278.);
                    self.step(ui, 1, tx, y);
                    let mut ty = self.words(ui, "getphone", tx + 26., y, tw - 26., &[("Install the VOISIFY app on your iPhone first: ", ""), ("how to install it", "https://github.com/sebxboss/voisify/blob/main/docs/IPHONE.md#install"), (". Without the app, the camera finds “no usable data” in this code.", "")]) + 12.;
                    for (n, t) in ["Open the iPhone’s Camera and point it at this code.", "Tap “Open in VOISIFY”. If the iPhone or Windows asks about the local network, allow it."].iter().enumerate() {
                        self.step(ui, n + 2, tx, ty);
                        ty += para(ui, pos2(tx + 26., ty), t, 14., W::R, self.pal.text, tw - 26., 1.45) + 12.;
                    }
                    let c = self.phones.count();
                    ty += 4. + para(ui, pos2(tx, ty + 4.), match c { 0 => "Waiting for your iPhone…", 1 => "Your iPhone is connected.", _ => "Your iPhones are connected." }, 14., W::M, self.pal.lavender, tw, 1.45);
                    para(ui, pos2(tx, ty + 8.), "The code works like a key. Switching this off and on again makes a new one, and every iPhone has to scan it anew.", 12.5, W::R, self.pal.muted, tw, 1.45);
                    y += 248. + 24.;
                }
            }
            _ => {
                panel!();
                let name = self.me.as_ref().map_or("Connected".to_string(), |m| m.name.clone());
                line!(&name, "Your sign-in is stored in Windows Credential Manager, on this PC only.", h, { let r = self.button(ui, "logout", pos2(end - 118., y + h / 2. - 21.), "Disconnect", None, true); if r.1 { self.logout(""); return y; } });
                let (label, note) = match &self.status { Status::Ready => ("The player works".to_string(), "Soloist by Spotify, running in the background.".to_string()), Status::Failed(e) => ("The player has a problem".into(), e.clone()), _ => ("The player is not ready".into(), "".into()) };
                line!(&label, &note, h, { if self.button(ui, "setup", pos2(end - 122., y + h / 2. - 21.), "Set up again", None, true).1 { self.engine.order(engine::Order::Unpair); self.go(View::Player); } });
                let (n, no) = (self.api.busy(), self.api.refused());
                line!("Questions to Spotify", &format!("{n} in the last hour. Spotify limits how many your key may ask, so VOISIFY remembers the answers.{}", no.map_or(String::new(), |t| format!(" Some are refused for now; Spotify answers again {}.", crate::spotify::clock(t)))), h, { let _ = h; });
                line!("Something wrong?", "The report says what the player did last, song titles included. It holds no keys or passwords.", h, { if self.button(ui, "report", pos2(end - 122., y + h / 2. - 21.), "Copy report", None, true).1 { let r = self.report(); ui.ctx().copy_text(r); self.say("Report copied. Paste it wherever you ask for help."); } });
                panel!();
                line!("Start over with the look", "Colors, layout and movement as they were in the beginning. Pins and sign-in stay.", h, { if self.button(ui, "reset", pos2(end - 118., y + h / 2. - 21.), "Reset look", None, true).1 {
                    let (d, s) = (crate::store::Settings::default(), self.set.clone());
                    self.set = crate::store::Settings { client_id: s.client_id, signed_in: s.signed_in, pins: s.pins, volume: s.volume, normalize: s.normalize, exclusive: s.exclusive, auto_gaming: s.auto_gaming, close_to_tray: s.close_to_tray, autostart: s.autostart, size: s.size, phone: s.phone, discord: s.discord, discord_id: s.discord_id, ..d };
                } });
            }
        }
        close!();
        if self.set.exclusive && !before.exclusive { self.set.eq_on = false; self.set.boost = 100; self.tune(); }
        if self.set != before {
            self.changed();
            if self.set.zoom != before.zoom && self.hold.is_none() { self.wins.push(Win::Zoom); }
            if self.set.autostart != before.autostart { os::autostart(self.set.autostart); }
            if (&self.set.normalize, self.set.exclusive) != (&before.normalize, before.exclusive) { self.claimed_again(); self.start_engine(); }
            if self.set.corners != before.corners { self.drop_faces(); }
        } else if self.hold.is_none() { self.wins.push(Win::Zoom); }
        let foot = y.max(nav + (PARTS.len() + 1) as f32 * 44.) + 24.;
        let made = text(ui, pos2(x, foot), Align2::LEFT_CENTER, "Made by SebX  ·", 13., W::R, self.pal.muted, 200.);
        if self.link(ui, "discord", pos2(made.max.x + 7., foot), "Discord", 13., W::R, self.pal.lavender, 200., true).1 { if let Err(e) = os::open(DISCORD) { self.say(e); } }
        foot + 14.
    }
    /// A row of options in one frame; the chosen one is filled.
    pub fn choice(&mut self, ui: &Ui, key: &str, right: egui::Pos2, names: &[&str], now: Option<usize>) -> Option<usize> {
        let sizes: Vec<f32> = names.iter().map(|n| ui.painter().layout_job(job(n, 13., W::M, Color32::WHITE, 0., 200., 1, None)).size().x + 24.).collect();
        let total: f32 = sizes.iter().sum::<f32>() + 8.;
        let whole = Rect::from_min_size(pos2(right.x - total, right.y - 19.), vec2(total, 38.));
        ui.painter().rect(whole, self.round(14.), self.pal.bg.gamma_multiply(0.7), Stroke::new(1., self.pal.line()), StrokeKind::Inside);
        let (mut x, mut hit) = (whole.min.x + 4., None);
        for (n, name) in names.iter().enumerate() {
            let r = Rect::from_min_size(pos2(x, whole.min.y + 4.), vec2(sizes[n], 30.));
            let res = hot(ui, r, (key, *name), &self.pal);
            res.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, now == Some(n), *name));
            let t = self.fade(ui, (key, *name, "h"), res.hovered(), 0.15);
            if now == Some(n) { ui.painter().rect_filled(r, self.round(11.), self.pal.deep); }
            text(ui, r.center(), Align2::CENTER_CENTER, name, 13., W::M, if now == Some(n) { self.pal.text } else { lerp(self.pal.muted, self.pal.text, t) }, 200.);
            if res.clicked() { hit = Some(n); }
            x += sizes[n];
        }
        hit
    }
    /// Ready-made colors, each shown as a small VOISIFY wearing it.
    fn themes(&mut self, ui: &Ui, x: f32, y: f32, w: f32) -> f32 {
        const THEMES: [(&str, Option<[u8; 3]>); 8] = [("From the song", None), ("Midnight Haze", Some([0x8B, 0x5C, 0xF6])), ("Glacier", Some([0x4F, 0xA8, 0xFF])), ("Toxic", Some([0x6F, 0xD6, 0x3A])), ("Ember", Some([0xFF, 0x6B, 0x3D])), ("Blood", Some([0xF0, 0x3E, 0x4E])), ("Rose", Some([0xF0, 0x5C, 0xB4])), ("Gold", Some([0xE8, 0xAE, 0x2E]))];
        let tw = (w + 12.) / 4. - 12.;
        for (n, (name, rgb)) in THEMES.iter().enumerate() {
            let r = Rect::from_min_size(pos2(x + (n % 4) as f32 * (tw + 12.), y + (n / 4) as f32 * 126.), vec2(tw, 88.));
            let own = *rgb == Some([0x8B, 0x5C, 0xF6]);
            let on = match rgb { None => self.set.tone == Tone::Song, Some(_) if own => self.set.tone == Tone::Purple, Some(c) => self.set.tone == Tone::Custom && self.set.custom == *c };
            let accent = match rgb { None => self.cover.as_ref().map_or(Accent::of(PURPLE), |c| c.accent), Some(c) => Accent::of(Color32::from_rgb(c[0], c[1], c[2])) };
            let p = Pal::new(accent, true);
            let res = hot(ui, r.expand2(vec2(0., 12.)).translate(vec2(0., 10.)), ("theme", n), &self.pal);
            res.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, on, *name));
            let t = self.fade(ui, ("themeh", n), res.hovered(), 0.15);
            let line = if on { Stroke::new(2., self.pal.lavender) } else { Stroke::new(1., lerp(self.pal.line(), self.pal.lavender.gamma_multiply(0.5), t)) };
            ui.painter().rect(r, self.round(14.), p.bg, line, StrokeKind::Outside);
            // haze from below, a cover, a title, the line with its V and the play button
            let mut m = Mesh::default();
            for (q, a) in [(r.left_center(), 0.), (r.right_center(), 0.), (r.left_bottom(), 0.75), (r.right_bottom(), 0.55)] { m.colored_vertex(q + vec2(if q.x > r.center().x { -4. } else { 4. }, if a > 0. { -4. } else { 0. }), p.deep.gamma_multiply(a)); }
            m.add_triangle(0, 1, 2); m.add_triangle(2, 1, 3);
            ui.painter().add(m);
            let c = Rect::from_min_size(r.min + vec2(12., 18.), Vec2::splat(42.));
            if let (None, true) = (rgb, self.now.source != Source::None) { let i = self.now.item.clone(); self.art(ui, &i, c, 8., 0.); } else { ui.painter().rect_filled(c, self.round(8.), p.primary); vee(ui, Rect::from_center_size(c.center() + vec2(0., 1.), vec2(20., 17.)), p.text); }
            let tx = c.max.x + 11.;
            ui.painter().rect_filled(Rect::from_min_size(pos2(tx, c.min.y + 4.), vec2((r.max.x - tx) * 0.62, 7.)), 3, p.text);
            ui.painter().rect_filled(Rect::from_min_size(pos2(tx, c.min.y + 17.), vec2((r.max.x - tx) * 0.4, 5.)), 2, p.muted.gamma_multiply(0.7));
            let ly = c.max.y - 5.;
            ui.painter().rect_filled(Rect::from_min_size(pos2(tx, ly), vec2(r.max.x - tx - 14., 3.)), 1, p.lavender.gamma_multiply(0.2));
            ui.painter().rect_filled(Rect::from_min_size(pos2(tx, ly), vec2((r.max.x - tx - 14.) * 0.55, 3.)), 1, p.electric);
            text(ui, pos2(r.min.x + 2., r.max.y + 17.), Align2::LEFT_CENTER, name, 13., W::M, if on { self.pal.text } else { lerp(self.pal.muted, self.pal.text, t) }, tw);
            if res.clicked() { match rgb { None => self.set.tone = Tone::Song, Some(_) if own => self.set.tone = Tone::Purple, Some(c) => { self.set.tone = Tone::Custom; self.set.custom = *c; } } }
        }
        y + 252.
    }
    fn rainbow(&mut self, ui: &Ui, r: Rect, value: f32, on: bool) -> Option<f32> {
        let res = ui.interact(r.expand2(vec2(0., 6.)), Id::unique("rainbow"), Sense::click_and_drag());
        res.widget_info(|| egui::WidgetInfo::slider(true, value as f64, "Color"));
        let mut m = Mesh::default();
        for n in 0..=24u32 {
            let k = n as f32 / 24.;
            let c = Lch(0.63, 0.2, k * std::f32::consts::TAU).rgb();
            for dy in [-4., 4.] { m.colored_vertex(pos2(r.min.x + k * r.width(), r.center().y + dy), c); }
            if n > 0 { let b = n * 2; m.add_triangle(b - 2, b - 1, b); m.add_triangle(b, b - 1, b + 1); }
        }
        ui.painter().add(m);
        let v = res.interact_pointer_pos().map(|p| ((p.x - r.min.x) / r.width()).clamp(0., 0.999));
        let k = Rect::from_center_size(pos2(r.min.x + v.unwrap_or(value) * r.width(), r.center().y), Vec2::splat(18.));
        ui.painter().rect(k, self.round(7.), Lch(0.63, 0.2, v.unwrap_or(value) * std::f32::consts::TAU).rgb(), Stroke::new(2.5, if on || v.is_some() { self.pal.text } else { self.pal.muted }), StrokeKind::Outside);
        res.on_hover_cursor(egui::CursorIcon::PointingHand);
        v
    }

    // ---------- signing in and setting up the player ----------
    fn steps(&mut self, ui: &mut Ui, m: Room, y: f32, draw: impl FnOnce(&mut App, &mut Ui, f32, f32, f32) -> f32) -> f32 {
        let gap = ((m.w - m.l + 10.) * 0.07).clamp(40., 110.);
        let w = 480f32.min(m.inner() - 210. - gap);
        let x = m.l + (m.w - m.l - 210. - gap - w) / 2.;
        let key = Id::unique(("steps", self.view == View::Login));
        let tall: f32 = ui.data(|d| d.get_temp(key)).unwrap_or(560.);
        let area = (m.h - 210.).max(tall);
        let top = y + (area - tall) / 2.;
        self.logo(ui, Rect::from_min_size(pos2(x, y + area / 2. - 105.), Vec2::splat(210.)));
        let end = draw(self, ui, x + 210. + gap, top, w);
        if (end - top - tall).abs() > 0.5 { ui.data_mut(|d| d.insert_temp(key, end - top)); ui.ctx().request_repaint(); }
        y + area
    }
    fn step(&mut self, ui: &Ui, n: usize, x: f32, y: f32) { text(ui, pos2(x, y + 10.), Align2::LEFT_CENTER, &n.to_string(), 14., W::S, self.pal.lavender, 30.); }
    /// Words with links in them, wrapped by hand: every piece is (text, address or nothing).
    fn words(&mut self, ui: &Ui, key: &str, x: f32, y: f32, w: f32, parts: &[(&str, &str)]) -> f32 {
        let (mut cx, mut cy) = (x, y + 10.);
        for (n, (t, url)) in parts.iter().enumerate() {
            let bits: Vec<&str> = if url.is_empty() { t.split_inclusive(' ').collect() } else { vec![t] };
            for (k, b) in bits.iter().enumerate() {
                let bw = ui.painter().layout_job(job(b.trim_end(), 14., W::R, Color32::WHITE, 0., 900., 1, None)).size().x;
                if cx + bw > x + w { cx = x; cy += 20.3; }
                if url.is_empty() { text(ui, pos2(cx, cy), Align2::LEFT_CENTER, b.trim_end(), 14., W::R, self.pal.text, 900.); }
                else if self.link(ui, &format!("{key}{n}{k}"), pos2(cx, cy), b, 14., W::R, self.pal.lavender, 900., true).1 { if let Err(e) = os::open(url) { self.say(e); } }
                cx += bw + if b.ends_with(' ') { 3.6 } else { 0. };
            }
        }
        cy + 10.3
    }
    fn login_page(&mut self, ui: &mut Ui, m: Room, y: f32) -> f32 {
        self.steps(ui, m, y, |a, ui, x, mut y, w| {
            a.title(ui, x, y, "Connect Spotify");
            y += 48.5 + 12.;
            y += para(ui, pos2(x, y), "This is the only time you need Spotify’s website. After it, VOISIFY plays everything by itself. Spotify gives every personal app its own key: you make yours once, and it needs a Premium account.", 14., W::R, a.pal.muted, w, 1.45) + 26.;
            let (lx, lw) = (x + 34., w - 34.);
            a.step(ui, 1, x, y);
            y = a.words(ui, "l1", lx, y, lw, &[("Log in to Spotify", "https://accounts.spotify.com/login"), (" in your browser first. The dashboard uses the same login.", "")]) + 18.;
            a.step(ui, 2, x, y);
            y = a.words(ui, "l2", lx, y, lw, &[("Open the ", ""), ("developer dashboard", "https://developer.spotify.com/dashboard/create"), (" and choose Create app. Any name without “Spotify” in it will do. Tick Web API if it asks.", "")]) + 18.;
            a.step(ui, 3, x, y);
            y = a.words(ui, "l3", lx, y, lw, &[("Paste this as the Redirect URI, then save:", "")]) + 9.;
            let r = Rect::from_min_size(pos2(lx, y), vec2(lw, 44.));
            let res = hot(ui, r, "copy", &a.pal);
            ui.painter().rect(r, a.round(14.), a.pal.bg2, Stroke::new(1., a.pal.lavender.gamma_multiply(if res.hovered() { 0.35 } else { 0.11 })), StrokeKind::Inside);
            text(ui, pos2(lx + 15., r.center().y), Align2::LEFT_CENTER, "http://127.0.0.1:43127/callback", 13., W::M, a.pal.text, lw - 80.);
            text(ui, pos2(r.max.x - 15., r.center().y), Align2::RIGHT_CENTER, "Copy", 13., W::M, a.pal.lavender, 60.);
            if res.clicked() { ui.ctx().copy_text("http://127.0.0.1:43127/callback".into()); a.say("Address copied"); }
            y += 44. + 18.;
            a.step(ui, 4, x, y);
            y = a.words(ui, "l4", lx, y, lw, &[("Copy your app’s Client ID in here:", "")]) + 9.;
            let mut id = std::mem::take(&mut a.login_id);
            let f = a.box_field(ui, "client-id", Rect::from_min_size(pos2(lx, y), vec2(lw, 44.)), &mut id, "32 characters", 13., 15., 14.);
            a.login_id = id;
            let enter = f.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            y += 44. + 20.;
            if !a.login_error.is_empty() { let e = a.login_error.clone(); y += para(ui, pos2(x, y), &e, 14., W::R, Color32::from_rgb(0xFF, 0x9A, 0xA5), w, 1.45); }
            if a.login_wait { y += para(ui, pos2(x, y), "Approve your app in the browser tab that just opened. No tab, or you closed it? Press Connect Spotify again. If the page mentions the redirect URI, the address in step 3 is not saved in your app exactly as shown.", 14., W::R, a.pal.muted, w, 1.45); }
            y += 16.;
            if a.button(ui, "connect", pos2(x, y), "Connect Spotify", None, false).1 || enter { a.login(); }
            y += 42. + 26.;
            text(ui, pos2(x, y + 9.), Align2::LEFT_CENTER, &format!("VOISIFY {}", env!("CARGO_PKG_VERSION")), 12.5, W::R, a.pal.muted, 200.);
            y + 18.
        })
    }
    fn player_page(&mut self, ui: &mut Ui, m: Room, y: f32) -> f32 {
        self.steps(ui, m, y, |a, ui, x, mut y, w| {
            a.title(ui, x, y, "Set up the player");
            y += 48.5 + 12.;
            y += para(ui, pos2(x, y), "VOISIFY plays through Soloist, Spotify’s own small player without a window. It needs a key of its own and has to meet your account once. After that you never see this page again.", 14., W::R, a.pal.muted, w, 1.45) + 26.;
            let (lx, lw) = (x + 34., w - 34.);
            let status = a.status.clone();
            a.step(ui, 1, x, y);
            let keyed = !matches!(status, Status::NoKey | Status::Fetching(_) | Status::Off) || a.key_hint;
            y = a.words(ui, "p1", lx, y, lw, &[("Open the ", ""), ("Soloist key page", "https://developer.spotify.com/dashboard/soloist"), (", generate a key and paste it here:", "")]) + 9.;
            if keyed && status != Status::NoKey { a.icon(ui, "check", pos2(lx + 9., y + 10.), 18., a.pal.lavender); text(ui, pos2(lx + 26., y + 10.), Align2::LEFT_CENTER, "The key is saved on this PC.", 14., W::R, a.pal.muted, lw); y += 20. + 18.; }
            else {
                let r = Rect::from_min_size(pos2(lx, y), vec2(lw - 100., 44.));
                ui.painter().rect(r, a.round(14.), a.pal.bg2, Stroke::new(1., a.pal.line()), StrokeKind::Inside);
                let mut k = std::mem::take(&mut a.key);
                let f = a.field(ui, "soloist-key", r.shrink2(vec2(15., 4.)), &mut k, "Soloist API key", 13., W::M, true);
                a.key = k;
                let enter = f.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                if (a.button(ui, "savekey", pos2(r.max.x + 10., y + 1.), "Save key", None, false).1 || enter) && !a.key.trim().is_empty() {
                    let k = std::mem::take(&mut a.key).trim().to_string();
                    if k.len() > 4096 || !k.bytes().all(|b| b.is_ascii_graphic()) { a.say("That does not look like a key. Copy it again from the page."); } else { a.key_hint = true; a.engine.order(engine::Order::Key(k)); }
                }
                y += 44. + 18.;
            }
            a.step(ui, 2, x, y);
            let t = if let Status::Fetching(p) = status { format!("VOISIFY is fetching the player from Spotify… {p}%") } else { "VOISIFY fetches the player from Spotify by itself. If Windows asks about the network, allow private networks.".into() };
            y = a.words(ui, "p2", lx, y, lw, &[(&t, "")]) + 18.;
            a.step(ui, 3, x, y);
            y = a.words(ui, "p3", lx, y, lw, &[("Open Spotify on your phone, on the same Wi-Fi as this PC. Play any song, tap the devices icon and choose VOISIFY.", "")]) + 26.;
            let (msg, warn) = match &status {
                Status::Pairing => ("Waiting for you to choose VOISIFY on your phone…".to_string(), false),
                Status::Ready => ("Done. VOISIFY plays by itself from now on.".into(), false),
                Status::Failed(e) => (format!("{e} Trying again by itself."), true),
                Status::Starting => ("Starting the player…".into(), false),
                Status::NoKey => ("Waiting for the key.".into(), false),
                _ => (String::new(), false),
            };
            y += para(ui, pos2(x, y), &msg, 14., W::M, if warn { Color32::from_rgb(0xFF, 0x9A, 0xA5) } else { a.pal.lavender }, w, 1.45);
            // Soloist takes any text as a key; a wrong one only shows by VOISIFY never turning up on the phone
            if status == Status::Pairing { y += 8. + para(ui, pos2(x, y + 8.), "Not in the list? Phone and PC must be in the same network, without a VPN. If it still does not show up, the key is wrong: copy it again.", 12.5, W::R, a.pal.muted, w, 1.45); }
            if warn || status == Status::Pairing { y += 14.; if a.button(ui, "newkey", pos2(x, y), "Use another key", None, true).1 { a.key_hint = false; a.engine.order(engine::Order::Unpair); } y += 42.; }
            y + 10.
        })
    }
}
