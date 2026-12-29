//! Building blocks: text, icons, covers, buttons, sliders. Sizes are those of the stylesheet VOISIFY 1.x used.
use crate::{app::*, color::{INK, Pal}, images::Shape, spotify::{Item, Kind}};
use egui::{pos2, text::{LayoutJob, TextWrapping}, vec2, Align2, Color32, CornerRadius, CursorIcon, FontFamily, FontId, Id, Mesh, Pos2, Rect, Response, Sense, Shadow, Stroke, StrokeKind, TextFormat, Ui, Vec2};

#[derive(Clone, Copy, PartialEq)]
pub enum W { R, M, S } // regular 400, medium 500, semibold 600
impl W { pub fn family(self) -> FontFamily { FontFamily::Name(match self { W::R => "r", W::M => "m", W::S => "s" }.into()) } }

/// Spotify's covers have 640 pixels a side: on a 4K screen, more than twice that would only cost memory.
const MOST: f32 = 1280.;
/// Unpacked only while icons are cut from it: see `App::tidy`.
pub static SHEET: std::sync::Mutex<Option<image::GrayImage>> = std::sync::Mutex::new(None);
const ICONS: [&str; 66] = ["house", "compass", "library", "heart", "search", "gamepad-2", "settings", "minus", "square", "copy", "x", "play", "pause", "skip-back", "skip-forward", "shuffle", "repeat", "repeat-1", "volume-2", "volume-x", "pin", "pin-off", "chevron-left", "chevron-right", "external-link", "arrow-left", "user", "log-out", "disc-3", "corner-down-left", "check", "volume-1", "heart-fill", "play-fill", "pause-fill", "pin-fill",
    "ellipsis", "list-music", "list-plus", "link", "moon", "maximize-2", "minimize-2", "picture-in-picture-2", "palette", "keyboard", "sliders-horizontal", "dices", "flame", "history", "sparkles", "user-round", "audio-lines", "arrow-up", "arrow-down", "sliders-vertical", "clock", "rotate-ccw", "waves", "speaker", "mic-vocal", "monitor-speaker", "monitor", "smartphone", "tv", "cast"];

pub fn job(s: &str, size: f32, w: W, color: Color32, spacing: f32, width: f32, rows: usize, line: Option<f32>) -> LayoutJob {
    if !s.is_ascii() { crate::fonts::want(s); }
    let mut j = LayoutJob::single_section(s.to_string(), TextFormat { font_id: FontId::new(size, w.family()), color, extra_letter_spacing: spacing * size, line_height: line.map(|l| l * size), ..Default::default() });
    j.wrap = TextWrapping { max_width: width, max_rows: rows, break_anywhere: rows == 1, overflow_character: Some('…') };
    j.break_on_newline = rows != 1;
    j
}
pub fn text(ui: &Ui, at: Pos2, anchor: Align2, s: &str, size: f32, w: W, color: Color32, width: f32) -> Rect { spaced(ui, at, anchor, s, size, w, color, width, 0.) }
#[allow(clippy::too_many_arguments)]
pub fn spaced(ui: &Ui, at: Pos2, anchor: Align2, s: &str, size: f32, w: W, color: Color32, width: f32, spacing: f32) -> Rect {
    if s.is_empty() || width <= 1. { return Rect::from_min_size(at, Vec2::ZERO); }
    let g = ui.painter().layout_job(job(s, size, w, color, spacing, width, 1, None));
    let r = anchor.anchor_size(at, g.size());
    ui.painter().galley(r.min, g, color);
    r
}
/// Several lines. Returns the height; `at` is the top left corner.
pub fn para(ui: &Ui, at: Pos2, s: &str, size: f32, w: W, color: Color32, width: f32, line: f32) -> f32 {
    let g = ui.painter().layout_job(job(s, size, w, color, 0., width, 40, Some(line)));
    let h = g.size().y;
    ui.painter().galley(at, g, color);
    h
}
/// Digits of equal width, so a running clock does not twitch.
pub fn clock(ui: &Ui, at: Pos2, right: bool, ms: f64, minus: bool, size: f32, color: Color32) -> f32 {
    let s = (ms.max(0.) / 1000.) as u64;
    let t = if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) };
    let (d, c) = (size * 0.615, size * 0.27);
    let adv = |ch: char| if ch == ':' { c } else { d };
    let t = if minus { format!("-{t}") } else { t };
    let total: f32 = t.chars().map(adv).sum();
    let mut x = if right { at.x - total } else { at.x };
    for ch in t.chars() { text(ui, pos2(x + adv(ch) / 2., at.y), Align2::CENTER_CENTER, &ch.to_string(), size, W::R, color, 99.); x += adv(ch); }
    total
}
pub fn hot(ui: &Ui, r: Rect, id: impl std::hash::Hash + std::fmt::Debug, pal: &Pal) -> Response {
    let res = ui.interact(r, ui.scope_id().with(id), Sense::click());
    if res.has_focus() { ui.painter().rect_stroke(r.expand(2.), CornerRadius::same(12), Stroke::new(2., pal.lavender), StrokeKind::Outside); }
    res.on_hover_cursor(CursorIcon::PointingHand)
}
pub fn lerp(a: Color32, b: Color32, t: f32) -> Color32 { a.lerp_to_gamma(b, t) }
pub fn snap(ui: &Ui, r: Rect) -> Rect { let p = ui.ctx().pixels_per_point(); let q = |v: f32| (v * p).round() / p; Rect::from_min_size(pos2(q(r.min.x), q(r.min.y)), r.size()) }
const FULL: Rect = Rect { min: Pos2::ZERO, max: pos2(1., 1.) };

/// The V-dip that marks the chosen page or tab; `at` is its middle, on the line.
pub fn dip(ui: &Ui, at: Pos2, color: Color32) {
    let p = [(-17., 0.), (-4.5, 0.), (0., 5.), (4.5, 0.), (17., 0.)].map(|(x, y)| at + vec2(x, y));
    ui.painter().add(egui::Shape::line(p.to_vec(), Stroke::new(1.75, color)));
}

/// The V of the logo.
pub fn vee(ui: &Ui, r: Rect, c: Color32) {
    let p = |a: f32, b: f32| r.min + vec2(a * r.width(), b * r.height());
    for q in [[p(0., 0.), p(0.3, 0.), p(0.5, 0.48), p(0.5, 1.)], [p(0.7, 0.), p(1., 0.), p(0.5, 1.), p(0.5, 0.48)]] { ui.painter().add(egui::Shape::convex_polygon(q.to_vec(), c, Stroke::NONE)); }
}

impl App {
    pub fn fade(&self, ui: &Ui, id: impl std::hash::Hash + std::fmt::Debug, on: bool, secs: f32) -> f32 { ui.ctx().animate_bool_with_time(Id::unique(id), on, if self.moving() { secs } else { 0. }) }
    pub fn round(&self, r: f32) -> CornerRadius { CornerRadius::same((r * self.set.corners as f32 / 100.).min(255.) as u8) }

    pub fn icon(&mut self, ui: &Ui, name: &str, at: Pos2, size: f32, color: Color32) {
        let Some(n) = ICONS.iter().position(|i| *i == name) else { return };
        let ppp = ui.ctx().pixels_per_point();
        let px = (size * ppp).round().max(1.) as u32;
        let ctx = ui.ctx().clone();
        let t = self.icons.entry((n, px)).or_insert_with(|| {
            let mut sheet = SHEET.lock().unwrap();
            let s = sheet.get_or_insert_with(|| image::load_from_memory(include_bytes!("../assets/icons.png")).unwrap().into_luma8());
            let one = image::imageops::crop_imm(s, 0, n as u32 * 96, 96, 96).to_image();
            let g = image::imageops::resize(&one, px, px, image::imageops::FilterType::Triangle);
            ctx.load_texture("", egui::ColorImage::new([px as usize; 2], g.pixels().map(|p| Color32::from_rgba_premultiplied(p[0], p[0], p[0], p[0])).collect()), egui::TextureOptions::LINEAR)
        });
        let r = snap(ui, Rect::from_center_size(at, Vec2::splat(px as f32 / ppp)));
        ui.painter().image(t.id(), r, FULL, color);
    }
    pub fn icon_button(&mut self, ui: &Ui, id: &str, name: &str, tip: &str, r: Rect, size: f32, color: Color32, enabled: bool) -> bool {
        let res = hot(ui, r, id, &self.pal);
        res.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, tip));
        let on = enabled && res.hovered();
        let t = self.fade(ui, (id, "h"), on, 0.2);
        let d = self.fade(ui, (id, "d"), enabled && res.is_pointer_button_down_on(), 0.1);
        if t > 0. { ui.painter().rect_filled(r, self.round(14.), self.pal.lift().gamma_multiply(t)); }
        let base = if enabled { color } else { color.gamma_multiply(0.32) };
        let c = if color == self.pal.muted { lerp(base, self.pal.text, t) } else { base };
        self.icon(ui, name, r.center(), size * (1. - d * 0.08), c);
        if on && !tip.is_empty() { self.tip(ui, &res, tip); }
        enabled && res.clicked()
    }
    pub fn tip(&self, ui: &Ui, res: &Response, s: &str) {
        if !ui.input(|i| i.pointer.time_since_last_movement() > 0.6) { ui.ctx().request_repaint_after(std::time::Duration::from_millis(620)); return; }
        let _ = (res, s);
        ui.data_mut(|d| d.insert_temp(Id::unique("tip"), (res.rect, s.to_string())));
    }
    pub fn draw_tip(&self, ui: &Ui) {
        let Some((r, s)) = ui.data_mut(|d| { let v = d.get_temp::<(Rect, String)>(Id::unique("tip")); d.remove::<(Rect, String)>(Id::unique("tip")); v }) else { return };
        let g = ui.painter().layout_job(job(&s, 12.5, W::R, self.pal.text, 0., 260., 1, None));
        let full = ui.max_rect();
        let below = r.max.y + 34. < full.max.y;
        let c = if r.max.x < 90. && r.min.y > 70. { pos2(r.max.x + 20. + g.size().x / 2., r.center().y) } else { pos2(r.center().x.clamp(g.size().x / 2. + 16., full.max.x - g.size().x / 2. - 16.), if below { r.max.y + 20. } else { r.min.y - 20. }) };
        let b = Rect::from_center_size(c, g.size() + vec2(18., 10.));
        ui.painter().rect(b, self.round(9.), self.pal.surface, Stroke::new(1., self.pal.line()), StrokeKind::Inside);
        ui.painter().galley(b.center() - g.size() / 2., g, self.pal.text);
    }
    pub fn button(&mut self, ui: &Ui, id: &str, at: Pos2, label: &str, icon: Option<&str>, quiet: bool) -> (Rect, bool) {
        let ic = if icon.is_some() { 24. } else { 0. };
        let g = ui.painter().layout_job(job(label, 14., W::S, if quiet { self.pal.text } else { INK }, 0., 500., 1, None));
        let r = Rect::from_min_size(at, vec2(g.size().x + 40. + ic, 42.));
        let res = hot(ui, r, id, &self.pal);
        res.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
        let t = self.fade(ui, (id, "h"), res.hovered(), 0.2);
        let b = r.shrink(self.fade(ui, (id, "d"), res.is_pointer_button_down_on(), 0.1) * 0.8);
        if quiet { ui.painter().rect(b, self.round(14.), self.pal.lift().gamma_multiply(t), Stroke::new(1., self.pal.line()), StrokeKind::Inside); }
        else { ui.painter().rect_filled(b, self.round(14.), lerp(self.pal.primary, self.pal.lavender, t)); }
        if let Some(i) = icon { self.icon(ui, i, pos2(r.min.x + 27.5, r.center().y), 15., if quiet { self.pal.text } else { INK }); }
        ui.painter().galley(pos2(r.min.x + 20. + ic, r.center().y - g.size().y / 2.), g, INK);
        (r, res.clicked())
    }
    /// Text that can be clicked.
    #[allow(clippy::too_many_arguments)]
    pub fn link(&mut self, ui: &Ui, id: &str, at: Pos2, s: &str, size: f32, w: W, color: Color32, width: f32, underline: bool) -> (Rect, bool) {
        let g = ui.painter().layout_job(job(s, size, w, color, 0., width, 1, None));
        let r = Rect::from_min_size(pos2(at.x, at.y - g.size().y / 2.), g.size());
        if !ui.is_rect_visible(r) { return (r, false); }
        let res = hot(ui, r, id, &self.pal);
        let t = self.fade(ui, (id, "h"), res.hovered(), 0.15);
        let c = lerp(color, self.pal.lavender, t);
        ui.painter().galley_with_override_text_color(r.min, g, c);
        if underline { ui.painter().hline(r.x_range(), r.max.y - 0.5, Stroke::new(1., self.pal.lavender.gamma_multiply(0.45))); }
        (r, res.clicked())
    }

    /// The cover of what plays: the one that flies when the window changes.
    pub fn face(&mut self, ui: &Ui, i: &Item, r: Rect, radius: f32) {
        if self.flight.as_ref().is_none_or(|f| f.face.is_none()) { self.art(ui, i, r, radius, 0.); } // it is on its way here
        if self.face.is_none() && ui.max_rect().contains(r.center()) {
            let ppp = ui.ctx().pixels_per_point().min(MOST / r.width().max(r.height()));
            let (w, h) = ((r.width() * ppp).round() as u32, (r.height() * ppp).round() as u32);
            let url = i.image(w as f32).map(str::to_string);
            let t = self.picture(url.as_deref(), &i.name, w, h, Shape::Round((radius * self.set.corners as f32 / 100. * ppp).round() as u16));
            self.face = Some((r, t));
        }
    }
    /// Draws what is still moving after the window changed.
    pub fn fly(&mut self, ui: &Ui) {
        let Some(mut f) = self.flight.take() else { return };
        let t = f.start.get_or_insert_with(std::time::Instant::now).elapsed().as_secs_f32() / 0.5;
        if t >= 1. { return; }
        let s = ui.max_rect();
        let e = 1. - (1. - t).powi(4); // quick away, soft landing
        let between = |a: Rect, b: Rect| Rect::from_min_max(a.min + (b.min - a.min) * e, a.max + (b.max - a.max) * e);
        let bg = self.pal.bg;
        ui.painter().rect_filled(s, 0, bg.gamma_multiply((1. - t * 1.5).clamp(0., 1.)));
        let open = between(f.from, s);
        if !open.contains_rect(s) {
            // everything outside of a frame that grows to the edges
            ui.painter().rect(open, self.round(28.), Color32::TRANSPARENT, Stroke::new(s.width() + s.height(), bg), StrokeKind::Outside);
            ui.painter().rect_stroke(open, self.round(28.), Stroke::new(1.5, self.pal.lavender.gamma_multiply(0.5 * (1. - t))), StrokeKind::Inside);
        }
        if let (Some((to, new)), Some((from, old))) = (&self.face, &f.face) {
            if let Some(tex) = new.as_ref().or(old.as_ref()) { ui.painter().image(tex.id(), between(*from, *to), FULL, Color32::WHITE); }
        }
        self.flight = Some(f);
        ui.ctx().request_repaint();
    }
    pub fn art(&mut self, ui: &Ui, i: &Item, r: Rect, radius: f32, grow: f32) {
        let ppp = ui.ctx().pixels_per_point();
        let ppp = ppp.min(MOST / r.width().max(r.height()));
        let (w, h) = ((r.width() * ppp).round() as u32, (r.height() * ppp).round() as u32);
        let shape = if radius < 0. { Shape::Shield } else { Shape::Round((radius * self.set.corners as f32 / 100. * ppp).round() as u16) };
        if !ui.is_rect_visible(r.expand(20.)) { return; }
        let url = i.image(w as f32).map(str::to_string);
        match self.picture(url.as_deref(), &i.name, w, h, shape) {
            Some(t) => { let r = snap(ui, r); ui.painter().image(t.id(), if grow > 0. { r.scale_from_center(1. + grow) } else { r }, FULL, Color32::WHITE); }
            None if radius >= 0. => { ui.painter().rect_filled(r, self.round(radius), self.pal.surface); }
            None => { ui.painter().rect_filled(r.shrink2(vec2(0., 6.)), 14, self.pal.surface); }
        }
    }
    /// A wide tile in the logo's camouflage, `turn` degrees away from the colour of the moment.
    pub fn tile(&mut self, ui: &Ui, key: &str, r: Rect, turn: f32, icon: &str, label: &str, sub: &str) -> bool {
        if !ui.is_rect_visible(r) { return false; }
        let res = hot(ui, r, key, &self.pal);
        res.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
        let t = self.fade(ui, (key, "h"), res.hovered(), 0.18);
        let ppp = ui.ctx().pixels_per_point();
        let a = self.aim();
        let deg = ((a.hue.to_degrees() + turn) / 6.).round() as i32 * 6;
        let round = Shape::Round((18. * self.set.corners as f32 / 100. * ppp).round() as u16);
        if t > 0. { self.shadow(ui, r.shrink(8.), 18., 12, 30, 0.6 * t); }
        let r2 = r.translate(vec2(0., -3. * t));
        match self.tinted(label, deg.rem_euclid(360) as u16, a.force.max(0.35), (r.width() * ppp).round() as u32, (r.height() * ppp).round() as u32, round) {
            Some(p) => { ui.painter().image(p.id(), snap(ui, r2), FULL, Color32::WHITE); }
            None => { ui.painter().rect_filled(r2, self.round(18.), self.pal.surface); }
        }
        if !icon.is_empty() { self.icon(ui, icon, pos2(r2.min.x + 27., r2.min.y + 27.), 20., Color32::WHITE.gamma_multiply(0.92)); }
        let big = if sub.is_empty() { 19. } else { 20. };
        spaced(ui, pos2(r2.min.x + 17., r2.max.y - if sub.is_empty() { 24. } else { 40. }), Align2::LEFT_CENTER, label, big, W::S, Color32::WHITE, r.width() - 30., -0.02);
        text(ui, pos2(r2.min.x + 17., r2.max.y - 19.), Align2::LEFT_CENTER, sub, 12.5, W::R, Color32::WHITE.gamma_multiply(0.82), r.width() - 30.);
        res.clicked()
    }
    /// A cover that is pointed at throws light in its own colour.
    pub fn shine(&self, ui: &Ui, r: Rect, i: &Item, t: f32) {
        self.shadow(ui, r.shrink(8.), 18., 14, 34, 0.6 * t);
        if let Some(a) = self.tint(i) { ui.painter().add(Shadow { offset: [0, 6], blur: 46, spread: 0, color: Pal::new(a, true).primary.gamma_multiply(0.5 * t) }.as_shape(r.shrink(4.), self.round(18.))); }
    }
    pub fn shadow(&self, ui: &Ui, r: Rect, radius: f32, y: i8, blur: u8, alpha: f32) {
        ui.painter().add(Shadow { offset: [0, y], blur, spread: 0, color: Color32::from_black_alpha((alpha * 255.) as u8) }.as_shape(r, self.round(radius)));
    }

    /// Returns the new value while it is moved, and whether it was let go.
    pub fn slider(&mut self, ui: &Ui, id: &str, r: Rect, value: f32, kind: Knob, enabled: bool) -> Option<(f32, bool)> {
        let gid = ui.scope_id().with(id);
        let res = ui.interact(r.expand2(vec2(0., 4.)), gid, if enabled { Sense::click_and_drag() } else { Sense::hover() });
        res.widget_info(|| egui::WidgetInfo::slider(enabled, value as f64, id));
        let half = if kind == Knob::Small { 5. } else { 8. };
        let mut out = None;
        let mut v = value;
        if let Some((h, x)) = self.hold { if h == gid { v = x; } }
        if enabled {
            if let Some(p) = res.interact_pointer_pos() { if res.dragged() || res.clicked() || res.is_pointer_button_down_on() { v = ((p.x - r.min.x - half) / (r.width() - half * 2.)).clamp(0., 1.); self.hold = Some((gid, v)); out = Some((v, false)); } }
            if res.drag_stopped() || res.clicked() { self.hold = None; out = Some((v, true)); }
            if res.has_focus() { let d = ui.input(|i| i.key_pressed(egui::Key::ArrowRight) as i32 - i.key_pressed(egui::Key::ArrowLeft) as i32) as f32 * 0.05; if d != 0. { v = (v + d).clamp(0., 1.); out = Some((v, true)); } }
            res.clone().on_hover_cursor(CursorIcon::PointingHand);
        }
        let v = v.clamp(0., 1.);
        let (y, x) = (r.center().y, r.min.x + half + v * (r.width() - half * 2.));
        let line = |a: f32, b: f32| Rect::from_min_max(pos2(a, y - 2.), pos2(b, y + 2.));
        ui.painter().rect_filled(line(r.min.x, r.max.x), 2, self.pal.lavender.gamma_multiply(0.14));
        if x > r.min.x + 1. {
            let (a, b) = (self.pal.deep, self.pal.electric);
            ui.painter().rect_filled(line(r.min.x, (r.min.x + 4.).min(x)), 2, a);
            let mut m = Mesh::default();
            let l = line((r.min.x + 2.).min(x), x);
            for (p, c) in [(l.left_top(), a), (l.right_top(), b), (l.left_bottom(), a), (l.right_bottom(), b)] { m.colored_vertex(p, c); }
            m.add_triangle(0, 1, 2); m.add_triangle(2, 1, 3);
            ui.painter().add(m);
        }
        let t = self.fade(ui, (id, "h"), enabled && (res.hovered() || res.dragged()), 0.2);
        match kind {
            Knob::V => { // the thumb is the V, its point resting on the line
                let c = if enabled { self.pal.lavender } else { self.pal.muted };
                vee(ui, Rect::from_min_size(pos2(x - 8., y - 9.), vec2(16., 13.)), c);
            }
            Knob::Small => { ui.painter().rect_filled(Rect::from_center_size(pos2(x, y), Vec2::splat(10.)), 4, lerp(self.pal.text, self.pal.lavender, t)); }
            Knob::Big => { ui.painter().rect_filled(Rect::from_center_size(pos2(x, y), Vec2::splat(16.)), 6, lerp(self.pal.text, self.pal.lavender, t)); }
        }
        out
    }
    pub fn switch(&mut self, ui: &Ui, id: &str, right: Pos2, on: bool) -> bool {
        let r = Rect::from_min_size(pos2(right.x - 44., right.y - 13.), vec2(44., 26.));
        let res = hot(ui, r, id, &self.pal);
        res.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, on, id));
        let t = self.fade(ui, (id, "on"), on, 0.2);
        ui.painter().rect(r, 14, lerp(self.pal.surface, self.pal.deep, t), Stroke::new(1., self.pal.line()), StrokeKind::Inside);
        ui.painter().rect_filled(Rect::from_center_size(pos2(r.min.x + 13. + 18. * t, r.center().y), Vec2::splat(18.)), 9, lerp(self.pal.muted, self.pal.text, t));
        res.clicked()
    }
    /// A one-line text field without a frame; the caller draws the box.
    pub fn field(&mut self, ui: &mut Ui, id: &str, r: Rect, value: &mut String, hint: &str, size: f32, w: W, secret: bool) -> Response {
        let gid = Id::unique(id);
        let font = FontId::new(size, w.family());
        let edit = egui::TextEdit::singleline(value).id(gid).font(font.clone()).text_color(self.pal.text).frame(egui::Frame::NONE).margin(egui::Margin::ZERO).desired_width(r.width()).align(Align2::LEFT_CENTER).password(secret);
        ui.visuals_mut().selection.bg_fill = self.pal.deep;
        ui.visuals_mut().text_cursor.stroke = Stroke::new(1.5, self.pal.lavender);
        let res = ui.put(r, edit);
        if value.is_empty() { text(ui, pos2(r.min.x, r.center().y), Align2::LEFT_CENTER, hint, size, w, self.pal.muted, r.width()); }
        if self.focus == Some(gid) { self.focus = None; res.request_focus(); }
        res
    }

    // ---------- the pieces pages are made of ----------
    pub fn open(&mut self, i: &Item) { self.meet(i); self.go(View::List(i.kind, i.id.clone())); }
    pub fn card(&mut self, ui: &Ui, key: &str, at: Pos2, w: f32, i: &Item, sub: &str, pin: bool) -> bool {
        let whole = Rect::from_min_size(at, vec2(w, w + 58.));
        if !ui.is_rect_visible(whole) { return false; }
        let over = self.over(ui, whole);
        let face = Rect::from_min_size(at, Vec2::splat(w));
        let res = hot(ui, face, (key, "face"), &self.pal);
        res.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &i.name));
        self.right_click(&res, i);
        let t = self.fade(ui, (key, "h"), over, 0.18);
        if t > 0. { self.shine(ui, face, i, t); }
        self.art(ui, i, face, 18., 0.03 * t);
        let pinned = pin && self.pinned(&i.uri);
        let y = at.y + w + 12.;
        let (_, name) = self.link(ui, &format!("{key}name"), pos2(at.x, y + 10.), &i.name, 14., W::M, self.pal.text, w, false);
        text(ui, pos2(at.x, y + 29.), Align2::LEFT_CENTER, sub, 12.5, W::R, self.pal.muted, w);
        // play rises onto the cover, the pin sits in its corner
        let mut go = false;
        if t > 0. {
            let b = Rect::from_min_size(pos2(face.max.x - 54., face.max.y - 54. + 10. * (1. - t)), Vec2::splat(44.));
            let res = hot(ui, b, (key, "go"), &self.pal);
            res.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("Play {}", i.name)));
            let h = self.fade(ui, (key, "goh"), res.hovered(), 0.12);
            self.shadow(ui, b.shrink(4.), 15., 6, 18, 0.7 * t);
            ui.painter().rect_filled(b.expand(h * 1.5), self.round(15.), lerp(self.pal.primary, self.pal.lavender, h).gamma_multiply(t));
            self.icon(ui, "play-fill", b.center(), 18., INK.gamma_multiply(t));
            go = res.clicked();
        }
        if pin && (over || pinned) {
            let b = Rect::from_min_size(pos2(face.max.x - 42., face.min.y + 10.), Vec2::splat(32.));
            ui.painter().rect_filled(b, self.round(11.), Color32::from_black_alpha(150));
            if self.icon_button(ui, &format!("{key}pin"), if pinned { "pin-fill" } else { "pin" }, if pinned { "Unpin from Home" } else { "Pin to Home" }, b, 16., if pinned { self.pal.lavender } else { Color32::WHITE }, true) { self.pin(i); return false; }
        }
        if i.kind == Kind::Track { return go || res.clicked() || name; } // the caller knows what follows it
        let ready = i.owner_id == "ready"; // Spotify shows other apps no page about these
        if go || ready && (res.clicked() || name) { self.play(Play::all(i)); } else if res.clicked() || name { self.open(i); }
        false
    }
    pub fn portrait(&mut self, ui: &Ui, key: &str, at: Pos2, w: f32, i: &Item) {
        let r = Rect::from_min_size(at, vec2(w, w / 0.86 + 32.));
        if !ui.is_rect_visible(r) { return; }
        let res = hot(ui, r, key, &self.pal);
        res.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &i.name));
        self.right_click(&res, i);
        let t = self.fade(ui, (key, "h"), res.hovered(), 0.22);
        self.art(ui, i, Rect::from_min_size(at, vec2(w, w / 0.86)), -1., 0.045 * t);
        text(ui, pos2(at.x + w / 2., at.y + w / 0.86 + 20.), Align2::CENTER_CENTER, &i.name, 14., W::M, self.pal.text, w);
        if res.clicked() { self.open(i); }
    }
    pub fn mini(&mut self, ui: &Ui, key: &str, r: Rect, art: f32, i: &Item, sub: &str) -> bool {
        if !ui.is_rect_visible(r) { return false; }
        let res = hot(ui, r, key, &self.pal);
        res.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("Play {} by {}", i.name, i.by())));
        self.right_click(&res, i);
        let t = self.fade(ui, (key, "h"), res.hovered(), 0.2);
        if t > 0. { ui.painter().rect_filled(r, self.round(18.), self.pal.lift().gamma_multiply(t)); }
        self.art(ui, i, Rect::from_min_size(r.min + vec2(6., 6.), Vec2::splat(art)), 14., 0.045 * t);
        let (x, w) = (r.min.x + art + 19., r.width() - art - 25.);
        text(ui, pos2(x, r.center().y - 9.5), Align2::LEFT_CENTER, &i.name, 14., W::M, self.pal.text, w);
        text(ui, pos2(x, r.center().y + 9.5), Align2::LEFT_CENTER, sub, 12.5, W::R, self.pal.muted, w);
        res.clicked()
    }
    /// A song in a list. `plain`: without cover and album, as on an album's own page.
    pub fn row(&mut self, ui: &Ui, key: &str, r: Rect, n: usize, i: &Item, plain: bool, heart: Option<bool>, moves: bool) -> RowHit {
        let mut hit = RowHit::None;
        let over = self.over(ui, r) && self.drag.is_none();
        let bg = ui.interact(r, ui.scope_id().with((key, "row")), if moves { Sense::click_and_drag() } else { Sense::click() });
        if bg.double_clicked() { hit = RowHit::Play; }
        if bg.drag_started_by(egui::PointerButton::Primary) { hit = RowHit::Drag; }
        self.right_click(&bg, i);
        let t = self.fade(ui, (key, "h"), over, 0.15);
        if t > 0. { ui.painter().rect_filled(r, self.round(14.), self.pal.lift().gamma_multiply(t)); }
        let y = r.center().y;
        let num = Rect::from_min_size(pos2(r.min.x + 4., y - 19.), vec2(38., 38.));
        let res = hot(ui, num, (key, "n"), &self.pal);
        res.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("Play {}", i.name)));
        if res.clicked() { hit = RowHit::Play; }
        let here = self.now.source != Source::None && self.now.item.uri == i.uri;
        if over || res.has_focus() { self.icon(ui, "play-fill", num.center(), 15., self.pal.lavender); } else if here { self.icon(ui, "audio-lines", num.center(), 17., self.pal.lavender); } else { text(ui, num.center(), Align2::CENTER_CENTER, &n.to_string(), 13., W::R, self.pal.muted, 60.); }
        let mut x = num.max.x + 14.;
        let right = r.max.x - 12.;
        if over { if self.icon_button(ui, &format!("{key}more"), "ellipsis", "More", Rect::from_min_size(pos2(right - 32., y - 17.), Vec2::splat(34.)), 18., self.pal.muted, true) { self.menu = Some((pos2(right - 230., y + 18.), i.clone(), self.frame)); } }
        else if i.ms > 0 { clock(ui, pos2(right, y), true, i.ms as f64, false, 13., self.pal.muted); }
        let free = right - 48. - 14. - x - if plain { 0. } else { 58. + 14. + 36. + 14. };
        let (a, b) = if plain { (free, 0.) } else { (free * 1.4 / 2.4, free / 2.4) };
        if !plain { self.art(ui, i, Rect::from_min_size(pos2(x, y - 22.), Vec2::splat(44.)), 10., 0.); x += 58.; }
        text(ui, pos2(x, y - 9.5), Align2::LEFT_CENTER, &i.name, 14., W::M, if here { self.pal.lavender } else { self.pal.text }, a);
        self.artists(ui, key, pos2(x, y + 9.5), i, 12.5, self.pal.muted, a);
        if !plain {
            let ax = x + a + 14.;
            if self.link(ui, &format!("{key}al"), pos2(ax, y), &i.album.0, 13., W::R, self.pal.muted, b, false).1 && !i.album.1.is_empty() { self.go(View::List(Kind::Album, i.album.1.clone())); }
            if let Some(on) = heart { if self.icon_button(ui, &format!("{key}hr"), if on { "heart-fill" } else { "heart" }, if on { "Remove from Liked Songs" } else { "Save to Liked Songs" }, Rect::from_min_size(pos2(ax + b + 14., y - 18.), Vec2::splat(36.)), 18., if on { self.pal.electric } else { self.pal.muted }, true) { hit = RowHit::Heart; } }
        }
        hit
    }
    /// Names that lead to the artists' pages.
    pub fn artists(&mut self, ui: &Ui, key: &str, at: Pos2, i: &Item, size: f32, color: Color32, width: f32) -> f32 {
        let (mut x, end) = (at.x, at.x + width);
        for (n, (name, id)) in i.artists.iter().enumerate() {
            if n > 0 { x = text(ui, pos2(x, at.y), Align2::LEFT_CENTER, ",", size, W::R, color, end - x).max.x + size * 0.26; }
            if end - x < size { break; }
            if id.is_empty() { x = text(ui, pos2(x, at.y), Align2::LEFT_CENTER, name, size, W::R, color, end - x).max.x; }
            else { let (r, c) = self.link(ui, &format!("{key}ar{n}"), pos2(x, at.y), name, size, W::R, color, end - x, false); x = r.max.x; if c { self.go(View::List(Kind::Artist, id.clone())); } }
        }
        x - at.x
    }
    pub fn transport(&mut self, ui: &Ui, key: &str, mut x: f32, y: f32, size: Size) -> f32 {
        let any = self.now.source != Source::None;
        let (lav, muted) = (self.pal.lavender, self.pal.muted);
        let big = size == Size::Big;
        let gap = match size { Size::Big => 6., Size::Bar => 2., Size::Tight => 0. };
        let b = |x: f32| Rect::from_min_size(pos2(x, y - 18.), Vec2::splat(36.));
        if size != Size::Tight { if self.icon_button(ui, &format!("{key}sh"), "shuffle", "Shuffle", b(x), if big { 18. } else { 16. }, if self.now.shuffle { lav } else { muted }, any) { self.shuffle(); } x += 36. + gap; }
        if self.icon_button(ui, &format!("{key}pv"), "skip-back", "Previous", b(x), 18., muted, any) { self.skip(false); }
        x += 36. + gap * 2.;
        let name = if self.now.playing { "pause" } else { "play" };
        let d = if big { 58. } else { 40. };
        if big { x += 6.; }
        let r = Rect::from_min_size(pos2(x, y - d / 2.), Vec2::splat(d));
        let res = hot(ui, r, (key, "pl"), &self.pal);
        res.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
        let t = self.fade(ui, (key, "plh"), res.hovered(), 0.2);
        let p = self.fade(ui, (key, "pld"), res.is_pointer_button_down_on(), 0.1);
        ui.painter().rect_filled(r.shrink(p * 1.8), self.round(d * 0.31), lerp(self.pal.text, self.pal.lavender, t));
        if self.now.waiting { // three dots until the first sound
            let k = ui.input(|i| i.time) as f32 * 5.;
            for n in 0..3 { let a = if self.moving() { 0.35 + 0.65 * (0.5 + 0.5 * (k - n as f32 * 0.9).sin()) } else { 0.8 }; ui.painter().rect_filled(Rect::from_center_size(r.center() + vec2((n as f32 - 1.) * d * 0.17, 0.), Vec2::splat(d * 0.09)), 2, INK.gamma_multiply(a)); }
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(40));
        } else { self.icon(ui, &format!("{name}-fill"), r.center(), d * 0.4, INK); }
        if res.clicked() { self.toggle(); }
        x += d + gap * 2. + if big { 6. } else { 0. };
        if self.icon_button(ui, &format!("{key}nx"), "skip-forward", "Next", b(x), 18., muted, any) { self.skip(true); }
        x += 36. + gap;
        if size != Size::Tight { let n = self.now.repeat; if self.icon_button(ui, &format!("{key}rp"), if n == 2 { "repeat-1" } else { "repeat" }, ["Repeat the list", "Repeat this song", "Stop repeating"][n as usize % 3], b(x), if big { 18. } else { 16. }, if n > 0 { lav } else { muted }, any) { self.repeat(); } x += 36.; }
        x
    }
    pub fn timeline(&mut self, ui: &Ui, key: &str, x: f32, y: f32, w: f32, gap: f32) {
        let total = self.now.item.ms as f64;
        let held = self.hold.filter(|h| h.0 == ui.scope_id().with(key)).map(|h| h.1 as f64 * total);
        let ms = held.unwrap_or_else(|| if total > 0. { self.now.ms() } else { 0. });
        clock(ui, pos2(x, y), false, ms, false, 12.5, self.pal.muted);
        let end = pos2(x + w, y);
        clock(ui, end, true, if self.set.time_left { total - ms } else { total }, self.set.time_left, 12.5, self.pal.muted);
        if hot(ui, Rect::from_center_size(end - vec2(18., 0.), vec2(40., 20.)), (key, "left"), &self.pal).clicked() { self.set.time_left ^= true; self.changed(); }
        let r = Rect::from_min_max(pos2(x + 32. + gap, y - 10.), pos2(x + w - 32. - gap, y + 10.));
        if let Some((v, true)) = self.slider(ui, key, r, if total > 0. { (ms / total) as f32 } else { 0. }, Knob::V, total > 0.) { self.seek(v as f64 * total); }
    }
    pub fn volume_bar(&mut self, ui: &Ui, key: &str, x: f32, y: f32, w: f32) {
        let (v, most) = (self.level(), self.most());
        let b = Rect::from_min_size(pos2(x - 6., y - 15.), Vec2::splat(30.));
        let hot = if v > 100 { self.pal.electric } else { self.pal.muted };
        if self.icon_button(ui, &format!("{key}mute"), if v == 0 { "volume-x" } else if v < 40 { "volume-1" } else { "volume-2" }, if v == 0 { "Sound on" } else { "Mute" }, b, 18., hot, true) { self.mute(); }
        let r = Rect::from_min_size(pos2(x + 27., y - 10.), vec2(w, 20.));
        let near = self.over(ui, r.expand2(vec2(30., 8.)));
        if self.set.wheel_volume && near {
            let d: f32 = ui.input_mut(|i| { let d = i.events.iter().map(|e| if let egui::Event::MouseWheel { delta, .. } = e { delta.y.signum() } else { 0. }).sum(); i.events.retain(|e| !matches!(e, egui::Event::MouseWheel { .. })); d });
            if d != 0. { self.volume((v as f32 + d * if v >= 100 && !(v == 100 && d < 0.) { 10. } else { 4. }).clamp(0., most as f32) as u16); }
        }
        if let Some((n, _)) = self.slider(ui, key, r, v as f32 / most as f32, Knob::Small, true) {
            let n = (n * most as f32).round() as u16;
            let n = if most > 100 && n.abs_diff(100) as f32 <= most as f32 * 0.03 { 100 } else { n }; // the mark holds on to the thumb
            if n != v { self.volume(n); }
        }
        if most > 100 { let m = r.min.x + 5. + (w - 10.) * 100. / most as f32; ui.painter().vline(m, (y + 6.)..=(y + 11.), Stroke::new(1.5, if v > 100 { self.pal.electric } else { self.pal.muted })); }
        // the number, while it matters
        let recent = self.volume_seen.is_some_and(|t| t.elapsed() < std::time::Duration::from_millis(1100)) && (near || self.hold.is_some());
        let t = self.fade(ui, (key, "num"), recent, 0.15);
        if recent { ui.ctx().request_repaint_after(std::time::Duration::from_millis(1150)); }
        if t > 0. {
            let g = ui.painter().layout_job(job(&format!("{v} %"), 12., W::M, self.pal.text.gamma_multiply(t), 0., 80., 1, None));
            let c = Rect::from_center_size(pos2(r.min.x + 5. + (w - 10.) * v as f32 / most as f32, y - 24.), g.size() + vec2(14., 8.));
            ui.painter().rect(c, self.round(8.), self.pal.surface.gamma_multiply(t), Stroke::new(1., self.pal.line()), StrokeKind::Inside);
            ui.painter().galley(c.center() - g.size() / 2., g, self.pal.text);
        }
    }
    pub fn heart(&mut self, ui: &Ui, key: &str, r: Rect) {
        let Some(on) = self.now.liked else { return };
        if self.icon_button(ui, key, if on { "heart-fill" } else { "heart" }, if on { "Remove from Liked Songs" } else { "Save to Liked Songs" }, r, 18., if on { self.pal.electric } else { self.pal.muted }, true) { let u = self.now.item.uri.clone(); self.like(u, !on); }
    }
}
#[derive(Clone, Copy, PartialEq)]
pub enum Size { Big, Bar, Tight }
#[derive(Clone, Copy, PartialEq)]
pub enum Knob { V, Small, Big }
#[derive(PartialEq)]
pub enum RowHit { None, Play, Heart, Drag }
