//! Settings: one small JSON file. The Spotify sign-in lives in Windows Credential Manager, the player's in Soloist's own folder.
use serde::{Deserialize, Serialize};
use std::{fs, path::PathBuf};

pub fn dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share"))).unwrap_or_default();
    let d = base.join("app.voisify.desktop");
    let _ = fs::create_dir_all(&d);
    d
}

#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
pub struct Pin { pub uri: String, pub id: String, pub name: String, #[serde(default)] pub owner: String, #[serde(default)] pub image: String }

#[derive(Clone, Copy, Serialize, Deserialize, PartialEq, Debug)]
pub enum Back { Artwork, Haze, Plain }
#[derive(Clone, Copy, Serialize, Deserialize, PartialEq, Debug)]
pub enum Tone { Song, Purple, Custom }

#[derive(Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Settings {
    pub client_id: String,
    pub signed_in: bool,
    pub pins: Vec<Pin>,
    pub volume: u8,
    pub back: Back,
    pub blur: u8,
    pub tint: u8,
    pub brightness: u8,
    pub tone: Tone,
    pub custom: [u8; 3],
    pub corners: u8, // percent of the designed radius
    pub zoom: u8,    // percent
    pub cover: u8,   // percent
    pub animate: bool,
    pub smooth_scroll: bool,
    pub scroll_speed: u8,
    pub rows: Vec<(String, bool)>, // the rows of Home, in order
    pub mini_on_home: bool,
    pub mini_volume: bool,
    pub time_left: bool,
    pub wheel_volume: bool,
    pub normalize: String,
    pub exclusive: bool,
    pub auto_gaming: bool,
    pub close_to_tray: bool,
    pub autostart: bool,
    pub size: [u32; 2],
    pub eq_on: bool,
    pub eq_name: String, // empty: the user's own curve
    pub eq: [i8; 10],
    pub eq_own: [i8; 10],
    pub loud: u16,  // how far the volume line goes, percent
    pub boost: u16, // 100 and more: how far past the player's own maximum
    pub searches: Vec<String>,
    pub lyrics: bool, // may ask lrclib.net
    pub sorts: std::collections::BTreeMap<String, (u8, bool)>, // how a list is sorted (see spotify::SORTS), and whether downwards
    pub phone: String, // the secret an iPhone needs to control VOISIFY; empty: none may
    pub discord: bool, // the song on the Discord profile
    pub discord_id: String, // the application made for it on Discord's page; no secret
    pub side: u8, // the column on the left: 0 none, 1 covers, 2 with names
}
pub const ROWS: [&str; 8] = ["Jump Back In", "Mixes for You", "Recommended for You", "Recently Played", "Your Favorite Artists", "Pinned Playlists", "Most Played", "Made For You"];
impl Default for Settings {
    fn default() -> Self {
        Settings {
            client_id: String::new(), signed_in: false, pins: vec![], volume: 60, back: Back::Artwork, blur: 25, tint: 72, brightness: 36, tone: Tone::Song, custom: [0x8B, 0x5C, 0xF6],
            corners: 100, zoom: 100, cover: 100, animate: true, smooth_scroll: true, scroll_speed: 100, rows: ROWS.map(|r| (r.to_string(), true)).to_vec(), mini_on_home: false, mini_volume: true,
            time_left: false, wheel_volume: true, normalize: "auto".into(), exclusive: false, auto_gaming: true, close_to_tray: true, autostart: false, size: [1280, 820],
            eq_on: false, eq_name: "Flat".into(), eq: [0; 10], eq_own: [0; 10], loud: 100, boost: 100, searches: vec![], lyrics: true, sorts: Default::default(), phone: String::new(), discord: false, discord_id: String::new(), side: 1,
        }
    }
}
impl Settings {
    pub fn load() -> Self {
        let mut s: Settings = match fs::read(dir().join("settings.json")) {
            Ok(b) => serde_json::from_slice(&b).unwrap_or_default(),
            Err(_) => old_version().unwrap_or_default(),
        };
        for (n, r) in ROWS.iter().enumerate() { if !s.rows.iter().any(|x| x.0 == *r) { s.rows.insert(n.min(s.rows.len()), (r.to_string(), true)); } } // a row that is new in this version
        s.rows.retain(|r| ROWS.contains(&r.0.as_str()));
        s
    }
    pub fn save(&self) {
        let (f, tmp) = (dir().join("settings.json"), dir().join("settings.new")); // whole file or none: a crash must not eat the settings
        if fs::write(&tmp, serde_json::to_vec_pretty(self).unwrap()).is_ok() { let _ = fs::rename(tmp, f); }
    }
}

/// VOISIFY 1.x kept its settings inside the browser engine's database. The newest copy in there that still reads as JSON is taken over.
fn old_version() -> Option<Settings> {
    let mut files: Vec<_> = fs::read_dir(dir().join("EBWebView/Default/Local Storage/leveldb")).ok()?.flatten().map(|f| f.path()).collect();
    files.sort_by_key(|f| fs::metadata(f).and_then(|m| m.modified()).ok());
    files.iter().filter_map(|f| { let b = fs::read(f).ok()?; from_old(&table(&b).unwrap_or(b)) }).next_back()
}
/// The contents of a LevelDB table: a footer points to an index, the index to compressed blocks. `None` for any other file.
fn table(b: &[u8]) -> Option<Vec<u8>> {
    fn number(b: &[u8], p: &mut usize) -> Option<usize> {
        let mut n = 0;
        for shift in (0..63).step_by(7) { let x = *b.get(*p)? as usize; *p += 1; n |= (x & 127) << shift; if x < 128 { return Some(n); } }
        None
    }
    let block = |b: &[u8], at: usize, len: usize| -> Option<Vec<u8>> {
        let end = at.checked_add(len)?;
        let raw = b.get(at..end)?;
        match b.get(end)? { 0 => Some(raw.to_vec()), 1 => snap::raw::Decoder::new().decompress_vec(raw).ok(), _ => None }
    };
    let foot = b.get(b.len().checked_sub(48)?..)?;
    if foot[40..] != 0xdb4775248b80fb57u64.to_le_bytes() { return None; }
    let mut p = 0;
    number(foot, &mut p)?; number(foot, &mut p)?;
    let index = block(b, number(foot, &mut p)?, number(foot, &mut p)?)?;
    let restarts = u32::from_le_bytes(index.get(index.len().checked_sub(4)?..)?.try_into().ok()?) as usize;
    let end = index.len().checked_sub(4 + restarts.checked_mul(4)?)?;
    let (mut p, mut out) = (0, vec![]);
    while p < end {
        number(&index, &mut p)?;
        let (key, _) = (number(&index, &mut p)?, number(&index, &mut p)?);
        p = p.checked_add(key)?;
        out.extend(block(b, number(&index, &mut p)?, number(&index, &mut p)?)?);
    }
    Some(out)
}
fn from_old(bytes: &[u8]) -> Option<Settings> {
    let mut found = None;
    let narrow: Vec<u8> = bytes.to_vec();
    let wide = |skip: usize| String::from_utf16_lossy(&bytes.get(skip..).unwrap_or(&[]).chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect::<Vec<_>>());
    let latin: String = narrow.iter().map(|b| *b as char).collect(); // short names are stored one byte per letter, others two
    for text in [latin, wide(0), wide(1)] {
        for (i, _) in text.match_indices("{\"clientId\":") {
            let Some(Ok(v)) = serde_json::Deserializer::from_str(&text[i..]).into_iter::<serde_json::Value>().next() else { continue };
            let s = |k: &str| v[k].as_str().unwrap_or_default().to_string();
            let d = Settings::default();
            found = Some(Settings {
                client_id: s("clientId"), signed_in: s("mode") == "spotify", volume: v["volume"].as_u64().unwrap_or(60).min(100) as u8,
                close_to_tray: v["closeToTray"].as_bool().unwrap_or(true), auto_gaming: v["autoGaming"].as_bool().unwrap_or(true),
                pins: v["pins"].as_array().into_iter().flatten().map(|p| {
                    let s = |v: &serde_json::Value| v.as_str().unwrap_or_default().to_string();
                    Pin { uri: s(&p["uri"]), id: s(&p["id"]), name: s(&p["name"]), owner: s(&p["owner"]["display_name"]), image: s(&p["images"][0]["url"]) }
                }).collect(), ..d
            });
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reads_a_real_database() {
        let s = from_old(&table(include_bytes!("../tests/voisify-1.4.ldb")).unwrap()).unwrap();
        assert_eq!((s.client_id.as_str(), s.signed_in, s.volume, s.close_to_tray, s.pins.len()), ("c0ffee00c0ffee11c0ffee22c0ffee33", true, 32, false, 5));
        assert_eq!((s.pins[4].name.as_str(), s.pins[4].owner.as_str(), s.pins[4].uri.as_str()), ("Piesă 4", "Aki", "spotify:playlist:p4abcdefgh"));
        assert!(table(b"no table").is_none() && table(&[255; 60]).is_none());
    }
    #[test]
    fn takes_over_old_settings() {
        let json = r#"{"clientId":"0123456789abcdef0123456789abcdef","mode":"spotify","closeToTray":false,"pins":[{"uri":"spotify:playlist:p1","id":"p1","name":"Muzică","owner":{"display_name":"Aki"},"images":[{"url":"https://i.scdn.co/x"}]}],"volume":30}"#;
        let mut b = b"\x00junk{\"clientId\":\"\",\"mode\":null}\x07".to_vec();
        b.extend(json.encode_utf16().flat_map(|c| c.to_le_bytes()));
        b.push(9);
        let s = from_old(&b).unwrap();
        assert_eq!((s.client_id.len(), s.signed_in, s.volume, s.close_to_tray, s.pins[0].name.as_str()), (32, true, 30, false, "Muzică"));
        assert!(from_old(b"nothing here").is_none());
    }
}
