//! State and everything that happens. How it looks is in ui.rs and pages.rs.
use crate::{color::{self, Accent, Pal, PURPLE}, engine::{self, Engine, Status}, images::{self, Cover, Look, Shape}, os, os_sound::{Sound, State, Wish}, player::Player, spotify::{Api, Edit, Error, Item, Kind, Page, What}, store::{Pin, Settings, Tone}};
use egui::{Color32, Context, TextureHandle};
use serde_json::{json, Value};
use std::{collections::HashMap, rc::Rc, sync::{atomic::{AtomicU64, Ordering::SeqCst}, mpsc::{channel, Receiver, Sender}, Arc, Mutex}, time::{Duration, Instant}};

pub type Then = Box<dyn FnOnce(&mut App) + Send>;
#[derive(Clone, PartialEq, Debug)]
pub enum View { Big, Lyrics, Home, Discover, Library, Liked, Search, Settings, Login, Player, List(Kind, String) }
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Source { None, Here, Remote }
/// What the screen shows as playing, here or on another device.
#[derive(Clone)]
pub struct Now { pub source: Source, pub item: Item, pub playing: bool, pub waiting: bool, pos: f64, at: Instant, speed: f64, pub shuffle: bool, pub repeat: u8, pub volume: Option<u8>, pub device: String, pub liked: Option<bool>, pub quality: String, pub context: (String, String) }
impl Now {
    fn blank() -> Self { Now { source: Source::None, item: Item::default(), playing: false, waiting: false, pos: 0., at: Instant::now(), speed: 0., shuffle: false, repeat: 0, volume: None, device: String::new(), liked: None, quality: String::new(), context: Default::default() } }
    pub fn ms(&self) -> f64 { (self.pos + self.at.elapsed().as_secs_f64() * 1000. * self.speed).clamp(0., self.item.ms.max(1) as f64) }
}
/// Something to start: a playlist, album or artist (`context`), a place in it (`at`), and the songs from there on as far as they are known.
#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Play { pub context: String, pub at: Option<u32>, pub songs: Vec<String>, pub first: Option<Item>, #[serde(skip)] pub rest: Vec<Item>, #[serde(default)] pub mixed: bool } // rest: what follows, for the screen; mixed: shuffled, otherwise the songs come as they are listed
impl Play {
    pub fn all(i: &Item) -> Self { Play { context: i.uri.clone(), ..Default::default() } }
    pub fn songs(items: &[Item], from: usize) -> Self { Play { songs: items.iter().skip(from).take(1000).map(|t| t.uri.clone()).collect(), first: items.get(from).cloned(), rest: items.iter().skip(from + 1).take(99).cloned().collect(), ..Default::default() } }
    /// The songs from place `n` of a sorted list on.
    pub fn sorted(items: &[Item], order: &[u32], n: usize) -> Self { Play::songs(&order.iter().skip(n).take(1000).map(|o| items[*o as usize].clone()).collect::<Vec<_>>(), 0) }
    /// The songs from place `n` of a page on, in the order it shows: with `order` a sorted one, otherwise the way Spotify has the list (`context`).
    pub fn listed(context: Option<&str>, items: &[Item], order: Option<&[u32]>, n: usize) -> Self { match (order, context) { (Some(o), _) => Play::sorted(items, o, n), (_, Some(c)) => Play::within(c, items, n), _ => Play::songs(items, n) } }
    pub fn within(context: &str, items: &[Item], n: usize) -> Self { Play { context: context.into(), at: Some(items[n].at), ..Play::songs(items, n) } }
}
/// A start that has not been heard yet. The first route is Spotify's servers (they know lists and places in them), the second the player itself.
struct Start { play: Play, ms: f64, second: bool, sent: Option<Instant>, old: Option<String>, begun: Instant, id: u64, why: Option<String>, sure: bool } // sure: nothing else can have changed the song since
/// Songs VOISIFY hands to the player one after the other, when Spotify's servers could not take the whole list.
struct Own { songs: Vec<String>, rest: Vec<Item>, at: usize, queued: bool }
impl Own {
    /// What comes next, for the screen.
    fn next(&self) -> impl Iterator<Item = (Item, String)> + '_ {
        self.songs.iter().skip(self.at + 1).take(30).map(|u| (self.rest.iter().find(|i| i.uri == *u).cloned().unwrap_or_else(|| Item { id: u.rsplit(':').next().unwrap_or("").into(), uri: u.clone(), ..Default::default() }), "context".to_string()))
    }
}
/// How many songs Spotify's servers get at once. The rest VOISIFY hands over itself when their turn comes.
const BATCH: usize = 100;
/// The songs of a start that is no list of Spotify's, and which of them plays: for going on after a pause and past the last one Spotify was given.
#[derive(Default)]
struct Line { songs: Vec<String>, at: usize }
impl Line {
    /// The place of a song, from the one that plays on first: the same song can be in a list twice.
    fn find(&self, uri: &str) -> Option<usize> { self.songs.iter().skip(self.at).position(|u| u == uri).map(|n| n + self.at).or_else(|| self.songs.iter().position(|u| u == uri)) }
}

#[derive(Default)]
pub struct Slot { pub page: Rc<Page>, pub busy: bool, pub error: Option<String>, pub at: Option<Instant>, pub seen: Option<Instant>, checked: Option<Instant>, turn: u32 }
// checked: when Spotify was last asked whether this changed; turn: goes up with every change made here, so that an answer from before it is not used
/// A song of a playlist on its way to another place.
#[derive(Clone)]
pub struct Drag { pub what: What, pub from: usize, pub uri: String, pub grab: f32, pub born: u64 }
/// What Ctrl+K's box is open for: a list for a song, or songs for a list.
#[derive(Clone)]
pub enum Pick { Into(Item), From(Item) }
#[derive(Clone, Copy, Default)]
pub struct Scroll { pub at: f32, pub to: f32, pub max: f32 }
impl Scroll { pub fn go(&mut self, to: f32) { self.to = to.clamp(0., self.max); } }
struct Art { tex: Option<TextureHandle>, bytes: usize, seen: u64 }
pub struct Search { pub text: String, pub at: usize, pub sent: String, pub when: Option<Instant>, pub enter: bool, pub pick: Option<Pick>, pub added: Vec<String> }
#[derive(Clone, Copy)]
pub enum Win { Drag, Minimize, Maximize, Close, Zoom, Small, Full(bool) }
/// Where the cover of the song was drawn, how round, and its picture.
pub type Face = (egui::Rect, Option<TextureHandle>);
/// One window turning into another: the cover flies to its new place while the rest opens up from where the old window was.
pub struct Flight { pub from: egui::Rect, pub face: Option<Face>, pub start: Option<Instant> }
/// Another place this account can play on.
#[derive(Clone, PartialEq, Debug)]
pub struct Device { pub id: String, pub name: String, pub kind: String, pub active: bool, pub ours: bool, pub fixed: bool }
/// The lyrics of the song on the screen.
#[derive(Clone)]
pub enum Words { Loading, None, Failed(String), Here(Rc<crate::lyrics::Lyrics>) }
/// What pages have to know about the space they get.
#[derive(Clone, Copy)]
pub struct Room { pub w: f32, pub h: f32, pub side: f32, pub l: f32, pub x: f32 } // l: where the column on the left ends; x: where the page begins
impl Room { pub fn inner(&self) -> f32 { self.w - self.x - self.side } }

pub struct App {
    pub set: Settings, dirty: Option<Instant>,
    pub ctx: Context, pub api: Arc<Api>, pub engine: Engine, pub status: Status,
    work: Sender<Box<dyn FnOnce() + Send>>, done: Sender<Then>, pub results: Receiver<Then>, wake: Arc<dyn Fn() + Send + Sync>,
    pub view: View, trail: Vec<(View, f32)>, pub scroll: Scroll, pub tracks: HashMap<String, Scroll>,
    pub slots: HashMap<What, Slot>, arts: HashMap<(String, u32, u32, Shape), Art>, pub icons: HashMap<(usize, u32), TextureHandle>, pub frame: u64,
    pub now: Now, pub player: Player, remote: Option<Now>, look_at: Option<Instant>, check_at: Option<Instant>, clicks: Arc<AtomicU64>, device: Arc<Mutex<Option<String>>>, pending: Option<(Play, f64)>, start: Option<Start>, own: Option<Own>, last: Option<(Play, f64)>, claimed: bool, volume_at: Option<Instant>, volume_sent: Option<u8>, pub mute: Option<u16>, pub sound: Sound, pub eq_open: bool, pub eq_rect: Option<egui::Rect>, pub volume_seen: Option<Instant>, tints: HashMap<String, Accent>,
    cover_for: String, pub cover: Option<Cover>, accent: (Accent, Accent, Instant), pub pal: Pal, art_on: bool,
    pub gaming: bool, by_game: bool, pub toast: Option<(String, Instant)>, pub me: Option<Item>, pub tab: usize, pub filter: String, pub sorted: Option<(What, (u8, bool), usize, Option<Instant>, Rc<Vec<u32>>)>,
    pub drag: Option<Drag>, edits: std::collections::VecDeque<(Item, Edit)>, editing: bool, wish: Option<(Item, Edit)>, back_at: Option<Instant>,
    pub find: Search, pub palette: Option<Search>, pub login_id: String, pub login_error: String, pub login_wait: bool, pub key: String, pub hold: Option<(egui::Id, f32)>,
    asked: std::collections::HashSet<String>, likes: HashMap<String, bool>, known: HashMap<String, Item>, looked: Option<Instant>, pub wins: Vec<Win>, pub maximized: bool, pub focus: Option<egui::Id>, pub visible: bool, pub spare: usize, pub hero_end: f32, pub key_hint: bool, wishes: bool,
    rested: bool, since: Option<Instant>, tell_at: Option<(Instant, u64)>, rest_at: Option<Instant>,
    pub devices: Vec<Device>, pub devices_open: bool, pub devices_said: Option<String>, devices_at: Option<Instant>,
    pub words: Option<(String, Words)>, pub words_at: Scroll, pub words_free: Option<Instant>, pub big_words: bool,
    pub side: crate::side::Side, pub queue: bool, pub queue_at: Scroll, pub menu: Option<(egui::Pos2, Item, u64)>, pub small: bool, pub face: Option<Face>, pub flight: Option<Flight>, pub focused: bool, pub entered: Instant, pub section: usize, pub sleep: Option<(u32, Instant)>, pub mixing: Option<usize>, mixed: Option<(bool, Instant)>, line: Line, leftover: Vec<(String, Option<Instant>)>, pub phones: crate::phone::Phones, pub discord: crate::discord::Discord, pub no_liked: bool, pub menu_play: Option<(u64, Play)>,
}

impl App {
    pub fn new(ctx: Context, wake: Arc<dyn Fn() + Send + Sync>) -> Self {
        let mut set = Settings::load();
        set.autostart = os::autostarts();
        let (work, rx) = channel::<Box<dyn FnOnce() + Send>>();
        let rx = Arc::new(Mutex::new(rx));
        for _ in 0..5 { let rx = rx.clone(); std::thread::Builder::new().stack_size(512 << 10).spawn(move || loop { let j = rx.lock().unwrap().recv(); match j { Ok(j) => j(), Err(_) => return } }).unwrap(); }
        let (done, results) = channel::<Then>();
        let (d, w) = (done.clone(), wake.clone());
        let engine = Engine::new(move |e| { let _ = d.send(Box::new(move |a: &mut App| a.heard(e))); w(); });
        let (w, log) = (wake.clone(), engine.log.clone());
        let sound = Sound::new(move || w(), move |l| engine::note(&log, &format!("voisify: {l}")));
        let own = Accent::of(PURPLE);
        let mut a = App {
            likes: std::fs::read(crate::store::dir().join("likes.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default(),
            sound, eq_open: false, eq_rect: None, volume_seen: None, tints: HashMap::new(),
            api: Arc::new(Api::new(&set.client_id)), login_id: set.client_id.clone(), volume_sent: None, player: Player::new(set.volume), set, dirty: None, ctx, engine, status: Status::Off, work, done, results, wake,
            view: View::Home, trail: vec![], scroll: Scroll::default(), tracks: HashMap::new(), slots: HashMap::new(), arts: HashMap::new(), icons: HashMap::new(), frame: 0,
            now: Now::blank(), remote: None, look_at: None, check_at: None, clicks: Default::default(), device: Default::default(), pending: None, start: None, own: None, last: None, claimed: false, volume_at: None, mute: None,
            cover_for: String::new(), cover: None, accent: (own, own, Instant::now()), pal: Pal::new(own, false), art_on: false,
            gaming: false, by_game: false, toast: None, me: None, tab: 0, filter: String::new(), sorted: None, drag: None, edits: Default::default(), editing: false, wish: None, back_at: None, find: Search::new(), palette: None, login_error: String::new(), login_wait: false, key: String::new(), hold: None,
            asked: Default::default(), known: HashMap::new(), looked: None, wins: vec![], maximized: false, focus: None, visible: true, spare: 0, hero_end: 250., key_hint: false, wishes: false,
            rested: false, since: None, tell_at: None, rest_at: None, devices: vec![], devices_open: false, devices_said: None, devices_at: None, words: None, words_at: Scroll::default(), words_free: None, big_words: false,
            side: Default::default(), queue: false, queue_at: Scroll::default(), menu: None, small: false, face: None, flight: None, focused: true, entered: Instant::now(), section: 0, sleep: None, mixing: None, mixed: None, line: Line::default(), leftover: vec![], phones: Default::default(), discord: Default::default(), no_liked: false, menu_play: None,
        };
        a.job(|api| { images::sweep(); api.sweep(); Box::new(|_| {}) });
        a.recall();
        a.phone_start();
        if a.set.signed_in { a.enter(); } else { a.view = View::Login; }
        a
    }
    pub fn job(&self, f: impl FnOnce(&Api) -> Then + Send + 'static) {
        let (api, done, wake) = (self.api.clone(), self.done.clone(), self.wake.clone());
        let _ = self.work.send(Box::new(move || { let _ = done.send(f(&api)); wake(); }));
    }
    /// For other threads: whatever they hand over is done here, one after the other.
    pub fn sender(&self) -> impl Fn(Then) + Send + Sync + 'static { let (done, wake) = (Mutex::new(self.done.clone()), self.wake.clone()); move |t| { let _ = done.lock().unwrap().send(t); wake(); } }
    /// Like `job`, for what can take very long: music must never wait for it.
    fn aside(&self, f: impl FnOnce(&Api) -> Then + Send + 'static) {
        let (api, done, wake) = (self.api.clone(), self.done.clone(), self.wake.clone());
        std::thread::spawn(move || { let _ = done.send(f(&api)); wake(); });
    }
    /// Coming back from Spotify's page with a copied Client ID: it is no secret and cannot be mistaken, so it goes in by itself.
    pub fn wants_id(&self) -> bool { self.view == View::Login && !self.set.signed_in && self.login_id.is_empty() }
    pub fn offer_id(&mut self, copied: &str) {
        let c = copied.trim();
        if c.len() == 32 && c.bytes().all(|b| b.is_ascii_hexdigit()) { self.login_id = c.to_ascii_lowercase(); self.say("Client ID taken from your clipboard. Now press Connect Spotify."); }
    }
    pub fn say(&mut self, t: impl Into<String>) { let t = t.into(); if !t.is_empty() { self.toast = Some((t, Instant::now())); } }
    pub fn changed(&mut self) { self.dirty = Some(Instant::now()); }

    /// Things that depend on time. Returns when to be called again.
    pub fn tick(&mut self) -> Duration {
        while let Ok(t) = self.results.try_recv() { t(self); }
        let mut next = Duration::from_secs(3600);
        let mut due = |t: Option<Instant>, after: u64| -> bool { let Some(t) = t else { return false }; let left = (t + Duration::from_millis(after)).saturating_duration_since(Instant::now()); if left.is_zero() { return true; } next = next.min(left); false };
        let (save, volume, look, check, toast) = (due(self.dirty, 400), due(self.volume_at, 60), due(self.look_at, 0), due(self.check_at, 0), due(self.toast.as_ref().map(|t| t.1), 4200));
        if save { self.dirty = None; self.set.save(); }
        if volume { self.volume_at = None; self.send_volume(); }
        if look { self.look_at = None; self.look(); }
        if toast { self.toast = None; }
        if check { self.check_at = None; if self.player.playing.get() && !self.player.told_playing() && self.now.source == Source::Here && self.start.is_none() { self.go_on(); } }
        let late = self.start.as_ref().and_then(|s| Some(s.sent? + Duration::from_secs(if s.second { 9 } else { 6 })));
        if due(late, 0) {
            // a slow connection is no reason to start over
            let s = self.start.as_mut().unwrap();
            if self.player.loading && s.begun.elapsed() < Duration::from_secs(25) { s.sent = Some(Instant::now()); due(s.sent, 6000); } else { self.not_heard(); }
        }
        if due(self.sleep.map(|s| s.1), 0) { self.sleep = None; if self.now.playing { self.toggle(); } self.say("Sleep timer: the music is paused. Good night."); }
        if due(self.rest_at, 0) { self.rest_at = None; os::rest(); }
        if due(self.tell_at.map(|t| t.0), 0) {
            let was = self.tell_at.take().unwrap().1;
            let mb = |b: u64| (b as f64 / 1048576.).round() as u64;
            let now = os::memory();
            self.say(if mb(now) + 2 < mb(was) { format!("Gaming Mode is on: no animations, and {} MB instead of {} MB of memory.", mb(now), mb(was)) } else { format!("Gaming Mode is on: no animations, {} MB of memory.", mb(now)) });
        }
        if let Some(t) = self.next_own() { next = next.min(t); }
        if let Some(t) = self.player.due() { next = next.min(t.saturating_duration_since(Instant::now()) + Duration::from_millis(5)); self.wishes = true; } else if self.wishes { self.wishes = false; self.refresh(); }
        if let Some(t) = self.phone_tick() { next = next.min(t); }
        self.discord_tick();
        next
    }

    // ---------- account ----------
    pub fn enter(&mut self) {
        self.view = View::Home; self.trail.clear(); self.scroll = Scroll::default(); self.claimed = false;
        self.start_engine();
        self.job(|api| { let r = api.load(&What::Me, 0, false, 0); Box::new(move |a| match r { Ok(p) => a.me = p.items.into_iter().next(), Err(e) => a.failed(&e) }) });
        self.look_at = Some(Instant::now());
    }
    pub fn start_engine(&mut self) { self.engine.order(engine::Order::Start(engine::Options { volume: self.set.volume, normalize: self.set.normalize.clone(), exclusive: self.set.exclusive })); }
    pub fn login(&mut self) {
        let id = self.login_id.trim().to_string();
        self.login_error.clear();
        if id.len() != 32 || !id.bytes().all(|b| b.is_ascii_hexdigit()) { self.login_error = "A Client ID is 32 letters and digits. Copy it from your app’s page in the dashboard.".into(); return; }
        self.login_wait = true;
        let (api, done, wake) = (self.api.clone(), self.done.clone(), self.wake.clone());
        std::thread::spawn(move || {
            let r = api.login(&id);
            let _ = done.send(Box::new(move |a: &mut App| match r {
                Ok(me) => { a.login_wait = false; a.me = Some(me); a.set.client_id = id; a.set.signed_in = true; a.set.save(); a.slots.clear(); a.enter(); }
                Err(e) if e.reason == "replaced" => {}
                Err(e) => { a.login_wait = false; a.login_error = e.text; }
            }));
            wake();
        });
    }
    pub fn logout(&mut self, why: &str) {
        self.engine.order(engine::Order::Rest);
        self.status = Status::Off;
        self.set.signed_in = false; self.set.save(); self.me = None; self.slots.clear(); self.player = Player::new(self.set.volume); (self.start, self.own, self.pending, self.last, self.remote) = (None, None, None, None, None); let _ = std::fs::remove_file(crate::store::dir().join("last.json")); self.now = Now::blank(); self.look_at = None; self.queue = false; self.menu = None;
        self.likes.clear(); let _ = std::fs::remove_file(crate::store::dir().join("likes.json"));
        self.follow_cover();
        self.login_error = why.into(); self.view = View::Login; self.trail.clear(); self.palette = None; self.scroll = Scroll::default();
        self.job(|api| { api.logout(); Box::new(|_| {}) });
    }
    fn failed(&mut self, e: &Error) { if e.signed_out() && self.set.signed_in { self.logout(&e.text); } }

    // ---------- moving about ----------
    pub fn go(&mut self, v: View) {
        if v == self.view { self.scroll.go(0.); return; }
        self.keep_search();
        if v == View::Search && self.api.refused().is_some() { self.aside(|_| { crate::find::warm(); Box::new(|_| {}) }); }
        let old = std::mem::replace(&mut self.view, v);
        self.trail.push((old, self.scroll.at));
        if self.trail.len() > 40 { self.trail.remove(0); }
        self.scroll = Scroll::default();
        self.entered = Instant::now();
        self.menu = None;
        self.filter.clear();
        if self.view == View::Search { self.focus = Some(egui::Id::unique("search")); }
    }
    /// A search that led somewhere is worth remembering.
    fn keep_search(&mut self) {
        let s = self.find.sent.trim().to_string();
        if self.view != View::Search || s.is_empty() || s.starts_with("genre:") { return; }
        self.set.searches.retain(|x| x.to_lowercase() != s.to_lowercase());
        self.set.searches.insert(0, s);
        self.set.searches.truncate(8);
        self.changed();
    }
    pub fn back(&mut self) {
        let (v, at) = self.trail.pop().unwrap_or((View::Home, 0.));
        self.view = v;
        self.entered = Instant::now();
        self.menu = None;
        self.scroll = Scroll { at, to: at, max: at };
    }

    // ---------- data ----------
    pub fn need(&mut self, what: &What, minutes: u64) -> Rc<Page> {
        let s = self.slots.entry(what.clone()).or_default();
        s.seen = Some(Instant::now());
        let minutes = if s.error.is_some() && s.page.items.is_empty() { minutes.min(2) } else { minutes }; // as soon as Spotify answers again
        let old = s.at.is_none_or(|t| t.elapsed() > Duration::from_secs(minutes * 60));
        if old && !s.busy { self.fetch(what, 0, false); }
        self.slots[what].page.clone()
    }
    pub fn more(&mut self, what: &What) {
        let Some(s) = self.slots.get_mut(what) else { return };
        let (Some(n), false) = (s.page.next, s.busy) else { return };
        let since = s.at.map_or(Duration::MAX, |t| t.elapsed());
        if matches!(what, What::Search(..)) {
            // a search through others is not worth starting before somebody has finished typing, and one without an answer is worth another try
            let wait = Duration::from_millis(if s.error.is_some() { 12_000 } else { 700 });
            if since < wait { self.ctx.request_repaint_after((wait - since).min(Duration::from_secs(1))); return; }
            s.error = None;
        } else if s.error.is_some() { return; }
        self.fetch(what, n, false);
    }
    /// Notices what was changed in the Spotify app or by friends: asked when a list is opened, when somebody comes back to VOISIFY, and
    /// every minute while it is on the screen.
    pub fn watch(&mut self, ui: &egui::Ui, what: &What) {
        if !self.visible || self.saving() || self.drag.is_some() || !self.edits.is_empty() { return; }
        let new = [Some(self.entered), self.back_at].into_iter().flatten().max();
        let Some(s) = self.slots.get_mut(what).filter(|s| !s.busy && s.at.is_some()) else { return };
        let since = s.checked.map_or(Duration::MAX, |t| t.elapsed());
        let every = if new > s.checked { engine::beat() } else { engine::beat() * 6 };
        if since < every { ui.ctx().request_repaint_after(every - since); return; }
        self.check(what);
    }
    /// Asks whether a list has changed since it was read, and reads it again if so.
    pub fn check(&mut self, what: &What) {
        let Some(s) = self.slots.get_mut(what) else { return };
        s.checked = Some(Instant::now());
        let (w, turn) = (what.clone(), s.turn);
        self.job(move |api| { let r = api.version(&w); Box::new(move |a| {
            if let Err(e) = &r { a.failed(e); }
            let Some(s) = a.slots.get(&w).filter(|s| s.turn == turn && !s.busy) else { return };
            if r.is_ok_and(|v| !v.is_empty() && v != s.page.version) { a.fetch(&w, 0, false); }
        }) });
    }
    /// Playlists of the user's own and those friends share for changing.
    pub fn may_change(&self, list: &Item) -> bool { list.kind == Kind::Playlist && (list.shared || self.me.as_ref().is_some_and(|m| !m.id.is_empty() && m.id == list.owner_id)) }
    /// Changes a playlist: on the screen at once, at Spotify one change after the other, because each counts from the one before.
    pub fn edit(&mut self, list: &Item, e: Edit) {
        if self.api.may_edit() == Some(false) { return self.allow(list, e); }
        if let Some(s) = self.slots.get_mut(&What::Playlist(list.id.clone())) { s.turn += 1; crate::spotify::change(Rc::make_mut(&mut s.page), &e); s.at = Some(Instant::now()); }
        self.edits.push_back((list.clone(), e));
        self.send_edit();
    }
    fn send_edit(&mut self) {
        if self.editing { return; }
        let Some((list, e)) = self.edits.front().cloned() else { return };
        self.editing = true;
        let what = What::Playlist(list.id.clone());
        let version = self.slots.get(&what).map_or(String::new(), |s| s.page.version.clone());
        self.job(move |api| { let r = api.edit(&list.id, &e, &version); Box::new(move |a| {
            a.editing = false;
            a.edits.pop_front();
            match r {
                Ok(v) => {
                    if let Some(s) = a.slots.get_mut(&what) { Rc::make_mut(&mut s.page).version = v; s.checked = Some(Instant::now()); }
                    match &e {
                        Edit::Add(i) => a.say(format!("{} is in {} now", i.name, list.name)),
                        Edit::Remove(_) => a.say(format!("Taken out of {}", list.name)),
                        Edit::Move { .. } => {}
                    }
                    if !matches!(e, Edit::Move { .. }) && a.edits.is_empty() && a.slots.get(&what).is_some_and(|s| s.at.is_some()) { a.fetch(&what, 0, false); }
                }
                Err(err) => {
                    a.edits.retain(|x| x.0.id != list.id); // they were counted from a state that never came to be
                    if a.slots.contains_key(&what) { a.renew(&what); }
                    if err.not_allowed() { a.allow(&list, e); } else { a.failed(&err); a.say(format!("{} was not changed. {}", list.name, err.text)); }
                }
            }
            a.send_edit();
        }) });
    }
    /// Sign-ins from before VOISIFY could change playlists lack the permission. Spotify asks for it once, then the change is made.
    fn allow(&mut self, list: &Item, e: Edit) {
        self.wish = Some((list.clone(), e));
        self.say("Spotify asks once whether VOISIFY may change your playlists. Press Agree in your browser, the rest happens by itself.");
        self.aside(|api| { let r = api.allow(); Box::new(move |a| match r {
            Ok(None) => if let Some((l, e)) = a.wish.take() { a.edit(&l, e); },
            Ok(Some(me)) => { a.wish = None; a.me = Some(me); a.slots.clear(); a.enter(); }
            Err(e) if e.reason == "replaced" => {}
            Err(e) => { a.wish = None; a.failed(&e); a.say(e.text); }
        }) });
    }
    /// Asks Spotify again, whatever is remembered.
    pub fn renew(&mut self, what: &What) { if !self.slots.get(what).is_some_and(|s| s.busy) { self.fetch(what, 0, true); } }
    fn fetch(&mut self, what: &What, from: u32, fresh: bool) {
        if self.edits.iter().any(|e| matches!(what, What::Playlist(id) if *id == e.0.id)) { return; } // what comes back now would be older than the screen
        self.slots.entry(what.clone()).or_default().busy = true;
        let s = &self.slots[what];
        let (upto, turn) = (if from == 0 { s.page.items.len() } else { 0 }, s.turn);
        let (w, long) = (what.clone(), from > 0 && matches!(what, What::Search(..)));
        let f = move |api: &Api| -> Then {
            let r = api.load(&w, from, fresh, upto);
            Box::new(move |a| {
                if let Err(e) = &r { a.failed(e); if fresh { a.say(e.text.clone()); } }
                if let (What::Liked, Ok(p)) = (&w, &r) { for i in &p.items { a.likes.insert(i.uri.clone(), true); } } // no need to ask about these
                let s = a.slots.entry(w).or_default();
                s.busy = false; s.at = Some(Instant::now());
                match r {
                    Ok(_) if s.turn != turn => s.checked = None,
                    Ok(p) if from == 0 => { if p.asked { s.checked = s.at; } s.page = Rc::new(p); s.error = None; }
                    Ok(p) => { let m = Rc::make_mut(&mut s.page); m.items.extend(p.items); m.next = p.next; if p.note.is_some() { m.note = p.note; } }
                    Err(e) => s.error = Some(e.text),
                }
            })
        };
        if long { self.aside(f); } else { self.job(f); }
    }
    /// Lets go of lists and covers nobody has looked at for a while.
    pub fn tidy(&mut self) {
        self.slots.retain(|_, s| s.busy || s.seen.is_some_and(|t| t.elapsed() < Duration::from_secs(180)));
        let f = self.frame;
        let mut total: usize = self.arts.values().map(|a| a.bytes).sum();
        if total > 6 << 20 { // what is on the screen stays, and that is 4 MB at most in a usual window
            let mut old: Vec<_> = self.arts.iter().filter(|(_, a)| a.seen + 2 < f && a.tex.is_some()).map(|(k, a)| (a.seen, k.clone(), a.bytes)).collect();
            old.sort_by_key(|o| o.0);
            for (_, k, b) in old { if total <= 4 << 20 { break; } total -= b; self.arts.remove(&k); }
        }
        *crate::ui::SHEET.lock().unwrap() = None;
        *images::CAMO.lock().unwrap() = None;
        *images::FOG.lock().unwrap() = None;
        os::trim();
        // the player holds more than VOISIFY; while nothing plays, Windows can have most of it back
        let quiet = self.now.source != Source::Here || !self.now.playing;
        if !quiet { self.rested = false; } else if !self.rested && self.start.is_none() { self.rested = true; os::rest_player(self.engine.pid.load(std::sync::atomic::Ordering::Relaxed)); }
    }
    /// `moved`: where the old window was, seen from the new one, and how big; in pixels.
    pub fn take_off(&mut self, moved: (i32, i32), size: (u32, u32)) {
        if !self.moving() { return; }
        let k = self.ctx.pixels_per_point();
        let by = egui::vec2(moved.0 as f32, moved.1 as f32) / k;
        self.flight = Some(Flight { from: egui::Rect::from_min_size(egui::Pos2::ZERO + by, egui::vec2(size.0 as f32, size.1 as f32) / k), face: self.face.take().map(|f| (f.0.translate(by), f.1)), start: None });
    }
    pub fn drop_faces(&mut self) { self.arts.clear(); self.icons.clear(); }

    pub fn picture(&mut self, url: Option<&str>, name: &str, w: u32, h: u32, shape: Shape) -> Option<TextureHandle> {
        let name = name.to_string();
        let key = url.map_or_else(|| format!("camo:{name}"), str::to_string);
        let from = url.map(str::to_string);
        self.made(key, w, h, shape, move || from.and_then(|u| images::fetch(&u)).unwrap_or_else(|| images::camo(&name).into()))
    }
    pub fn tinted(&mut self, name: &str, degrees: u16, force: f32, w: u32, h: u32, shape: Shape) -> Option<TextureHandle> {
        let name = name.to_string();
        self.made(format!("tint:{degrees}:{:.1}:{name}", force), w, h, shape, move || images::tinted(&name, degrees, force).into())
    }
    fn made(&mut self, key: String, w: u32, h: u32, shape: Shape, make: impl FnOnce() -> images::Open + Send + 'static) -> Option<TextureHandle> {
        let key = (key, w, h, shape);
        let f = self.frame;
        if let Some(a) = self.arts.get_mut(&key) { a.seen = f; return a.tex.clone(); }
        self.arts.insert(key.clone(), Art { tex: None, bytes: 0, seen: f });
        self.job(move |_| {
            let i = make();
            let tint = key.0.starts_with("http").then(|| color::of_cover(&i.img.thumbnail_exact(24, 24).into_rgb8().pixels().map(|p| p.0).collect::<Vec<_>>()));
            let c = images::shaped(&i.img, w, h, shape);
            drop(i);
            Box::new(move |a| {
                let seen = a.frame;
                if let Some(t) = tint { if a.tints.len() > 600 { a.tints.clear(); } a.tints.insert(key.0.clone(), t); }
                let tex = a.ctx.load_texture("", c, egui::TextureOptions::LINEAR);
                a.arts.insert(key, Art { tex: Some(tex), bytes: (w * h * 4) as usize, seen });
            })
        });
        None
    }

    /// The colour of a cover that has been on the screen.
    pub fn tint(&self, i: &Item) -> Option<Accent> { i.images.iter().find_map(|u| self.tints.get(&u.0)).copied() }

    // ---------- colours ----------
    pub fn aim(&self) -> Accent {
        let rgb = |c: [u8; 3]| Accent::of(Color32::from_rgb(c[0], c[1], c[2]));
        match self.set.tone { Tone::Purple => Accent::of(PURPLE), Tone::Custom => rgb(self.set.custom), Tone::Song => self.cover.as_ref().map_or(Accent::of(PURPLE), |c| c.accent) }
    }
    /// Somebody plays and VOISIFY is not the window in use: as little as possible.
    pub fn saving(&self) -> bool { self.gaming && !self.focused }
    pub fn moving(&self) -> bool { self.set.animate && !self.gaming }
    /// Follows the song's cover. True while the colours are still changing.
    pub fn recolor(&mut self) -> bool {
        let aim = self.aim();
        if aim != self.accent.1 { let t = self.accent_now(); self.accent = (t, aim, Instant::now()); }
        let on = self.cover.is_some() && self.set.back == crate::store::Back::Artwork && !self.gaming;
        let t = self.accent_now();
        self.art_on = on;
        self.pal = Pal::new(t, on);
        t != self.accent.1
    }
    fn accent_now(&self) -> Accent {
        let t = if self.moving() { (self.accent.2.elapsed().as_secs_f32() / 0.45).min(1.) } else { 1. };
        if t >= 1. { self.accent.1 } else { self.accent.0.toward(self.accent.1, t * t * (3. - 2. * t)) }
    }
    pub fn look_now(&self) -> Look { let p = Pal::new(self.aim(), true); Look { back: if self.gaming { crate::store::Back::Plain } else { self.set.back }, blur: self.set.blur, tint: self.set.tint, brightness: self.set.brightness, tone: p.primary, bg: p.bg } }
    fn follow_cover(&mut self) {
        let url = if self.now.source == Source::None { String::new() } else { self.now.item.image(400.).unwrap_or("").to_string() };
        if url == self.cover_for { return; }
        self.cover_for = url.clone();
        if url.is_empty() { self.cover = None; return; }
        self.job(move |_| { let c = images::fetch(&url).map(|i| images::cover(&i.img)); Box::new(move |a| if a.cover_for == url { a.cover = c; }) });
    }

    // ---------- the player ----------
    fn heard(&mut self, e: engine::Event) {
        if !self.set.signed_in { return; }
        match e {
            engine::Event::Status(s) => {
                let was = std::mem::replace(&mut self.status, s.clone());
                if s != Status::Ready && was == Status::Ready {
                    // the player went away in the middle of a song: remember where, and go on from there
                    if (self.player.sounding() || self.start.is_some()) && self.pending.is_none() { self.pending = self.here(); }
                    self.claimed = false;
                    self.start = None;
                    self.player.hear(&json!({ "type": "device_changed", "is_active": false }));
                    if let Some((p, ms)) = self.pending.clone() { self.player.expect(p.first, ms); }
                }
                if matches!(s, Status::Failed(_) | Status::Pairing | Status::NoKey) { self.player.give_up(); }
                if s == Status::Ready {
                    // what VOISIFY 1.x left behind; the settings in it were taken over
                    if crate::store::dir().join("settings.json").exists() { let _ = std::fs::remove_dir_all(crate::store::dir().join("EBWebView")); }
                    if self.view == View::Player { self.back(); self.say("VOISIFY is ready to play."); }
                    self.volume_sent = None;
                    if let Some((p, ms)) = self.pending.take() { self.begin(p, ms); } else { self.claim(); }
                }
            }
            engine::Event::Message(v) => self.message(&v),
        }
        self.refresh();
    }
    fn message(&mut self, v: &Value) {
        let list = self.own.is_some().then(|| self.player.context.clone());
        let n = self.player.hear(v);
        if let Some(l) = list.filter(|_| self.player.context.0.is_empty()) { self.player.context = l; } // song by song is still that list
        if n.volume && self.volume_at.is_none() && self.player.active { let v = self.player.volume.get(); self.volume_sent = None; if self.set.volume != v { self.set.volume = v; if v < 100 { self.set.boost = 100; } self.changed(); } }
        if n.active == Some(false) && self.start.is_none() { self.look_at = Some(Instant::now() + Duration::from_millis(700)); }
        if n.active == Some(true) { self.remote = None; }
        if n.ask { self.engine.tell("get_state", json!({})); }
        if self.player.bare.is_some() { self.fill(); }
        if n.song || n.active == Some(true) { self.engine.tell("get_queue", json!({ "limit": 30 })); self.fill(); }
        if v["type"] == "queue_changed" {
            for l in self.leftover.iter_mut().filter(|l| l.1.is_none() && !self.player.next.iter().any(|n| n.1 == "queue" && n.0.uri == l.0)) { l.1 = Some(Instant::now()); }
            self.player.next.retain(|n| n.1 != "queue" || !self.leftover.iter().any(|l| l.0 == n.0.uri));
            if let Some(o) = &self.own { // the player knows of one song at a time; what follows is for VOISIFY to know
                let ours = o.songs.get(o.at + 1).filter(|_| o.queued);
                let mut l: Vec<_> = self.player.next.drain(..).filter(|n| n.1 == "queue" && Some(&n.0.uri) != ours).collect();
                l.extend(o.next());
                self.player.next = l;
            }
            self.fill();
        }
        if let Some(s) = &self.start {
            let uri = self.player.item.as_ref().map(|i| &i.uri);
            if self.player.sounding() && !self.player.waiting && (uri != s.old.as_ref() || self.player.ms() < s.ms + s.begun.elapsed().as_millis() as f64 + 3000.) {
                // neither what was clicked nor what comes right after it (Spotify passes over songs it may not play)
                let other = s.sure && !s.second && !s.play.mixed && uri != s.old.as_ref() && s.play.first.as_ref().zip(self.player.item.as_ref()).is_some_and(|(a, b)| !b.name.is_empty() && a.name != b.name && !s.play.songs.iter().take(4).any(|u| *u == b.uri));
                if other {
                    if s.play.context.ends_with(":collection") { self.no_liked = true; }
                    self.player.expect(s.play.first.clone(), s.ms); // what the player says about the other song is old news from now on
                    self.start.as_mut().unwrap().why = Some("Spotify started another song".into());
                    self.not_heard();
                } else { self.start = None; self.remember(); }
            }
        } else if let Some(k) = self.leftover.iter().position(|l| n.song && self.player.item.as_ref().is_some_and(|i| i.uri == l.0) && l.1.is_none_or(|t| t.elapsed() < Duration::from_secs(3))) {
            self.leftover.remove(k);
            self.engine.tell("skip_next", json!({}));
            self.player.skip();
        } else if n.song {
            let by_hand = self.player.item.as_ref().is_some_and(|i| self.player.next.iter().any(|n| n.1 == "queue" && n.0.uri == i.uri)); // comes in between
            if let Some(k) = self.player.item.as_ref().and_then(|i| self.line.find(&i.uri)) { self.line.at = k; }
            if let Some(o) = self.own.as_mut().filter(|_| !by_hand) { if o.queued { o.at += 1; o.queued = false; } else { self.own = None; } }
            self.remember();
        }
        self.in_order();
        if let Some(m) = n.error { engine::note(&self.engine.log, &format!("voisify: the player says: {m}")); if self.start.as_ref().is_some_and(|s| s.sent.is_some()) { self.start.as_mut().unwrap().why = Some(format!("Spotify’s player: {m}")); self.not_heard(); } }
    }
    /// Brings the screen in line with what is known.
    fn refresh(&mut self) {
        let p = &self.player;
        let mut n = match &p.item {
            Some(i) if p.active || self.start.is_some() || self.remote.is_none() => Now {
                source: Source::Here, item: i.clone(), playing: p.playing.get() || p.waiting, waiting: p.waiting, pos: p.ms(), at: Instant::now(), speed: p.speed(), shuffle: p.shuffle.get(), repeat: p.repeat.get(),
                volume: Some(p.volume.get()), device: String::new(), liked: None, quality: p.quality.clone(), context: p.context.clone() },
            _ => self.remote.clone().unwrap_or_else(Now::blank),
        };
        let same = n.item.uri == self.now.item.uri;
        if same { n.liked = self.now.liked; }
        self.now = n;
        self.tune();
        if !same { self.liked(); }
        #[cfg(debug_assertions)]
        if let Some(d) = std::env::var_os("VOISIFY_TEST_DIR") { // what the screen shows, for the tests
            use std::io::Write;
            let n = &self.now;
            if let Ok(mut f) = std::fs::OpenOptions::new().append(true).create(true).open(std::path::Path::new(&d).join("now.log")) { let _ = writeln!(f, "{}", json!({ "from": format!("{:?}", n.source), "name": n.item.name, "playing": n.playing, "waiting": n.waiting, "ms": n.ms(), "volume": n.volume, "said": self.toast.as_ref().map(|t| &t.0), "t": std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as u64 })); }
        }
        self.follow_cover();
        self.media();
    }
    /// Tells the equalizer what is wanted. Without a curve and at 100 % or less it is out of the way, and the player's sound untouched.
    pub fn tune(&mut self) {
        let curve = self.set.eq_on && self.set.eq != [0; 10];
        let on = self.set.signed_in && !self.set.exclusive && (curve || self.set.boost > 100) && self.now.source != Source::Remote;
        self.sound.set(Wish { on, pid: self.engine.pid.load(SeqCst), bands: if curve { self.set.eq.map(|v| v as f32) } else { [0.; 10] }, boost: self.set.boost as f32 / 100., watch: self.eq_open && self.visible });
    }
    pub fn equalize(&mut self, on: bool) {
        self.set.eq_on = on;
        if on && self.set.exclusive { self.set.exclusive = false; self.start_engine(); self.say("Exclusive sound is off now: it leaves no room for the equalizer."); }
        self.changed();
        self.tune();
    }
    pub fn curve(&mut self, name: &str, c: [i8; 10]) { self.set.eq_name = name.into(); self.set.eq = c; if name.is_empty() { self.set.eq_own = c; } self.equalize(true); }
    pub fn sound_trouble(&self) -> Option<String> { match self.sound.state() { State::Failed(e) => Some(e), _ => None } }
    /// What plays here now, as something that can be started again.
    fn here(&self) -> Option<(Play, f64)> {
        let i = self.player.item.clone()?;
        let ms = self.player.ms();
        if let Some(s) = &self.start { return Some((s.play.clone(), s.ms)); }
        if let Some(o) = &self.own { return Some((Play { songs: o.songs[o.at..].to_vec(), first: Some(i), rest: o.next().map(|n| n.0).filter(|i| !i.name.is_empty()).collect(), ..Default::default() }, ms)); }
        let (context, mixed) = (self.player.context.0.clone(), self.mixed.map_or(self.player.shuffle.get(), |m| m.0));
        let mut songs = vec![i.uri.clone()];
        songs.extend(self.player.next.iter().map(|n| n.0.uri.clone()));
        if context.is_empty() && !mixed { if let Some(n) = self.line.find(&i.uri) { songs = self.line.songs[n..].to_vec(); } } // the player tells only the next few
        if songs.len() == 1 { if let Some((l, _)) = &self.last { if l.songs.first() == Some(&i.uri) { songs = l.songs.clone(); } } }
        Some((Play { context, at: None, songs, first: Some(i), rest: self.player.next.iter().map(|n| n.0.clone()).collect(), mixed }, ms))
    }
    /// The last song survives a restart of VOISIFY.
    pub fn remember(&mut self) {
        if self.player.sounding() && self.start.is_none() {
            if let Some(i) = self.player.item.clone().filter(|i| !i.name.is_empty()) {
                self.api.hear(&i, &self.player.context.0);
                for w in [What::Recent, What::Jump] { if let Some(s) = self.slots.get_mut(&w) { s.at = None; } }
            }
        }
        if let Some(h) = self.here() { if let Ok(b) = serde_json::to_vec(&h) { let _ = std::fs::write(crate::store::dir().join("last.json"), b); } self.last = Some(h); }
    }
    fn recall(&mut self) {
        if !self.set.signed_in { return; }
        self.last = std::fs::read(crate::store::dir().join("last.json")).ok().and_then(|b| serde_json::from_slice(&b).ok());
        if let Some((p, ms)) = self.last.clone() { self.player.show(p.first, ms, &p.context); self.refresh(); }
    }
    /// Songs can come without a name; Spotify's catalogue knows them.
    fn fill(&mut self) {
        let bare = |i: &Item| i.name.is_empty() && i.uri.starts_with("spotify:track:");
        let ids: Vec<String> = self.player.item.iter().chain(self.player.bare.iter()).chain(self.player.next.iter().take(6).map(|n| &n.0)).filter(|i| bare(i)).map(|i| i.id.clone()).collect();
        for id in ids {
            if !self.asked.insert(id.clone()) { continue; }
            self.job(move |api| { let r = api.track(&id).ok(); Box::new(move |a| if let Some(i) = r { a.player.learn(&i); a.refresh(); }) });
        }
    }
    /// Like Spotify's own apps: on start this PC becomes the device, unless music plays elsewhere.
    fn claim(&mut self) {
        if self.claimed { return; }
        self.claimed = true;
        self.job(|api| {
            let elsewhere = api.call("GET", "me/player", &[], None).is_ok_and(|p| p["is_playing"] == true && p["device"]["name"] != engine::NAME);
            Box::new(move |a| { if !elsewhere && a.start.is_none() { a.engine.tell("activate", json!({})); } a.engine.tell("get_state", json!({})); if elsewhere { a.look_at = Some(Instant::now()); } })
        });
    }
    pub fn claimed_again(&mut self) { self.claimed = false; }
    /// Whether the song is liked. Asked once per song and remembered, and only while somebody can see the heart.
    fn liked(&mut self) {
        if self.visible || self.phones.count() > 0 { self.liked_now(); }
    }
    pub fn liked_now(&mut self) {
        let uri = self.now.item.uri.clone();
        if !uri.starts_with("spotify:track:") || !self.set.signed_in { return; }
        if let Some(on) = self.likes.get(&uri) { self.now.liked = Some(*on); return; }
        self.job(move |api| { let r = api.call("GET", "me/library/contains", &[("uris", uri.clone())], None).ok(); Box::new(move |a| if let Some(on) = r.and_then(|v| v[0].as_bool()) { a.like_known(&uri, on); }) });
    }
    fn like_known(&mut self, uri: &str, on: bool) {
        if self.likes.len() > 4000 { self.likes.clear(); }
        self.likes.insert(uri.into(), on);
        if self.now.item.uri == uri { self.now.liked = Some(on); }
        if let Ok(b) = serde_json::to_vec(&self.likes) { let _ = std::fs::write(crate::store::dir().join("likes.json"), b); }
    }
    pub fn known_like(&self, uri: &str) -> Option<bool> { self.likes.get(uri).copied() }
    /// What another device of this account plays: a phone or a console.
    fn look(&mut self) {
        if self.player.active || self.start.is_some() || !self.set.signed_in || !self.visible || !self.focused { return; }
        if !self.claimed && matches!(self.status, Status::Off | Status::Starting) { return; } // the player asks the same thing in a moment
        self.looked = Some(Instant::now());
        self.job(|api| {
            let r = api.call("GET", "me/player", &[("additional_types", "track,episode".into())], None);
            Box::new(move |a| {
                if a.player.active || a.start.is_some() || !a.set.signed_in { return; }
                let wait = match r {
                    Ok(p) => {
                        let ours = p["device"]["name"] == engine::NAME; // Spotify keeps listing a player of ours for a while after it stopped
                        if ours && p["is_playing"] == true { a.engine.tell("get_state", json!({})); }
                        a.remote = Item::parse(&p["item"]).filter(|_| !ours && (p["is_playing"] == true || a.player.item.is_none())).map(|i| {
                            let playing = p["is_playing"] == true;
                            Now { source: Source::Remote, playing, waiting: false, pos: p["progress_ms"].as_f64().unwrap_or(0.), at: Instant::now(), speed: playing as u8 as f64, shuffle: p["shuffle_state"] == true, repeat: crate::player::repeat(&p["repeat_state"]),
                                volume: p["device"]["volume_percent"].as_u64().filter(|_| p["device"]["supports_volume"] != false).map(|v| v as u8), device: p["device"]["name"].as_str().unwrap_or("another device").into(),
                                liked: None, quality: String::new(), item: i, context: (p["context"]["uri"].as_str().unwrap_or("").into(), String::new()) }
                        });
                        a.refresh();
                        let playing = a.now.source == Source::Remote && a.now.playing;
                        let left = if playing { (a.now.item.ms as f64 - a.now.ms()) as u64 + 600 } else { u64::MAX };
                        // every look counts against the key's quota: at the end of a song, and seldom otherwise
                        left.clamp(1000, if playing { 90_000 } else { 600_000 })
                    }
                    Err(e) => { a.failed(&e); if e.quota() { 1_800_000 } else { 60_000 } } // keep the last picture
                };
                if a.look_at.is_none() { a.look_at = Some(Instant::now() + Duration::from_millis(wait)); }
            })
        });
    }
    pub fn seen(&mut self, on: bool) { self.visible = on; self.tune(); if on { self.liked(); if self.looked.is_none_or(|t| t.elapsed() > Duration::from_secs(60)) { self.look_at = Some(Instant::now()); } } else { self.remember(); } }

    /// Someone chose "Listen on VOISIFY" on a Discord profile.
    pub fn linked(&mut self, id: String) {
        if !self.set.signed_in { self.say("Connect Spotify first, then choose the song on Discord again."); return; }
        self.job(move |s| { let t = s.track(&id); Box::new(move |a| match t { Ok(i) => a.play(Play::songs(&[i], 0)), Err(e) => { a.failed(&e); a.say(e.text); } }) });
    }
    /// Everything that starts music goes through here and plays on this PC. The newest click wins.
    pub fn play(&mut self, p: Play) { self.keep_search(); self.begin(p, 0.); }
    fn begin(&mut self, p: Play, ms: f64) {
        if let Some(o) = self.own.take() { self.leave(&o); }
        match &self.status {
            Status::Ready => {}
            Status::Off | Status::NoKey | Status::Pairing => { self.pending = Some((p, ms)); if self.view != View::Player { self.go(View::Player); } return; }
            s => { let t = if let Status::Failed(e) = s { e.clone() } else { "Connecting to the player. Your song starts in a moment.".into() }; self.player.expect(p.first.clone(), ms); self.remote = None; self.pending = Some((p, ms)); self.refresh(); self.say(t); return; }
        }
        let id = self.clicks.fetch_add(1, SeqCst) + 1;
        let old = self.player.item.as_ref().map(|i| i.uri.clone());
        self.player.expect(p.first.clone(), ms);
        if !p.rest.is_empty() { self.player.next = p.rest.iter().map(|i| (i.clone(), "context".to_string())).collect(); }
        self.remote = None;
        if self.player.context.0 != p.context { self.player.context = (if crate::player::is_list(&p.context) { p.context.clone() } else { String::new() }, String::new()); }
        self.line = Line { songs: if p.context.is_empty() { p.songs.clone() } else { vec![] }, at: 0 };
        self.mixed = Some((p.mixed, Instant::now() + Duration::from_secs(15)));
        self.in_order();
        // a whole list from its beginning needs nobody but the player itself, unless it still shuffles
        let second = !p.context.is_empty() && ms == 0. && (p.mixed || !self.player.shuffle.get()) && (p.songs.is_empty() && p.at.is_none() && p.first.is_none() || p.at == Some(0) && !p.mixed && !p.context.ends_with(":collection"));
        self.start = Some(Start { play: p, ms, second: false, sent: None, old, begun: Instant::now(), id, why: None, sure: true });
        if second { self.engine.tell("play", json!({ "uri": self.start.as_ref().unwrap().play.context })); self.start.as_mut().unwrap().sent = Some(Instant::now()); } else { self.by_servers(); }
        self.refresh();
    }
    /// Songs come as they are listed, unless Shuffle was pressed for this list. The player itself carries shuffling along from one list
    /// to the next, and takes it over from the account when it becomes the device.
    fn in_order(&mut self) {
        let Some((mixed, until)) = self.mixed else { return };
        if Instant::now() > until { self.mixed = None; return; }
        if !self.player.active || self.player.shuffle.get() == mixed { return; }
        self.player.shuffle.want(mixed);
        self.engine.tell("set_shuffle", json!({ "enabled": mixed }));
        self.engine.tell("get_queue", json!({ "limit": 30 }));
    }
    fn by_servers(&mut self) {
        let Some(s) = &mut self.start else { return };
        s.sent = None;
        let (p, ms, mine) = (s.play.clone(), s.ms, s.id);
        let (engine, clicks, device) = (self.engine.clone(), self.clicks.clone(), self.device.clone());
        self.job(move |api| {
            let mut body = if p.context.is_empty() { json!({ "uris": p.songs[..p.songs.len().min(BATCH)] }) } else { json!({ "context_uri": p.context }) };
            if !p.context.is_empty() { if let Some(o) = p.at.map(|n| json!({ "position": n })).or_else(|| p.songs.first().map(|u| json!({ "uri": u }))).or_else(|| (!p.mixed && ["spotify:playlist:", "spotify:album:"].iter().any(|k| p.context.starts_with(k))).then(|| json!({ "position": 0 }))) { body["offset"] = o; } }
            if ms > 0. { body["position_ms"] = json!(ms as u64); }
            let (mut why, own) = (None, engine.device()); // an earlier setup can still be listed under the same name
            for i in 0..5u64 {
                if clicks.load(SeqCst) != mine { return Box::new(|_| {}); }
                let known = device.lock().unwrap().clone().or_else(|| own.clone().filter(|_| i == 0)); // the player says itself what Spotify calls it
                let id = match known { Some(d) => Ok(Some(d)), None => api.call("GET", "me/player/devices", &[], None).map(|v| v["devices"].as_array().into_iter().flatten().filter(|d| d["name"] == engine::NAME).max_by_key(|d| (own.as_deref() == d["id"].as_str(), d["is_active"] == true)).and_then(|d| d["id"].as_str()).map(str::to_string)) };
                match id {
                    Ok(Some(d)) => match api.call("PUT", "me/player/play", &[("device_id", d.clone())], Some(body.clone())) {
                        Ok(_) => { *device.lock().unwrap() = Some(d); why = None; break; }
                        Err(e) if e.status == 404 || e.status >= 500 => { *device.lock().unwrap() = None; why = Some(e); } // Spotify's servers need a moment to learn about a new player
                        Err(e) => { why = Some(e); break; }
                    },
                    Ok(None) => why = Some(Error::new(404, "", "Spotify does not see this PC yet.")),
                    Err(e) => { why = Some(e); break; }
                }
                if i == 0 { engine.tell("activate", json!({})); }
                std::thread::sleep(Duration::from_millis(300 + 200 * i));
            }
            Box::new(move |a| {
                if let Some(e) = &why { a.failed(e); if (400..404).contains(&e.status) && p.context.ends_with(":collection") { a.no_liked = true; } }
                let Some(s) = a.start.as_mut().filter(|s| s.id == mine) else { return };
                s.sent = Some(Instant::now());
                if let Some(e) = why { s.why = Some(e.text); a.not_heard(); }
            })
        });
    }
    /// A start brought no sound. Take the other route once; after that, say so.
    fn not_heard(&mut self) {
        let Some(s) = &mut self.start else { return };
        let why = s.why.clone().unwrap_or_else(|| "no answer".into());
        engine::note(&self.engine.log, &format!("voisify: start {} not heard: {why}", if s.second { 2 } else { 1 }));
        if s.second {
            let why = s.why.take();
            self.start = None;
            self.player.give_up();
            self.engine.tell("get_state", json!({}));
            self.say(why.unwrap_or("Spotify did not start this song. It may not be available in your country, or the connection is slow.".into()));
            self.refresh();
            return;
        }
        s.second = true;
        if s.play.songs.is_empty() { self.by_servers(); return; }
        let (songs, rest, ms) = (s.play.songs.clone(), s.play.rest.clone(), s.ms);
        s.sent = Some(Instant::now());
        self.engine.tell("play", json!({ "uri": songs[0] }));
        if ms > 1000. { self.engine.tell("seek", json!({ "position_ms": ms as u64 })); }
        let o = Own { songs, rest, at: 0, queued: false };
        self.player.next = o.next().collect();
        self.own = Some(o);
    }
    /// Hands over the next song shortly before the current one ends. Returns when to look again.
    fn next_own(&mut self) -> Option<Duration> {
        if self.own.is_none() && self.start.is_none() && self.line.songs.len() > BATCH && self.player.context.0.is_empty() && !self.player.shuffle.get() {
            if let Some(n) = self.player.item.as_ref().and_then(|i| self.line.find(&i.uri)) {
                if n + 1 == BATCH { // the last one Spotify was given
                    let rest = self.line.songs[BATCH..].iter().take(99).filter_map(|u| self.slots.values().flat_map(|s| s.page.items.iter()).find(|i| i.uri == *u).cloned()).collect();
                    self.own = Some(Own { songs: self.line.songs.clone(), rest, at: n, queued: false });
                }
            }
        }
        let o = self.own.as_mut().filter(|o| !o.queued && o.at + 1 < o.songs.len())?;
        if !self.player.sounding() || self.start.is_some() { return None; }
        let left = self.player.item.as_ref()?.ms as f64 - self.player.ms() - 9000.;
        if left > 0. { return Some(Duration::from_millis(left as u64 + 20)); }
        o.queued = true;
        self.engine.tell("add_to_queue", json!({ "uri": o.songs[o.at + 1] }));
        None
    }
    /// Go on with the song on the screen, whatever state the player is in.
    fn go_on(&mut self) {
        if let Some((p, ms)) = self.here().or_else(|| self.last.clone()) { self.begin(p, ms); }
    }
    /// Go on with the last song, or bring the music over from another device.
    pub fn resume(&mut self) {
        if let Some(r) = self.remote.take() { let p = Play { context: r.context.0.clone(), at: None, songs: vec![r.item.uri.clone()], first: Some(r.item.clone()), rest: vec![], mixed: r.shuffle }; self.begin(p, r.ms()); return; }
        if self.player.item.is_some() || self.last.is_some() { self.go_on(); return; }
        self.job(|api| { let r = api.load(&What::Recent, 0, false, 0); Box::new(move |a| match r { Ok(p) if !p.items.is_empty() => a.play(Play::songs(&p.items, 0)), Ok(_) => a.say("Pick something to play first."), Err(e) => { a.failed(&e); a.say(e.text); } }) });
    }
    fn on_remote(&mut self, method: &'static str, path: &str, q: Vec<(&'static str, String)>) {
        let path = format!("me/player/{path}");
        self.job(move |api| { let r = api.call(method, &path, &q, None); Box::new(move |a| { if let Err(e) = r { a.failed(&e); a.say(if e.status == 404 { format!("{} no longer answers.", a.now.device) } else { e.text }); } a.look_at = Some(Instant::now() + Duration::from_millis(700)); }) });
    }
    pub fn toggle(&mut self) {
        let play = !self.now.playing;
        match self.now.source {
            Source::None => self.resume(),
            Source::Here if play && (!self.player.active || self.status != Status::Ready) => self.go_on(),
            Source::Here => {
                if !play { self.start = None; self.player.waiting = false; self.pending = None; }
                self.player.toggle(play);
                self.engine.tell(if play { "play" } else { "pause" }, json!({}));
                self.check_at = play.then(|| Instant::now() + Duration::from_millis(2300)); // play must mean sound
                self.remember();
            }
            Source::Remote => { if let Some(r) = &mut self.remote { r.pos = r.ms(); r.at = Instant::now(); r.playing = play; r.speed = play as u8 as f64; } self.on_remote("PUT", if play { "play" } else { "pause" }, vec![]); }
        }
        self.refresh();
    }
    pub fn skip(&mut self, next: bool) {
        match self.now.source {
            Source::Here if !self.player.active => {
                if next { if let Some((mut p, _)) = self.here() { if p.songs.len() > 1 { p.songs.remove(0); p.first = p.rest.iter().find(|i| i.uri == p.songs[0]).cloned(); if p.first.is_some() { p.rest.remove(0); } p.at = None; self.begin(p, 0.); } } } else { self.seek(0.); }
            }
            Source::Here => {
                if let Some(s) = &mut self.start { s.sure = false; }
                let by_hand = next && self.player.next.first().is_some_and(|n| n.1 == "queue");
                let ms = self.player.ms();
                if let Some(o) = self.own.as_mut().filter(|_| !by_hand) {
                    let to = if next { o.at + 1 } else if ms > 3000. || o.at == 0 { o.at } else { o.at - 1 };
                    if next && o.queued { o.at += 1; o.queued = false; } // the player has it already
                    else if to < o.songs.len() { self.begin_own(to); return; }
                }
                if next { self.player.skip(); }
                self.engine.tell(if next { "skip_next" } else { "skip_prev" }, json!({}));
                self.engine.tell("get_queue", json!({ "limit": 30 }));
                self.check_at = Some(Instant::now() + Duration::from_millis(4000));
            }
            Source::Remote => self.on_remote("POST", if next { "next" } else { "previous" }, vec![]),
            _ => {}
        }
        self.refresh();
    }
    /// The next song was lined up already when something else was started. The player cannot take it back, so it is passed over when it comes.
    fn leave(&mut self, o: &Own) { if let Some(u) = o.songs.get(o.at + 1).filter(|_| o.queued) { self.leftover.push((u.clone(), None)); } }
    fn begin_own(&mut self, at: usize) {
        let Some(mut o) = self.own.take() else { return };
        self.leave(&o);
        let id = self.clicks.fetch_add(1, SeqCst) + 1;
        let old = self.player.item.as_ref().map(|i| i.uri.clone());
        let first = o.rest.iter().find(|i| i.uri == o.songs[at]).cloned();
        self.player.expect(first.clone(), 0.);
        self.engine.tell("play", json!({ "uri": o.songs[at] }));
        self.start = Some(Start { play: Play { songs: o.songs[at..].to_vec(), first, rest: o.rest.clone(), ..Default::default() }, ms: 0., second: true, sent: Some(Instant::now()), old, begun: Instant::now(), id, why: None, sure: false });
        (o.at, o.queued) = (at, false);
        self.player.next = o.next().collect();
        self.own = Some(o);
        self.refresh();
    }
    // ---------- other devices ----------
    pub fn show_devices(&mut self) {
        self.devices_open ^= true;
        if self.devices_open && self.devices_at.is_none_or(|t| t.elapsed() > Duration::from_secs(15)) { self.find_devices(); }
    }
    pub fn find_devices(&mut self) {
        self.devices_at = Some(Instant::now());
        self.devices_said = None;
        let own = self.engine.device();
        self.job(move |api| {
            let r = api.call("GET", "me/player/devices", &[], None);
            Box::new(move |a| match r {
                Ok(v) => {
                    let s = |v: &Value| v.as_str().unwrap_or("").to_string();
                    let mut l: Vec<Device> = v["devices"].as_array().into_iter().flatten().filter(|d| d["id"].is_string()).map(|d| Device { id: s(&d["id"]), name: s(&d["name"]), kind: s(&d["type"]).to_lowercase(), active: d["is_active"] == true, ours: own.as_deref() == d["id"].as_str() || own.is_none() && d["name"] == engine::NAME, fixed: d["is_restricted"] == true }).collect();
                    if l.iter().any(|d| d.ours) { l.retain(|d| d.ours || d.name != engine::NAME); } // players of earlier setups
                    l.sort_by_key(|d| (!d.ours, d.name.to_lowercase()));
                    a.devices = l;
                }
                Err(e) => { a.failed(&e); a.devices_said = Some(e.text); }
            })
        });
    }
    /// Moves the music to another device.
    pub fn move_to(&mut self, d: &Device) {
        if d.ours { if self.now.source == Source::Remote { self.resume(); } self.devices_open = false; return; }
        let (id, name, play) = (d.id.clone(), d.name.clone(), self.now.playing);
        for x in &mut self.devices { x.active = x.id == id; }
        self.say(format!("Moving the music to {name}…"));
        self.job(move |api| {
            let r = api.call("PUT", "me/player", &[], Some(json!({ "device_ids": [id], "play": play })));
            Box::new(move |a| {
                match r { Ok(_) => { a.say(format!("Playing on {name}")); a.looked = None; } Err(e) => { a.failed(&e); a.say(if e.status == 404 { format!("{name} does not answer. Open Spotify there and try again.") } else { e.text }); a.devices_at = None; } }
                a.look_at = Some(Instant::now() + Duration::from_millis(900));
            })
        });
    }

    // ---------- lyrics ----------
    /// Gets the words of the current song, while somebody wants to read them.
    pub fn need_words(&mut self) {
        let i = self.now.item.clone();
        if self.now.source == Source::None || !self.set.lyrics || self.words.as_ref().is_some_and(|w| w.0 == i.uri) { return; }
        self.words = Some((i.uri.clone(), Words::Loading));
        self.words_at = Scroll::default();
        self.words_free = None;
        self.job(move |_| {
            let r = crate::lyrics::fetch(&i);
            Box::new(move |a| if a.words.as_ref().is_some_and(|w| w.0 == i.uri) { a.words = Some((i.uri.clone(), match r { Ok(Some(l)) => Words::Here(Rc::new(l)), Ok(None) => Words::None, Err(e) => Words::Failed(e) })); })
        });
    }

    pub fn shuffled(&mut self, p: Play) {
        self.play(Play { mixed: true, ..p });
    }
    /// A list made on the spot from what you listen to. See `Api::mix`.
    pub fn mix(&mut self, n: usize) {
        if self.mixing.is_some() { return; }
        self.mixing = Some(n);
        self.job(move |api| { let r = api.mix(n); Box::new(move |a| { a.mixing = None; match r {
            Ok(l) if l.is_empty() => a.say("There is not enough in your account for this yet."),
            Ok(l) if l[0].owner_id == "ready" => { a.say(format!("Your own songs are not to be had right now. Here is {} by Spotify.", l[0].name)); a.shuffled(Play::all(&l[0])); }
            Ok(l) if l[0].kind != Kind::Track => { a.say(format!("Surprise: {}", l[0].name)); a.shuffled(Play::all(&l[0])); }
            Ok(l) => a.play(Play::songs(&l, 0)),
            Err(e) => { a.failed(&e); a.say(e.text); }
        } }) });
    }
    /// Jumps to a song that is coming up.
    pub fn jump(&mut self, n: usize) {
        let Some((i, source)) = self.player.next.get(n).cloned() else { return };
        if let Some(o) = self.own.as_ref().filter(|_| source == "context") {
            let to = o.at + 1 + self.player.next[..n].iter().filter(|x| x.1 == "context").count();
            if to < o.songs.len() && !(o.queued && to == o.at + 1) { self.begin_own(to); return; }
        }
        let (context, mixed) = (self.player.context.0.clone(), self.mixed.map_or(self.player.shuffle.get(), |m| m.0));
        if source == "context" && self.own.is_none() && n > 2 {
            let songs = match self.line.find(&i.uri).filter(|_| context.is_empty() && !mixed) { Some(k) => self.line.songs[k..].to_vec(), None => self.player.next[n..].iter().map(|x| x.0.uri.clone()).collect() };
            self.begin(Play { context, at: None, songs, first: Some(i), rest: self.player.next[n + 1..].iter().map(|x| x.0.clone()).collect(), mixed }, 0.);
        } else { for _ in 0..=n { self.skip(true); } }
    }
    pub fn enqueue(&mut self, i: &Item) {
        if !i.uri.starts_with("spotify:track:") { return; }
        if self.now.source == Source::Remote { self.on_remote("POST", "queue", vec![("uri", i.uri.clone())]); }
        else if !self.player.active { self.play(Play { songs: vec![i.uri.clone()], first: Some(i.clone()), ..Default::default() }); return; }
        else { self.engine.tell("add_to_queue", json!({ "uri": i.uri })); self.engine.tell("get_queue", json!({ "limit": 30 })); }
        self.say(format!("{} plays next", i.name));
    }
    pub fn seek(&mut self, ms: f64) {
        let ms = ms.max(0.);
        match self.now.source {
            Source::Here if self.start.is_some() => { self.start.as_mut().unwrap().ms = ms; }
            Source::Here => { self.player.seek(ms); self.next_own(); if self.player.active { self.engine.tell("seek", json!({ "position_ms": ms as u64 })); } else { self.player.rest(ms); } }
            Source::Remote => { if let Some(r) = &mut self.remote { r.pos = ms; r.at = Instant::now(); } self.on_remote("PUT", "seek", vec![("position_ms", (ms as u64).to_string())]); }
            _ => {}
        }
        self.refresh();
    }
    pub fn shuffle(&mut self) {
        let on = !self.now.shuffle;
        self.mixed = None;
        match self.now.source { Source::Here => { self.player.shuffle.want(on); self.engine.tell("set_shuffle", json!({ "enabled": on })); self.engine.tell("get_queue", json!({ "limit": 30 })); } Source::Remote => { if let Some(r) = &mut self.remote { r.shuffle = on; } self.on_remote("PUT", "shuffle", vec![("state", on.to_string())]); } _ => {} }
        self.refresh();
    }
    pub fn repeat(&mut self) {
        let r = (self.now.repeat + 1) % 3;
        match self.now.source {
            Source::Here => { self.player.repeat.want(r); let (a, b) = (("set_repeat_track", r == 2), ("set_repeat_context", r == 1)); for (c, on) in if r == 2 { [b, a] } else { [a, b] } { self.engine.tell(c, json!({ "enabled": on })); } }
            Source::Remote => { if let Some(x) = &mut self.remote { x.repeat = r; } self.on_remote("PUT", "repeat", vec![("state", ["off", "context", "track"][r as usize].into())]); }
            _ => {}
        }
        self.refresh();
    }
    /// In percent; more than 100 is what VOISIFY adds to the player's own maximum.
    pub fn level(&self) -> u16 {
        if self.now.source == Source::Remote { return self.now.volume.unwrap_or(self.set.volume) as u16; }
        if self.set.volume >= 100 { self.set.boost.clamp(100, self.most()) } else { self.set.volume as u16 }
    }
    /// The end of the volume line.
    pub fn most(&self) -> u16 { if self.now.source == Source::Remote { 100 } else { self.set.loud.clamp(100, 400) } }
    pub fn volume(&mut self, v: u16) {
        let v = v.min(self.most());
        if v > 0 { self.mute = None; }
        self.volume_seen = Some(Instant::now());
        if self.now.source == Source::Remote { if let Some(r) = &mut self.remote { r.volume = Some(v as u8); } self.now.volume = Some(v as u8); }
        else {
            if v > 100 && self.set.exclusive { self.equalize(self.set.eq_on); self.set.exclusive = false; self.start_engine(); }
            self.set.boost = v.max(100);
            self.set.volume = v.min(100) as u8;
            self.player.volume.want(self.set.volume);
            self.changed();
            self.tune();
        }
        if self.volume_at.is_none() { self.volume_at = Some(Instant::now()); }
    }
    pub fn mute(&mut self) { let v = self.level(); if let Some(m) = self.mute.take() { self.volume(m); } else if v > 0 { self.volume(0); self.mute = Some(v); } }
    fn send_volume(&mut self) {
        let v = self.level().min(100) as u8;
        if self.now.source == Source::Remote { self.on_remote("PUT", "volume", vec![("volume_percent", v.to_string())]); return; }
        if self.volume_sent == Some(v) { return; }
        self.volume_sent = Some(v);
        self.engine.tell("set_volume", json!({ "volume": v }));
    }
    pub fn like(&mut self, uri: String, on: bool) {
        if uri.is_empty() { return; }
        self.like_known(&uri, on);
        if let Some(s) = self.slots.get_mut(&What::Liked) { if self.view != View::Liked { s.at = None; } }
        self.job(move |api| { let r = api.call(if on { "PUT" } else { "DELETE" }, "me/library", &[("uris", uri.clone())], None); Box::new(move |a| if let Err(e) = r { a.like_known(&uri, !on); a.failed(&e); a.say(e.text); }) });
    }
    /// Remembers what a card said, so its page has a head even when Spotify does not answer.
    pub fn meet(&mut self, i: &Item) { if self.known.len() > 400 { self.known.clear(); } self.known.insert(i.uri.clone(), i.clone()); }
    pub fn met(&self, uri: &str) -> Option<Item> { self.known.get(uri).cloned().or_else(|| self.set.pins.iter().find(|p| p.uri == uri).map(|p| Item { kind: Kind::Playlist, id: p.id.clone(), uri: p.uri.clone(), name: p.name.clone(), owner: p.owner.clone(), images: vec![(p.image.clone(), 300)], ..Default::default() })) }
    pub fn pinned(&self, uri: &str) -> bool { self.set.pins.iter().any(|p| p.uri == uri) }
    pub fn pin(&mut self, i: &Item) {
        if self.pinned(&i.uri) { self.set.pins.retain(|p| p.uri != i.uri); self.say(format!("Unpinned {}", i.name)); }
        else { self.set.pins.push(Pin { uri: i.uri.clone(), id: i.id.clone(), name: i.name.clone(), owner: i.owner.clone(), image: i.image(300.).unwrap_or("").into() }); self.say(format!("Pinned {} to Home", i.name)); }
        self.changed();
    }
    /// Black instead of the cover, no movement, pictures let go, and while another window is in use only the clock moves now and then.
    pub fn gaming(&mut self, on: bool, by_game: bool) {
        let before = os::memory();
        self.gaming = on;
        self.by_game = on && by_game;
        os::efficiency_mode(self.saving());
        if on {
            self.since = Some(Instant::now());
            self.drop_faces();
            self.slots.retain(|_, s| s.busy || s.seen.is_some_and(|t| t.elapsed() < Duration::from_secs(2)));
            self.rest_at = Some(Instant::now() + Duration::from_millis(if self.focused { 900 } else { 100 }));
            self.tell_at = (!by_game).then(|| (Instant::now() + Duration::from_millis(1900), before));
        } else {
            self.tell_at = None;
            let long = self.since.take().map_or(0, |t| t.elapsed().as_secs());
            if by_game && long >= 20 { self.say(format!("Gaming Mode was on for {}, while a game or video filled the screen.", if long < 90 { format!("{long} seconds") } else { format!("{} minutes", (long + 30) / 60) })); }
        }
    }
    pub fn focus(&mut self, on: bool) {
        self.focused = on;
        if on { self.back_at = Some(Instant::now()); }
        if on && !self.player.active && self.looked.is_none_or(|t| t.elapsed() > Duration::from_secs(60)) { self.look_at = Some(Instant::now()); }
        if self.gaming { os::efficiency_mode(self.saving()); } if !on { self.rest_at = Some(Instant::now() + Duration::from_secs(if self.gaming { 1 } else { 20 })); } }
    pub fn fullscreen(&mut self, on: bool) { if self.set.auto_gaming && (if on { !self.gaming } else { self.by_game }) { self.gaming(on, true); } }
    /// How long Gaming Mode has been on.
    pub fn gaming_for(&self) -> Option<Duration> { self.since.filter(|_| self.gaming).map(|t| t.elapsed()) }

    /// Enough to find out from a distance why something does not work. No keys, no account data.
    pub fn report(&self) -> String { format!("VOISIFY {} {}\nrequests in the last hour: {}, refused until: {}\nplayer: {:?}\nlast network error: {}\n{}", env!("CARGO_PKG_VERSION"), std::env::consts::OS, self.api.busy(), self.api.refused().map_or("-".into(), crate::spotify::clock), self.status, crate::spotify::NETWORK.lock().unwrap(), self.engine.log.lock().unwrap().iter().cloned().collect::<Vec<_>>().join("\n")) }
    fn media(&mut self) { crate::media::show(&self.now); }
}
impl Search { pub fn new() -> Self { Search { text: String::new(), at: 0, sent: String::new(), when: None, enter: false, pick: None, added: vec![] } } }

