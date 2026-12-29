//! What this PC plays, put together from what Soloist reports and what was asked for a moment ago. No input or output in here,
//! so every order of events can be tested. Three rules keep it calm:
//! - what you just clicked shows at once and is only taken back when the player has not followed after a while;
//! - a song stays on screen until another one is there, whatever half-empty reports come in between;
//! - the clock runs only while sound comes out.
use crate::spotify::Item;
use serde_json::Value;
use std::time::{Duration, Instant};

/// A value the player reports and the user can change. For a moment the wish counts, so old reports cannot flip it back.
#[derive(Clone, Copy)]
pub struct Held<T> { told: T, want: Option<(T, Instant)> }
impl<T: PartialEq + Copy> Held<T> {
    fn new(v: T) -> Self { Held { told: v, want: None } }
    fn tell(&mut self, v: T) { self.told = v; if self.want.is_some_and(|w| w.0 == v) { self.want = None; } }
    pub fn want(&mut self, v: T) { self.want = Some((v, Instant::now() + PATIENCE)); }
    pub fn get(&self) -> T { match self.want { Some((v, t)) if t > Instant::now() => v, _ => self.told } }
}
pub const PATIENCE: Duration = Duration::from_millis(2500);

#[derive(Default, Debug, PartialEq)]
pub struct News { pub song: bool, pub active: Option<bool>, pub ask: bool, pub volume: bool, pub error: Option<String> }

pub struct Player {
    /// Whether Spotify sees this PC as the place where the music plays.
    pub active: bool,
    pub item: Option<Item>,
    pub playing: Held<bool>, pub shuffle: Held<bool>, pub repeat: Held<u8>, pub volume: Held<u8>,
    pub quality: String,
    /// Address and name of the playlist, album or artist the song comes from.
    pub context: (String, String),
    /// What comes next, and whether it was put there by hand (`queue`), comes from the list (`context`) or is Spotify's pick (`autoplay`).
    pub next: Vec<(Item, String)>,
    pub before: Vec<Item>,
    pos: f64, at: Instant, speed: f64, ahead: Option<f64>, seek: Option<(f64, Instant)>,
    /// Songs that were just left; late reports about them are old news.
    left: Vec<String>, left_until: Instant,
    /// The song that plays, while only its number is known.
    pub bare: Option<Item>,
    /// Something new was asked for and no sound has come yet.
    pub waiting: bool,
    /// The player has taken it on and is loading.
    pub loading: bool,
}
impl Player {
    pub fn new(volume: u8) -> Self {
        let now = Instant::now();
        Player { active: false, item: None, playing: Held::new(false), shuffle: Held::new(false), repeat: Held::new(0), volume: Held::new(volume), quality: String::new(), context: Default::default(), next: vec![], before: vec![],
            pos: 0., at: now, speed: 0., ahead: None, seek: None, left: vec![], left_until: now, bare: None, waiting: false, loading: false }
    }
    pub fn speed(&self) -> f64 { if self.waiting || !self.playing.get() { 0. } else { self.speed } }
    pub fn ms(&self) -> f64 {
        let (pos, at) = match self.seek { Some((p, t)) if t.elapsed() < PATIENCE => (p, t), _ => (self.pos, self.at) };
        (pos + at.elapsed().as_secs_f64() * 1000. * self.speed()).clamp(0., self.item.as_ref().map_or(0., |i| i.ms as f64).max(1.))
    }
    fn anchor(&mut self, ms: f64) { self.pos = ms; self.at = Instant::now(); }
    /// Really making sound, by its own account.
    pub fn sounding(&self) -> bool { self.active && self.playing.told && self.speed > 0. }
    pub fn told_playing(&self) -> bool { self.playing.told }

    fn status(&mut self, s: &str) {
        let ms = self.ms();
        self.anchor(ms);
        match s {
            "playing" => { self.playing.tell(true); if self.speed == 0. { self.speed = 1.; } }
            "buffering" => { self.playing.tell(true); self.speed = 0.; }
            "paused" | "idle" => { self.playing.tell(false); self.speed = 0.; }
            _ => {}
        }
    }
    /// `fresh`: sent because the position changed just now; that also shows how far the two clocks are apart.
    fn position(&mut self, p: &Value, fresh: bool) {
        let Some(ms) = p["position_ms"].as_f64() else { return };
        let wall = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0., |d| d.as_millis() as f64);
        let gap = p["timestamp_ms"].as_f64().filter(|t| *t > 0.).map_or(0., |t| wall - t);
        if fresh { self.ahead = Some(gap); }
        let speed = p["speed"].as_f64().unwrap_or(if self.playing.told { 1. } else { 0. });
        let long = self.item.as_ref().map_or(0., |i| i.ms as f64);
        let mut age = gap - self.ahead.unwrap_or(0.);
        if !(0. ..=long.max(1.)).contains(&age) { age = 0.; } // clocks that far apart tell nothing
        self.speed = speed;
        self.anchor(ms + age * speed);
        if let Some((want, t)) = self.seek { if (self.pos - (want + t.elapsed().as_secs_f64() * 1000. * speed)).abs() < 2500. { self.seek = None; } }
    }
    fn old_news(&self, uri: &str) -> bool { Instant::now() < self.left_until && self.left.iter().any(|u| u == uri) }
    fn song(&mut self, mut new: Item) -> bool {
        let same = self.item.as_ref().is_some_and(|i| i.uri == new.uri);
        if let Some(old) = self.item.as_ref().filter(|_| same) { if new.name.is_empty() || new.images.is_empty() { new = old.clone(); } } // reports can come without the details
        if new.name.is_empty() { if let Some((i, _)) = self.next.iter().find(|n| n.0.uri == new.uri && !n.0.name.is_empty()) { new = i.clone(); } }
        if new.name.is_empty() && self.item.is_some() && !same { self.bare = Some(new); return false; } // shown as soon as somebody knows its name
        self.bare = None;
        self.item = Some(new);
        !same
    }

    pub fn hear(&mut self, v: &Value) -> News {
        let mut n = News::default();
        let active = v["is_active"].as_bool();
        match v["type"].as_str().unwrap_or("") {
            "auth_state" | "device_changed" => { if let Some(a) = active { self.turn(a, &mut n); if n.active == Some(true) { n.ask = true; } } }
            "playback_state" => {
                if let Some(a) = active { self.turn(a, &mut n); }
                let item = entity(&v["item"]);
                if item.as_ref().is_some_and(|i| self.old_news(&i.uri)) { return n; }
                let o = &v["options"];
                self.shuffle.tell(o["shuffle"] == true);
                self.repeat.tell(repeat(&o["repeat"]));
                if let Some(q) = quality(&v["audio_quality"]) { self.quality = q; }
                if let Some(c) = named(&v["context"]) { self.context = c; }
                if let Some(x) = v["volume"].as_u64() { let old = self.volume.told; self.volume.tell(x.min(100) as u8); n.volume = old != self.volume.told; }
                let Some(item) = item else { self.status(v["status"].as_str().unwrap_or("")); return n }; // nothing named: the last song stays on screen
                n.song = self.song(item);
                if n.song { self.seek = None; }
                self.status(v["status"].as_str().unwrap_or(""));
                self.position(&v["position"], false);
                self.loading = v["status"] == "buffering";
                if self.loading { self.speed = 0.; }
                if self.playing.told && self.speed > 0. { self.waiting = false; }
            }
            "track_changed" => if let Some(i) = entity(&v["item"]) {
                if self.old_news(&i.uri) { return n; }
                n.song = self.song(i);
                if n.song { self.seek = None; self.anchor(0.); }
                n.ask = true;
            },
            "playback_changed" => { let s = v["status"].as_str().unwrap_or(""); if Instant::now() >= self.left_until || s == "playing" { self.status(s); } if s == "playing" && self.left_until <= Instant::now() { self.waiting = false; } n.ask = s == "playing"; }
            "position_sync" => self.position(&v["position"], true),
            "volume_changed" => if let Some(x) = v["volume"].as_u64() { self.volume.tell(x.min(100) as u8); n.volume = true; },
            "options_changed" => { self.shuffle.tell(v["options"]["shuffle"] == true); self.repeat.tell(repeat(&v["options"]["repeat"])); }
            "context_changed" => if let Some(c) = named(&v["context"]) { self.context = c; },
            "queue_changed" => {
                let list = |v: &Value| v.as_array().into_iter().flatten().filter_map(|e| Some((entity(&e["item"])?, e["source"].as_str().unwrap_or("").to_string()))).collect::<Vec<_>>();
                self.next = list(&v["upcoming"]);
                // after some fast skips the screen is ahead of the player: what it calls upcoming is partly over already
                if Instant::now() < self.left_until { if let Some(n) = self.item.as_ref().and_then(|i| self.next.iter().position(|x| x.0.uri == i.uri)) { self.next.drain(..=n); } }
                self.before = list(&v["previous"]).into_iter().map(|e| e.0).collect();
            }
            "error" => n.error = Some(v["message"].as_str().unwrap_or("unknown error").to_string()),
            _ => {}
        }
        n
    }
    fn turn(&mut self, on: bool, n: &mut News) {
        if on == self.active { return; }
        self.active = on;
        n.active = Some(on);
        if !on { let ms = self.ms(); self.anchor(ms); self.playing.tell(false); self.speed = 0.; }
    }

    // ---------- wishes ----------
    /// Shows a song before the player has got to it.
    pub fn expect(&mut self, new: Option<Item>, ms: f64) {
        let keep = new.as_ref().zip(self.item.as_ref()).is_some_and(|(a, b)| a.uri == b.uri);
        if Instant::now() >= self.left_until { self.left.clear(); }
        if let Some(old) = self.item.take() { if !keep { self.left.push(old.uri.clone()); } self.item = Some(old); }
        if let Some(n) = new { self.left.retain(|u| *u != n.uri); self.item = Some(n); }
        self.left_until = Instant::now() + if keep { Duration::ZERO } else { PATIENCE };
        self.seek = None;
        self.anchor(ms);
        self.speed = 0.;
        self.playing.want(true);
        self.waiting = true;
        self.loading = false;
    }
    pub fn skip(&mut self) {
        if self.next.is_empty() || self.next[0].0.name.is_empty() { return; }
        let n = self.next.remove(0).0;
        self.expect(Some(n), 0.);
    }
    pub fn toggle(&mut self, on: bool) { let ms = self.ms(); self.anchor(ms); self.seek = None; self.playing.want(on); if on && self.speed == 0. { self.speed = 1.; } }
    pub fn seek(&mut self, ms: f64) { self.seek = Some((ms, Instant::now())); }
    /// The last song of the last time, at rest.
    pub fn show(&mut self, i: Option<Item>, ms: f64, context: &str) { self.item = i; self.context = (context.into(), String::new()); self.rest(ms); }
    pub fn rest(&mut self, ms: f64) { self.seek = None; self.speed = 0.; self.anchor(ms); }
    /// Details of a song that came without any.
    pub fn learn(&mut self, i: &Item) {
        if self.bare.as_ref().is_some_and(|b| b.uri == i.uri) { self.bare = None; self.item = Some(i.clone()); }
        for x in self.item.iter_mut().chain(self.next.iter_mut().map(|n| &mut n.0)).filter(|x| x.uri == i.uri && x.name.is_empty()) { *x = i.clone(); } }
    /// The start failed: back to what the player itself says.
    pub fn give_up(&mut self) { self.waiting = false; self.left_until = Instant::now(); self.playing.want = None; }
    /// Wishes run out by themselves; this is when the screen has to be looked at again.
    pub fn due(&self) -> Option<Instant> { [self.playing.want.map(|w| w.1), self.shuffle.want.map(|w| w.1), self.repeat.want.map(|w| w.1), self.volume.want.map(|w| w.1), self.seek.map(|s| s.1 + PATIENCE)].into_iter().flatten().filter(|t| *t > Instant::now()).min() }
}

pub fn repeat(v: &Value) -> u8 { match v.as_str() { Some("context") => 1, Some("track") => 2, _ => 0 } }
fn quality(v: &Value) -> Option<String> {
    Some(match v["tier"].as_str()? { "lossless" => match v["source_bit_depth"].as_u64() { Some(b) => format!("Lossless, {b} bit"), None => "Lossless".into() }, "very_high" => "Very high".into(), "high" => "High".into(), "normal" => "Normal".into(), "low" => "Low".into(), _ => return None })
}
/// Playlists and the like. What plays song by song gets addresses of other kinds, and those cannot be started again.
pub fn is_list(uri: &str) -> bool { ["spotify:playlist:", "spotify:album:", "spotify:artist:", "spotify:show:"].iter().any(|k| uri.starts_with(k)) || uri.starts_with("spotify:user:") }
fn named(v: &Value) -> Option<(String, String)> { let u = v["uri"].as_str().filter(|u| !u.is_empty())?; if !is_list(u) { return Some(Default::default()); } Some((u.into(), v["decorations"]["identity"]["name"].as_str().unwrap_or("").into())) }
/// Soloist's description of a song.
fn entity(v: &Value) -> Option<Item> {
    let s = |v: &Value| v.as_str().unwrap_or_default().to_string();
    let uri = s(&v["uri"]);
    if uri.is_empty() { return None; }
    let d = &v["decorations"];
    let id = |u: &Value| u.as_str().unwrap_or("").rsplit(':').next().unwrap_or("").to_string();
    let p = &d["parent"]["entity"];
    let size = |s: &Value| match s.as_str() { Some("small") => 64, Some("large") => 640, Some("xlarge") => 1000, _ => 300 };
    let pics = |v: &Value| v["visual_identity"]["cover"].as_array().into_iter().flatten().map(|c| (s(&c["url"]), size(&c["size"]))).collect::<Vec<_>>();
    let mut images = pics(d);
    if images.is_empty() { images = pics(&p["decorations"]); }
    let album = p["entity_type"] == "album";
    Some(Item {
        id: id(&v["uri"]), uri, name: s(&d["identity"]["name"]), images, ms: d["playback"]["duration_ms"].as_u64().unwrap_or(0) as u32,
        artists: d["creators"].as_array().into_iter().flatten().map(|c| (s(&c["entity"]["decorations"]["identity"]["name"]), id(&c["entity"]["uri"]))).collect(),
        album: (s(&p["decorations"]["identity"]["name"]), if album { id(&p["uri"]) } else { String::new() }), ..Default::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn wall() -> u64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as u64 }
    fn song(n: u32) -> Value { json!({ "uri": format!("spotify:track:{n}"), "entity_type": "track", "decorations": { "identity": { "name": format!("Song {n}") }, "visual_identity": { "cover": [{ "url": "u", "size": "large" }] }, "playback": { "duration_ms": 200000 } } }) }
    fn state(n: u32, status: &str, active: bool, ms: u64) -> Value { json!({ "type": "playback_state", "status": status, "is_active": active, "item": song(n), "volume": 40, "position": { "position_ms": ms, "timestamp_ms": wall(), "speed": if status == "playing" { 1.0 } else { 0.0 } }, "options": { "shuffle": false, "repeat": "off" }, "audio_quality": { "tier": "lossless", "source_bit_depth": 24 } }) }
    fn name(p: &Player) -> &str { p.item.as_ref().map_or("", |i| &i.name) }

    #[test]
    fn song_before_device() { // the report with the song can come before "this PC is active"
        let mut p = Player::new(50);
        assert!(p.hear(&state(1, "playing", false, 0)).song);
        let n = p.hear(&json!({ "type": "device_changed", "is_active": true }));
        assert_eq!((n.active, n.ask), (Some(true), true));
        p.hear(&state(1, "playing", true, 1000));
        assert!(p.sounding() && name(&p) == "Song 1" && p.quality == "Lossless, 24 bit" && p.volume.get() == 40);
    }
    #[test]
    fn empty_reports_do_not_clear_the_screen() {
        let mut p = Player::new(50);
        p.hear(&state(1, "playing", true, 5000));
        p.hear(&json!({ "type": "playback_state", "status": "buffering", "is_active": true, "item": {} }));
        assert_eq!(name(&p), "Song 1");
        p.hear(&json!({ "type": "playback_state", "status": "idle", "is_active": false, "item": { "uri": "" } }));
        assert!(name(&p) == "Song 1" && !p.active && !p.playing.get());
        p.hear(&json!({ "type": "track_changed", "item": { "uri": "spotify:track:1", "decorations": {} } })); // without details
        assert_eq!(name(&p), "Song 1");
    }
    #[test]
    fn a_click_is_not_flipped_back() {
        let mut p = Player::new(50);
        p.hear(&state(1, "playing", true, 5000));
        p.toggle(false);
        assert!(!p.playing.get());
        p.hear(&state(1, "playing", true, 5100)); // was on its way already
        assert!(!p.playing.get());
        p.hear(&json!({ "type": "playback_changed", "status": "paused" }));
        assert!(!p.playing.get() && p.playing.want.is_none());
        p.volume.want(80);
        p.hear(&json!({ "type": "volume_changed", "volume": 60 }));
        assert_eq!(p.volume.get(), 80);
        p.volume.want = Some((80, Instant::now()));
        assert_eq!(p.volume.get(), 60, "in the end the player is right");
    }
    #[test]
    fn a_new_song_shows_at_once_and_stays() {
        let mut p = Player::new(50);
        p.hear(&state(1, "playing", true, 90000));
        p.expect(entity(&song(2)), 0.);
        assert!(name(&p) == "Song 2" && p.waiting && p.ms() < 1.);
        p.hear(&state(1, "paused", true, 90100)); // the old song's last words
        p.hear(&json!({ "type": "track_changed", "item": song(1) }));
        assert!(name(&p) == "Song 2" && p.playing.get());
        p.hear(&state(2, "buffering", true, 0));
        std::thread::sleep(Duration::from_millis(30));
        assert!(p.waiting && p.ms() < 1., "no sound yet, so the clock stands");
        p.hear(&state(2, "playing", true, 0));
        assert!(!p.waiting && p.sounding());
    }
    #[test]
    fn skipping_fast() {
        let mut p = Player::new(50);
        p.hear(&state(1, "playing", true, 0));
        p.hear(&json!({ "type": "queue_changed", "previous": [], "upcoming": [{ "source": "context", "item": song(2) }, { "source": "queue", "item": song(3) }, { "source": "autoplay", "item": song(4) }] }));
        p.skip(); p.skip(); p.skip();
        assert_eq!(name(&p), "Song 4");
        for n in [2, 3] { p.hear(&json!({ "type": "track_changed", "item": song(n) })); p.hear(&state(n, "playing", true, 0)); }
        assert_eq!(name(&p), "Song 4", "songs passed on the way do not flash up");
        p.hear(&state(4, "playing", true, 0));
        assert!(p.sounding() && name(&p) == "Song 4");
    }
    #[test]
    fn late_queues_and_songs_without_a_name() {
        let mut p = Player::new(50);
        let q = |from: u32| json!({ "type": "queue_changed", "previous": [], "upcoming": (from..from + 5).map(|n| json!({ "source": "context", "item": song(n) })).collect::<Vec<_>>() });
        p.hear(&state(1, "playing", true, 0));
        p.hear(&q(2));
        p.skip(); p.skip();
        p.hear(&q(3)); // the answer to the first skip
        p.skip();
        assert_eq!(name(&p), "Song 4");
        p.hear(&json!({ "type": "track_changed", "item": { "uri": "spotify:track:99", "decorations": {} } }));
        assert!(name(&p) == "Song 4" && p.bare.is_some());
        p.learn(&entity(&song(99)).unwrap());
        assert_eq!(name(&p), "Song 99");
    }
    #[test]
    fn clock() {
        let mut p = Player::new(50);
        // the player's clock is 90 s ahead of this PC's
        let skewed = |ms: u64, age: u64, kind: &str| { let mut s = state(1, "playing", true, ms); s["type"] = json!(kind); s["position"]["timestamp_ms"] = json!(wall() + 90000 - age); s };
        p.hear(&skewed(0, 0, "playback_state"));
        p.hear(&skewed(10000, 0, "position_sync"));
        assert!((p.ms() - 10000.).abs() < 50.);
        p.hear(&skewed(10000, 45000, "playback_state")); // asked for later: the same anchor, 45 s old
        assert!((p.ms() - 55000.).abs() < 50., "{}", p.ms());
        p.seek(100000.);
        p.hear(&skewed(10000, 45100, "playback_state"));
        assert!((p.ms() - 100000.).abs() < 100., "an old report does not pull the line back");
        p.hear(&skewed(100000, 0, "position_sync"));
        assert!(p.seek.is_none() && (p.ms() - 100000.).abs() < 100.);
    }
    #[test]
    fn moved_to_the_phone() {
        let mut p = Player::new(50);
        p.hear(&state(1, "playing", true, 0));
        let n = p.hear(&json!({ "type": "device_changed", "is_active": false }));
        assert!(n.active == Some(false) && !n.ask && !p.playing.get() && name(&p) == "Song 1");
    }
}
