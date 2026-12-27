//! The colours. Everything purple in VOISIFY is one set of tones; a song's cover replaces their hue and strength, never their
//! lightness, so text stays as readable as it was designed.
use egui::Color32;

#[derive(Clone, Copy, PartialEq)]
pub struct Lch(pub f32, pub f32, pub f32); // OKLCH, hue in radians

impl Lch {
    pub fn from_rgb(r: u8, g: u8, b: u8) -> Self {
        let l = |v: u8| { let v = v as f32 / 255.; if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) } };
        let (r, g, b) = (l(r), l(g), l(b));
        let x = (0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b).cbrt();
        let y = (0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b).cbrt();
        let z = (0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b).cbrt();
        let a = 1.9779984951 * x - 2.4285922050 * y + 0.4505937099 * z;
        let bb = 0.0259040371 * x + 0.7827717662 * y - 0.8086757660 * z;
        Lch(0.2104542553 * x + 0.7936177850 * y - 0.0040720468 * z, a.hypot(bb), bb.atan2(a))
    }
    fn linear(self) -> [f32; 3] {
        let (a, b) = (self.1 * self.2.cos(), self.1 * self.2.sin());
        let x = (self.0 + 0.3963377774 * a + 0.2158037573 * b).powi(3);
        let y = (self.0 - 0.1055613458 * a - 0.0638541728 * b).powi(3);
        let z = (self.0 - 0.0894841775 * a - 1.2914855480 * b).powi(3);
        [4.0767416621 * x - 3.3077115913 * y + 0.2309699292 * z, -1.2684380046 * x + 2.6097574011 * y - 0.3413193965 * z, -0.0041960863 * x - 0.7034186147 * y + 1.7076147010 * z]
    }
    pub fn rgb(mut self) -> Color32 {
        for _ in 0..24 {
            if self.linear().iter().all(|v| (-0.0005..1.0005).contains(v)) { break; }
            self.1 *= 0.93; // too strong for a screen: weaker, not another colour
        }
        let g = |v: f32| { let v = v.clamp(0., 1.); (if v <= 0.0031308 { v * 12.92 } else { 1.055 * v.powf(1. / 2.4) - 0.055 } * 255.).round() as u8 };
        let c = self.linear();
        Color32::from_rgb(g(c[0]), g(c[1]), g(c[2]))
    }
}

/// Hue and strength relative to VOISIFY's own purple.
#[derive(Clone, Copy, PartialEq)]
pub struct Accent { pub hue: f32, pub force: f32 }
pub const PURPLE: Color32 = Color32::from_rgb(0x8B, 0x5C, 0xF6);
impl Accent {
    pub fn of(c: Color32) -> Self {
        let l = Lch::from_rgb(c.r(), c.g(), c.b());
        Accent { hue: l.2, force: (l.1 / 0.2189).clamp(0.05, 1.25) }
    }
    pub fn toward(self, to: Accent, t: f32) -> Accent {
        let (a, b) = ((self.force * self.hue.cos(), self.force * self.hue.sin()), (to.force * to.hue.cos(), to.force * to.hue.sin()));
        let m = (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
        Accent { hue: m.1.atan2(m.0), force: self.force + (to.force - self.force) * t }
    }
}

#[derive(Clone, Copy)]
pub struct Pal { pub bg: Color32, pub bg2: Color32, pub surface: Color32, pub deep: Color32, pub primary: Color32, pub electric: Color32, pub lavender: Color32, pub text: Color32, pub muted: Color32 }
impl Pal {
    pub fn new(a: Accent, art: bool) -> Self {
        let own = a == Accent::of(PURPLE);
        let base = Lch::from_rgb(0x8B, 0x5C, 0xF6).2;
        let t = |hex: u32| {
            let (r, g, b) = ((hex >> 16) as u8, (hex >> 8) as u8, hex as u8);
            if own { return Color32::from_rgb(r, g, b); }
            let c = Lch::from_rgb(r, g, b);
            Lch(c.0, c.1 * a.force, c.2 - base + a.hue).rgb()
        };
        Pal { bg: t(0x07060B), bg2: t(0x100C18), surface: t(0x171121), deep: t(0x4C1D95), primary: t(0x8B5CF6), electric: t(0xA855F7), lavender: t(0xC4B5FD),
            text: Color32::from_rgb(0xF5, 0xF3, 0xFF), muted: if art { t(0xBDB6CC) } else { t(0x9892A6) } }
    }
    pub fn line(&self) -> Color32 { self.lavender.gamma_multiply(0.11) }
    pub fn lift(&self) -> Color32 { self.lavender.gamma_multiply(0.07) }
}
pub const INK: Color32 = Color32::from_rgb(0x0B, 0x06, 0x14);

/// The colour a cover is remembered by: the strongest hue that also covers a fair part of it.
pub fn of_cover(rgb: &[[u8; 3]]) -> Accent {
    let mut bins = [[0f32; 4]; 24];
    for p in rgb.iter() {
        let c = Lch::from_rgb(p[0], p[1], p[2]);
        if c.1 < 0.03 || c.0 < 0.18 || c.0 > 0.97 { continue; }
        let i = ((c.2.rem_euclid(std::f32::consts::TAU)) / std::f32::consts::TAU * 24.) as usize % 24;
        let w = c.1 * c.1;
        bins[i][0] += w; bins[i][1] += w * c.2.cos(); bins[i][2] += w * c.2.sin(); bins[i][3] += w * c.1;
    }
    let near = |i: usize| (0..4).map(|k| bins[(i + 23) % 24][k] + bins[i][k] + bins[(i + 1) % 24][k]).collect::<Vec<_>>();
    let best = (0..24).map(near).max_by(|a, b| a[0].total_cmp(&b[0])).unwrap();
    if best[0] / (rgb.len().max(1) as f32) < 0.00012 { return Accent { hue: Lch::from_rgb(0x8B, 0x5C, 0xF6).2, force: 0.12 }; } // black and white covers
    Accent { hue: best[2].atan2(best[1]), force: (best[3] / best[0] / 0.17).clamp(0.45, 1.1) }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn round_trip() {
        for c in [0x8B5CF6u32, 0xFF7A59, 0x07060B, 0x57D3C8] {
            let r = Lch::from_rgb((c >> 16) as u8, (c >> 8) as u8, c as u8).rgb();
            for (a, b) in [(r.r(), c >> 16 & 255), (r.g(), c >> 8 & 255), (r.b(), c & 255)] { assert!((a as i32 - b as i32).abs() <= 1); }
        }
    }
    #[test]
    fn covers() {
        let orange = of_cover(&[[[0x1b, 0x10, 0x36]; 60], [[0xff, 0x7a, 0x59]; 60]].concat());
        let p = Pal::new(orange, true).primary;
        assert!(p.r() > p.b() + 60, "{p:?}");
        assert!(of_cover(&[[128, 128, 128]; 50]).force < 0.2);
    }
}
