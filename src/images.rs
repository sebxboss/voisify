//! Covers: fetched once, kept on disk, decoded straight to the size and shape they are shown in, so only visible pixels stay in memory.
use crate::{color::{self, Accent}, raster::mix, spotify::agent, store::{self, Back}};
use egui::Color32;
use image::{imageops::FilterType, DynamicImage, RgbaImage};
use sha2::{Digest, Sha256};
use std::{collections::VecDeque, fs, path::PathBuf, sync::{Mutex, MutexGuard, OnceLock}, time::Duration};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Shape { Round(u16), Shield } // radius in pixels

fn folder() -> PathBuf { store::dir().join("cache/covers") }
/// Deletes the oldest covers beyond 80 MB. Runs once per start.
pub fn sweep() {
    let mut f: Vec<_> = fs::read_dir(folder()).into_iter().flatten().flatten().filter_map(|e| { let m = e.metadata().ok()?; Some((m.modified().ok()?, m.len(), e.path())) }).collect();
    f.sort();
    let mut sum: u64 = f.iter().map(|x| x.1).sum();
    for (_, n, p) in f { if sum <= 80 << 20 { break; } if fs::remove_file(p).is_ok() { sum -= n; } }
}
/// An unpacked cover is ten times what is shown of it, so only two are open at any time: the others wait their turn, which takes milliseconds.
pub struct Open { pub img: DynamicImage, _turn: Option<MutexGuard<'static, ()>> }
impl From<DynamicImage> for Open { fn from(img: DynamicImage) -> Self { Open { img, _turn: None } } }
fn open(b: &[u8]) -> Option<Open> {
    static TURNS: [Mutex<()>; 2] = [Mutex::new(()), Mutex::new(())];
    let turn = TURNS.iter().find_map(|t| t.try_lock().ok()).unwrap_or_else(|| TURNS[b.len() % 2].lock().unwrap_or_else(|e| e.into_inner()));
    Some(Open { img: image::load_from_memory(b).ok()?, _turn: Some(turn) })
}
pub fn fetch(url: &str) -> Option<Open> {
    static AGENT: OnceLock<ureq::Agent> = OnceLock::new();
    let file = folder().join(Sha256::digest(url.as_bytes())[..12].iter().map(|b| format!("{b:02x}")).collect::<String>());
    if let Some(i) = fs::read(&file).ok().and_then(|b| open(&b)) { return Some(i); }
    let local = cfg!(debug_assertions) && url.starts_with("http://127.0.0.1");
    if !url.starts_with("https://") && !local { return None; }
    for n in 0..2 {
        if n > 0 { std::thread::sleep(Duration::from_secs(2)); }
        let Ok(mut r) = AGENT.get_or_init(|| agent(20)).get(url).call() else { continue };
        if !r.status().is_success() { return None; }
        let Ok(b) = r.body_mut().with_config().limit(8 << 20).read_to_vec() else { continue };
        let i = open(&b)?;
        let _ = fs::create_dir_all(folder());
        let _ = fs::write(&file, &b);
        return Some(i);
    }
    None
}
/// For every new pixel: the first old one that counts, and how much each does.
fn shares(old: usize, new: usize, from: f32, span: f32, soft: bool) -> Vec<(usize, Vec<f32>)> {
    let step = span / new as f32;
    let wide = step.max(1.);
    let reach = if soft { 1. } else { 2. }; // a tent, or a Catmull-Rom curve, which stays sharper
    let curve = |x: f32| { let x = x.abs(); if soft { (1. - x).max(0.) } else if x < 1. { (1.5 * x - 2.5) * x * x + 1. } else if x < 2. { ((2.5 - 0.5 * x) * x - 4.) * x + 2. } else { 0. } };
    (0..new).map(|n| {
        let mid = from + (n as f32 + 0.5) * step;
        let first = ((mid - reach * wide).floor().max(0.) as usize).min(old - 1);
        let end = ((mid + reach * wide).ceil() as usize).clamp(first + 1, old);
        let mut w: Vec<f32> = (first..end).map(|i| curve((i as f32 + 0.5 - mid) / wide)).collect();
        let sum: f32 = w.iter().sum();
        w.iter_mut().for_each(|v| *v /= sum);
        (first, w)
    }).collect()
}
/// The middle of a picture in the size asked for. Works row by row, so it needs next to no memory of its own.
fn sized(i: &DynamicImage, w: usize, h: usize) -> Vec<[u8; 4]> {
    let other;
    let (raw, n) = match i { DynamicImage::ImageRgb8(p) => (p.as_raw(), 3), DynamicImage::ImageRgba8(p) => (p.as_raw(), 4), _ => { other = i.to_rgba8(); (other.as_raw(), 4) } };
    let (iw, ih) = (i.width() as usize, i.height() as usize);
    let (fw, fh) = (iw as f32, ih as f32);
    let (sw, sh) = (fw.min(fh * w as f32 / h as f32), fh.min(fw * h as f32 / w as f32));
    let soft = iw > w * 2;
    let (across, down) = (shares(iw, w, (fw - sw) / 2., sw, soft), shares(ih, h, (fh - sh) / 2., sh, soft));
    let (mut rows, mut top): (VecDeque<Vec<[f32; 4]>>, usize) = (VecDeque::new(), down[0].0);
    let mut out = Vec::with_capacity(w * h);
    let mut line = vec![[0f32; 4]; w];
    for (first, part) in &down {
        while top < *first { rows.pop_front(); top += 1; }
        while top + rows.len() < first + part.len() {
            let row = &raw[(top + rows.len()) * iw * n..][..iw * n];
            rows.push_back(across.iter().map(|(first, part)| {
                let mut s = [0f32; 4];
                for (p, k) in row[first * n..].chunks_exact(n).zip(part) { for c in 0..n { s[c] += p[c] as f32 * k; } }
                if n == 3 { s[3] = 255.; }
                s
            }).collect());
        }
        line.fill([0.; 4]);
        for (row, k) in rows.iter().zip(part) { for (d, p) in line.iter_mut().zip(row) { for c in 0..4 { d[c] += p[c] * k; } } }
        out.extend(line.iter().map(|p| p.map(|v| (v + 0.5) as u8)));
    }
    out
}
/// Cropped to the middle, sized, and cut to shape with soft edges. Premultiplied, ready to draw.
pub fn shaped(i: &DynamicImage, w: u32, h: u32, shape: Shape) -> egui::ColorImage {
    let (w, h) = (w.max(1), h.max(1));
    let (fw, fh) = (w as f32, h as f32);
    let out = sized(i, w as usize, h as usize).into_iter().enumerate().map(|(n, p)| {
        let (x, y) = ((n as u32 % w) as f32 + 0.5, (n as u32 / w) as f32 + 0.5);
        let k = match shape {
            Shape::Round(0) => 1.,
            Shape::Round(r) => {
                let r = (r as f32).min(fw / 2.).min(fh / 2.);
                let (dx, dy) = ((r - x).max(x - (fw - r)).max(0.), (r - y).max(y - (fh - r)).max(0.));
                (r - dx.hypot(dy) + 0.5).clamp(0., 1.)
            }
            Shape::Shield => shield(x / fw, y / fh, 1. / fw),
        };
        Color32::from_rgba_unmultiplied(p[0], p[1], p[2], (p[3] as f32 * k) as u8)
    }).collect();
    egui::ColorImage::new([w as usize, h as usize], out)
}
/// The portrait frame: rounded on top, coming to the logo's blunt point below. Coordinates 0..1, `e` one pixel.
fn shield(x: f32, y: f32, e: f32) -> f32 {
    let m = (x - 0.5).abs() * 2.; // 0 in the middle, 1 at the side
    let r = 0.085;
    let (dx, dy) = ((m - (1. - r * 2.)).max(0.) / 2., (r - y).max(0.));
    let top = r - dx.hypot(dy);
    let low = 0.995 - 0.133 * m - (m * m * m * m) * 0.02 - y; // the slanted lower edge
    let tip = 0.988 - y;
    let side = (0.5 - m / 2.) + 0.5 * e;
    let near_corner = if y > 0.78 && m > 0.86 { let (cx, cy) = (m - 0.86, y - 0.80); 0.12 - (cx * 0.86).hypot(cy.max(0.)) } else { 1. };
    (top.min(low).min(tip).min(side).min(near_corner) / e + 0.5).clamp(0., 1.)
}
/// Unpacked only while something is cut from it: see `App::tidy`.
pub static CAMO: Mutex<Option<RgbaImage>> = Mutex::new(None);
/// Likewise: nobody sees the haze once a song plays.
pub static FOG: Mutex<Option<[image::GrayImage; 2]>> = Mutex::new(None);
/// Something without a picture wears the logo's camouflage, shifted by its name so neighbours differ.
pub fn camo(name: &str) -> DynamicImage {
    let mut img = CAMO.lock().unwrap();
    let img = &*img.get_or_insert_with(|| image::load_from_memory(include_bytes!("../assets/camo.webp")).unwrap().into_rgba8());
    let n = name.encode_utf16().fold(0u32, |n, c| (n * 31 + c as u32) % 997);
    let s = (img.width() as f32 / 1.7) as u32;
    let free = img.width() - s;
    DynamicImage::ImageRgba8(image::imageops::crop_imm(img, free * (n % 100) / 100, free * (n * 7 % 100) / 100, s, s).to_image())
}

/// The same pattern in another colour, dark enough for white words on it.
pub fn tinted(name: &str, degrees: u16, force: f32) -> DynamicImage {
    let mut i = camo(name).resize(420, 420, FilterType::Triangle).into_rgba8();
    let hue = (degrees as f32).to_radians();
    let mut seen: std::collections::HashMap<[u8; 3], [u8; 3]> = Default::default(); // few colours, many pixels
    for p in i.pixels_mut() {
        let k = [p[0] & 0xfc, p[1] & 0xfc, p[2] & 0xfc];
        let c = seen.entry(k).or_insert_with(|| { let c = color::Lch::from_rgb(k[0], k[1], k[2]); let c = color::Lch(0.17 + c.0 * 0.62, c.1 * force, hue).rgb(); [c.r(), c.g(), c.b()] });
        (p[0], p[1], p[2]) = (c[0], c[1], c[2]);
    }
    DynamicImage::ImageRgba8(i)
}

// ---------- the background ----------
pub const SIDE: usize = 320; // blurred anyway: more pixels would only cost memory
#[derive(Clone)]
pub struct Cover { pub accent: Accent, small: Vec<[u8; 3]> }
pub fn cover(i: &DynamicImage) -> Cover {
    let small: Vec<[u8; 3]> = sized(i, SIDE, SIDE).into_iter().map(|p| [p[0], p[1], p[2]]).collect();
    let few: Vec<[u8; 3]> = small.iter().step_by(13).copied().collect();
    Cover { accent: color::of_cover(&few), small }
}
fn blurred(px: &[[u8; 3]], sigma: f32) -> Vec<[f32; 3]> {
    let r = (sigma * 0.94) as usize; // three box blurs are a Gaussian to the eye
    let mut a: Vec<[f32; 3]> = px.iter().map(|p| p.map(|v| v as f32 / 255.)).collect();
    if r == 0 { return a; }
    for _ in 0..3 { for _ in 0..2 {
        let mut b = vec![[0f32; 3]; a.len()]; // blurs rows and turns the picture; twice makes both directions
        for y in 0..SIDE {
            let at = |x: isize| a[y * SIDE + x.clamp(0, SIDE as isize - 1) as usize];
            let mut s = [0f32; 3];
            for x in -(r as isize)..=r as isize { let p = at(x); for c in 0..3 { s[c] += p[c]; } }
            for x in 0..SIDE {
                b[x * SIDE + y] = s.map(|v| v / (2 * r + 1) as f32);
                let (n, o) = (at((x + r + 1) as isize), at(x as isize - r as isize));
                for c in 0..3 { s[c] += n[c] - o[c]; }
            }
        }
        a = b;
    } }
    a
}
#[derive(Clone, PartialEq)]
pub struct Look { pub back: Back, pub blur: u8, pub tint: u8, pub brightness: u8, pub tone: Color32, pub bg: Color32 }

/// The finished background in window size, drawn once per song.
pub fn backdrop(cover: Option<&Cover>, look: &Look, w: usize, h: usize) -> Vec<u32> {
    let bg = [look.bg.r(), look.bg.g(), look.bg.b()].map(|v| v as f32 / 255.);
    let solid = 0xff000000 | (look.bg.r() as u32) << 16 | (look.bg.g() as u32) << 8 | look.bg.b() as u32;
    let mut out = vec![solid; w * h];
    let tone = [look.tone.r(), look.tone.g(), look.tone.b()].map(|v| v as f32 / 255.);
    match (look.back, cover) {
        (Back::Artwork, Some(c)) => {
            let (k, dark) = (look.tint as f32 / 100., 1. - (0.1 + look.brightness as f32 * 0.007));
            let lum = |c: [f32; 3]| 0.3 * c[0] + 0.59 * c[1] + 0.11 * c[2];
            let px: Vec<[f32; 3]> = blurred(&c.small, look.blur as f32 * 0.128).into_iter().map(|p| {
                let p = [0, 1, 2].map(|i| p[i] * (1. - k + k * tone[i])); // bright covers take the colour too
                let d = lum(p) - lum(tone);
                let mut t = tone.map(|v| v + d); // the tone with the picture's lightness
                let l = lum(t);
                let (n, x) = (t[0].min(t[1]).min(t[2]), t[0].max(t[1]).max(t[2]));
                if n < 0. { t = t.map(|v| l + (v - l) * l / (l - n)); }
                if x > 1. { t = t.map(|v| l + (v - l) * (1. - l) / (x - l)); }
                [0, 1, 2].map(|i| (p[i] * (1. - k) + t[i] * k) * (1. - dark) + bg[i] * dark)
            }).collect();
            let side = w.max(h) as f32;
            let (ox, oy, step) = ((side - w as f32) / 2., (side - h as f32) / 2., SIDE as f32 / side);
            rows(&mut out, w, |x, y| {
                let (u, v) = (((x as f32 + 0.5 + ox) * step - 0.5).max(0.), ((y as f32 + 0.5 + oy) * step - 0.5).max(0.));
                let (i, j) = ((u as usize).min(SIDE - 2), (v as usize).min(SIDE - 2));
                let (fu, fv) = ((u - i as f32).min(1.), (v - j as f32).min(1.));
                let (a, b, c, d) = (px[j * SIDE + i], px[j * SIDE + i + 1], px[(j + 1) * SIDE + i], px[(j + 1) * SIDE + i + 1]);
                let n = noise(x, y); // no visible steps in dark gradients
                let q = |k: usize| ((((a[k] * (1. - fu) + b[k] * fu) * (1. - fv) + (c[k] * (1. - fu) + d[k] * fu) * fv) * 255. + n).clamp(0., 255.)) as u32;
                0xff000000 | q(0) << 16 | q(1) << 8 | q(2)
            });
        }
        (Back::Plain, _) => {}
        _ => { // nothing playing: a still haze in the lower corners
            let haze = Color32::from_rgb((tone[0] * 140.) as u8, (tone[1] * 116.) as u8, (tone[2] * 152.) as u8);
            let col = 0xff000000 | (haze.r() as u32) << 16 | (haze.g() as u32) << 8 | haze.b() as u32;
            let mut fog = FOG.lock().unwrap();
            let fog = &*fog.get_or_insert_with(|| [&include_bytes!("../assets/fog-left.png")[..], include_bytes!("../assets/fog-right.png")].map(|b| image::load_from_memory(b).unwrap().into_luma8()));
            let (fw, fh) = (w as f32 * 0.74, h as f32 * 0.86);
            for (n, f) in fog.iter().enumerate() {
                let left = if n == 0 { 0. } else { w as f32 - fw };
                let top = h as f32 - fh;
                let prev = std::mem::take(&mut out);
                out = vec![0; w * h];
                rows(&mut out, w, |x, y| {
                    let d = prev[y * w + x];
                    let (u, v) = ((x as f32 - left) / fw * 479., (y as f32 - top) / fh * 319.);
                    if u < 0. || v < 0. || u >= 479. || v >= 319. { return d; }
                    let (i, j, fu, fv) = (u as u32, v as u32, u.fract(), v.fract());
                    let g = |a: u32, b: u32| f.get_pixel(i + a, j + b)[0] as f32;
                    let m = (g(0, 0) * (1. - fu) + g(1, 0) * fu) * (1. - fv) + (g(0, 1) * (1. - fu) + g(1, 1) * fu) * fv;
                    mix(d, col, (m * 0.6 + noise(x, y)) as u32)
                });
            }
        }
    }
    out
}
fn noise(x: usize, y: usize) -> f32 { let n = (x as u32).wrapping_mul(374761393).wrapping_add((y as u32).wrapping_mul(668265263)); ((n ^ n >> 13).wrapping_mul(1274126177) >> 24) as f32 / 255. }
fn rows(out: &mut [u32], w: usize, f: impl Fn(usize, usize) -> u32 + Sync) {
    let n = std::thread::available_parallelism().map_or(1, |n| n.get()).clamp(1, 4);
    let band = (out.len() / w).div_ceil(n) * w;
    std::thread::scope(|s| for (b, part) in out.chunks_mut(band).enumerate() { let f = &f; s.spawn(move || for (i, p) in part.iter_mut().enumerate() { *p = f(i % w, b * band / w + i / w); }); });
}

#[cfg(test)]
mod tests {
    use super::*;
    /// The own way of sizing gives the picture the image library gives, for less memory.
    #[test]
    fn same_picture() {
        let src = image::RgbImage::from_fn(200, 200, |x, y| image::Rgb([(x * 255 / 199) as u8, (y * 255 / 199) as u8, if (x / 20 + y / 20) % 2 == 0 { 30 } else { 220 }]));
        let i = DynamicImage::ImageRgb8(src);
        for (w, h) in [(48, 48), (90, 90), (150, 150), (300, 300), (1, 1)] {
            let their = i.resize_to_fill(w, h, if i.width() > w * 2 { FilterType::Triangle } else { FilterType::CatmullRom }).into_rgba8();
            let mine = sized(&i, w as usize, h as usize);
            assert_eq!(mine.len(), (w * h) as usize);
            let far = mine.iter().zip(their.pixels()).map(|(a, b)| (0..4).map(|c| a[c].abs_diff(b[c]) as u32).sum::<u32>()).sum::<u32>() as f32 / (w * h) as f32;
            assert!(far < 3., "{w}×{h}: {far}");
        }
        // of a wide picture the middle is shown
        let wide = DynamicImage::ImageRgb8(image::RgbImage::from_fn(300, 100, |x, _| image::Rgb(if (100..200).contains(&x) { [200; 3] } else { [0; 3] })));
        assert!(sized(&wide, 50, 50).iter().enumerate().all(|(n, p)| [0, 49].contains(&(n % 50)) || p[0] == 200 && p[3] == 255));
        assert_eq!(shaped(&i, 40, 40, Shape::Round(20)).pixels()[0], Color32::TRANSPARENT);
    }
}
