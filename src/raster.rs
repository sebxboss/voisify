//! Draws the interface on the processor: no graphics card, no video memory, a few MB in all.
//! egui hands over triangles; big areas are plain row fills and copies, and rows are shared between a few threads.
use egui::{epaint::Primitive, ClippedPrimitive, Color32, ImageData, TextureId, TexturesDelta};
use std::collections::HashMap;

/// Letters and icons are white with holes: one byte per pixel says it all.
enum Px {
    Full(Vec<u32>), // premultiplied ARGB
    White(Vec<u8>),
}
struct Tex {
    w: usize,
    h: usize,
    px: Px,
    age: u64, // changes with every change to the picture
    solid: Vec<bool>, // rows without a single see-through pixel are copied as they are; empty for letters
}
impl Tex {
    #[inline(always)]
    fn at(&self, i: usize) -> u32 {
        match &self.px { Px::Full(p) => p[i], Px::White(p) => p[i] as u32 * 0x01010101 }
    }
}

#[derive(Default)]
pub struct Raster {
    tex: HashMap<TextureId, Tex>,
    drawn: Vec<u64>, // what each tile of the window showed last, strip by strip
    ages: u64,
}
const STRIP: usize = 16; // rows, and columns of a tile; even, because the background is made of double pixels
const TILE: usize = 64;
/// A part of the window: left, top, right, bottom.
pub type Part = (usize, usize, usize, usize);

fn pack(c: Color32) -> u32 {
    (c.a() as u32) << 24 | (c.r() as u32) << 16 | (c.g() as u32) << 8 | c.b() as u32
}

/// c * k / 256 for all four channels, k in 0..=256
#[inline(always)]
fn scale(c: u32, k: u32) -> u32 {
    let rb = ((c & 0xff00ff) * k >> 8) & 0xff00ff;
    let ag = ((c >> 8 & 0xff00ff) * k) & 0xff00ff00;
    rb | ag
}
#[inline(always)]
fn over(d: &mut u32, s: u32) {
    let a = s >> 24;
    *d = if a == 255 { s } else { s + scale(*d, 256 - (a + (a >> 7))) };
}
/// Mixes two opaque pictures, t in 0..=256.
pub fn mix(a: u32, b: u32, t: u32) -> u32 {
    scale(a, 256 - t) + scale(b, t)
}
/// The same picture with round corners, see-through outside of them.
pub fn rounded(px: &[u32], w: usize, r: f32) -> Vec<u32> {
    let (h, n) = (px.len() / w, r.ceil() as usize);
    let mut out: Vec<u32> = px.iter().map(|p| p | 0xff000000).collect();
    for y in (0..n.min(h / 2)).flat_map(|y| [y, h - 1 - y]) {
        for x in (0..n.min(w / 2)).flat_map(|x| [x, w - 1 - x]) {
            let far = |v: usize, all: usize| r - (v.min(all - 1 - v) as f32 + 0.5);
            let k = (r - far(x, w).hypot(far(y, h)) + 0.5).clamp(0., 1.);
            out[y * w + x] = scale(out[y * w + x], (k * 256.) as u32);
        }
    }
    out
}
#[inline(always)]
fn times(t: u32, c: u32) -> u32 {
    let m = |s: u32| {
        let v = (t >> s & 255) * (c >> s & 255) + 128;
        ((v + (v >> 8)) >> 8) << s
    };
    m(0) | m(8) | m(16) | m(24)
}

struct Tri<'a> {
    y0: i32,
    y1: i32,
    x0: i32,
    x1: i32,
    edge: [(i64, i64, i64); 3], // step in x, step in y, value at pixel 0,0
    flat: Option<u32>,
    color: [[f32; 3]; 4], // value at 0,0, step x, step y
    tex: Option<(&'a Tex, [f32; 3], [f32; 3], bool)>,
}

impl Raster {
    /// Takes in new pictures; returns the ones to `free` after drawing.
    pub fn update(&mut self, mut d: TexturesDelta) -> Vec<TextureId> {
        let set = std::mem::take(&mut d.set);
        for (id, delta) in set.iter().flat_map(|(id, l)| l.iter().map(move |x| (id, x))) {
            let ImageData::Color(img) = &delta.image;
            let (w, h) = (img.width(), img.height());
            self.ages += 1;
            let age = self.ages;
            let white = img.pixels().iter().all(|c| c.r() == c.a() && c.g() == c.a() && c.b() == c.a());
            match delta.pos {
                None => {
                    let px = if white { Px::White(img.pixels().iter().map(|c| c.a()).collect()) } else { Px::Full(img.pixels().iter().map(|c| pack(*c)).collect()) };
                    let solid = if let Px::Full(p) = &px { p.chunks(w.max(1)).map(|r| r.iter().all(|c| c >> 24 == 255)).collect() } else { vec![] };
                    self.tex.insert(*id, Tex { w, h, px, age, solid });
                }
                Some([x, y]) => {
                    if let Some(t) = self.tex.get_mut(id) {
                        t.age = age;
                        t.solid.clear();
                        if !white { if let Px::White(p) = &t.px { t.px = Px::Full(p.iter().map(|a| *a as u32 * 0x01010101).collect()); } } // a coloured letter came in
                        for (i, c) in img.pixels().iter().enumerate() {
                            let at = (y + i / w) * t.w + x + i % w;
                            match &mut t.px {
                                Px::Full(p) => if let Some(d) = p.get_mut(at) { *d = pack(*c) },
                                Px::White(p) => if let Some(d) = p.get_mut(at) { *d = c.a() },
                            }
                        }
                    }
                }
            }
        }
        std::mem::take(&mut d.free).into_iter().collect()
    }
    pub fn free(&mut self, ids: &[TextureId]) {
        for id in ids {
            self.tex.remove(id);
        }
    }

    /// Pictures are made anew when they are needed again; egui sends its letters only once.
    pub fn only_letters(&mut self) {
        self.tex.retain(|id, _| *id == TextureId::default());
    }

    /// Draws what is different from last time, and returns the parts that changed. `fresh`: everything is, because the window was resized or
    /// its background changed. `back` fills rows with the background: the rows, the number of the first of them, and from where to where.
    #[allow(clippy::too_many_arguments)]
    pub fn draw(&mut self, out: &mut [u32], w: usize, h: usize, ppp: f32, prims: &[ClippedPrimitive], fresh: bool, back: &(impl Fn(&mut [u32], usize, usize, usize) + Sync)) -> Vec<Part> {
        let (across, strips) = (w.div_ceil(TILE), h.div_ceil(STRIP));
        let mut now = vec![0xcbf29ce484222325u64; across * strips];
        let mix = |h: u64, v: u64| (h ^ v).wrapping_mul(0x9E3779B97F4A7C15).rotate_left(29);
        let clip = |p: &ClippedPrimitive| {
            let c = p.clip_rect;
            let c = [
                ((c.min.x * ppp).round() as i32).max(0),
                ((c.min.y * ppp).round() as i32).max(0),
                ((c.max.x * ppp).round() as i32).min(w as i32),
                ((c.max.y * ppp).round() as i32).min(h as i32),
            ];
            (c[0] < c[2] && c[1] < c[3]).then_some(c)
        };
        // the pixels a triangle can touch
        let reach = |v: &[&egui::epaint::Vertex; 3], c: &[i32; 4]| {
            let (x, y) = (v.map(|v| v.pos.x * ppp), v.map(|v| v.pos.y * ppp));
            let low = |v: [f32; 3], c: i32| (v[0].min(v[1]).min(v[2]).floor() as i32).max(c) as usize;
            let high = |v: [f32; 3], c: i32| (v[0].max(v[1]).max(v[2]).ceil() as i32).min(c).max(0) as usize;
            let r = (low(x, c[0]), low(y, c[1]), high(x, c[2]), high(y, c[3]));
            (r.0 < r.2 && r.1 < r.3 && !v.iter().all(|v| v.color == Color32::TRANSPARENT)).then_some(r)
        };
        for p in prims {
            let (Primitive::Mesh(m), Some(c)) = (&p.primitive, clip(p)) else { continue };
            let start = mix(c.iter().fold(self.tex.get(&m.texture_id).map_or(1, |t| t.age), |h, v| mix(h, *v as u64)), match m.texture_id { TextureId::Managed(n) => n, TextureId::User(n) => !n });
            for i in m.indices.chunks_exact(3) {
                let v = [&m.vertices[i[0] as usize], &m.vertices[i[1] as usize], &m.vertices[i[2] as usize]];
                let Some((l, t, r, b)) = reach(&v, &c) else { continue };
                let sum = v.iter().fold(start, |h, v| mix(mix(h, (v.pos.x.to_bits() as u64) << 32 | v.pos.y.to_bits() as u64), mix((v.uv.x.to_bits() as u64) << 32 | v.uv.y.to_bits() as u64, pack(v.color) as u64)));
                for y in t / STRIP..=(b - 1) / STRIP {
                    for s in &mut now[y * across + l / TILE..=y * across + (r - 1) / TILE] {
                        *s = mix(*s, sum);
                    }
                }
            }
        }
        let fresh = fresh || self.drawn.len() != now.len();
        // from which to which tile each strip is different
        let changed: Vec<Option<(usize, usize)>> = (0..strips).map(|y| {
            let row = y * across..(y + 1) * across;
            let new = |x: &usize| fresh || self.drawn[row.start + x] != now[row.start + x];
            Some(((0..across).find(new)?, (0..across).rfind(new)? + 1))
        }).collect();
        self.drawn = now;
        // neighbouring strips that changed become one piece of work, unless it gets too big for one thread
        let pixels: usize = changed.iter().flatten().map(|c| (c.1 - c.0) * TILE * STRIP).sum();
        let rows = changed.iter().flatten().count() * STRIP;
        let threads = if pixels < 250_000 { 1 } else { std::thread::available_parallelism().map_or(1, |n| n.get()).clamp(1, 4) };
        let most = rows.div_ceil(threads).max(STRIP);
        let mut parts: Vec<Part> = Vec::new();
        let mut i = 0;
        while i < changed.len() {
            let n = changed[i..].iter().take_while(|c| c.is_some() == changed[i].is_some()).count().min(if changed[i].is_some() { most / STRIP } else { usize::MAX });
            if let Some((l, r)) = changed[i..i + n].iter().copied().flatten().reduce(|a, b| (a.0.min(b.0), a.1.max(b.1))) {
                parts.push((l * TILE, i * STRIP, (r * TILE).min(w), ((i + n) * STRIP).min(h)));
            }
            i += n;
        }
        // only what reaches into those parts is worth preparing
        let mut tris = Vec::new();
        for p in prims {
            let (Primitive::Mesh(m), Some(c)) = (&p.primitive, clip(p)) else { continue };
            let tex = self.tex.get(&m.texture_id);
            for i in m.indices.chunks_exact(3) {
                let v = [&m.vertices[i[0] as usize], &m.vertices[i[1] as usize], &m.vertices[i[2] as usize]];
                let Some((l, t, r, b)) = reach(&v, &c) else { continue };
                if parts.iter().any(|p| p.0 < r && p.2 > l && p.1 < b && p.3 > t) {
                    tris.extend(setup(v, ppp, c, tex));
                }
            }
        }
        let mut work: Vec<(&mut [u32], Part)> = Vec::new();
        let (mut rest, mut from) = (out, 0);
        for p in &parts {
            let (rows, more) = std::mem::take(&mut rest)[(p.1 - from) * w..].split_at_mut((p.3 - p.1) * w);
            (rest, from) = (more, p.3);
            work.push((rows, *p));
        }
        let paint_all = |jobs: &mut [(&mut [u32], Part)]| {
            for (rows, part) in jobs {
                back(rows, part.1, part.0, part.2);
                paint(&tris, rows, w, *part);
            }
        };
        if threads == 1 {
            paint_all(&mut work);
        } else {
            let each = work.len().div_ceil(threads);
            std::thread::scope(|s| {
                let mut groups = work.chunks_mut(each);
                let first = groups.next();
                for g in groups { let paint_all = &paint_all; s.spawn(move || paint_all(g)); }
                if let Some(g) = first { paint_all(g); }
            });
        }
        parts
    }
}

fn setup<'a>(v: [&egui::epaint::Vertex; 3], ppp: f32, clip: [i32; 4], tex: Option<&'a Tex>) -> Option<Tri<'a>> {
    if v.iter().all(|v| v.color.a() == 0 && v.color == Color32::TRANSPARENT) {
        return None;
    }
    let mut v = v;
    let fx = |v: &egui::epaint::Vertex| ((v.pos.x * ppp * 256.).round() as i64, (v.pos.y * ppp * 256.).round() as i64);
    let (a, mut b, mut c) = (fx(v[0]), fx(v[1]), fx(v[2]));
    let mut area = (b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0);
    if area == 0 {
        return None;
    }
    if area < 0 {
        std::mem::swap(&mut b, &mut c);
        v.swap(1, 2);
        area = -area;
    }
    let px = |n: i64| ((n - 128).div_euclid(256) + if (n - 128).rem_euclid(256) > 0 { 1 } else { 0 }) as i32; // first pixel centre at or after n
    let (y0, y1) = (px(a.1.min(b.1).min(c.1)).max(clip[1]), (px(a.1.max(b.1).max(c.1)) + 1).min(clip[3]));
    let (x0, x1) = (px(a.0.min(b.0).min(c.0)).max(clip[0]), (px(a.0.max(b.0).max(c.0)) + 1).min(clip[2]));
    if y0 >= y1 || x0 >= x1 {
        return None;
    }
    let edge = |p: (i64, i64), q: (i64, i64)| {
        let (dx, dy) = (q.0 - p.0, q.1 - p.1);
        // top and left edges own the pixels on them, so neighbours never paint one twice
        let own = dy < 0 || (dy == 0 && dx > 0);
        (-dy * 256, dx * 256, dx * (128 - p.1) - dy * (128 - p.0) - if own { 0 } else { 1 })
    };
    let e = [edge(b, c), edge(c, a), edge(a, b)];
    let inv = 1. / area as f32;
    let plane = |f: [f32; 3]| {
        let s = |i: usize| f[0] * [e[0].0, e[0].1][i] as f32 + f[1] * [e[1].0, e[1].1][i] as f32 + f[2] * [e[2].0, e[2].1][i] as f32;
        let at = |p: (i64, i64), sx: f32, sy: f32| f[0] - (p.0 - 128) as f32 / 256. * sx - (p.1 - 128) as f32 / 256. * sy;
        let (sx, sy) = (s(0) * inv, s(1) * inv);
        [at(a, sx, sy), sx, sy]
    };
    let same = v[0].color == v[1].color && v[1].color == v[2].color;
    let ch = |f: fn(&Color32) -> u8| if same { [0.; 3] } else { plane([f(&v[0].color) as f32, f(&v[1].color) as f32, f(&v[2].color) as f32]) };
    let color = [ch(Color32::b), ch(Color32::g), ch(Color32::r), ch(Color32::a)];
    let mut flat = same.then(|| pack(v[0].color));
    let mut t = None;
    if let Some(tx) = tex {
        if v[0].uv == v[1].uv && v[1].uv == v[2].uv {
            let (x, y) = ((v[0].uv.x * tx.w as f32) as usize, (v[0].uv.y * tx.h as f32) as usize);
            let p = tx.at(y.min(tx.h - 1) * tx.w + x.min(tx.w - 1));
            if p != u32::MAX {
                flat = flat.map(|f| times(f, p));
            }
        } else {
            let u = plane([v[0].uv.x, v[1].uv.x, v[2].uv.x]).map(|n| n * tx.w as f32);
            let w = plane([v[0].uv.y, v[1].uv.y, v[2].uv.y]).map(|n| n * tx.h as f32);
            let near = |a: f32, b: f32| (a - b).abs() < 0.002;
            // one texel per pixel and lined up: a plain copy
            let whole = |f: f32| (f - 0.5 - (f - 0.5).round()).abs() < 0.08;
            let copy = near(u[1], 1.) && near(w[2], 1.) && near(u[2], 0.) && near(w[1], 0.)
                && whole(u[0] + u[1] * x0 as f32) && whole(w[0] + w[2] * y0 as f32);
            t = Some((tx, u, w, copy));
        }
    }
    Some(Tri { y0, y1, x0, x1, edge: e, flat, color, tex: t })
}

fn paint(tris: &[Tri], out: &mut [u32], w: usize, (left, top, right, bottom): Part) {
    let (left, top, right, bottom) = (left as i32, top as i32, right as i32, bottom as i32);
    for t in tris.iter().filter(|t| t.x0 < right && t.x1 > left) {
        for y in t.y0.max(top)..t.y1.min(bottom) {
            let (mut l, mut r) = (t.x0.max(left) as i64, t.x1.min(right) as i64);
            for (dx, dy, c) in t.edge {
                let v = c + dy * y as i64;
                if dx > 0 {
                    l = l.max((-v).div_euclid(dx) + ((-v).rem_euclid(dx) > 0) as i64);
                } else if dx < 0 {
                    r = r.min(v.div_euclid(-dx) + 1);
                } else if v < 0 {
                    r = l;
                }
            }
            if l >= r {
                continue;
            }
            let row = ((y - top) as usize) * w;
            let span = &mut out[row + l as usize..row + r as usize];
            let (fx, fy) = (l as f32, y as f32);
            match (&t.tex, t.flat) {
                (None, Some(c)) if c >> 24 == 255 => span.fill(c),
                (None, Some(c)) => {
                    if c != 0 {
                        span.iter_mut().for_each(|d| over(d, c));
                    }
                }
                (None, None) => {
                    let mut c = t.color.map(|p| p[0] + p[1] * fx + p[2] * fy);
                    for d in span {
                        over(d, join(&c));
                        for i in 0..4 {
                            c[i] += t.color[i][1];
                        }
                    }
                }
                (Some((tx, u, v, copy)), flat) => {
                    let (mut tu, mut tv) = (u[0] + u[1] * fx + u[2] * fy, v[0] + v[1] * fx + v[2] * fy);
                    if *copy {
                        let ty = (tv.floor().max(0.) as usize).min(tx.h - 1);
                        let mut x = tu.floor().max(0.) as usize;
                        let c = flat.unwrap_or(u32::MAX);
                        match &tx.px {
                            Px::Full(px) => {
                                let from = &px[ty * tx.w..][..tx.w];
                                if c == u32::MAX && x + span.len() <= tx.w && tx.solid.get(ty) == Some(&true) {
                                    span.copy_from_slice(&from[x..x + span.len()]);
                                    continue;
                                }
                                for d in span {
                                    let p = from[x.min(tx.w - 1)];
                                    x += 1;
                                    if p != 0 {
                                        over(d, if c == u32::MAX { p } else { times(p, c) });
                                    }
                                }
                            }
                            Px::White(px) => {
                                let from = &px[ty * tx.w..][..tx.w];
                                for d in span {
                                    let p = from[x.min(tx.w - 1)] as u32;
                                    x += 1;
                                    if p != 0 {
                                        over(d, times(p * 0x01010101, c));
                                    }
                                }
                            }
                        }
                        continue;
                    }
                    let mut c = t.color.map(|p| p[0] + p[1] * fx + p[2] * fy);
                    for d in span {
                        let p = sample(tx, tu - 0.5, tv - 0.5);
                        tu += u[1];
                        tv += v[1];
                        let k = flat.unwrap_or_else(|| join(&c));
                        for i in 0..4 {
                            c[i] += t.color[i][1];
                        }
                        over(d, if k == u32::MAX { p } else { times(p, k) });
                    }
                }
            }
        }
    }
}
#[inline(always)]
fn join(c: &[f32; 4]) -> u32 {
    let a = c[3].clamp(0., 255.);
    let q = |v: f32| v.clamp(0., a) as u32;
    q(c[0]) | q(c[1]) << 8 | q(c[2]) << 16 | (a as u32) << 24
}
#[inline(always)]
fn sample(t: &Tex, u: f32, v: f32) -> u32 {
    let (x, y) = ((u * 256.) as i32, (v * 256.) as i32);
    let (xi, yi, fx, fy) = (x >> 8, y >> 8, (x & 255) as u32, (y & 255) as u32);
    let g = |x: i32, y: i32| t.at(y.clamp(0, t.h as i32 - 1) as usize * t.w + x.clamp(0, t.w as i32 - 1) as usize);
    let m = |a: u32, b: u32, f: u32| if a == b { a } else { scale(a, 256 - f) + scale(b, f) };
    m(m(g(xi, yi), g(xi + 1, yi), fx), m(g(xi, yi + 1), g(xi + 1, yi + 1), fx), fy)
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{epaint::Vertex, pos2, Mesh, Rect};

    fn quad(m: &mut Mesh, r: Rect, uv: Rect, c: Color32) {
        let n = m.vertices.len() as u32;
        for (p, u) in [(r.left_top(), uv.left_top()), (r.right_top(), uv.right_top()), (r.left_bottom(), uv.left_bottom()), (r.right_bottom(), uv.right_bottom())] {
            m.vertices.push(Vertex { pos: p, uv: u, color: c });
        }
        m.indices.extend([n, n + 1, n + 2, n + 2, n + 1, n + 3]);
    }
    fn run(mut r: Raster, m: Mesh) -> Vec<u32> {
        let mut out = vec![0; 64 * 64];
        r.draw(&mut out, 64, 64, 1., &[ClippedPrimitive { clip_rect: Rect::EVERYTHING, primitive: Primitive::Mesh(m) }], true, &|p, _, _, _| p.fill(0xff000000));
        out
    }

    /// Neighbouring translucent shapes must neither overlap nor leave a gap.
    #[test]
    fn seams() {
        let mut m = Mesh::default();
        let c = Color32::from_rgba_premultiplied(100, 0, 0, 128);
        for x in 0..4 {
            quad(&mut m, Rect::from_min_max(pos2(x as f32 * 10.3, 3.7), pos2((x + 1) as f32 * 10.3, 20.2)), Rect::NOTHING.intersect(Rect::ZERO), c);
        }
        for v in &mut m.vertices {
            v.uv = pos2(0., 0.);
        }
        let out = run(Raster::default(), m);
        for y in 4..20 {
            for x in 0..41 {
                assert_eq!(out[y * 64 + x] >> 16 & 255, 100, "{x},{y}");
            }
        }
        assert_eq!(out[3 * 64 + 5] & 0xffffff, 0);
    }

    /// Drawing only the parts that changed gives the same picture as drawing everything.
    #[test]
    fn parts_equal_the_whole() {
        let (w, h) = (200, 170);
        let back = |p: &mut [u32], top: usize, l: usize, r: usize| for (i, d) in p.iter_mut().enumerate().filter(|(i, _)| (l..r).contains(&(i % w))) { *d = 0xff000000 | ((top + i / w) * 3 + i % w) as u32; };
        let (mut some, mut kept, mut saved) = (Raster::default(), vec![0; w * h], 0);
        let mut n = 7u32;
        let mut dice = |m: u32| { n = n.wrapping_mul(1664525).wrapping_add(1013904223); (n >> 16) % m };
        let mut scene: Vec<(Rect, Color32)> = vec![];
        for step in 0..60 {
            // one shape comes, moves, or goes
            match dice(3) {
                0 if scene.len() > 3 => { let k = dice(scene.len() as u32) as usize; scene.remove(k); }
                1 if !scene.is_empty() => { let k = dice(scene.len() as u32) as usize; scene[k].0 = scene[k].0.translate(egui::vec2(dice(9) as f32 - 4.3, dice(9) as f32 - 4.1)); }
                _ => { let p = pos2(dice(180) as f32, dice(150) as f32); scene.push((Rect::from_min_size(p, egui::vec2(5. + dice(60) as f32, 3. + dice(30) as f32)), Color32::from_rgba_premultiplied(dice(90) as u8, dice(90) as u8, dice(90) as u8, 128))); }
            }
            let mut m = Mesh::default();
            for (r, c) in &scene { quad(&mut m, *r, Rect::ZERO, *c); }
            let prims = [ClippedPrimitive { clip_rect: Rect::EVERYTHING, primitive: Primitive::Mesh(m) }];
            let pixels: usize = some.draw(&mut kept, w, h, 1., &prims, step == 0, &back).iter().map(|r| (r.2 - r.0) * (r.3 - r.1)).sum();
            if pixels < w * h / 2 { saved += 1; }
            let mut whole = vec![0; w * h];
            Raster::default().draw(&mut whole, w, h, 1., &prims, true, &back);
            assert!(kept == whole, "step {step}");
            assert!(some.draw(&mut kept, w, h, 1., &prims, false, &back).is_empty(), "nothing new, nothing drawn");
        }
        assert!(saved > 40);
    }

    #[test]
    fn round_corners() {
        let p = rounded(&vec![0x00336699; 420 * 112], 420, 26.);
        let at = |x: usize, y: usize| p[y * 420 + x];
        assert_eq!([at(0, 0), at(419, 0), at(0, 111), at(419, 111)], [0; 4]);
        assert_eq!([at(210, 0), at(0, 56), at(210, 56), at(26, 26)], [0xff336699; 4]);
        assert!((0..420).all(|x| (0..112).all(|y| at(x, y) == at(419 - x, y) && at(x, y) == at(x, 111 - y))));
        assert!(p.iter().any(|c| (1..255).contains(&(c >> 24))), "smooth edge");
        assert!(p.iter().all(|c| (c & 255) <= c >> 24), "premultiplied");
    }
    #[test]
    fn picture_is_copied_exactly() {
        let mut r = Raster::default();
        let id = TextureId::Managed(1);
        r.tex.insert(id, Tex { w: 16, h: 16, px: Px::Full((0..256).map(|i| 0xff000000 | i * 65793).collect()), age: 1, solid: vec![true; 16] });
        let mut m = Mesh::with_texture(id);
        quad(&mut m, Rect::from_min_max(pos2(8., 8.), pos2(24., 24.)), Rect::from_min_max(pos2(0., 0.), pos2(1., 1.)), Color32::WHITE);
        let out = run(r, m);
        for i in 0..256usize {
            assert_eq!(out[(8 + i / 16) * 64 + 8 + i % 16] & 255, i as u32);
        }
    }
}
