//! The iPhone as a remote control. It finds this PC through a code shown in Settings, in the own network and without a server in between.
//!
//! The code holds a secret made here. The secret itself never goes over the network: both sides mix it with a random number from each of them
//! into two keys for this one connection, and seal every message with those (ChaCha20-Poly1305). Whoever does not know the secret can neither
//! read along nor press a button, and a recorded button press is worth nothing.
//!
//! One message: its length (4 bytes, highest first), then the sealed JSON. The iPhone's side is ios/Core/Wire.swift.
use crate::{app::{App, Play, Source}, color::Pal, engine::Status, spotify::{self, Item, Kind, Page, What}};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD as B64, Engine as _};
use chacha20poly1305::{aead::Aead, ChaCha20Poly1305, KeyInit};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{collections::HashMap, io::{Read, Write}, net::{IpAddr, Shutdown, TcpListener, TcpStream, ToSocketAddrs, UdpSocket}, rc::Rc, sync::{atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering::SeqCst}, mpsc::{channel, Sender}, Arc, Mutex}, time::{Duration, Instant}};

fn port() -> u16 { if cfg!(debug_assertions) { if let Some(p) = std::env::var("VOISIFY_TEST_PHONE").ok().and_then(|p| p.parse().ok()) { return p; } } 43129 }
const HELLO: &[u8; 8] = b"VOISIFY1";
const MOST: usize = 8; // connections at a time

/// One direction of a connection. Both sides count the messages, so none can be left out, repeated or swapped.
struct Seal { key: ChaCha20Poly1305, n: u64 }
impl Seal {
    fn new(to: &str, secret: &[u8], phone: &[u8], pc: &[u8]) -> Seal {
        let key = Sha256::new().chain_update(to).chain_update(secret).chain_update(phone).chain_update(pc).finalize();
        Seal { key: ChaCha20Poly1305::new(&key), n: 0 }
    }
    fn nonce(&mut self) -> chacha20poly1305::Nonce { let mut b = [0; 12]; b[4..].copy_from_slice(&self.n.to_be_bytes()); self.n += 1; b.into() }
    fn close(&mut self, plain: &[u8]) -> Vec<u8> { let n = self.nonce(); let c = self.key.encrypt(&n, plain).expect("too long"); [&(c.len() as u32).to_be_bytes()[..], &c].concat() }
    fn open(&mut self, sealed: &[u8]) -> Option<Vec<u8>> { let n = self.nonce(); self.key.decrypt(&n, sealed).ok() }
    fn read(&mut self, s: &mut TcpStream) -> Option<Value> {
        let mut l = [0; 4];
        s.read_exact(&mut l).ok()?;
        let l = u32::from_be_bytes(l) as usize;
        if !(16..=16 << 10).contains(&l) { return None; } // an iPhone only ever sends short commands
        let mut b = vec![0; l];
        s.read_exact(&mut b).ok()?;
        serde_json::from_slice(&self.open(&b)?).ok()
    }
}

type Lines = Arc<Mutex<HashMap<u64, Sender<Vec<u8>>>>>;
struct Server { lines: Lines, stop: Arc<AtomicBool>, thread: Option<std::thread::JoinHandle<()>> }
impl Server {
    /// `emit` gets what the phones say, each by its number, and `None` when one has gone.
    fn start(secret: &str, emit: impl Fn(u64, Option<Value>) + Send + Sync + 'static) -> Result<Server, String> {
        let secret = B64.decode(secret).map_err(|e| e.to_string())?;
        let l = TcpListener::bind(("0.0.0.0", port())).map_err(|e| format!("Another program uses port {}: {e}", port()))?;
        let (lines, stop) = (Lines::default(), Arc::new(AtomicBool::new(false)));
        let (all, end) = (lines.clone(), stop.clone());
        let (emit, count) = (Arc::new(emit), Arc::new(AtomicUsize::new(0)));
        static ID: AtomicU64 = AtomicU64::new(0);
        let thread = std::thread::spawn(move || for s in l.incoming() {
            if end.load(SeqCst) { return; }
            let Ok(s) = s else { std::thread::sleep(Duration::from_millis(200)); continue };
            if count.fetch_add(1, SeqCst) >= MOST { count.fetch_sub(1, SeqCst); continue; }
            let (id, secret, all, end, emit, count) = (ID.fetch_add(1, SeqCst), secret.clone(), all.clone(), end.clone(), emit.clone(), count.clone());
            let _ = std::thread::Builder::new().stack_size(256 << 10).spawn(move || { serve(s, id, &secret, &all, &end, &*emit); count.fetch_sub(1, SeqCst); });
        });
        Ok(Server { lines, stop, thread: Some(thread) })
    }
    fn tell(&self, id: u64, v: &Value) { if let Some(l) = self.lines.lock().unwrap().get(&id) { let _ = l.send(v.to_string().into_bytes()); } }
    fn all(&self, v: &Value) { let t = v.to_string().into_bytes(); for l in self.lines.lock().unwrap().values() { let _ = l.send(t.clone()); } }
}
impl Drop for Server {
    fn drop(&mut self) {
        self.stop.store(true, SeqCst);
        self.lines.lock().unwrap().clear(); // ends the writers, and they end their connections
        let _ = TcpStream::connect_timeout(&([127, 0, 0, 1], port()).into(), Duration::from_secs(1)); // wakes the thread that waits for the next phone
        if let Some(t) = self.thread.take() { let _ = t.join(); }
    }
}
fn serve(mut s: TcpStream, id: u64, secret: &[u8], lines: &Lines, end: &AtomicBool, emit: &dyn Fn(u64, Option<Value>)) {
    let hello = |s: &mut TcpStream| -> Option<(Seal, Seal, Value)> {
        s.set_read_timeout(Some(Duration::from_secs(5))).ok()?;
        s.set_write_timeout(Some(Duration::from_secs(5))).ok()?;
        s.set_nodelay(true).ok()?;
        let (mut a, mut b) = ([0; 24], [0; 16]);
        s.read_exact(&mut a).ok()?;
        if a[..8] != HELLO[..] { return None; }
        getrandom::fill(&mut b).ok()?;
        s.write_all(&b).ok()?;
        let (mut from, to) = (Seal::new("to pc", secret, &a[8..], &b), Seal::new("to phone", secret, &a[8..], &b));
        let first = from.read(s)?; // nobody without the secret gets past this
        s.set_read_timeout(Some(Duration::from_secs(40))).ok()?; // it says something every few seconds while it is on
        Some((from, to, first))
    };
    let (Some((mut from, mut to, first)), Ok(mut out)) = (hello(&mut s), s.try_clone()) else { return };
    let (tx, rx) = channel::<Vec<u8>>();
    { let mut l = lines.lock().unwrap(); if end.load(SeqCst) { return; } l.insert(id, tx); }
    let writer = std::thread::Builder::new().stack_size(256 << 10).spawn(move || { for t in rx { if out.write_all(&to.close(&t)).is_err() { break; } } let _ = out.shutdown(Shutdown::Both); });
    emit(id, Some(first));
    while let Some(v) = from.read(&mut s) {
        if v["do"] != "ping" { emit(id, Some(v)); continue; }
        if let Some(l) = lines.lock().unwrap().get(&id) { let _ = l.send(b"{}".to_vec()); } // answered here: nothing of VOISIFY has to wake up for it
    }
    lines.lock().unwrap().remove(&id);
    let _ = s.shutdown(Shutdown::Both);
    if let Ok(w) = writer { let _ = w.join(); }
    emit(id, None);
}

/// Where this PC can be reached: the way out to the internet first, then every other address, then its name.
fn addresses() -> Vec<String> {
    let name = std::env::var("COMPUTERNAME").unwrap_or_default();
    let out = UdpSocket::bind("0.0.0.0:0").and_then(|s| { s.connect("1.1.1.1:53")?; s.local_addr() }).map(|a| a.ip()); // sends nothing, only asks which way it would go
    let mut v: Vec<String> = vec![];
    for a in out.into_iter().chain((name.as_str(), 0).to_socket_addrs().into_iter().flatten().map(|a| a.ip())) {
        if let IpAddr::V4(a) = a { if !a.is_loopback() && !a.is_link_local() && !a.is_unspecified() && !v.contains(&a.to_string()) { v.push(a.to_string()); } }
    }
    v.truncate(5);
    if !name.is_empty() { v.push(format!("{}.local", name.to_lowercase())); } // Windows answers to this, and it stays when the address changes
    v
}

/// What one iPhone has open, and what it was told about it.
#[derive(Default)]
struct Open { key: String, name: String, mark: Option<Mark>, sent: Vec<String>, more: bool }
type Mark = (Option<Instant>, bool, usize, Option<(u8, bool)>);
#[derive(Default)]
pub struct Phones { server: Option<Server>, pub trouble: Option<String>, open: HashMap<u64, Open>, state: Value, at: Option<(f64, Instant)>, next: Vec<String>, said: Option<Instant>, code: Option<(Vec<String>, Rc<qrcodegen::QrCode>)>, asked: Option<Instant> }
impl Phones {
    pub fn count(&self) -> usize { self.open.len() }
    fn tell(&self, id: u64, v: Value) { if let Some(s) = &self.server { s.tell(id, &v); } }
    fn all(&self, v: Value) { if let Some(s) = &self.server { s.all(&v); } }
}

fn row(i: &Item) -> Value {
    let kind = match i.kind { Kind::Track => "track", Kind::Album => "album", Kind::Playlist => "playlist", Kind::Artist => "artist" };
    json!({ "uri": i.uri, "name": i.name, "by": if i.kind == Kind::Playlist { i.owner.clone() } else { i.by() }, "cover": i.image(150.), "ms": i.ms, "kind": kind, "total": i.total.filter(|n| *n > 0) })
}
/// "playlists", "liked", "search:…" or the address of a playlist, an album or an artist.
fn what(key: &str, name: &str) -> Option<What> {
    if let Some(q) = key.strip_prefix("search:") { let q = q.trim(); return (q.chars().count() > 1).then(|| What::Search(q.chars().take(200).collect(), 10)); }
    match key { "playlists" => return Some(What::Playlists), "liked" => return Some(What::Liked), _ => {} }
    let (kind, id) = key.strip_prefix("spotify:")?.split_once(':')?;
    if id.is_empty() || id.len() > 64 || !id.bytes().all(|b| b.is_ascii_alphanumeric()) { return None; }
    Some(match kind { "playlist" => What::Playlist(id.into()), "album" => What::Album(id.into()), "artist" => What::ArtistSongs(id.into(), name.into()), _ => return None })
}

impl App {
    pub fn phone_switch(&mut self, on: bool) {
        self.set.phone = if on { let mut b = [0; 32]; getrandom::fill(&mut b).expect("no randomness"); B64.encode(b) } else { String::new() };
        self.changed();
        self.phone_start();
    }
    pub fn phone_start(&mut self) {
        self.phones = Phones::default(); // the old one has to let go of the port first
        if self.set.phone.is_empty() { return; }
        let hear = self.sender();
        match Server::start(&self.set.phone, move |id, v| hear(Box::new(move |a| a.phone_says(id, v)))) { Ok(s) => self.phones.server = Some(s), Err(e) => self.phones.trouble = Some(e) }
    }
    /// The code for the iPhone's camera. Addresses can change, so they are looked up again while it is on the screen.
    pub fn phone_code(&mut self) -> Option<Rc<qrcodegen::QrCode>> {
        if self.phones.asked.is_none_or(|t| t.elapsed() > Duration::from_secs(10)) {
            self.phones.asked = Some(Instant::now());
            self.job(|_| { let l = addresses(); Box::new(move |a| if a.phones.code.as_ref().is_none_or(|c| c.0 != l) {
                // a screen has no scratches: larger dots help a camera more than spare ones
                let t = format!("voisify://pair?k={}&p={}&a={}", a.set.phone, port(), l.join(","));
                a.phones.code = qrcodegen::QrCode::encode_text(&t, qrcodegen::QrCodeEcc::Low).ok().map(|q| (l, Rc::new(q)));
            }) });
        }
        self.phones.code.as_ref().map(|c| c.1.clone())
    }
    fn phone_says(&mut self, id: u64, v: Option<Value>) {
        if self.phones.server.is_none() { return; } // switched off meanwhile
        let Some(v) = v else { self.phones.open.remove(&id); return };
        if !self.phones.open.contains_key(&id) {
            self.phones.open.insert(id, Open::default());
            (self.phones.state, self.phones.next, self.phones.said) = (Value::Null, vec!["?".into()], self.toast.as_ref().map(|t| t.1)); // everything is told once more
            self.job(move |_| { let l = addresses(); Box::new(move |a| a.phones.tell(id, json!({ "addresses": l }))) });
            self.liked_now();
        }
        let s = |k: &str| v[k].as_str().unwrap_or("");
        let n = v["n"].as_u64().map(|n| n as usize);
        match s("do") {
            "toggle" => self.toggle(),
            "next" => self.skip(true),
            "previous" => self.skip(false),
            "seek" => self.seek(v["ms"].as_f64().unwrap_or(0.)),
            "volume" => self.volume(v["to"].as_u64().unwrap_or(0).min(400) as u16),
            "shuffle" => self.shuffle(),
            "repeat" => self.repeat(),
            "like" => self.like(s("uri").into(), v["on"] == true),
            "add" => self.enqueue(&Item { uri: s("uri").into(), name: s("name").into(), ..Default::default() }),
            "jump" => if let Some(n) = n.filter(|n| self.player.next.get(*n).is_some_and(|i| i.0.uri == s("uri"))) { self.jump(n); }, // not if the list has moved on
            "open" => {
                self.phones.open.insert(id, Open { key: s("list").into(), name: s("name").into(), ..Default::default() });
                if let Some(w) = what(s("list"), s("name")) { if self.slots.get(&w).is_some_and(|s| s.at.is_some() && !s.busy) { self.check(&w); } }
            }
            "more" => if let Some(o) = self.phones.open.get_mut(&id) { o.more = true; },
            "again" => if let Some(w) = self.phones.open.get(&id).and_then(|o| what(&o.key, &o.name)) { self.renew(&w); },
            "play" => self.phone_play(s("list"), s("name"), n.map(|n| (n, s("uri"))), v["mixed"] == true),
            _ => self.phones.tell(id, json!({})), // still there
        }
    }
    /// The same as the buttons and rows of the page on the PC.
    fn phone_play(&mut self, key: &str, name: &str, at: Option<(usize, &str)>, mixed: bool) {
        let Some(w) = what(key, name) else { return };
        let page = self.slots.get(&w).map(|s| s.page.clone()).unwrap_or_default();
        let order = self.phone_order(key, &page);
        let whole = Play::all(&Item { uri: key.into(), ..Default::default() });
        let (n, uri) = match at {
            None if w == What::Liked && (mixed || page.items.is_empty()) => { self.mix(2); return; }
            None if mixed => { self.shuffled(whole); return; }
            None if key.starts_with("spotify:") && (order.is_none() || page.items.is_empty()) => { self.play(whole); return; }
            None => (0, ""),
            Some(a) => a,
        };
        let of = |n: usize| page.items.get(order.as_ref().map_or(Some(n), |o| o.get(n).map(|n| *n as usize))?);
        let is = |n: usize| of(n).is_some_and(|i| uri.is_empty() || i.uri == uri);
        let Some(n) = Some(n).filter(|n| is(*n)).or_else(|| (0..page.items.len()).find(|n| is(*n))) else { return }; // songs may have been added above it meanwhile
        let Some(i) = of(n).cloned() else { return };
        if i.kind != Kind::Track { self.play(Play::all(&i)); return; }
        if let What::Search(..) = w { let l: Vec<Item> = page.items.iter().skip(n).filter(|i| i.kind == Kind::Track).cloned().collect(); self.play(Play::songs(&l, 0)); return; }
        let context = match w { What::Liked => self.liked_list(), What::ArtistSongs(..) => None, _ => Some(key.to_string()) };
        self.play(Play::listed(context.as_deref(), &page.items, order.as_ref().map(|o| &o[..]), n));
    }
    fn phone_order(&self, key: &str, page: &Page) -> Option<Vec<u32>> { self.sort_of(key).map(|(by, down)| spotify::order(&page.items, by, down)) }

    /// Tells the iPhones what has changed. Returns when to be called again, if that is soon.
    pub fn phone_tick(&mut self) -> Option<Duration> {
        if self.phones.open.is_empty() { return None; }
        let n = &self.now;
        let hex = |c: egui::Color32| u32::from_be_bytes([0, c.r(), c.g(), c.b()]);
        let p = Pal::new(self.aim(), true);
        let trouble = if !self.set.signed_in { "Connect Spotify in VOISIFY on your PC first." } else { match &self.status {
            Status::Ready => "", Status::Failed(e) => e, Status::Fetching(_) | Status::Starting => "The player on your PC is starting…", _ => "Finish setting up the player in VOISIFY on your PC.",
        } };
        let state = json!({
            "uri": n.item.uri, "name": n.item.name, "by": n.item.by(), "album": n.item.album.0, "cover": n.item.image(640.), "ms": n.item.ms, "on": n.source != Source::None, "playing": n.playing, "waiting": n.waiting,
            "shuffle": n.shuffle, "repeat": n.repeat, "volume": self.level(), "most": self.most(), "liked": n.liked, "quality": n.quality, "device": n.device, "trouble": trouble, "colors": [hex(p.bg), hex(p.deep), hex(p.electric), hex(p.lavender)],
        });
        let ms = n.ms();
        let off = self.phones.at.is_none_or(|(was, t)| (was + if n.playing && !n.waiting { t.elapsed().as_secs_f64() * 1000. } else { 0. } - ms).abs() > 1200.);
        if off || state != self.phones.state {
            self.phones.at = Some((ms, Instant::now()));
            let mut now = state.clone();
            now["at"] = json!(ms as u64);
            self.phones.all(json!({ "now": now }));
            self.phones.state = state;
        }
        if !self.player.next.iter().map(|i| &i.0.uri).eq(self.phones.next.iter()) {
            self.phones.next = self.player.next.iter().map(|i| i.0.uri.clone()).collect();
            self.phones.all(json!({ "next": self.player.next.iter().map(|i| row(&i.0)).collect::<Vec<_>>() }));
        }
        if let Some((t, at)) = &self.toast { if self.phones.said != Some(*at) { self.phones.all(json!({ "said": t })); self.phones.said = Some(*at); } }
        let mut soon = None;
        let open: Vec<_> = self.phones.open.iter().filter_map(|(id, o)| Some((*id, o.key.clone(), what(&o.key, &o.name)?, o.more))).collect();
        for (id, key, w, more) in open {
            let page = self.need(&w, 60);
            let sort = self.sort_of(&key);
            if page.next.is_some() && (sort.is_some() || more) { self.more(&w); soon = Some(Duration::from_secs(1)); }
            let slot = &self.slots[&w];
            let mark = (slot.at, slot.busy, page.items.len(), sort);
            if self.phones.open[&id].mark == Some(mark) { continue; }
            let part = sort.is_some() && page.next.is_some() && slot.error.is_none(); // a sorted list is shown once all of it is there
            let order = self.phone_order(&key, &page);
            let rows: Vec<&Item> = if part { vec![] } else { match &order { Some(o) => o.iter().map(|n| &page.items[*n as usize]).collect(), None => page.items.iter().collect() } };
            let hidden = page.total == Some(u32::MAX);
            let error = if hidden { Some("Spotify does not let other apps list the songs in this playlist. Play still works.".to_string()) } else { slot.error.clone() };
            let (busy, count) = (slot.busy, page.total.filter(|_| !hidden));
            let o = self.phones.open.get_mut(&id).unwrap();
            if busy || page.next.is_none() { o.more = false; }
            let uris: Vec<String> = rows.iter().map(|i| i.uri.clone()).collect();
            let from = if uris.starts_with(&o.sent) { o.sent.len() } else { 0 }; // of a list that has only grown the rest is enough
            (o.mark, o.sent) = (Some(mark), uris);
            self.phones.tell(id, json!({ "list": key, "from": from, "rows": rows[from..].iter().map(|i| row(i)).collect::<Vec<_>>(), "head": page.head.as_ref().map(row), "total": count,
                "more": page.next.is_some() && sort.is_none(), "busy": busy || part, "error": error, "note": page.note, "sorted": sort.map(|s| spotify::SORTS[s.0 as usize]) }));
        }
        soon
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// The same numbers as in ios/Check: both sides have to come to the same bytes.
    #[test]
    fn seals() {
        let (secret, a, b) = ([7u8; 32], [1u8; 16], [2u8; 16]);
        let mut s = Seal::new("to pc", &secret, &a, &b);
        let (x, y) = (s.close(b"{}"), s.close(b"{}"));
        assert_eq!((x.iter().map(|b| format!("{b:02x}")).collect::<String>(), y.iter().map(|b| format!("{b:02x}")).collect::<String>()), ("000000125c25e3500f4f0e59c7dc8ea54ac7587d52b4".into(), "00000012d5158e7d8b3c91b4d8860d281b969f7fae1b".into()));
        let mut o = Seal::new("to pc", &secret, &a, &b);
        assert_eq!(o.open(&x[4..]).as_deref(), Some(&b"{}"[..]));
        assert_eq!(o.open(&x[4..]), None, "the same one again");
        assert_eq!(Seal::new("to phone", &secret, &a, &b).open(&x[4..]), None, "sent back to where it came from");
    }
    #[test]
    fn lists() {
        assert_eq!(what("spotify:playlist:abc1", ""), Some(What::Playlist("abc1".into())));
        assert_eq!(what("spotify:artist:9", "Kai"), Some(What::ArtistSongs("9".into(), "Kai".into())));
        assert_eq!(what("search: violet ", ""), Some(What::Search("violet".into(), 10)));
        for bad in ["", "search:v", "spotify:playlist:", "spotify:playlist:../me", "spotify:user:x:collection", "me"] { assert_eq!(what(bad, ""), None, "{bad}"); }
    }
}
