//! The column on the left: Liked Songs, what is pinned, what was played last, then all playlists, artists and albums. Covers, or covers with names.
use crate::{app::*, images::Shape, spotify::{Item, Kind, Page, What}, ui::*};
use egui::{pos2, vec2, Align2, Color32, Id, Rect, Sense, Stroke, StrokeKind, Ui, Vec2};
use std::{hash::{DefaultHasher, Hash, Hasher}, rc::Rc};

const LEFT: f32 = 12.;
const TOP: f32 = 78.;
const SLIM: f32 = 72.;
const WIDE: f32 = 264.;
const HEAD: f32 = 56.; // the button on top
const STEP: f32 = 56.;
const FACE: f32 = 46.;
/// Everything below the last lists, in the order it is asked for: a group only once somebody scrolls near its place.
const GROUPS: [(What, &str); 3] = [(What::Playlists, "Playlists"), (What::Artists, "Artists"), (What::Albums, "Albums")];

enum Row { Part(&'static str), Liked, One(Item) }
#[derive(Default)]
pub struct Side { rows: Rc<Vec<Row>>, mark: u64, groups: usize, last: Rc<Page>, pub at: Scroll }

/// Nothing appears twice: pins first, then the lists played last, then the groups.
fn arrange(pins: Vec<Item>, last: &[Item], groups: &[(&'static str, &[Item])]) -> Vec<Row> {
    let mut seen = std::collections::HashSet::new();
    let mut rows = vec![Row::Liked];
    let known = |i: &Item| groups.iter().flat_map(|g| g.1).find(|k| k.uri == i.uri).cloned(); // a pin remembers less than the list itself
    rows.extend(pins.into_iter().filter(|i| seen.insert(i.uri.clone())).map(|i| Row::One(known(&i).unwrap_or(i))));
    rows.extend(last.iter().filter(|i| seen.insert(i.uri.clone())).take(5).map(|i| Row::One(i.clone())));
    for (name, items) in groups {
        let new: Vec<_> = items.iter().filter(|i| seen.insert(i.uri.clone())).map(|i| Row::One(i.clone())).collect();
        if !new.is_empty() { rows.push(Row::Part(name)); rows.extend(new); }
    }
    rows
}

impl App {
    fn side_wide(&self, s: Rect) -> bool { self.set.side == 2 && self.side_can(s) }
    /// Names need a window that still has room for a page beside them.
    fn side_can(&self, s: Rect) -> bool { self.free(s) >= 1040. }
    /// Where the column ends; 0 without one. The smallest window with everything enlarged has no room for both.
    pub fn side_end(&self, s: Rect) -> f32 { if self.set.side == 0 || s.width() < 860. || !self.set.signed_in || self.small || matches!(self.view, View::Login | View::Big) { 0. } else { LEFT + if self.side_wide(s) { WIDE } else { SLIM } } }
    pub fn side_rect(&self, s: Rect) -> Option<Rect> { let e = self.side_end(s); (e > 0.).then(|| Rect::from_min_max(pos2(LEFT, TOP), pos2(e, s.max.y - 18.))) }

    fn side_rows(&mut self, still: bool) -> Rc<Vec<Row>> {
        self.side.groups = self.side.groups.max(1);
        let last = self.need(&What::Jump, 2);
        if !still || self.side.last.items.is_empty() { self.side.last = last; } // what is played moves up, but never away from under the pointer
        let last = self.side.last.clone();
        let mut pages: Vec<_> = GROUPS[..self.side.groups].iter().map(|(w, n)| (*n, self.need(w, 60))).collect();
        // a new account, or Spotify does not answer: its own lists are better than an empty column
        if pages[0].1.items.is_empty() && !self.slots[&What::Playlists].busy { pages.push(("Made by Spotify", self.need(&What::Ready(0), 1440))); }
        let mut h = DefaultHasher::new();
        for p in pages.iter().map(|p| &p.1).chain([&last]) { (Rc::as_ptr(p) as usize, p.items.len()).hash(&mut h); }
        for p in &self.set.pins { p.uri.hash(&mut h); }
        if self.side.mark != h.finish() {
            self.side.mark = h.finish();
            let groups: Vec<_> = pages.iter().map(|p| (p.0, &p.1.items[..])).collect();
            self.side.rows = Rc::new(arrange(self.pinned_items(), &last.items, &groups));
        }
        self.side.rows.clone()
    }

    pub fn side(&mut self, ui: &mut Ui, s: Rect) {
        let Some(end) = self.side_rect(s) else { return };
        let wide = self.side_wide(s);
        let t = 1. - (1. - self.fade(ui, "sideopen", wide, 0.22)).powi(3);
        let r = Rect::from_min_size(end.min, vec2(SLIM + (WIDE - SLIM) * t, end.height()));
        ui.interact(r, Id::unique("sidebg"), Sense::click());
        self.shadow(ui, r.shrink2(vec2(6., 12.)), 22., 10, 30, 0.5);
        ui.painter().rect(r, self.round(22.), self.pal.bg2.gamma_multiply(0.86), Stroke::new(1., self.pal.line()), StrokeKind::Inside);
        let old = ui.clip_rect();
        ui.set_clip_rect(r.shrink(1.));

        let head = Rect::from_min_size(r.min + vec2(8., 8.), vec2(r.width() - 16., 42.));
        let can = self.side_can(s);
        let tip = if !can { "Library" } else if wide { "Covers only" } else { "Show names" };
        let res = hot(ui, head, "sidehead", &self.pal);
        res.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tip));
        let over = self.fade(ui, "sideheadh", res.hovered(), 0.15);
        if over > 0. { ui.painter().rect_filled(head, self.round(15.), self.pal.lift().gamma_multiply(over)); }
        let c = lerp(self.pal.muted, self.pal.text, over);
        self.icon(ui, "library", pos2(r.min.x + SLIM / 2., head.center().y), 20., c);
        if t > 0. {
            text(ui, pos2(r.min.x + 72., head.center().y), Align2::LEFT_CENTER, "Your Library", 14., W::S, lerp(self.pal.text.gamma_multiply(0.9), self.pal.text, over).gamma_multiply(t), 140.);
            self.icon(ui, "chevron-left", pos2(head.max.x - 18., head.center().y), 17., c.gamma_multiply(t));
        }
        if !wide && res.hovered() { self.tip(ui, &res, tip); }
        if res.clicked() { if can { self.set.side = if wide { 1 } else { 2 }; self.changed(); } else { self.go(View::Library); } }

        let rows = self.side_rows(ui.input(|i| i.pointer.hover_pos()).is_some_and(|p| r.contains(p)));
        let list = Rect::from_min_max(pos2(r.min.x, r.min.y + HEAD), pos2(r.max.x, r.max.y - 1.));
        let part = 17. + 19. * t; // a line between covers, a word between names
        let tall = rows.iter().map(|w| if matches!(w, Row::Part(_)) { part } else { STEP }).sum::<f32>() + 8.;
        let side = &mut self.side;
        side.at.max = (tall - list.height()).max(0.);
        side.at.to = side.at.to.min(side.at.max);
        side.at.at = side.at.at.min(side.at.max);
        let last = &GROUPS[side.groups - 1].0;
        if side.groups < GROUPS.len() && side.at.at + list.height() > tall - 300. && !self.slots.get(last).is_some_and(|s| s.busy) { self.side.groups += 1; ui.ctx().request_repaint(); }
        ui.painter().hline(r.min.x + 14.0..=r.max.x - 14., list.min.y - 1., Stroke::new(1., self.pal.line().gamma_multiply(0.7)));
        ui.set_clip_rect(list.intersect(old));
        let mut y = list.min.y + 3. - self.side.at.at.round();
        for row in rows.iter() {
            let h = if matches!(row, Row::Part(_)) { part } else { STEP };
            let at = Rect::from_min_size(pos2(r.min.x, y), vec2(r.width(), h));
            y += h;
            if at.max.y < list.min.y { continue; }
            if at.min.y > list.max.y { break; }
            match row {
                Row::Part(name) => {
                    if t < 1. { ui.painter().hline(r.min.x + 24.0..=r.min.x + 48., at.center().y, Stroke::new(1., self.pal.line().gamma_multiply(1. - t))); }
                    if t > 0. { text(ui, pos2(r.min.x + 14., at.max.y - 13.), Align2::LEFT_CENTER, name, 12.5, W::M, self.pal.muted.gamma_multiply(t), 200.); }
                }
                Row::Liked => { let i = Item { name: "Liked Songs".into(), ..Default::default() }; self.side_row(ui, at, &i, true, wide, t); }
                Row::One(i) => self.side_row(ui, at, i, false, wide, t),
            }
        }
        if rows.len() == 1 && self.slots.get(&What::Playlists).is_some_and(|s| s.busy) { for n in 0..4 { ui.painter().rect_filled(Rect::from_min_size(pos2(r.min.x + 13., y + 5. + n as f32 * STEP), Vec2::splat(FACE)), self.round(12.), self.pal.surface.gamma_multiply(0.55 - 0.12 * n as f32)); } }
        ui.set_clip_rect(old);
    }

    /// Liked Songs in the logo's camouflage and the colour of the song.
    fn heart_tile(&mut self, ui: &Ui, r: Rect) {
        let (a, ppp) = (self.aim(), ui.ctx().pixels_per_point());
        let px = (r.width() * ppp).round() as u32;
        let round = Shape::Round((12. * self.set.corners as f32 / 100. * ppp).round() as u16);
        match self.tinted("", ((a.hue.to_degrees() / 6.).round() as i32 * 6).rem_euclid(360) as u16, a.force.max(0.35), px, px, round) {
            Some(p) => { ui.painter().image(p.id(), snap(ui, r), Rect::from_min_max(pos2(0., 0.), pos2(1., 1.)), Color32::WHITE); }
            None => { ui.painter().rect_filled(r, self.round(12.), self.pal.surface); }
        }
        self.icon(ui, "heart-fill", r.center(), 20., Color32::WHITE);
    }
    fn side_row(&mut self, ui: &mut Ui, at: Rect, i: &Item, liked: bool, wide: bool, t: f32) {
        let key = if liked { "liked" } else { i.uri.as_str() };
        let r = at.shrink2(vec2(6., 0.));
        let over = self.over(ui, r);
        let res = hot(ui, r, ("side", key), &self.pal);
        res.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &i.name));
        let h = self.fade(ui, ("sideh", key), over, 0.15);
        let open = if liked { self.view == View::Liked } else { self.view == View::List(i.kind, i.id.clone()) };
        let plays = !liked && self.now.source != Source::None && self.now.context.0 == i.uri;
        if open { ui.painter().rect_filled(r, self.round(15.), self.pal.primary.gamma_multiply(0.24)); }
        if h > 0. { ui.painter().rect_filled(r, self.round(15.), self.pal.lift().gamma_multiply(h)); }
        let face = Rect::from_min_size(pos2(at.min.x + 13., at.center().y - FACE / 2.), Vec2::splat(FACE));
        let round = if i.kind == Kind::Artist && !liked { FACE / 2. } else { 12. };
        if liked { self.heart_tile(ui, face); } else { self.right_click(&res, i); self.art(ui, i, face, round, 0.); }
        // with names, the cover is the play button
        let mut go = None;
        if wide && !liked && h > 0. {
            let b = hot(ui, face, ("sidego", key), &self.pal);
            b.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("Play {}", i.name)));
            self.right_click(&b, i);
            go = Some(b.clicked() && !b.double_clicked()); // the second press of a double click would pause it again
        }
        let pause = plays && self.now.playing;
        if plays || go.is_some() {
            let a = if plays { 1. } else { h };
            ui.painter().rect_filled(face, self.round(round), Color32::from_black_alpha((135. * a) as u8));
            let icon = if go.is_none() { "audio-lines" } else if pause { "pause-fill" } else { "play-fill" };
            self.icon(ui, icon, face.center(), if go.is_none() { 20. } else { 17. }, if go.is_none() { self.pal.lavender } else { Color32::WHITE }.gamma_multiply(a));
        }
        let sub = if liked { "Playlist".to_string() } else { match i.kind { Kind::Artist => "Artist".into(), Kind::Album => format!("Album · {}", i.by()), _ if i.owner.is_empty() => "Playlist".into(), _ => format!("Playlist · {}", i.owner) } };
        if t > 0. {
            let (x, w) = (face.max.x + 12., at.max.x - face.max.x - 26.);
            text(ui, pos2(x, at.center().y - 9.), Align2::LEFT_CENTER, &i.name, 14., W::M, if plays { self.pal.lavender } else { self.pal.text }.gamma_multiply(t), w);
            text(ui, pos2(x, at.center().y + 9.5), Align2::LEFT_CENTER, &sub, 12.5, W::R, self.pal.muted.gamma_multiply(t), w);
        }
        if !wide && res.hovered() { let s = if liked || i.kind == Kind::Artist { i.name.clone() } else { format!("{}  ·  {}", i.name, if i.kind == Kind::Album { i.by() } else { "Playlist".into() }) }; self.tip(ui, &res, &s); }
        if go == Some(true) { if plays { self.toggle(); } else { self.play(Play::all(i)); } }
        else if res.double_clicked() && !liked { self.play(Play::all(i)); }
        else if res.clicked() { if liked { self.go(View::Liked); } else { self.open(i); } }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn order() {
        let i = |u: &str, o: &str| Item { uri: u.into(), owner: o.into(), ..Default::default() };
        let (lists, artists) = ([i("a", "me"), i("b", "me"), i("c", "me")], [i("x", "")]);
        let rows = arrange(vec![i("b", "")], &[i("d", ""), i("b", ""), i("a", "")], &[("Playlists", &lists), ("Artists", &artists), ("Albums", &[])]);
        let said: Vec<String> = rows.iter().map(|r| match r { Row::Part(n) => format!("[{n}]"), Row::Liked => "liked".into(), Row::One(i) => format!("{}{}", i.uri, i.owner) }).collect();
        assert_eq!(said, ["liked", "bme", "d", "a", "[Playlists]", "cme", "[Artists]", "x"], "every list once, an empty group not at all");
    }
}
