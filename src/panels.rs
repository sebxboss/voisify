//! What lies over the pages: the player bar, Up next, the right-click menu, the mini window and the big screen.
use crate::{app::*, engine::Status, os_sound::State, sound, spotify::{Edit, Item, Kind, What}, ui::*};
use egui::{pos2, vec2, Align2, Color32, CornerRadius, Id, Key, Mesh, Rect, Sense, Stroke, StrokeKind, Ui, Vec2};
use std::time::Duration;

pub const PANEL: f32 = 372.;
pub const SMALL: [f32; 2] = [420., 112.];
pub const SMALL_ROUND: f32 = 30.; // its corners; the cover inside follows them
#[derive(Clone, Copy, PartialEq)]
enum Act { Into, Out, Play, Next, Shuffle, Open, Album, Artist(usize), Like, Pin, Link }

impl App {
    // ---------- the player bar: on every page ----------
    pub fn mini_shown(&self) -> bool { self.now.source != Source::None && !matches!(self.view, View::Login | View::Big) && (self.view != View::Home || self.set.mini_on_home || self.scroll.at > self.hero_end) }
    /// The width pages have: Up next takes its part where enough is left.
    pub fn free(&self, s: Rect) -> f32 { s.width() - if self.queue && s.width() > 1230. { PANEL } else { 0. } }
    pub fn mini_rect(&self, s: Rect) -> Rect {
        let l = self.side_end(s);
        let free = self.free(s) - l;
        let w = 1080f32.min(free - if l > 0. { 28. } else { 48. });
        Rect::from_min_size(pos2(l + (free - w) / 2., s.max.y - 88.), vec2(w, 70.))
    }
    pub fn mini_player(&mut self, ui: &Ui, s: Rect) {
        let r = self.mini_rect(s);
        ui.interact(r, Id::unique("minibg"), Sense::click());
        self.shadow(ui, r.shrink2(vec2(14., 8.)), 22., 18, 44, 0.9);
        ui.painter().rect(r, self.round(22.), self.pal.bg2.gamma_multiply(0.97), Stroke::new(1., self.pal.line()), StrokeKind::Inside);
        let (y, i) = (r.center().y, self.now.item.clone());
        let face = Rect::from_min_size(pos2(r.min.x + 11., y - 24.), Vec2::splat(48.));
        let res = hot(ui, face, "miniart", &self.pal);
        if res.clicked() { if self.view == View::Home { self.scroll.go(0.); } else { self.go(View::Home); } }
        self.right_click(&res, &i);
        self.face(ui, &i, face, 13.);
        let full = r.width() > 1000.;
        let vol = if self.set.mini_volume { 142. } else { 12. };
        // from the right: volume, queue, then the line takes what is left
        let mut right = r.max.x - vol;
        if self.set.mini_volume { self.volume_bar(ui, "minivol", r.max.x - 137., y, 92.); }
        let mut at = || { right -= 38.; Rect::from_min_size(pos2(right, y - 18.), Vec2::splat(36.)) };
        // in the smallest window beside the column, the line needs the room more than these two; Home and the keys E and D still have them
        if r.width() > 830. { self.eq_button(ui, "minieq", at()); self.devices_button(ui, "minidev", at()); }
        let (c, d) = (at(), at());
        let q = self.queue;
        if self.icon_button(ui, "miniqueue", "list-music", "Up next", c, 18., if q { self.pal.lavender } else { self.pal.muted }, true) { self.queue ^= true; }
        let l = self.view == View::Lyrics;
        if self.icon_button(ui, "miniwords", "mic-vocal", "Lyrics", d, 17., if l { self.pal.lavender } else { self.pal.muted }, true) { self.toggle_words(); }
        let names = (r.width() * 0.2).clamp(120., 230.);
        let x = face.max.x + 14.;
        self.title_line(ui, "mini", pos2(x, y - 9.5), &i.name, 14., names);
        self.artists(ui, "mini", pos2(x, y + 9.5), &i, 12.5, self.pal.muted, names);
        let mut x = x + names + 8.;
        if self.now.liked.is_some() { self.heart(ui, "miniheart", Rect::from_min_size(pos2(x, y - 18.), Vec2::splat(36.))); }
        x += 44.;
        x = self.transport(ui, "mini", x, y, if full { Size::Bar } else { Size::Tight }) + 16.;
        self.timeline(ui, "minitime", x, y, right - x - 10., 10.);
    }
    /// A title that is too long moves on while the pointer is over it.
    pub fn title_line(&mut self, ui: &Ui, key: &str, at: egui::Pos2, s: &str, size: f32, w: f32) {
        let r = Rect::from_min_size(at - vec2(0., size * 0.75), vec2(w, size * 1.5));
        let g = ui.painter().layout_job(job(s, size, W::M, self.pal.text, 0., f32::INFINITY, 1, None));
        let extra = g.size().x - w;
        if extra <= 0. || !self.over(ui, r) || !self.moving() { ui.data_mut(|d| d.remove::<f64>(Id::unique((key, "t")))); text(ui, at, Align2::LEFT_CENTER, s, size, W::M, self.pal.text, w); return; }
        let now = ui.input(|i| i.time);
        let from = ui.data_mut(|d| *d.get_temp_mut_or(Id::unique((key, "t")), now));
        let round = extra as f64 / 40. + 1.6;
        let t = ((now - from) % (round * 2.)) as f32;
        let t = if t > round as f32 { round as f32 * 2. - t } else { t };
        let dx = ((t - 0.8) * 40.).clamp(0., extra);
        ui.painter().with_clip_rect(r.intersect(ui.clip_rect())).galley(pos2(at.x - dx, at.y - g.size().y / 2.), g, self.pal.text);
        ui.ctx().request_repaint();
    }

    // ---------- Up next ----------
    pub fn queue_panel(&mut self, ui: &mut Ui, s: Rect) {
        let t = self.fade(ui, "queue", self.queue, 0.22);
        if t <= 0. { return; }
        let ease = 1. - (1. - t) * (1. - t);
        let r = Rect::from_min_size(pos2(s.max.x - PANEL * ease, 70.), vec2(PANEL, s.height() - 70.));
        ui.interact(r, Id::unique("queuebg"), Sense::click());
        self.shadow(ui, r, 0., 0, 50, 0.6 * t);
        ui.painter().rect_filled(r, CornerRadius { nw: self.round(22.).nw, ..CornerRadius::ZERO }, self.pal.bg2.gamma_multiply(0.985));
        let x = r.min.x + 22.;
        spaced(ui, pos2(x, r.min.y + 34.), Align2::LEFT_CENTER, "Up next", 21., W::S, self.pal.text, 300., -0.01);
        if self.icon_button(ui, "queueclose", "x", "Close", Rect::from_min_size(pos2(r.max.x - 52., r.min.y + 17.), Vec2::splat(34.)), 16., self.pal.muted, true) { self.queue = false; }
        let list = Rect::from_min_max(pos2(r.min.x, r.min.y + 64.), r.max);
        let clip = ui.clip_rect();
        ui.set_clip_rect(list);
        let mut y = list.min.y - self.queue_at.at.round();
        let start = y;
        if self.now.source != Source::Here || self.player.next.is_empty() {
            let t = if self.now.source == Source::Remote { "This is another device’s music. Play something here and you see what comes next." } else { "Nothing is lined up. Play a playlist or an album, or right-click any song and choose Play next." };
            para(ui, pos2(x, y + 6.), t, 14., W::R, self.pal.muted, PANEL - 44., 1.45);
        } else {
            let (mut last, mut jump, mut again) = (String::new(), None, None);
            for (n, (i, source)) in self.player.next.clone().iter().enumerate() {
                if *source != last {
                    last = source.clone();
                    let name = self.now.context.1.clone();
                    let h = match source.as_str() { "queue" => "Added by you".to_string(), "autoplay" => "Spotify goes on with".into(), _ if name.is_empty() => "From here on".into(), _ => format!("From {name}") };
                    text(ui, pos2(x, y + 18.), Align2::LEFT_CENTER, &h, 12.5, W::M, self.pal.muted, PANEL - 44.);
                    y += 34.;
                }
                if self.queue_row(ui, &format!("q{n}"), Rect::from_min_size(pos2(r.min.x + 10., y), vec2(PANEL - 20., 56.)), i, 1.) { jump = Some(n); }
                y += 56.;
            }
            let before = self.player.before.clone();
            if !before.is_empty() {
                y += 10.;
                text(ui, pos2(x, y + 18.), Align2::LEFT_CENTER, "Just played", 12.5, W::M, self.pal.muted, 300.);
                y += 34.;
                for (n, i) in before.iter().take(5).enumerate() { if self.queue_row(ui, &format!("b{n}"), Rect::from_min_size(pos2(r.min.x + 10., y), vec2(PANEL - 20., 56.)), i, 0.6) { again = Some(i.clone()); } y += 56.; }
            }
            if let Some(n) = jump { self.jump(n); }
            if let Some(i) = again { let context = self.now.context.0.clone(); self.play(Play { context, at: None, songs: vec![i.uri.clone()], first: Some(i), ..Default::default() }); }
        }
        ui.set_clip_rect(clip);
        self.queue_at.max = (y - start + 30. - list.height()).max(0.);
        let q = &mut self.queue_at; q.to = q.to.min(q.max);
    }
    pub fn queue_row(&mut self, ui: &Ui, key: &str, r: Rect, i: &Item, strength: f32) -> bool {
        if !ui.is_rect_visible(r) { return false; }
        let res = hot(ui, r, key, &self.pal);
        res.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("Play {}", i.name)));
        self.right_click(&res, i);
        let t = self.fade(ui, (key, "h"), res.hovered(), 0.15);
        if t > 0. { ui.painter().rect_filled(r, self.round(14.), self.pal.lift().gamma_multiply(t)); }
        let y = r.center().y;
        let face = Rect::from_min_size(pos2(r.min.x + 8., y - 21.), Vec2::splat(42.));
        self.art(ui, i, face, 11., 0.);
        if t > 0. { ui.painter().rect_filled(face, self.round(11.), Color32::from_black_alpha((140. * t) as u8)); self.icon(ui, "play-fill", face.center(), 15., Color32::WHITE.gamma_multiply(t)); }
        let (x, w) = (face.max.x + 13., r.max.x - face.max.x - 27.);
        text(ui, pos2(x, y - 9.5), Align2::LEFT_CENTER, if i.name.is_empty() { "…" } else { &i.name }, 14., W::M, self.pal.text.gamma_multiply(strength), w);
        text(ui, pos2(x, y + 9.5), Align2::LEFT_CENTER, &i.by(), 12.5, W::R, self.pal.muted.gamma_multiply(strength), w);
        res.clicked()
    }

    // ---------- the equalizer ----------
    pub fn eq_button(&mut self, ui: &Ui, key: &str, r: Rect) {
        let on = self.set.eq_on && self.set.eq != [0; 10];
        if self.icon_button(ui, key, "sliders-vertical", "Equalizer", r, 17., if on || self.eq_open { self.pal.lavender } else { self.pal.muted }, true) { self.show_eq(); }
    }
    pub fn show_eq(&mut self) { self.eq_open ^= true; if self.eq_open { self.devices_open = false; } self.tune(); }
    pub fn equalizer(&mut self, ui: &mut Ui, s: Rect) {
        let t = self.fade(ui, "eq", self.eq_open, 0.18);
        if t <= 0. { if !self.devices_open { self.eq_rect = None; } return; }
        const W: f32 = 508.;
        let inner = W - 44.;
        let mut names: Vec<(String, [i8; 10])> = sound::presets().map(|(n, c)| (n.to_string(), c)).collect();
        if self.set.eq_own != [0; 10] { names.push(("My own".into(), self.set.eq_own)); }
        // the names flow like words in a line
        let (mut chips, mut x, mut y) = (vec![], 0., 0.);
        for (n, _) in &names {
            let w = ui.painter().layout_job(job(n, 13., W::M, Color32::WHITE, 0., 200., 1, None)).size().x + 24.;
            if x + w > inner { x = 0.; y += 38.; }
            chips.push(Rect::from_min_size(pos2(x, y), vec2(w, 32.)));
            x += w + 6.;
        }
        let chips_h = y + 32.;
        let h = 72. + chips_h + 18. + 24. + 158. + 28. + 20. + 142.;
        let low = if self.mini_shown() { self.mini_rect(s).min.y - 12. } else { s.max.y - 22. };
        let top = (low - h).max(78.) + (1. - t) * 16.;
        let r = Rect::from_min_size(pos2(self.free(s) - W - 24., top), vec2(W, h));
        self.eq_rect = Some(r);
        ui.interact(r, Id::unique("eqbg"), Sense::click());
        ui.set_opacity(t);
        self.shadow(ui, r.shrink(10.), 24., 24, 60, 0.95);
        ui.painter().rect(r, self.round(24.), self.pal.bg2.gamma_multiply(0.985), Stroke::new(1., self.pal.lavender.gamma_multiply(0.16)), StrokeKind::Inside);
        let x = r.min.x + 22.;
        spaced(ui, pos2(x, r.min.y + 36.), Align2::LEFT_CENTER, "Equalizer", 21., W::S, self.pal.text, 200., -0.01);
        if self.icon_button(ui, "eqclose", "x", "Close", Rect::from_min_size(pos2(r.max.x - 52., r.min.y + 19.), Vec2::splat(34.)), 16., self.pal.muted, true) || ui.input(|i| i.key_pressed(Key::Escape)) { self.eq_open = false; self.tune(); }
        if self.switch(ui, "eqon", pos2(r.max.x - 64., r.min.y + 36.), self.set.eq_on) { let on = !self.set.eq_on; self.equalize(on); }
        let on = self.set.eq_on;
        let dim = if on { 1. } else { 0.45 };

        let mut y = r.min.y + 72.;
        for (n, (name, c)) in names.iter().enumerate() {
            let b = chips[n].translate(vec2(x, y));
            let own = n >= 16;
            let chosen = on && if own { self.set.eq_name.is_empty() } else { self.set.eq_name == *name };
            let res = hot(ui, b, ("eqp", n), &self.pal);
            res.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, chosen, name));
            let h = self.fade(ui, ("eqph", n), res.hovered(), 0.15);
            ui.painter().rect_filled(b, self.round(12.), if chosen { self.pal.lavender } else { lerp(self.pal.surface, self.pal.deep, h * 0.7) });
            text(ui, b.center(), Align2::CENTER_CENTER, name, 13., W::M, if chosen { crate::color::INK } else { lerp(self.pal.muted, self.pal.text, 0.35 + 0.65 * h) }, 200.);
            if res.clicked() { self.curve(if own { "" } else { name }, *c); }
        }
        y += chips_h + 18.;

        // the curve is what the filters really do, the bars behind it are the music right now
        let (cw, tall) = (inner / 10., 158.);
        let area = Rect::from_min_size(pos2(x, y + 24.), vec2(inner, tall));
        let mid = area.center().y;
        const SEE: f32 = 13.5;
        let at = |db: f32| mid - db.clamp(-SEE, SEE) / SEE * tall / 2.;
        let bands = self.set.eq.map(|v| v as f32);
        let meters = self.sound.meters();
        let live = matches!(self.sound.state(), State::On) && self.now.playing;
        if live { ui.ctx().request_repaint_after(Duration::from_millis(45)); }
        for (n, m) in meters.iter().enumerate() {
            if *m <= 0.01 { continue; }
            let cx = x + (n as f32 + 0.5) * cw;
            let b = Rect::from_min_max(pos2(cx - cw * 0.3, area.max.y - tall * m), pos2(cx + cw * 0.3, area.max.y));
            ui.painter().rect_filled(b, 5, self.pal.primary.gamma_multiply(0.16));
        }
        ui.painter().hline(area.x_range(), mid, Stroke::new(1., self.pal.line()));
        let points: Vec<egui::Pos2> = (0..=96).map(|i| { let k = i as f32 / 96.; pos2(area.min.x + k * inner, at(sound::response(&bands, 31.25 * 2f32.powf(k * 10. - 0.5)))) }).collect();
        let mut m = Mesh::default();
        for (i, p) in points.iter().enumerate() {
            m.colored_vertex(*p, self.pal.electric.gamma_multiply(0.34 * dim));
            m.colored_vertex(pos2(p.x, area.max.y), self.pal.primary.gamma_multiply(0.02));
            if i > 0 { let b = i as u32 * 2; m.add_triangle(b - 2, b - 1, b); m.add_triangle(b, b - 1, b + 1); }
        }
        ui.painter().add(m);
        ui.painter().add(egui::Shape::line(points, Stroke::new(2., self.pal.lavender.gamma_multiply(0.75 * dim))));
        for n in 0..10 {
            let cx = x + (n as f32 + 0.5) * cw;
            let col = Rect::from_min_max(pos2(cx - cw / 2., area.min.y - 6.), pos2(cx + cw / 2., area.max.y + 6.));
            let res = ui.interact(col, Id::unique(("band", n)), Sense::click_and_drag());
            res.widget_info(|| egui::WidgetInfo::slider(true, bands[n] as f64, format!("{} hertz", sound::BANDS[n])));
            let mut v = self.set.eq[n];
            if res.double_clicked() { v = 0; } else if let Some(p) = res.interact_pointer_pos() { if res.dragged() || res.clicked() { v = ((mid - p.y) / (tall / 2.) * SEE).round().clamp(-12., 12.) as i8; } }
            if res.hovered() {
                let d: f32 = ui.input_mut(|i| { let d = i.events.iter().map(|e| if let egui::Event::MouseWheel { delta, .. } = e { delta.y.signum() } else { 0. }).sum(); i.events.retain(|e| !matches!(e, egui::Event::MouseWheel { .. })); d });
                if d != 0. { v = (v + d as i8).clamp(-12, 12); }
            }
            if v != self.set.eq[n] { let mut c = self.set.eq; c[n] = v; self.curve("", c); }
            let h = self.fade(ui, ("bandh", n), res.hovered() || res.dragged(), 0.12);
            let ky = at(self.set.eq[n] as f32);
            ui.painter().rect_filled(Rect::from_center_size(area.center(), vec2(3., tall)).translate(vec2(cx - area.center().x, 0.)), 2, self.pal.lavender.gamma_multiply(0.13));
            let knob = Rect::from_center_size(pos2(cx, ky), Vec2::splat(16. + 3. * h));
            ui.painter().rect_filled(knob, self.round(6.5), lerp(self.pal.muted, lerp(self.pal.text, self.pal.lavender, h), if on { 1. } else { 0.3 }));
            text(ui, pos2(cx, area.min.y - 16.), Align2::CENTER_CENTER, &format!("{:+}", self.set.eq[n]).replace("+0", "0"), 12.5, W::M, if self.set.eq[n] == 0 { self.pal.muted } else { self.pal.text.gamma_multiply(dim.max(0.6)) }, 50.);
            let f = sound::BANDS[n];
            text(ui, pos2(cx, area.max.y + 20.), Align2::CENTER_CENTER, &if f >= 1000. { format!("{}k", f / 1000.) } else { format!("{f}") }, 12.5, W::R, self.pal.muted, 50.);
            res.on_hover_cursor(egui::CursorIcon::ResizeVertical);
        }
        y = area.max.y + 48.;
        ui.painter().hline(x..=r.max.x - 22., y, Stroke::new(1., self.pal.line()));
        y += 12.;
        text(ui, pos2(x, y + 11.), Align2::LEFT_CENTER, "Volume up to", 14., W::S, self.pal.text, 200.);
        let trouble = self.sound_trouble();
        let waiting = matches!(self.sound.state(), State::Waiting) && self.now.playing;
        let said = trouble.clone().unwrap_or_else(|| if waiting { "One moment: VOISIFY is taking over the sound from Spotify’s player.".into() } else { "Drag the volume line past its mark for more. High settings sound denser, and loud music harms your hearing.".into() });
        para(ui, pos2(x, y + 25.), &said, 12.5, W::R, if trouble.is_some() { Color32::from_rgb(0xFF, 0x9A, 0xA5) } else { self.pal.muted }, inner, 1.4);
        const LOUD: [&str; 5] = ["100%", "150%", "200%", "300%", "400%"];
        let loud_w: f32 = LOUD.iter().map(|n| ui.painter().layout_job(job(n, 13., W::M, Color32::WHITE, 0., 200., 1, None)).size().x + 24.).sum::<f32>() + 8.;
        let steps = [100u16, 150, 200, 300, 400];
        if let Some(n) = self.choice(ui, "loud", pos2(x + loud_w, y + 90.), &LOUD, steps.iter().position(|v| *v == self.set.loud)) {
            self.set.loud = steps[n];
            self.set.boost = self.set.boost.min(steps[n]);
            self.changed();
            self.tune();
        }
        ui.set_opacity(1.);
    }

    // ---------- where the music plays ----------
    pub fn devices_button(&mut self, ui: &Ui, key: &str, r: Rect) {
        let away = self.now.source == Source::Remote;
        let tip = if away { format!("Playing on {}", self.now.device) } else { "Devices".into() };
        if self.icon_button(ui, key, "monitor-speaker", &tip, r, 17., if away || self.devices_open { self.pal.lavender } else { self.pal.muted }, true) { self.eq_open = false; self.show_devices(); }
    }
    pub fn device_panel(&mut self, ui: &mut Ui, s: Rect) {
        let t = self.fade(ui, "devices", self.devices_open, 0.18);
        if t <= 0. { return; }
        const W: f32 = 352.;
        let l = self.devices.clone();
        let away = self.now.source == Source::Remote;
        let said = self.devices_said.clone().unwrap_or_else(|| "A phone, TV or speaker shows up here once Spotify is open on it, with the same account.".into());
        let foot = ui.painter().layout_job(job(&said, 12.5, W::R, Color32::WHITE, 0., W - 44., 8, Some(1.4))).size().y;
        let rows = l.iter().filter(|d| !d.ours).count() + 1;
        let h = 70. + rows as f32 * 58. + 14. + foot + 22.;
        let low = if self.mini_shown() { self.mini_rect(s).min.y - 12. } else { s.max.y - 22. };
        let r = Rect::from_min_size(pos2(self.free(s) - W - 24., (low - h).max(78.) + (1. - t) * 16.), vec2(W, h));
        self.eq_rect = Some(r);
        ui.interact(r, Id::unique("devbg"), Sense::click());
        ui.set_opacity(t);
        self.shadow(ui, r.shrink(10.), 24., 24, 60, 0.95);
        ui.painter().rect(r, self.round(24.), self.pal.bg2.gamma_multiply(0.985), Stroke::new(1., self.pal.lavender.gamma_multiply(0.16)), StrokeKind::Inside);
        spaced(ui, pos2(r.min.x + 22., r.min.y + 36.), Align2::LEFT_CENTER, "Play on", 21., W::S, self.pal.text, 200., -0.01);
        if self.icon_button(ui, "devclose", "x", "Close", Rect::from_min_size(pos2(r.max.x - 52., r.min.y + 19.), Vec2::splat(34.)), 16., self.pal.muted, true) || ui.input(|i| i.key_pressed(Key::Escape)) { self.devices_open = false; }
        if self.icon_button(ui, "devagain", "rotate-ccw", "Look again", Rect::from_min_size(pos2(r.max.x - 88., r.min.y + 19.), Vec2::splat(34.)), 15., self.pal.muted, true) { self.find_devices(); }
        let mut y = r.min.y + 68.;
        let pc = Device { id: String::new(), name: "This PC".into(), kind: "computer".into(), active: !away, ours: true, fixed: false };
        let mut to = None;
        for (n, d) in std::iter::once(pc).chain(l.into_iter().filter(|d| !d.ours)).enumerate() {
            let b = Rect::from_min_size(pos2(r.min.x + 12., y), vec2(W - 24., 54.));
            let on = if d.ours { !away } else { d.active && away };
            let res = hot(ui, b, ("dev", n), &self.pal);
            res.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, !d.fixed, on, &d.name));
            let h = self.fade(ui, ("devh", n), res.hovered() && !d.fixed, 0.15);
            if on { ui.painter().rect_filled(b, self.round(16.), self.pal.primary.gamma_multiply(0.18)); } else if h > 0. { ui.painter().rect_filled(b, self.round(16.), self.pal.lift().gamma_multiply(h)); }
            let icon = match d.kind.as_str() { "smartphone" | "tablet" => "smartphone", "tv" | "stb" | "castvideo" | "gameconsole" => "tv", "speaker" | "avr" | "audiodongle" | "castaudio" => "speaker", "computer" => "monitor", _ => "cast" };
            self.icon(ui, icon, pos2(b.min.x + 28., b.center().y), 20., if on { self.pal.lavender } else { self.pal.muted });
            let sub = if on { if self.now.playing { "Playing now" } else { "Selected" } } else if d.fixed { "Cannot be controlled from here" } else if d.ours { "VOISIFY" } else { match icon { "smartphone" => "Phone or tablet", "tv" => "TV", "speaker" => "Speaker", "monitor" => "Computer", _ => "Device" } };
            text(ui, pos2(b.min.x + 56., b.center().y - 9.), Align2::LEFT_CENTER, &d.name, 14., W::M, if on { self.pal.lavender } else { self.pal.text }, W - 130.);
            text(ui, pos2(b.min.x + 56., b.center().y + 10.), Align2::LEFT_CENTER, sub, 12.5, W::R, self.pal.muted, W - 130.);
            if on { self.icon(ui, if self.now.playing { "audio-lines" } else { "check" }, pos2(b.max.x - 26., b.center().y), 17., self.pal.lavender); }
            if res.clicked() && !on && !d.fixed { to = Some(d); }
            y += 58.;
        }
        para(ui, pos2(r.min.x + 22., y + 12.), &said, 12.5, W::R, if self.devices_said.is_some() { Color32::from_rgb(0xFF, 0x9A, 0xA5) } else { self.pal.muted }, W - 44., 1.4);
        if let Some(d) = to { self.move_to(&d); }
        ui.set_opacity(1.);
    }

    // ---------- lyrics ----------
    pub fn toggle_words(&mut self) { if self.view == View::Lyrics { self.back(); } else { self.go(View::Lyrics); } }
    /// The words, as big as they fit, the line that is sung lit up. `area`: where they may go.
    pub fn lyrics(&mut self, ui: &mut Ui, area: Rect) {
        self.need_words();
        let i = self.now.item.clone();
        if self.now.source == Source::None { para(ui, area.min, "Play a song, and its words show up here.", 16., W::R, self.pal.muted, 500., 1.45); return; }
        let mut col = area;
        if area.width() > 960. {
            // the song at the left, its words at the right
            let w = (area.width() * 0.3).min(area.height() - 110.).min(460.);
            let c = Rect::from_min_size(pos2(area.min.x, area.center().y - w / 2. - 40.), Vec2::splat(w));
            self.shadow(ui, c, 22., 26, 60, 0.55);
            self.face(ui, &i, c, 22.);
            self.title_line(ui, "wordstitle", pos2(c.min.x, c.max.y + 34.), &i.name, 22., w);
            self.artists(ui, "words", pos2(c.min.x, c.max.y + 62.), &i, 15., self.pal.muted, w);
            col.min.x = c.max.x + (area.width() * 0.07).clamp(50., 110.);
        }
        let w = col.width();
        let say = |a: &Self, s: &str| { para(ui, pos2(col.min.x, col.center().y - 20.), s, 18., W::M, a.pal.muted, w.min(560.), 1.45); };
        if !self.set.lyrics {
            say(self, "Lyrics are switched off. VOISIFY gets them from lrclib.net, a free collection: title, artist, album and length of the song would go there.");
            if self.button(ui, "wordson", pos2(col.min.x, col.center().y + 80.), "Switch lyrics on", None, false).1 { self.set.lyrics = true; self.changed(); }
            return;
        }
        let l = match self.words.clone().map(|w| w.1) {
            Some(Words::Here(l)) => l,
            Some(Words::None) => { say(self, "Nobody has written down the words of this song yet."); return; }
            Some(Words::Failed(e)) => { say(self, &e); if self.button(ui, "wordsagain", pos2(col.min.x, col.center().y + 50.), "Try again", None, true).1 { self.words = None; } return; }
            _ => { for n in 0..5 { let r = Rect::from_min_size(pos2(col.min.x, col.center().y - 120. + n as f32 * 58.), vec2(w * [0.7, 0.5, 0.82, 0.6, 0.4][n], 26.)); ui.painter().rect_filled(r, self.round(10.), self.pal.lavender.gamma_multiply(0.09)); } return; }
        };
        if l.instrumental { say(self, "This one has no words. Just listen."); return; }
        let size = (w * 0.052).clamp(22., 40.);
        let now = self.now.ms() + 180.; // eyes are a little slower than ears
        let cur = if l.timed { l.lines.iter().rposition(|x| x.ms as f64 <= now) } else { None };
        let clip = ui.clip_rect();
        ui.set_clip_rect(Rect::from_min_max(pos2(col.min.x - 40., col.min.y), pos2(col.max.x + 40., col.max.y)));
        // where everything is
        let gap = size * 0.62;
        let mut tops = Vec::with_capacity(l.lines.len());
        let mut y = 0.;
        for x in &l.lines { tops.push(y); y += if x.text.is_empty() { size * 0.8 } else { ui.painter().layout_job(job(&x.text, size, W::S, Color32::WHITE, -0.02, w, 6, Some(1.2))).size().y } + gap; }
        let free = self.words_free.is_some_and(|t| t.elapsed() < Duration::from_millis(3500));
        self.words_at.max = y.max(1.);
        if l.timed && !free { self.words_at.to = (tops[cur.unwrap_or(0)] - col.height() * 0.36).max(-col.height() * 0.2); if self.words_at.at == 0. && cur.unwrap_or(0) > 2 { self.words_at.at = self.words_at.to; } }
        let from = col.min.y + 10. - self.words_at.at.round();
        for (n, x) in l.lines.iter().enumerate() {
            let y = from + tops[n];
            if y > col.max.y + 20. { break; }
            let high = tops.get(n + 1).copied().unwrap_or(tops[n] + size * 1.2 + gap) - tops[n] - gap;
            if y + high < col.min.y - 20. { continue; }
            // towards the edges the lines fade into the picture
            let edge = ((y + high / 2. - col.min.y).min(col.max.y - y - high / 2.) / 110.).clamp(0., 1.);
            let r = Rect::from_min_size(pos2(col.min.x, y), vec2(w, high));
            let on = cur == Some(n);
            let t = self.fade(ui, ("line", n), on, 0.3);
            let dim = if !l.timed { 0.88 } else if cur.is_some_and(|c| n < c) { 0.3 } else { 0.42 };
            let res = hot(ui, r.expand2(vec2(10., gap / 2. - 1.)), ("lineh", n), &self.pal);
            let h = if l.timed { self.fade(ui, ("linehov", n), res.hovered(), 0.15) } else { 0. };
            let a = (dim + (1. - dim) * t.max(h * 0.5)) * edge;
            if x.text.is_empty() {
                // a pause: three dots, filling up until the next line
                let end = l.lines.get(n + 1).map_or(x.ms as f64 + 4000., |e| e.ms as f64);
                let k = if on { ((now - x.ms as f64) / (end - x.ms as f64).max(1.)) as f32 * 3. } else { 0. };
                for d in 0..3 { let f = (k - d as f32).clamp(0., 1.); ui.painter().rect_filled(Rect::from_center_size(pos2(col.min.x + 8. + d as f32 * 20., y + high / 2.), Vec2::splat(8. + 3. * f)), 5, self.pal.text.gamma_multiply(edge * (0.25 + 0.7 * f) * if on { 1. } else { 0.6 })); }
                if on && self.now.playing { ui.ctx().request_repaint_after(Duration::from_millis(60)); }
            } else {
                if t > 0. { ui.painter().add(egui::Shadow { offset: [0, 0], blur: 70, spread: 0, color: self.pal.primary.gamma_multiply(0.2 * t * edge) }.as_shape(Rect::from_min_size(r.min, vec2(ui.painter().layout_job(job(&x.text, size, W::S, Color32::WHITE, -0.02, w, 6, Some(1.2))).size().x, high)).shrink(6.), 20)); }
                let mut j = job(&x.text, size, W::S, self.pal.text.gamma_multiply(a), -0.02, w, 6, Some(1.2));
                if on && !x.words.is_empty() {
                    // word by word, where the collection knows the times
                    let f = j.sections[0].format.clone();
                    j.sections.clear();
                    let mut start = 0;
                    for (k, (end, ms)) in x.words.iter().enumerate() {
                        let until = x.words.get(k + 1).map_or(*ms + 450, |w| w.1) as f64;
                        let p = ((now - *ms as f64) / (until - *ms as f64).clamp(60., 900.)).clamp(0., 1.) as f32;
                        if *end > start { j.sections.push(egui::text::LayoutSection { leading_space: 0., wrap_indent: 0., byte_range: egui::text::ByteIndex(start)..egui::text::ByteIndex(*end), format: egui::TextFormat { color: self.pal.text.gamma_multiply(edge * (0.42 + 0.58 * p)), ..f.clone() } }); start = *end; }
                    }
                    if start < x.text.len() { j.sections.push(egui::text::LayoutSection { leading_space: 0., wrap_indent: 0., byte_range: egui::text::ByteIndex(start)..egui::text::ByteIndex(x.text.len()), format: f }); }
                    if self.now.playing { ui.ctx().request_repaint_after(Duration::from_millis(33)); }
                }
                let g = ui.painter().layout_job(j);
                ui.painter().galley(r.min, g, self.pal.text);
            }
            if res.clicked() && l.timed { self.words_free = None; self.seek(x.ms as f64); }
        }
        ui.set_clip_rect(clip);
        if let Some(next) = l.lines.get(cur.map_or(0, |c| c + 1)).filter(|_| l.timed && self.now.playing) { ui.ctx().request_repaint_after(Duration::from_millis((next.ms as f64 - now).max(8.) as u64 + 2)); }
        if free { ui.ctx().request_repaint_after(Duration::from_millis(400)); }
        text(ui, pos2(col.max.x, col.max.y + 14.), Align2::RIGHT_CENTER, if l.timed { "Lyrics from LRCLIB" } else { "Lyrics from LRCLIB, without times" }, 12., W::R, self.pal.muted.gamma_multiply(0.7), 300.);
    }

    // ---------- right click ----------
    pub fn right_click(&mut self, res: &egui::Response, i: &Item) { if res.secondary_clicked() { if let Some(p) = res.interact_pointer_pos() { self.menu = Some((p, i.clone(), self.frame)); } } }
    /// The menu was just opened on this song: Play in it means the same as a click on the song.
    pub fn menu_goes_on(&mut self, i: &Item, play: impl FnOnce() -> Play) { if let Some(at) = self.menu.as_ref().filter(|m| m.2 == self.frame && m.1.uri == i.uri && self.menu_play.as_ref().is_none_or(|p| p.0 != m.2)).map(|m| m.2) { self.menu_play = Some((at, play())); } }
    pub fn menu(&mut self, ui: &Ui, s: Rect) {
        let Some((at, i, born)) = self.menu.clone() else { return };
        let mut l: Vec<(Act, &str, String)> = vec![(Act::Play, "play", "Play".into())];
        let track = i.kind == Kind::Track;
        if track { l.push((Act::Next, "list-plus", "Play next".into())); } else { l.push((Act::Shuffle, "shuffle", "Shuffle".into())); l.push((Act::Open, "corner-down-left", "Open".into())); }
        if track && i.uri.starts_with("spotify:track:") { let on = self.is_liked(ui, &i); l.push((Act::Like, if on { "heart-fill" } else { "heart" }, if on { "Remove from Liked Songs" } else { "Save to Liked Songs" }.into())); }
        // the playlist on the screen, if the song is in it and the user may change it
        let list = if let View::List(Kind::Playlist, id) = &self.view { self.slots.get(&What::Playlist(id.clone())).filter(|s| s.page.items.iter().any(|t| t.uri == i.uri)).and_then(|s| s.page.head.clone()).filter(|h| self.may_change(h)) } else { None };
        if track && !i.uri.is_empty() { l.push((Act::Into, "list-music", "Add to a playlist".into())); }
        if list.is_some() { l.push((Act::Out, "x", "Take out of this playlist".into())); }
        if i.kind == Kind::Playlist { let on = self.pinned(&i.uri); l.push((Act::Pin, if on { "pin-off" } else { "pin" }, if on { "Unpin from Home" } else { "Pin to Home" }.into())); }
        if track && !i.album.1.is_empty() { l.push((Act::Album, "disc-3", "Go to the album".into())); }
        if i.kind != Kind::Artist { for (n, a) in i.artists.iter().enumerate().take(3).filter(|a| !a.1.1.is_empty()) { l.push((Act::Artist(n), "user", format!("Go to {}", a.0))); } }
        l.push((Act::Link, "link", "Copy link".into()));
        let size = vec2(248., l.len() as f32 * 38. + 14.);
        let r = Rect::from_min_size(pos2(at.x.min(s.max.x - size.x - 10.), if at.y + size.y > s.max.y - 10. { (at.y - size.y).max(10.) } else { at.y }), size);
        let away = ui.interact(s, Id::unique("menuaway"), Sense::click());
        ui.interact(r, Id::unique("menubg"), Sense::click());
        self.shadow(ui, r.shrink(6.), 16., 14, 40, 0.9);
        ui.painter().rect(r, self.round(16.), self.pal.surface, Stroke::new(1., self.pal.lavender.gamma_multiply(0.18)), StrokeKind::Inside);
        let mut done = (away.clicked() || away.secondary_clicked()) && self.frame > born + 1 || ui.input(|i| i.key_pressed(Key::Escape));
        for (n, (act, icon, label)) in l.into_iter().enumerate() {
            let b = Rect::from_min_size(pos2(r.min.x + 7., r.min.y + 7. + n as f32 * 38.), vec2(size.x - 14., 38.));
            let res = hot(ui, b, ("menu", n), &self.pal);
            res.widget_info(|| egui::WidgetInfo::labeled(egui::Role::MenuItem, true, &label));
            if res.hovered() { ui.painter().rect_filled(b, self.round(11.), self.pal.primary.gamma_multiply(0.22)); }
            self.icon(ui, icon, pos2(b.min.x + 20., b.center().y), 16., if res.hovered() { self.pal.lavender } else { self.pal.muted });
            text(ui, pos2(b.min.x + 40., b.center().y), Align2::LEFT_CENTER, &label, 13.5, W::M, self.pal.text, b.width() - 50.);
            if res.clicked() {
                done = true;
                match act {
                    Act::Play => { let p = self.menu_play.take().filter(|p| p.0 == born).map(|p| p.1); self.play(p.unwrap_or_else(|| if track { Play::songs(&[i.clone()], 0) } else { Play::all(&i) })); }
                    Act::Shuffle => self.shuffled(Play::all(&i)),
                    Act::Next => self.enqueue(&i),
                    Act::Into => self.pick(Pick::Into(i.clone())),
                    Act::Out => if let Some(p) = &list { self.edit(p, Edit::Remove(i.uri.clone())); },
                    Act::Open => self.open(&i),
                    Act::Album => self.go(View::List(Kind::Album, i.album.1.clone())),
                    Act::Artist(n) => self.go(View::List(Kind::Artist, i.artists[n].1.clone())),
                    Act::Like => { let on = !self.is_liked(ui, &i); ui.data_mut(|d| d.insert_temp(Id::unique(&format!("liked{}", i.uri)), on)); self.like(i.uri.clone(), on); self.say(if on { format!("{} is in your Liked Songs", i.name) } else { format!("{} is no longer in your Liked Songs", i.name) }); }
                    Act::Pin => self.pin(&i),
                    Act::Link => { let mut p = i.uri.split(':').skip(1); if let (Some(a), Some(b)) = (p.next(), p.next()) { ui.ctx().copy_text(format!("https://open.spotify.com/{a}/{b}")); self.say("Link copied"); } }
                }
            }
        }
        if done { self.menu = None; }
    }

    /// As far as the page knows: the song that plays, and everything on the page of liked songs that was not taken out just now.
    fn is_liked(&self, ui: &Ui, i: &Item) -> bool {
        if i.uri == self.now.item.uri { return self.now.liked == Some(true); }
        ui.data(|d| d.get_temp::<bool>(Id::unique(&format!("liked{}", i.uri)))).or(self.known_like(&i.uri)).unwrap_or(self.view == View::Liked)
    }

    // ---------- the mini window: small, always on top, for next to a game ----------
    pub fn small_window(&mut self, ui: &mut Ui, s: Rect) {
        let back = ui.interact(s, Id::unique("smallbg"), Sense::click_and_drag());
        if back.drag_started() { self.wins.push(Win::Drag); }
        if back.double_clicked() { self.wins.push(Win::Small); }
        ui.painter().rect(s, (SMALL_ROUND * self.set.corners as f32 / 100.).max(8.) as u8, self.pal.bg.gamma_multiply(0.35), Stroke::new(1., self.pal.lavender.gamma_multiply(0.3)), StrokeKind::Inside);
        let i = self.now.item.clone();
        let face = Rect::from_min_size(pos2(12., 12.), Vec2::splat(88.));
        if self.now.source == Source::None { self.logo(ui, face); } else { self.face(ui, &i, face, 18.); }
        let over = ui.input(|i| i.pointer.hover_pos()).is_some_and(|p| s.contains(p));
        let x = 116.;
        let w = s.width() - x - 16.;
        let names = if over { w - 72. } else { w };
        if self.now.source == Source::None { text(ui, pos2(x, 34.), Align2::LEFT_CENTER, "Nothing playing", 15., W::M, self.pal.text, names); }
        else { self.title_line(ui, "small", pos2(x, 25.), &i.name, 15., names); text(ui, pos2(x, 45.), Align2::LEFT_CENTER, &i.by(), 12.5, W::R, self.pal.muted, names); }
        if over {
            if self.icon_button(ui, "smallback", "maximize-2", "Full window", Rect::from_min_size(pos2(s.max.x - 74., 10.), Vec2::splat(30.)), 15., self.pal.muted, true) { self.wins.push(Win::Small); }
            if self.icon_button(ui, "smallclose", "x", "", Rect::from_min_size(pos2(s.max.x - 42., 10.), Vec2::splat(30.)), 15., self.pal.muted, true) { self.wins.push(Win::Close); }
        }
        let y = 78.;
        let end = self.transport(ui, "small", x - 9., y, Size::Tight) + 8.;
        let total = self.now.item.ms as f64;
        let l = Rect::from_min_max(pos2(end, y - 10.), pos2(s.max.x - 16., y + 10.));
        let v = if total > 0. { (self.now.ms() / total) as f32 } else { 0. };
        if let Some((v, true)) = self.slider(ui, "smalltime", l, v, Knob::V, total > 0.) { self.seek(v as f64 * total); }
        self.draw_tip(ui);
        if self.now.playing { ui.ctx().request_repaint_after(Duration::from_millis(500)); }
    }

    // ---------- the big screen: only the music, for a second monitor ----------
    pub fn big(&mut self, ui: &mut Ui, s: Rect) {
        let idle = ui.input(|i| i.pointer.time_since_last_movement()) > 2.5 && self.menu.is_none();
        let t = self.fade(ui, "bigidle", !idle, 0.35);
        let h = s.height();
        if self.big_words { self.lyrics(ui, Rect::from_min_max(pos2((s.width() * 0.07).max(40.), h * 0.08), pos2(s.width() * 0.93, h * 0.92))); }
        else { let side = (s.width() * 0.07).max(40.); self.hero(ui, Room { w: s.width() - 10., h, side, l: 0., x: side }, h * 0.12, h * 0.76); }
        let b = self.big_words;
        if self.icon_button(ui, "bigwords", "mic-vocal", "Lyrics", Rect::from_min_size(pos2(s.max.x - 106., 24.), Vec2::splat(38.)), 18., if b { self.pal.lavender } else { self.pal.muted }.gamma_multiply(t.max(0.01)), true) { self.big_words ^= true; }
        if self.icon_button(ui, "bigout", "minimize-2", "Back (Esc)", Rect::from_min_size(pos2(s.max.x - 62., 24.), Vec2::splat(38.)), 18., self.pal.muted.gamma_multiply(t.max(0.01)), true) || ui.input(|i| i.key_pressed(Key::Escape)) { self.big_screen(); }
        if idle { ui.ctx().set_cursor_icon(egui::CursorIcon::None); } else { ui.ctx().request_repaint_after(Duration::from_millis(400)); }
    }
    pub fn big_screen(&mut self) {
        if self.view == View::Big { self.back(); } else { self.queue = false; self.go(View::Big); }
        self.wins.push(Win::Full(self.view == View::Big));
    }

    /// One line about the player, when there is something to say.
    pub fn trouble(&self) -> Option<(String, bool)> {
        if self.now.source == Source::Remote { return None; }
        Some(match &self.status {
            Status::Ready => return self.now.waiting.then(|| ("Starting…".into(), false)),
            Status::Fetching(p) => (format!("Fetching Spotify’s player… {p}%"), false),
            Status::NoKey | Status::Pairing => ("The player is not set up yet.".into(), true),
            Status::Failed(e) => (format!("{e} Trying again by itself."), true),
            _ => ("Connecting to the player…".into(), false),
        })
    }
}
