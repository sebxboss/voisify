//! The sound: Spotify's own headless player, Soloist, run in the background without a window and driven over a local socket.
//! Its licence does not allow passing it on, so VOISIFY fetches it from Spotify on this PC. Builds stop working after 90 days;
//! a fresh one is fetched well before that.
//!
//! The music must outlive every hiccup in here: a lost connection is made anew while Soloist plays on, and only a Soloist that
//! ended or no longer answers is started again.
use crate::{os, spotify::agent, store};
use serde_json::{json, Value};
use std::{
    collections::VecDeque, fs, io::{BufRead, BufReader, Read, Write}, net::TcpStream, path::PathBuf, process::{Child, Command, Stdio},
    sync::{atomic::{AtomicU32, Ordering::Relaxed}, mpsc::{channel, Receiver, RecvTimeoutError, Sender}, Arc, Mutex}, time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

const FROM: &str = if cfg!(windows) { "https://soloist-builds.spotifycdn.com/soloist_release_windows_x86_64.zip" } else { "https://soloist-builds.spotifycdn.com/soloist_release_x86_64.tar.gz" };
pub const NAME: &str = "VOISIFY"; // what Spotify lists this player as

#[derive(Clone, PartialEq, Debug)]
pub enum Status { Off, NoKey, Fetching(u8), Starting, Pairing, Ready, Failed(String) }
pub enum Event { Status(Status), Message(Value) }
#[derive(Clone, PartialEq)]
pub struct Options { pub volume: u8, pub normalize: String, pub exclusive: bool }
pub enum Order { Start(Options), Key(String), Send(Value), Unpair, Rest, Again, Gone(u64), Heard(u64, Value) }

pub type Log = Arc<Mutex<VecDeque<String>>>;
#[derive(Clone)]
pub struct Engine { tx: Sender<Order>, pub log: Log, pub pid: Arc<AtomicU32> } // pid: the running player, 0 for none
impl Engine {
    pub fn new(emit: impl Fn(Event) + Send + 'static) -> Self {
        let (tx, rx) = channel();
        // the end of the last run's log is worth keeping: people report a problem after a restart
        let old = fs::read_to_string(log_file()).unwrap_or_default();
        let mut old: VecDeque<String> = old.lines().rev().take(60).map(str::to_string).collect::<Vec<_>>().into_iter().rev().collect();
        if !old.is_empty() { old.push_back("----".into()); }
        let _ = fs::write(log_file(), old.iter().map(|l| format!("{l}\n")).collect::<String>());
        let log = Arc::new(Mutex::new(old));
        let pid = Arc::new(AtomicU32::new(0));
        let e = Engine { tx: tx.clone(), log: log.clone(), pid: pid.clone() };
        std::thread::spawn(move || Runner { rx, tx, log, pid, emit: Box::new(emit), opt: None, child: None, out: None, run: 0, fails: 0, status: Status::Off, heard: Instant::now(), asked: Instant::now(), since: Instant::now(), lost: 0 }.main());
        e
    }
    /// The id Spotify knows this player by, as Soloist said it at its start.
    pub fn device(&self) -> Option<String> { self.log.lock().unwrap().iter().rev().find_map(|l| Some(l.split_once("device_id=")?.1.split_whitespace().next()?.to_string())) }
    pub fn order(&self, o: Order) { let _ = self.tx.send(o); }
    pub fn tell(&self, command: &str, more: Value) {
        let mut v = json!({ "type": "command", "command": command });
        if let (Some(a), Some(b)) = (v.as_object_mut(), more.as_object()) { a.extend(b.clone()); }
        self.order(Order::Send(v));
    }
}

fn home() -> PathBuf { store::dir().join("soloist") }
fn log_file() -> PathBuf { store::dir().join("player.log") }
fn exe() -> PathBuf {
    if cfg!(debug_assertions) { if let Some(p) = std::env::var_os("VOISIFY_TEST_SOLOIST") { return p.into(); } }
    home().join(if cfg!(windows) { "soloist.exe" } else { "soloist" })
}
/// Left behind once this PC has met the account. From then on "not logged in" means "not yet", for a while.
fn met() -> PathBuf { home().join("paired") }

pub fn beat() -> Duration { Duration::from_millis(if cfg!(debug_assertions) { std::env::var("VOISIFY_TEST_BEAT").ok().and_then(|b| b.parse().ok()).unwrap_or(10_000) } else { 10_000 }) }

struct Runner {
    rx: Receiver<Order>, tx: Sender<Order>, log: Log, pid: Arc<AtomicU32>, emit: Box<dyn Fn(Event) + Send>,
    opt: Option<Options>, child: Option<Child>, out: Option<Arc<TcpStream>>, run: u64, fails: u32, status: Status,
    heard: Instant, asked: Instant, since: Instant, lost: u32,
}
impl Runner {
    fn say(&mut self, s: Status) {
        if s == self.status { return; }
        if !matches!(s, Status::Fetching(_)) { note(&self.log, &format!("voisify: {s:?}")); }
        self.status = s.clone();
        (self.emit)(Event::Status(s));
    }

    fn main(mut self) {
        let mut again: Option<Instant> = None;
        loop {
            let wait = again.map_or(beat() / 6, |t| t.saturating_duration_since(Instant::now()).min(beat() / 6));
            let order = match self.rx.recv_timeout(wait) { Ok(o) => Some(o), Err(RecvTimeoutError::Timeout) => None, Err(_) => return };
            if again.is_some_and(|t| t <= Instant::now()) { again = self.start(); }
            match order {
                None => {}
                Some(Order::Again) => again = self.start(),
                Some(Order::Start(o)) => { if self.opt.as_ref() != Some(&o) || (self.child.is_none() && again.is_none()) { self.opt = Some(o); self.fails = 0; again = self.start(); } }
                Some(Order::Key(k)) => {
                    self.stop();
                    match save_key(&k, &self.log) { Ok(()) => { self.fails = 0; again = self.start(); } Err(e) => self.say(Status::Failed(e)) }
                }
                Some(Order::Unpair) => {
                    self.stop();
                    let _ = fs::remove_dir_all(home().join("data"));
                    let _ = fs::remove_file(home().join("key-saved"));
                    let _ = fs::remove_file(met());
                    self.say(Status::NoKey);
                    again = None;
                }
                Some(Order::Rest) => { self.stop(); self.opt = None; again = None; self.status = Status::Off; }
                Some(Order::Send(v)) => {
                    if v["command"] == "set_volume" { if let (Some(o), Some(n)) = (&mut self.opt, v["volume"].as_u64()) { o.volume = n as u8; } } // so a new start is not louder
                    if let Some(o) = &self.out { let _ = send(o, 1, v.to_string().as_bytes()); }
                }
                Some(Order::Heard(run, v)) if run == self.run => {
                    self.heard = Instant::now();
                    if v["type"] == "auth_state" {
                        self.lost = 0;
                        if v["logged_in"] == true { self.fails = 0; if !met().exists() { let _ = fs::write(met(), ""); } self.say(Status::Ready); }
                        // right after the start, and while the internet is away, a player that knows its account says "not logged in" too
                        else if self.since.elapsed() > if met().exists() { Duration::from_secs(40) } else { beat() / 3 } { self.say(Status::Pairing); }
                    }
                    (self.emit)(Event::Message(v));
                }
                Some(Order::Gone(run)) if run == self.run => { if let Some(t) = self.gone() { again = Some(t); } }
                _ => {}
            }
            if again.is_none() { if let Some(t) = self.beat() { again = Some(t); } }
        }
    }
    /// The connection is lost. Soloist itself usually still plays, so knock again before anything else.
    fn gone(&mut self) -> Option<Instant> {
        self.out = None;
        std::thread::sleep(Duration::from_millis(150));
        if self.ended().is_none() && self.lost < 5 {
            self.lost += 1;
            note(&self.log, &format!("voisify: connection lost, trying again ({})", self.lost));
            if self.connect(Duration::from_secs(3)) { return None; }
        }
        Some(self.ended_after())
    }
    fn ended(&mut self) -> Option<i32> { self.child.as_mut().and_then(|c| c.try_wait().ok().flatten()).map(|s| s.code().unwrap_or(-1)) }
    /// Soloist is over (or does not answer). Says when to start it again.
    fn ended_after(&mut self) -> Instant {
        let code = self.ended();
        note(&self.log, &format!("voisify: the player ended, code {code:?}, after {} s", self.since.elapsed().as_secs()));
        self.stop();
        if code == Some(10) { let _ = fs::remove_file(exe_age()); } // this build has expired: fetch a new one
        let last = self.log.lock().unwrap().iter().rev().find(|l| !l.contains("voisify: ")).cloned().unwrap_or_default();
        if last.contains("API key") { let _ = fs::remove_file(home().join("key-saved")); self.say(Status::NoKey); return Instant::now() + Duration::from_secs(86400); }
        if self.since.elapsed() > Duration::from_secs(60) { self.fails = 0; } // it ran well before
        self.fails += 1;
        if self.fails > 2 && code != Some(10) { self.say(Status::Failed(format!("Spotify’s player stopped. {}", last.split_once(": ").map_or(last.as_str(), |l| l.1)))); } else { self.say(Status::Starting); }
        Instant::now() + Duration::from_millis([200, 1000, 5000, 15000, 30000][(self.fails as usize - 1).min(4)])
    }
    /// Every few seconds: is Soloist still there, and does it answer?
    fn beat(&mut self) -> Option<Instant> {
        self.child.as_ref()?;
        if self.ended().is_some() { return Some(self.ended_after()); }
        if self.asked.elapsed() >= if self.status == Status::Starting { beat() / 6 } else { beat() } {
            self.asked = Instant::now();
            if let Some(o) = &self.out { let _ = send(o, 1, br#"{"type":"command","command":"get_auth_state"}"#); }
        }
        if self.heard.elapsed() > beat() * 3 {
            note(&self.log, "voisify: no answer from the player");
            self.heard = Instant::now();
            self.run += 1; // whatever the old connection still says is no longer listened to
            return self.gone();
        }
        None
    }
    fn stop(&mut self) {
        self.run += 1;
        self.pid.store(0, Relaxed);
        if let Some(o) = self.out.take() { let _ = o.shutdown(std::net::Shutdown::Both); }
        if let Some(mut c) = self.child.take() { let _ = c.kill(); let _ = c.wait(); }
        let _ = fs::remove_file(home().join("data/ws.port"));
    }
    /// Returns when to try again, if it did not work.
    fn start(&mut self) -> Option<Instant> {
        self.stop();
        let o = self.opt.clone()?;
        if !home().join("key-saved").exists() { self.say(Status::NoKey); }
        if let Err(e) = self.fetch() { self.say(Status::Failed(e)); self.fails += 1; return Some(Instant::now() + Duration::from_secs(30)); }
        if !home().join("key-saved").exists() { self.say(Status::NoKey); return None; }
        self.say(Status::Starting);
        let mut c = Command::new(exe());
        c.args(["--device-name", NAME, "--integrator-name", NAME, "--ws", "127.0.0.1:0", "--cache-size", "500"]);
        c.args(["--initial-volume", &o.volume.to_string(), "--volume-normalization", &o.normalize]);
        c.arg("--data-dir").arg(home().join("data")).arg("--cache-dir").arg(home().join("cache"));
        if o.exclusive { c.arg("--exclusive"); }
        os::background(&mut c, true);
        let mut child = match c.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn() { Ok(c) => c, Err(e) => {
            self.say(Status::Failed(format!("Spotify’s player could not start: {e}")));
            self.fails += 1;
            return Some(Instant::now() + Duration::from_secs(30));
        } };
        os::adopt(&child);
        self.pid.store(child.id(), Relaxed);
        self.since = Instant::now();
        for r in [child.stdout.take().map(|s| Box::new(s) as Box<dyn Read + Send>), child.stderr.take().map(|s| Box::new(s) as _)].into_iter().flatten() {
            let log = self.log.clone();
            // Read to the very end, whatever is in it: Soloist dies when nobody takes its log, and song titles in there are not always clean text.
            std::thread::spawn(move || { let (mut r, mut l) = (BufReader::new(r), vec![]); while { l.clear(); r.read_until(b'\n', &mut l).is_ok_and(|n| n > 0) } { note(&log, String::from_utf8_lossy(&l).trim_end()); } });
        }
        self.child = Some(child);
        self.lost = 0;
        if self.connect(Duration::from_secs(20)) { None } else { Some(self.ended_after()) }
    }
    fn connect(&mut self, patience: Duration) -> bool {
        self.run += 1;
        let until = Instant::now() + patience;
        let (conn, mut read) = loop {
            if let Some(s) = fs::read_to_string(home().join("data/ws.port")).ok().and_then(|p| open(p.trim().parse().ok()?)) { break s; }
            if self.ended().is_some() || Instant::now() > until { return false; }
            std::thread::sleep(Duration::from_millis(60));
        };
        self.out = Some(conn.clone());
        (self.heard, self.asked) = (Instant::now(), Instant::now());
        let (tx, run) = (self.tx.clone(), self.run);
        std::thread::spawn(move || {
            while let Some(t) = receive(&mut read, &conn) { if let Ok(v) = serde_json::from_str(&t) { if tx.send(Order::Heard(run, v)).is_err() { return; } } }
            let _ = tx.send(Order::Gone(run));
        });
        true
    }

    /// Makes sure a build that still works for a while is there.
    fn fetch(&mut self) -> Result<(), String> {
        if std::env::var_os("VOISIFY_TEST_SOLOIST").is_some() && cfg!(debug_assertions) { return Ok(()); }
        let fresh = fs::metadata(exe_age()).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|d| d < Duration::from_secs(45 * 86400));
        if fresh && exe().exists() { return Ok(()); }
        self.say(Status::Fetching(0));
        match self.fetch_now() {
            Err(e) if exe().exists() && exe_age().exists() => { note(&self.log, &format!("voisify: update failed, going on with the old build: {e}")); Ok(()) }
            r => r,
        }
    }
    fn fetch_now(&mut self) -> Result<(), String> {
        let tmp = home().join("new");
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).map_err(|e| e.to_string())?;
        let mut r = agent(600).get(FROM).call().map_err(|e| { note(&self.log, &format!("voisify: {e}")); "Cannot reach Spotify to fetch its player. Check your connection.".to_string() })?;
        if !r.status().is_success() { return Err(format!("Spotify did not hand out its player (error {}).", r.status().as_u16())); }
        let total = r.headers().get("content-length").and_then(|v| v.to_str().ok()?.parse::<u64>().ok()).unwrap_or(12 << 20).max(1);
        let pack = tmp.join("pack");
        let mut f = fs::File::create(&pack).map_err(|e| e.to_string())?;
        let (mut from, mut buf, mut n, mut shown) = (r.body_mut().as_reader(), vec![0u8; 64 << 10], 0u64, 0u8);
        loop {
            let k = from.read(&mut buf).map_err(|_| "The download broke off. Trying again soon.".to_string())?;
            if k == 0 { break; }
            f.write_all(&buf[..k]).map_err(|e| e.to_string())?;
            n += k as u64;
            let p = (n * 100 / total).min(99) as u8;
            if p != shown { shown = p; (self.emit)(Event::Status(Status::Fetching(p))); }
        }
        drop(f);
        // Windows 10 and later bring this `tar`, which also opens zip files.
        let tar = if cfg!(windows) { PathBuf::from(std::env::var_os("SystemRoot").unwrap_or("C:\\Windows".into())).join("System32\\tar.exe") } else { "tar".into() };
        let mut c = Command::new(tar);
        c.arg("-xf").arg(&pack).arg("-C").arg(&tmp);
        os::background(&mut c, false);
        let name = exe().file_name().unwrap().to_owned();
        if !c.status().is_ok_and(|s| s.success()) || !tmp.join(&name).exists() { return Err("Spotify’s player could not be unpacked.".into()); }
        fs::rename(tmp.join(&name), exe()).map_err(|_| "Spotify’s player could not be saved.".to_string())?;
        let _ = fs::rename(tmp.join("THIRD_PARTY_LICENSES.txt"), home().join("THIRD_PARTY_LICENSES.txt"));
        let _ = fs::remove_dir_all(&tmp);
        fs::write(exe_age(), "").map_err(|e| e.to_string())
    }
}
fn exe_age() -> PathBuf { home().join("fetched") }
impl Drop for Runner { fn drop(&mut self) { self.stop(); } }

pub fn note(log: &Log, line: &str) {
    if cfg!(debug_assertions) { eprintln!("{line}"); }
    let s = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() % 86400);
    let line: String = format!("{:02}:{:02}:{:02} {line}", s / 3600, s / 60 % 60, s % 60).chars().take(300).collect();
    if let Ok(mut f) = fs::OpenOptions::new().append(true).create(true).open(log_file()) { let _ = writeln!(f, "{line}"); }
    let mut l = log.lock().unwrap();
    if l.len() >= 160 { l.pop_front(); }
    l.push_back(line);
}

fn save_key(key: &str, log: &Log) -> Result<(), String> {
    let mut c = Command::new(exe());
    c.arg("setup-api-key").arg("--data-dir").arg(home().join("data"));
    os::background(&mut c, false);
    let _ = fs::create_dir_all(home().join("data"));
    let mut p = c.stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::piped()).spawn().map_err(|e| format!("Spotify’s player could not start: {e}"))?;
    p.stdin.take().unwrap().write_all(format!("{key}\n").as_bytes()).map_err(|e| e.to_string())?; // never on the command line, where other programs can read it
    let o = p.wait_with_output().map_err(|e| e.to_string())?;
    if !o.status.success() { let e = String::from_utf8_lossy(&o.stderr).trim().to_string(); note(log, &e); return Err(format!("The key was not accepted. {e}")); }
    fs::write(home().join("key-saved"), "").map_err(|e| e.to_string())
}

// ---------- the few parts of WebSocket a local client needs ----------
/// One socket for both directions, never a copy of it: on Windows a copy can keep a time limit that was lifted on the original,
/// and then five quiet seconds look like a lost connection. For the same reason a time limit is never taken for the end here.
#[derive(Clone)]
struct Wire(Arc<TcpStream>);
impl Read for Wire {
    fn read(&mut self, b: &mut [u8]) -> std::io::Result<usize> {
        use std::io::ErrorKind::*;
        loop { match (&*self.0).read(b) { Err(e) if matches!(e.kind(), WouldBlock | TimedOut | Interrupted) => {} r => return r } }
    }
}
fn open(port: u16) -> Option<(Arc<TcpStream>, BufReader<Wire>)> {
    let s = Arc::new(TcpStream::connect_timeout(&([127, 0, 0, 1], port).into(), Duration::from_secs(1)).ok()?);
    let _ = s.set_nodelay(true);
    s.set_write_timeout(Some(Duration::from_secs(5))).ok()?; // a player that hangs must not hang VOISIFY
    s.set_read_timeout(Some(Duration::from_secs(5))).ok()?;
    write!(&*s, "GET / HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: dm9pc2lmeS1wbGF5ZXItMQ==\r\nSec-WebSocket-Version: 13\r\n\r\n").ok()?;
    // the answer's head, byte by byte: what follows belongs to the reader below
    let mut head = vec![];
    while !head.ends_with(b"\r\n\r\n") { let mut b = [0]; if (&*s).read(&mut b).ok()? == 0 || head.len() > 4096 { return None; } head.push(b[0]); }
    if !String::from_utf8_lossy(&head).lines().next()?.contains(" 101") { return None; }
    s.set_read_timeout(if cfg!(debug_assertions) && std::env::var_os("VOISIFY_TEST_LIMIT").is_some() { Some(Duration::from_millis(300)) } else { None }).ok()?;
    Some((s.clone(), BufReader::new(Wire(s))))
}
fn send(mut s: &TcpStream, kind: u8, data: &[u8]) -> std::io::Result<()> {
    let mut f = vec![0x80 | kind];
    match data.len() { n @ 0..=125 => f.push(0x80 | n as u8), n @ 126..=65535 => { f.push(0x80 | 126); f.extend((n as u16).to_be_bytes()); } n => { f.push(0x80 | 127); f.extend((n as u64).to_be_bytes()); } }
    let mut mask = [0u8; 4];
    let _ = getrandom::fill(&mut mask);
    f.extend(mask);
    f.extend(data.iter().enumerate().map(|(i, b)| b ^ mask[i % 4]));
    s.write_all(&f)
}
fn receive(r: &mut impl Read, back: &TcpStream) -> Option<String> {
    let mut whole = Vec::new();
    loop {
        let mut h = [0u8; 2];
        r.read_exact(&mut h).ok()?;
        let n = match h[1] & 127 { 126 => { let mut b = [0; 2]; r.read_exact(&mut b).ok()?; u16::from_be_bytes(b) as usize } 127 => { let mut b = [0; 8]; r.read_exact(&mut b).ok()?; u64::from_be_bytes(b) as usize } n => n as usize };
        if n > 16 << 20 { return None; }
        let mut d = vec![0u8; n];
        r.read_exact(&mut d).ok()?;
        match h[0] & 15 {
            8 => return None,
            9 => { send(back, 10, &d).ok()?; }
            10 => {}
            _ => { whole.extend(d); if h[0] & 128 != 0 { return Some(String::from_utf8_lossy(&whole).into_owned()); } }
        }
    }
}
