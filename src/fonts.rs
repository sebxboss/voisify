//! Geist for Latin and Cyrillic. Other scripts use the fonts Windows already has, opened only when a song needs them and mapped
//! from disk, so only the letters actually drawn take memory.
use egui::{FontData, FontDefinitions, FontFamily};
use std::sync::{atomic::{AtomicU32, Ordering::Relaxed}, Arc, Mutex};

static WANTED: AtomicU32 = AtomicU32::new(0);
const SCRIPTS: [(&[&str], &[&str]); 6] = [
    (&["YuGothM.ttc", "msyh.ttc", "msgothic.ttc"], &["/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc"]),
    (&["malgun.ttf"], &["/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc"]),
    (&["segoeui.ttf"], &["/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf"]),
    (&["LeelawUI.ttf", "leelawad.ttf"], &[]),
    (&["seguisym.ttf", "seguiemj.ttf"], &["/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf"]),
    (&["Nirmala.ttf", "Nirmala.ttc"], &[]),
];
fn script(c: char) -> Option<u32> {
    Some(match c as u32 {
        0..=0x24F | 0x400..=0x45F | 0x1E00..=0x1EFF | 0x2010..=0x2027 | 0x2030..=0x203A | 0x20AC | 0x2122 => return None,
        0x1100..=0x11FF | 0x3130..=0x318F | 0xAC00..=0xD7AF => 1,
        0x2E80..=0x9FFF | 0xF900..=0xFAFF | 0xFF00..=0xFFEF | 0x20000..=0x3FFFF => 0,
        0xE00..=0xE7F | 0xE80..=0xEFF | 0x1780..=0x17FF => 3,
        0x900..=0xDFF => 5,
        0x2190..=0x2BFF | 0x1F000..=0x1FAFF => 4,
        _ => 2,
    })
}
pub fn want(s: &str) { for c in s.chars() { if let Some(n) = script(c) { WANTED.fetch_or(1 << n, Relaxed); } } }

pub fn wanted() -> u32 { WANTED.load(Relaxed) }
pub fn build(scripts: u32) -> FontDefinitions {
    let mut d = FontDefinitions::empty();
    let own: [(&str, &'static [u8]); 3] = [("r", include_bytes!("../assets/geist-regular.ttf")), ("m", include_bytes!("../assets/geist-medium.ttf")), ("s", include_bytes!("../assets/geist-semibold.ttf"))];
    let mut more = vec![];
    for (n, (win, other)) in SCRIPTS.iter().enumerate() {
        if scripts & (1 << n) == 0 { continue; }
        let root = std::env::var("SystemRoot").unwrap_or_default();
        for f in win.iter().map(|f| format!("{root}\\Fonts\\{f}")).chain(other.iter().map(|f| f.to_string())) {
            let Ok(file) = std::fs::File::open(&f) else { continue };
            static OPEN: Mutex<Vec<(String, &'static [u8])>> = Mutex::new(vec![]);
            let mut open = OPEN.lock().unwrap();
            if let Some((_, b)) = open.iter().find(|o| o.0 == f) { if !more.contains(&f) { d.font_data.insert(f.clone(), Arc::new(FontData::from_static(b))); more.push(f); } continue; }
            // Safety: system fonts are not changed while in use; the mapping lives as long as the program.
            let Ok(map) = (unsafe { memmap2::Mmap::map(&file) }) else { continue };
            let b: &'static [u8] = &Box::leak(Box::new(map))[..];
            open.push((f.clone(), b));
            d.font_data.insert(f.clone(), Arc::new(FontData::from_static(b)));
            more.push(f);
        }
    }
    for (name, data) in own {
        d.font_data.insert(name.into(), Arc::new(FontData::from_static(data)));
        d.families.insert(FontFamily::Name(name.into()), std::iter::once(name.to_string()).chain(more.iter().cloned()).collect());
    }
    d.families.insert(FontFamily::Proportional, vec!["r".into()]);
    d.families.insert(FontFamily::Monospace, vec!["r".into()]);
    d
}
