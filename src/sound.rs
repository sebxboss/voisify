//! The equalizer and the volume beyond 100 %.
//!
//! Spotify's player has neither, and plays straight to the sound card. Windows can hand over a copy of one program's sound, so
//! VOISIFY takes that copy, works on it and plays it, while the original is turned down until nobody hears it.
//! Everything that has to be right for the ears is in here, without a single call to Windows, and is tested against a simulated
//! mixer: `Chain` decides, os_sound.rs only carries sound and volumes back and forth. Nothing is ever stored.
use std::f32::consts::PI;

pub const BANDS: [f32; 10] = [31., 62., 125., 250., 500., 1000., 2000., 4000., 8000., 16000.];
pub const REACH: f32 = 12.; // dB up and down
pub const PRESETS: [(&str, [i8; 10]); 15] = [
    ("Flat", [0; 10]),
    ("Bass boost", [6, 5, 2, -1, -1, 0, 1, 2, 2, 1]),
    ("Extra bass", [10, 9, 6, 2, -1, -1, 0, 1, 2, 2]),
    ("Less bass", [-8, -6, -4, -2, 0, 0, 0, 0, 0, 0]),
    ("Treble boost", [0, 0, 0, 0, 0, 1, 3, 5, 6, 6]),
    ("Vocals", [-4, -3, -2, 1, 3, 4, 4, 2, 0, -1]),
    ("Pop", [-1, 1, 3, 3, 1, -1, 0, 1, 2, 2]),
    ("Rock", [5, 4, 2, 0, -2, -1, 1, 3, 4, 4]),
    ("Hip-hop", [6, 5, 3, 1, -1, -1, 1, 1, 2, 3]),
    ("Electronic", [5, 4, 1, 0, -2, 1, 1, 2, 4, 5]),
    ("Phonk", [9, 8, 4, 0, -2, 0, 2, 3, 3, 1]),
    ("Acoustic", [3, 3, 2, 1, 1, 1, 2, 2, 2, 1]),
    ("Jazz", [3, 2, 1, 2, -1, -1, 0, 1, 2, 3]),
    ("Classical", [4, 3, 2, 1, 0, 0, 0, 2, 3, 3]),
    ("Late night", [-6, -4, -2, 1, 2, 3, 3, 2, 0, -2]),
];
/// For laptop and monitor speakers: they cannot do deep bass, so it only costs them power.
pub const SMALL: (&str, [i8; 10]) = ("Small speakers", [-9, -5, 3, 4, 2, 0, 1, 2, 3, 2]);
pub fn presets() -> impl Iterator<Item = (&'static str, [i8; 10])> { PRESETS.into_iter().chain([SMALL]) }

// ---------- filters ----------
#[derive(Clone, Copy, PartialEq, Debug)]
struct Shape { b0: f32, b1: f32, b2: f32, a1: f32, a2: f32 }
impl Shape {
    /// A bell one octave wide (RBJ's cookbook).
    fn bell(f: f32, db: f32, rate: f32) -> Self {
        let (a, w) = (10f32.powf(db / 40.), 2. * PI * f.min(rate * 0.45) / rate);
        let al = w.sin() / (2. * 1.41);
        let n = 1. + al / a;
        Shape { b0: (1. + al * a) / n, b1: -2. * w.cos() / n, b2: (1. - al * a) / n, a1: -2. * w.cos() / n, a2: (1. - al / a) / n }
    }
    /// Only what is around one frequency: for the meters.
    fn only(f: f32, rate: f32) -> Self {
        let w = 2. * PI * f.min(rate * 0.45) / rate;
        let al = w.sin() / (2. * 1.41);
        let n = 1. + al;
        Shape { b0: al / n, b1: 0., b2: -al / n, a1: -2. * w.cos() / n, a2: (1. - al) / n }
    }
    fn db(&self, f: f32, rate: f32) -> f32 {
        let w = 2. * PI * f / rate;
        let part = |a: f32, b: f32, c: f32| { let (re, im) = (a + b * w.cos() + c * (2. * w).cos(), -(b * w.sin() + c * (2. * w).sin())); re * re + im * im };
        10. * (part(self.b0, self.b1, self.b2) / part(1., self.a1, self.a2)).log10()
    }
}
#[derive(Clone, Copy, Default)]
struct Memory([f32; 2]);
impl Memory {
    #[inline]
    fn run(&mut self, s: &Shape, x: f32) -> f32 {
        let y = s.b0 * x + self.0[0];
        self.0 = [s.b1 * x - s.a1 * y + self.0[1], s.b2 * x - s.a2 * y];
        y
    }
}
/// What all bands together do to a frequency, in dB. The panel draws this, so the picture is the truth.
pub fn response(bands: &[f32; 10], f: f32) -> f32 { BANDS.iter().zip(bands).map(|(b, db)| Shape::bell(*b, *db, 48000.).db(f, 48000.)).sum() }

/// Filters and limiter for stereo sound.
pub struct Dsp {
    rate: f32, now: [f32; 10], shape: [Shape; 10], left: [Memory; 10], right: [Memory; 10], gain: f32,
    // the limiter looks a few milliseconds ahead, so it is down before the peak arrives
    ahead: Vec<[f32; 2]>, lows: std::collections::VecDeque<(u64, f32)>, holds: Vec<f32>, sum: f64, hold: f32, t: u64,
    meters: [(Shape, Memory, f32); 10],
}
const STEP: usize = 16; // frames between two looks at the sliders
const TOP: f32 = 0.97;
impl Dsp {
    pub fn new(rate: f32) -> Self {
        let n = (rate * 0.004) as usize;
        Dsp { rate, now: [0.; 10], shape: BANDS.map(|f| Shape::bell(f, 0., rate)), left: Default::default(), right: Default::default(), gain: 1.,
            ahead: vec![[0.; 2]; n], lows: Default::default(), holds: vec![1.; n], sum: n as f64, hold: 1., t: 0, meters: BANDS.map(|f| (Shape::only(f, rate), Memory::default(), 0.)) }
    }
    /// Works on `x` (left, right, left, …) in place. Sliders and volume glide, so nothing clicks.
    pub fn run(&mut self, x: &mut [f32], bands: &[f32; 10], gain: f32) {
        let up = 1. - (-1. / (self.rate * 0.12)).exp(); // the limiter lets go within a tenth of a second
        for part in x.chunks_mut(STEP * 2) {
            for n in 0..10 {
                let to = bands[n].clamp(-REACH, REACH);
                if self.now[n] != to {
                    let d = to - self.now[n];
                    self.now[n] = if d.abs() < 0.05 { to } else { self.now[n] + d.signum() * 0.05 };
                    self.shape[n] = Shape::bell(BANDS[n], self.now[n], self.rate);
                }
            }
            let slope = (gain - self.gain) * 0.02 / STEP as f32;
            for f in part.chunks_exact_mut(2) {
                self.gain += slope;
                let (mut l, mut r) = (f[0], f[1]);
                for n in 0..10 {
                    if self.now[n] == 0. { continue; } // a flat band costs nothing
                    l = self.left[n].run(&self.shape[n], l);
                    r = self.right[n].run(&self.shape[n], r);
                }
                (l, r) = (l * self.gain, r * self.gain);
                if !(l.is_finite() && r.is_finite()) { (l, r) = (0., 0.); self.left = Default::default(); self.right = Default::default(); }
                // the lowest gain needed by anything still ahead, let go of slowly, averaged over the same time: smooth, and never too late
                let need = TOP / l.abs().max(r.abs()).max(TOP);
                let len = self.ahead.len() as u64;
                while self.lows.back().is_some_and(|b| b.1 >= need) { self.lows.pop_back(); }
                self.lows.push_back((self.t, need));
                if self.lows.front().is_some_and(|b| b.0 + len < self.t) { self.lows.pop_front(); }
                self.hold = (self.hold + (1. - self.hold) * up).min(self.lows[0].1);
                let at = (self.t % len) as usize;
                self.sum += (self.hold - std::mem::replace(&mut self.holds[at], self.hold)) as f64;
                if at == 0 { self.sum = self.holds.iter().map(|v| *v as f64).sum(); } // rounding must not add up over hours
                let old = std::mem::replace(&mut self.ahead[at], [l, r]);
                self.t += 1;
                let k = (self.sum / len as f64) as f32;
                f[0] = (old[0] * k).clamp(-1., 1.);
                f[1] = (old[1] * k).clamp(-1., 1.);
            }
            if (gain - self.gain).abs() < 0.001 { self.gain = gain; }
        }
    }
    /// How loud each band is, 0 to 1, for the picture behind the sliders.
    pub fn meters(&mut self, x: &[f32]) -> [f32; 10] {
        let mut out = [0.; 10];
        for (n, (s, m, level)) in self.meters.iter_mut().enumerate() {
            let mut sum = 0.;
            for f in x.chunks_exact(2) { let y = m.run(s, (f[0] + f[1]) * 0.5); sum += y * y; }
            let db = 10. * (sum / (x.len() / 2).max(1) as f32 + 1e-9).log10();
            let v = ((db + 58.) / 46.).clamp(0., 1.);
            *level = if v > *level { v } else { *level * 0.86 + v * 0.14 };
            out[n] = *level;
        }
        out
    }
}

// ---------- taking over from the original ----------
/// The volume the original is turned down to: 48 dB less, far below what the copy covers.
pub const LOW: f32 = 0.004;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tap { Before, After } // the copy is taken before or after the original's own volume; Windows versions differ, so it is measured

#[derive(Clone, Copy, PartialEq, Debug)]
enum Step {
    /// The original plays as always; the copy is only listened to until there is something to measure.
    Listen { heard: f32, frames: usize },
    /// The original was just turned down: what does the copy do?
    Settle { heard: f32, frames: usize },
    Measure { heard: f32, sum: f32, frames: usize },
    On,
}
/// Decides from the copy and the volumes who is heard. Feed it everything that comes; it says what to play and how loud the original must be.
pub struct Chain { pub dsp: Dsp, rate: f32, step: Step, pub tap: Option<Tap>, own: f32, strange: usize, tries: u32, open: f32, seen: f32, calm: usize }
pub struct Told { /// volume the original must have from now on
    pub original: f32, /// play `x`? Otherwise it is silence
    pub play: bool }
impl Chain {
    /// `own` is the original's volume as the user had it. `tap` is what an earlier measurement on this PC found.
    pub fn new(rate: f32, own: f32, tap: Option<Tap>) -> Self {
        Chain { dsp: Dsp::new(rate), rate, step: Step::Listen { heard: 0., frames: 0 }, tap, own: own.clamp(0.05, 1.), strange: 0, tries: 0, open: 0., seen: 1., calm: 0 }
    }
    pub fn on(&self) -> bool { self.step == Step::On }
    /// It cannot be told apart, or the numbers make no sense: better no equalizer than a wrong one.
    pub fn hopeless(&self) -> bool { self.tries >= 4 }
    /// `volume` is what the original's volume really is right now.
    pub fn feed(&mut self, x: &mut [f32], volume: f32, bands: &[f32; 10], boost: f32) -> Told {
        let n = x.len() / 2;
        let rms = |x: &[f32]| (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt();
        let ms = |m: f32| (self.rate * m / 1000.) as usize;
        let level = rms(x);
        match self.step {
            Step::Listen { heard, frames } => {
                // loud enough, for long enough: averages over music are only comparable over some time
                let (h, f) = if level > 0.002 * volume.max(0.05) { (heard + level * level * n as f32, frames + n) } else { (0., 0) };
                self.step = Step::Listen { heard: h, frames: f };
                if f >= ms(250.) { self.step = Step::Settle { heard: (h / f as f32).sqrt(), frames: 0 }; }
                x.fill(0.);
                Told { original: if matches!(self.step, Step::Settle { .. }) { LOW } else { self.own }, play: false }
            }
            Step::Settle { heard, frames } => {
                // the change needs a moment to come through all buffers
                let f = if volume < LOW * 2. { frames + n } else { frames };
                self.step = if f >= ms(120.) { Step::Measure { heard, sum: 0., frames: 0 } } else { Step::Settle { heard, frames: f } };
                // already known from last time: no need to wait in silence
                if let Some(t) = self.tap.filter(|_| f >= ms(30.)) { let fits = level < heard * 0.12; if fits == (t == Tap::After) { self.start(volume); } }
                x.fill(0.);
                Told { original: LOW, play: false }
            }
            Step::Measure { heard, sum, frames } => {
                let (s, f) = (sum + level * level * n as f32, frames + n);
                self.step = Step::Measure { heard, sum: s, frames: f };
                if f >= ms(160.) {
                    let ratio = (s / f as f32).sqrt() / heard.max(1e-6);
                    // after the volume it must have become very quiet, before it nothing may have changed; anything between proves nothing
                    self.tap = if ratio < 0.08 && ratio > 1e-5 { Some(Tap::After) } else if ratio > 0.25 { Some(Tap::Before) } else { None };
                    if self.tap.is_some() { self.start(volume); } else { self.again(); }
                }
                x.fill(0.);
                Told { original: if matches!(self.step, Step::Listen { .. }) { self.own } else { LOW }, play: false }
            }
            Step::On => {
                // Somebody moved the original's volume in Windows. Never both at once: down with it again, and wait until that has come through.
                if (volume - self.seen).abs() > 1e-4 { self.seen = volume; self.calm = ms(70.); }
                if volume > LOW * 1.5 || self.calm > 0 { self.calm = self.calm.saturating_sub(n); self.open = 0.; x.fill(0.); return Told { original: LOW, play: false }; }
                let lift = match self.tap { Some(Tap::After) => self.own / volume.max(LOW * 0.25), _ => self.own };
                let peak = x.iter().fold(0f32, |m, v| m.max(v.abs())) * lift;
                // Spotify's sound never goes far beyond full scale. If it seems to, the measurement was wrong: silence first, then again.
                if peak > 2.5 { self.strange += n; } else if self.strange > 0 { self.strange = self.strange.saturating_sub(n / 4); }
                if self.strange > ms(20.) { self.strange = 0; self.tap = None; self.again(); x.fill(0.); return Told { original: self.own, play: false }; }
                let open = self.open;
                self.open = (self.open + n as f32 / (self.rate * 0.08)).min(1.); // fades in
                let k = lift * if peak > 2.5 { 0. } else { 1. };
                let len = x.len().max(1) as f32;
                for (i, v) in x.iter_mut().enumerate() { *v *= k * (open + (self.open - open) * i as f32 / len); }
                self.dsp.run(x, bands, boost);
                Told { original: LOW, play: true }
            }
        }
    }
    fn start(&mut self, volume: f32) { self.step = Step::On; self.open = 0.; self.seen = volume; self.calm = 0; }
    fn again(&mut self) { self.tries += 1; self.step = Step::Listen { heard: 0., frames: 0 }; }
}

// ---------- between two clocks ----------
/// Holds a little sound in store between the copy and the sound card. Their clocks drift apart by a hair, so it is stretched or
/// squeezed by a thousandth now and then, instead of leaving gaps.
pub struct Store { q: std::collections::VecDeque<[f32; 2]>, want: usize, pos: f32, pace: f32, filling: bool }
impl Store {
    pub fn new(rate: f32) -> Self { Store { q: Default::default(), want: (rate * 0.045) as usize, pos: 0., pace: 1., filling: true } }
    pub fn put(&mut self, x: &[f32]) {
        self.q.extend(x.chunks_exact(2).map(|f| [f[0], f[1]]));
        let most = self.want * 5;
        if self.q.len() > most { let n = self.q.len() - self.want; self.q.drain(..n); self.pos = 0.; } // after a hang: do not lag behind for ever
    }
    pub fn len(&self) -> usize { self.q.len() }
    /// Fills `out`; whatever is missing is silence.
    pub fn take(&mut self, out: &mut [f32]) {
        if self.filling { if self.q.len() < self.want { out.fill(0.); return; } self.filling = false; }
        let have = self.q.len();
        if have > self.want * 2 { self.pace = 1.002; } else if have < self.want / 2 { self.pace = 0.998; }
        else if (self.pace > 1. && have <= self.want) || (self.pace < 1. && have >= self.want) { self.pace = 1.; }
        for f in out.chunks_exact_mut(2) {
            if self.q.len() < 4 { self.filling = true; f.fill(0.); continue; }
            if self.pace == 1. && self.pos == 0. { let s = self.q.pop_front().unwrap(); f.copy_from_slice(&s); continue; }
            let t = self.pos;
            for c in 0..2 { // a smooth curve through four neighbours
                let (a, b, d, e) = (self.q[0][c], self.q[1][c], self.q[2][c], self.q[3][c]);
                f[c] = b + 0.5 * t * (d - a + t * (2. * a - 5. * b + 4. * d - e + t * (3. * (b - d) + e - a)));
            }
            self.pos += self.pace;
            while self.pos >= 1. { self.pos -= 1.; self.q.pop_front(); }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const RATE: f32 = 48000.;
    fn sine(f: f32, amp: f32, from: usize, n: usize) -> Vec<f32> { (from..from + n).flat_map(|i| { let v = amp * (2. * PI * f * i as f32 / RATE).sin(); [v, v] }).collect() }
    fn rms(x: &[f32]) -> f32 { (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).sqrt() }
    fn db(x: f32) -> f32 { 20. * x.log10() }

    #[test]
    fn bands_do_what_the_curve_shows() {
        for (_, p) in presets() {
            let b = p.map(|v| v as f32);
            for f in [40., 125., 700., 1000., 3000., 8000.] {
                let mut d = Dsp::new(RATE);
                let mut x = sine(f, 0.05, 0, 48000);
                d.run(&mut x, &b, 1.);
                let got = db(rms(&x[48000..]) / (0.05 / 2f32.sqrt()));
                assert!((got - response(&b, f)).abs() < 0.35, "{f} Hz: {got} instead of {}", response(&b, f));
            }
        }
        assert!((response(&[0., 0., 0., 0., 0., 6., 0., 0., 0., 0.], 1000.) - 6.).abs() < 0.01);
    }
    #[test]
    fn flat_changes_nothing() {
        let mut d = Dsp::new(RATE);
        let x = sine(440., 0.8, 0, 9600);
        let mut y = x.clone();
        d.run(&mut y, &[0.; 10], 1.);
        let late = (RATE * 0.004) as usize * 2;
        assert!(x[..x.len() - late].iter().zip(&y[late..]).all(|(a, b)| (a - b).abs() < 1e-6));
    }
    #[test]
    fn never_beyond_full_scale() {
        let mut d = Dsp::new(RATE);
        for (n, f) in [60., 997., 5000.].iter().enumerate() {
            for amp in [0.2, 0.7, 1.] {
                let mut x = sine(*f, amp, n * 48000, 48000);
                d.run(&mut x, &[12.; 10], 4.);
                assert!(x.iter().all(|v| v.abs() <= TOP + 1e-6));
                // turned down as a whole, not cut flat: a cut sine has far more than its 0.707
                let k = rms(&x[40000..]) / x[40000..].iter().fold(0f32, |m, v| m.max(v.abs()));
                assert!(k < 0.75, "{f} Hz at {amp}: {k}");
            }
        }
    }
    #[test]
    fn moving_a_slider_does_not_click() {
        let mut d = Dsp::new(RATE);
        let mut all = vec![];
        for n in 0..60 { let mut x = sine(200., 0.3, n * 480, 480); d.run(&mut x, &if n < 20 { [0.; 10] } else { [-12.; 10] }, if n < 40 { 1. } else { 0.3 }); all.extend(x); }
        let l: Vec<f32> = all.iter().step_by(2).copied().collect();
        let bend = l[1000..].windows(3).map(|w| (w[2] - 2. * w[1] + w[0]).abs()).fold(0., f32::max);
        assert!(bend < 0.0025, "{bend}");
    }

    /// The Windows mixer: the original at its volume plus what VOISIFY plays, 10 ms at a time. A new volume arrives a little late.
    struct Mixer { tap: Tap, volume: f32, coming: Vec<(usize, f32)>, t: usize }
    impl Mixer {
        fn run(&mut self, c: &mut Chain, amp: f32, seconds: f32, bands: &[f32; 10], boost: f32) -> Vec<f32> {
            let mut heard = vec![];
            for _ in 0..(seconds * 100.) as usize {
                self.t += 1;
                if let Some(v) = self.coming.iter().filter(|c| c.0 <= self.t).next_back().map(|c| c.1) { self.volume = v; self.coming.retain(|c| c.0 > self.t); }
                let src = sine(440., amp, self.t * 480, 480);
                let mut x: Vec<f32> = src.iter().map(|v| if self.tap == Tap::After { v * self.volume } else { *v }).collect();
                let asked = self.coming.last().map_or(self.volume, |c| c.1);
                let told = c.feed(&mut x, asked, bands, boost);
                assert!(told.play || x.iter().all(|v| *v == 0.));
                heard.extend(src.iter().zip(&x).map(|(o, y)| o * self.volume + y));
                if told.original != asked { self.coming.push((self.t + 3, told.original)); }
            }
            heard
        }
    }
    fn mixer(tap: Tap) -> Mixer { Mixer { tap, volume: 1., coming: vec![], t: 0 } }

    #[test]
    fn takes_over_whichever_way_windows_does_it() {
        for tap in [Tap::After, Tap::Before] {
            let (mut m, mut c) = (mixer(tap), Chain::new(RATE, 1., None));
            let h = m.run(&mut c, 0.3, 2., &[0.; 10], 1.);
            assert!(c.on() && c.tap == Some(tap), "{tap:?} {:?}", c.tap);
            assert!((db(rms(&h[h.len() - 48000..]) / (0.3 / 2f32.sqrt()))).abs() < 0.3, "as loud as before");
            assert!(h.iter().all(|v| v.abs() < 0.4), "and no blast on the way");
            let mut b = [0.; 10];
            b[4] = 6.; // 500 Hz
            let h = m.run(&mut c, 0.1, 1., &b, 2.);
            let got = db(rms(&h[h.len() - 48000..]) / (0.1 / 2f32.sqrt()));
            assert!((got - response(&b, 440.) - 6.02).abs() < 0.4, "{got}");
        }
    }
    #[test]
    fn a_wrong_memory_does_no_harm() {
        for (really, thought) in [(Tap::Before, Tap::After), (Tap::After, Tap::Before)] {
            let (mut m, mut c) = (mixer(really), Chain::new(RATE, 1., Some(thought)));
            let h = m.run(&mut c, 0.5, 3., &[0.; 10], 1.);
            assert!(c.on() && c.tap == Some(really), "{really:?} {:?}", c.tap);
            assert!(h.iter().all(|v| v.abs() < 0.6), "{}", h.iter().fold(0f32, |m, v| m.max(v.abs())));
        }
    }
    #[test]
    fn right_memory_is_quick() {
        let (mut m, mut c) = (mixer(Tap::After), Chain::new(RATE, 1., Some(Tap::After)));
        m.run(&mut c, 0.3, 0.36, &[0.; 10], 1.);
        assert!(c.on());
    }
    #[test]
    fn waits_for_sound() {
        let (mut m, mut c) = (mixer(Tap::After), Chain::new(RATE, 1., None));
        m.run(&mut c, 0., 3., &[0.; 10], 1.);
        assert!(!c.on() && m.volume == 1. && !c.hopeless(), "silence proves nothing, the original stays as it is");
        m.run(&mut c, 0.02, 2., &[0.; 10], 1.);
        assert!(c.on(), "quiet music is enough");
    }
    #[test]
    fn somebody_moves_the_volume_in_windows() {
        let (mut m, mut c) = (mixer(Tap::After), Chain::new(RATE, 1., None));
        m.run(&mut c, 0.3, 2., &[0.; 10], 1.);
        m.volume = 1.;
        let h = m.run(&mut c, 0.3, 1., &[0.; 10], 1.);
        assert!(h.iter().all(|v| v.abs() < 0.45), "never both at once");
        assert!(m.volume == LOW && (db(rms(&h[h.len() - 24000..]) / (0.3 / 2f32.sqrt()))).abs() < 0.3);
        m.volume = 0.002; // lower still: made up for
        let h = m.run(&mut c, 0.3, 1., &[0.; 10], 1.);
        assert!((db(rms(&h[h.len() - 24000..]) / (0.3 / 2f32.sqrt()))).abs() < 0.5);
    }
    #[test]
    fn keeps_the_users_own_level() {
        let (mut m, mut c) = (mixer(Tap::After), Chain::new(RATE, 0.5, None));
        m.volume = 0.5;
        let h = m.run(&mut c, 0.6, 2., &[0.; 10], 1.);
        assert!(c.on() && (db(rms(&h[h.len() - 24000..]) / (0.3 / 2f32.sqrt()))).abs() < 0.4);
    }
    #[test]
    fn clocks_that_drift() {
        for drift in [0.9996, 1.0004] {
            let (mut s, mut got, mut fed) = (Store::new(RATE), vec![], 0.);
            for t in 0..12000 { // two minutes
                fed += 480. * drift;
                let n = fed as usize; fed -= n as f64;
                let at = got.len() / 2; let _ = at;
                let x: Vec<f32> = (0..n).flat_map(|i| { let v = ((t * 480 + i) as f32 * 0.03).sin() * 0.5; [v, v] }).collect();
                s.put(&x);
                let mut o = vec![0.; 960];
                s.take(&mut o);
                if t > 20 { got.extend(o); }
            }
            let quiet = got.chunks_exact(2).collect::<Vec<_>>().windows(40).filter(|w| w.iter().all(|f| f[0] == 0.)).count();
            assert_eq!(quiet, 0, "no gaps");
            assert!(s.len() < (RATE * 0.12) as usize && s.len() > 200, "{}", s.len());
        }
    }
}
