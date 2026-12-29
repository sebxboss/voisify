//! The song on your Discord profile. Discord's program on this PC listens on a pipe for what other programs want to show; no sign-in is needed, only
//! the number of an application made on Discord's page, whose name is what "Listening to" says.
//! https://github.com/discord/discord-api-docs/blob/main/developers/topics/rpc.mdx
use crate::{app::{App, Source}, spotify::Item};
use serde_json::{json, Value};
use std::{io::{self, Read, Write}, sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender}, time::{Duration, Instant, SystemTime, UNIX_EPOCH}};

#[derive(Default)]
pub struct Discord { to: Option<Sender<Option<Value>>>, id: Option<String>, shown: Option<(String, f64)>, /// for Settings: how it went
    pub said: String }

const DOWNLOAD: &str = "https://github.com/sebxboss/voisify/releases/latest";
const LOGO: &str = "https://raw.githubusercontent.com/sebxboss/voisify/main/brand/discord.png";

pub fn is_id(s: &str) -> bool { (17..=20).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_digit()) }

/// Discord refuses texts of less than 2 or more than 128 letters, counted the way JavaScript does.
fn fit(s: &str) -> String {
    let mut n = 0;
    let mut t: String = s.chars().take_while(|c| { n += c.len_utf16(); n <= 128 }).collect();
    while t.encode_utf16().count() < 2 { t.push('\u{200b}'); }
    t
}
/// Spotify's own page of a song, artist or album. What has no number there (a file from the PC) gets no link.
fn web(kind: &str, id: &str) -> Option<String> { (!id.is_empty() && id.bytes().all(|b| b.is_ascii_alphanumeric())).then(|| format!("https://open.spotify.com/{kind}/{id}")) }
/// Opens VOISIFY with a song on every PC that has it: the installer tells Windows whose links these are.
pub fn link(id: &str) -> String { format!("voisify://track/{id}") }
fn activity(i: &Item, start: f64) -> Value {
    let id = i.uri.strip_prefix("spotify:track:").unwrap_or_default();
    let song = web("track", id);
    let mut buttons: Vec<Value> = song.iter().map(|_| json!({ "label": "Listen on VOISIFY", "url": link(id) })).collect();
    buttons.push(json!({ "label": "Download VOISIFY", "url": DOWNLOAD })); // Discord takes two; this one stays at the bottom
    let mut a = json!({ "type": 2, "status_display_type": 2, // the member list says "Listening to <song>"
        "details": fit(&i.name), "timestamps": { "start": start as u64, "end": (start + i.ms as f64) as u64 }, // both times make the bar
        "assets": { "large_image": LOGO, "large_text": "VOISIFY, made by SebX" }, "buttons": buttons });
    if let Some(u) = song { a["details_url"] = json!(u); }
    let by = i.by();
    if !by.is_empty() { a["state"] = json!(fit(&by)); }
    if let Some(u) = i.artists.first().and_then(|x| web("artist", &x.1)) { a["state_url"] = json!(u); }
    if let Some(u) = i.image(300.).filter(|u| u.len() <= 256) {
        let art = &mut a["assets"];
        art["large_image"] = json!(u);
        if let Some(u) = web("album", &i.album.1) { art["large_url"] = json!(u); }
        art["small_image"] = json!(LOGO); art["small_text"] = json!("Download VOISIFY"); art["small_url"] = json!(DOWNLOAD);
    }
    a
}

impl App {
    pub fn discord_tick(&mut self) {
        let id = Some(&self.set.discord_id).filter(|i| self.set.discord && is_id(i)).cloned();
        if id != self.discord.id {
            self.discord = Discord { id: id.clone(), ..Default::default() }; // the old thread hangs up when its sender is gone
            if let Some(id) = id {
                let (to, from) = channel();
                let (hear, mine) = (self.sender(), id.clone());
                let say = move |t: String| { let id = mine.clone(); hear(Box::new(move |a| if a.discord.id == Some(id) { a.discord.said = t; })); };
                if std::thread::Builder::new().stack_size(256 << 10).spawn(move || run(&id, from, say)).is_ok() { self.discord.to = Some(to); }
            }
        }
        let (Some(to), n) = (&self.discord.to, &self.now) else { return };
        if n.waiting { return; }
        let on = n.source == Source::Here && n.playing && !n.item.name.is_empty();
        let start = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0., |d| d.as_secs_f64() * 1000.) - n.ms();
        if match &self.discord.shown { Some((uri, at)) => on && *uri == n.item.uri && (at - start).abs() < 1500., None => !on } { return; }
        let _ = to.send(on.then(|| activity(&n.item, start)));
        self.discord.shown = on.then(|| (n.item.uri.clone(), start));
    }
}

/// Shows the newest wish. Discord takes 5 in 20 seconds, so a quick series of clicks is let to settle first.
fn run(id: &str, from: Receiver<Option<Value>>, say: impl Fn(String)) {
    let (mut line, mut want, mut last, mut again, mut plain) = (None::<Line>, None::<Value>, None::<Instant>, false, false);
    loop {
        if again { match from.recv_timeout(Duration::from_secs(15)) { Ok(w) => want = w, Err(RecvTimeoutError::Timeout) => {} Err(_) => return } } else { let Ok(w) = from.recv() else { return }; want = w; }
        let ready = (Instant::now() + Duration::from_millis(700)).max(last.map_or(Instant::now(), |t| t + Duration::from_secs(4)));
        loop { match from.recv_timeout(ready.saturating_duration_since(Instant::now())) { Ok(w) => want = w, Err(RecvTimeoutError::Timeout) => break, Err(_) => return } }
        again = false;
        if want.is_none() { if let Some(mut l) = line.take() { let _ = l.show(None); last = Some(Instant::now()); } say(String::new()); continue; } // nothing stays open while nothing plays
        let only_web = |w: &mut Option<Value>| if let Some(b) = w.as_mut().and_then(|w| w["buttons"].as_array_mut()) { b.retain(|b| b["url"].as_str().is_some_and(|u| u.starts_with("https:"))); };
        if plain { only_web(&mut want); }
        let mut r = put(id, &mut line, want.as_ref());
        if matches!(r, Err(No::Said(_))) && !plain { only_web(&mut want); r = put(id, &mut line, want.as_ref()); plain = r.is_ok(); } // should Discord ever not take VOISIFY's own links, the song is still shown
        last = Some(Instant::now());
        say(match r {
            Ok(()) => "On your Discord profile now.".into(),
            Err(No::Gone) => { again = true; "Discord is not open on this PC. VOISIFY keeps looking for it.".into() }
            Err(No::Said(t)) => format!("Discord refused it: {t}"),
        });
    }
}

fn put(id: &str, line: &mut Option<Line>, a: Option<&Value>) -> Result<(), No> {
    if let Some(mut l) = line.take() { match l.show(a) { Err(No::Gone) => {} r => { if r.is_ok() { *line = Some(l); } return r; } } } // shortcut: that Discord was restarted shows only at the next song
    let mut l = Line::open(id)?;
    l.show(a)?;
    *line = Some(l);
    Ok(())
}

#[cfg(windows)]
type Pipe = std::fs::File;
#[cfg(not(windows))]
type Pipe = std::os::unix::net::UnixStream; // only the tests run there
#[cfg(windows)]
fn pipe(n: u8) -> io::Result<Pipe> {
    use std::os::windows::fs::OpenOptionsExt;
    std::fs::OpenOptions::new().read(true).write(true).security_qos_flags(0x10000).open(format!(r"\\?\pipe\discord-ipc-{n}")) // whoever answers may see who asks, not act as them
}
#[cfg(not(windows))]
fn pipe(n: u8) -> io::Result<Pipe> { Pipe::connect(std::path::Path::new(&std::env::var_os("XDG_RUNTIME_DIR").unwrap_or("/tmp".into())).join(format!("discord-ipc-{n}"))) }

enum No { Gone, Said(String) }
impl From<io::Error> for No { fn from(_: io::Error) -> No { No::Gone } }
struct Line { pipe: Pipe, count: u64 }
impl Line {
    fn open(id: &str) -> Result<Line, No> {
        let pipe = (0..10).find_map(|n| pipe(n).ok()).ok_or(No::Gone)?;
        let mut l = Line { pipe, count: 0 };
        l.write(0, json!({ "v": 1, "client_id": id }).to_string().as_bytes())?;
        l.read(|v| v["evt"] == "READY")?;
        Ok(l)
    }
    fn show(&mut self, a: Option<&Value>) -> Result<(), No> {
        self.count += 1;
        let (nonce, mut args) = (self.count.to_string(), json!({ "pid": std::process::id() }));
        if let Some(a) = a { args["activity"] = a.clone(); } // without one it is taken away
        self.write(1, json!({ "cmd": "SET_ACTIVITY", "args": args, "nonce": nonce }).to_string().as_bytes())?;
        self.read(|v| v["nonce"] == nonce)
    }
    fn write(&mut self, op: u32, text: &[u8]) -> io::Result<()> { self.pipe.write_all(&[&op.to_le_bytes(), &(text.len() as u32).to_le_bytes(), text].concat()) }
    /// Reads on until the answer that is meant.
    fn read(&mut self, meant: impl Fn(&Value) -> bool) -> Result<(), No> {
        loop {
            let mut head = [0; 8];
            self.pipe.read_exact(&mut head)?;
            let (op, len) = (u32::from_le_bytes(head[..4].try_into().unwrap()), u32::from_le_bytes(head[4..].try_into().unwrap()) as usize);
            if len > 1 << 20 { return Err(No::Gone); }
            let mut text = vec![0; len];
            self.pipe.read_exact(&mut text)?;
            let v: Value = serde_json::from_slice(&text).unwrap_or_default();
            let said = |v: &Value| No::Said(v["message"].as_str().unwrap_or("no reason given").chars().take(160).collect());
            match op { 1 if v["evt"] == "ERROR" => return Err(said(&v["data"])), 1 if meant(&v) => return Ok(()), 2 => return Err(said(&v)), 3 => self.write(4, &text)?, _ => {} }
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn texts_fit() {
        assert_eq!(super::fit("Glass"), "Glass");
        assert_eq!(super::fit("X").encode_utf16().count(), 2);
        assert_eq!(super::fit(&"🎧".repeat(100)).encode_utf16().count(), 128);
        assert!(super::is_id("1455000000000000000") && !super::is_id("") && !super::is_id("145500000000000000x"));
    }
}
