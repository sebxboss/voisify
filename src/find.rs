//! Songs without Spotify's search, for the hours in which the key may not ask any more. Two free collections that need no key:
//! LRCLIB and ListenBrainz know titles, and ListenBrainz knows which song on Spotify belongs to a title. The player needs no more than that.
use crate::spotify::{agent, kept, Item, Kind};
use serde_json::{json, Value};
use std::{collections::HashMap, sync::{atomic::{AtomicU64, Ordering::SeqCst}, Mutex, OnceLock}};

/// Letters and digits only, the way ListenBrainz compares names.
pub fn plain(s: &str) -> String { s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect() }
/// Every word of the question is somewhere in the name, the artist or the album.
pub fn fits(i: &Item, q: &str) -> bool {
    let all = format!("{} {} {} {}", i.name, i.by(), i.album.0, i.owner).to_lowercase();
    let mut w = q.split_whitespace().peekable();
    w.peek().is_some() && w.all(|w| all.contains(&w.to_lowercase()))
}
/// "https://open.spotify.com/intl-ro/track/…?si=…" or "spotify:track:…": what somebody copied from Spotify.
pub fn link(q: &str) -> Option<(Kind, String)> {
    let q = q.trim();
    let path = match q.split_once("open.spotify.com/") { Some((_, p)) => p.split(['?', '#']).next()?.replace('/', ":"), None => q.strip_prefix("spotify:")?.to_string() };
    let mut p = path.split(':').skip_while(|x| x.starts_with("intl-"));
    let kind = match p.next()? { "track" => Kind::Track, "album" => Kind::Album, "playlist" => Kind::Playlist, "artist" => Kind::Artist, _ => return None };
    p.next().filter(|id| id.len() == 22 && id.bytes().all(|b| b.is_ascii_alphanumeric())).map(|id| (kind, id.to_string()))
}

#[derive(Debug, Default, Clone, PartialEq)]
struct Title { name: String, by: Vec<String>, guests: Vec<String>, ms: u32 }
fn names(s: &str) -> Vec<String> { s.replace(" X ", " x ").split([',', '&', ';', '/']).flat_map(|p| p.split(" x ")).map(|p| p.trim().to_string()).filter(|p| !p.is_empty()).collect() }
/// Cuts "feat. somebody" off: what is before it, and who.
fn guests(s: &str) -> (String, Vec<String>) {
    let low = s.to_ascii_lowercase(); // same length as `s`
    let Some((at, n)) = ["(feat. ", "(feat ", "(ft. ", "(ft ", "(with ", "[feat. ", "[ft. ", " feat. ", " feat ", " ft. ", " ft "].iter().filter_map(|m| low.find(m).map(|i| (i, m.len()))).min() else { return (s.trim().into(), vec![]) };
    let rest = &s[at + n..];
    (s[..at].trim().into(), names(rest.split([')', ']']).next().unwrap_or("")))
}
/// Many titles there come from videos: "Somebody x Other - Song (ft. Third) (Official Video)".
fn title(artist: &str, name: &str, seconds: f64) -> Title {
    const NOISE: [&str; 11] = ["official", "video", "audio", "lyric", "visual", "prod", "clip", " hd", "4k", "explicit", "out now"];
    let mut t = String::new();
    let mut rest = name;
    while let Some(a) = rest.find(['(', '[']) {
        let Some(e) = rest[a..].find([')', ']']).map(|e| a + e + 1) else { break };
        t.push_str(&rest[..a]);
        let low = rest[a..e].to_lowercase();
        if !NOISE.iter().any(|n| low.contains(n)) { t.push_str(&rest[a..e]); }
        rest = &rest[e..];
    }
    t.push_str(rest);
    let mut by = artist.to_string();
    let first = names(&guests(artist).0).first().map(|a| plain(a)).unwrap_or_default();
    if let Some((l, r)) = t.clone().split_once(" - ") { if !first.is_empty() && plain(l).contains(&first) && !plain(r).is_empty() { by = l.into(); t = r.into(); } }
    let (by, mut g) = guests(&by);
    let (name, more) = guests(&t);
    for m in more { if !g.iter().any(|x| plain(x) == plain(&m)) { g.push(m); } }
    Title { name, by: names(&by).into_iter().filter(|b| !g.iter().any(|x| plain(x) == plain(b))).collect(), guests: g, ms: (seconds.max(0.) * 1000.) as u32 }
}
impl Title {
    /// How Spotify may have written it down: guests among the artists, in the title, in both, or nowhere.
    fn ways(&self) -> Vec<(String, String)> {
        let (by, all) = (self.by.join(" "), [&self.by[..], &self.guests[..]].concat().join(" "));
        if self.guests.is_empty() { return vec![(by, self.name.clone())]; }
        let long = format!("{} (feat. {})", self.name, self.guests.join(", "));
        vec![(all.clone(), long.clone()), (all, self.name.clone()), (by.clone(), long), (by, self.name.clone())]
    }
}

fn base(real: &str, test: &str) -> String { if cfg!(debug_assertions) { if let Ok(s) = std::env::var("VOISIFY_TEST_SERVER") { return s + test; } } real.into() }
/// ListenBrainz answers at once, but it takes up to ten seconds until it accepts a connection, and sometimes it hangs up. So the connection is kept.
fn brainz(send: impl Fn(&ureq::Agent, String) -> Result<ureq::http::Response<ureq::Body>, ureq::Error>) -> Option<Vec<Value>> {
    static A: OnceLock<ureq::Agent> = OnceLock::new();
    let a = A.get_or_init(|| kept(25, 50));
    (0..3).find_map(|_| send(a, base("https://labs.api.listenbrainz.org", "/labs")).ok().filter(|r| r.status().as_u16() < 500)).filter(|r| r.status().is_success()).and_then(|mut r| r.body_mut().read_json().ok())
}
/// Gets the connection ready while somebody is still typing.
pub fn warm() { if let Ok(_one) = TURN.try_lock() { brainz(|a, b| a.get(b + "/recording-search/json").query("query", "a").call()); } }
static TURN: Mutex<()> = Mutex::new(()); // one search at a time, all over the same connection
static LAST: AtomicU64 = AtomicU64::new(0);
/// The songs both collections know for these words, as far as they are on Spotify. Covers are still missing.
/// `Err(true)`: somebody has typed on in the meantime. `Err(false)`: no answer.
pub fn songs(q: &str, max: usize) -> Result<Vec<Item>, bool> {
    let mine = LAST.fetch_add(1, SeqCst) + 1;
    let _one = TURN.lock().unwrap_or_else(|e| e.into_inner());
    if LAST.load(SeqCst) != mine { return Err(true); }
    let s = |v: &Value| v.as_str().unwrap_or_default().to_string();
    let (x, y) = std::thread::scope(|t| {
        let x = t.spawn(|| {
            let mut r = agent(12).get(base("https://lrclib.net/api", "/lyrics") + "/search").query("q", q).call().ok().filter(|r| r.status().is_success())?;
            let l: Vec<Value> = r.body_mut().with_config().limit(8 << 20).read_json().ok()?;
            Some(l.iter().map(|v| title(&s(&v["artistName"]), &s(&v["trackName"]), v["duration"].as_f64().unwrap_or(0.))).collect::<Vec<_>>())
        });
        let y = brainz(|a, b| a.get(b + "/recording-search/json").query("query", q).call()).map(|l| l.iter().map(|v| title(&s(&v["artist_credit_name"]), &s(&v["recording_name"]), 0.)).collect::<Vec<_>>());
        (x.join().ok().flatten(), y)
    });
    let whole = x.is_some() && y.is_some();
    let mut seen = std::collections::HashSet::new();
    let titles: Vec<Title> = x.into_iter().chain(y).flatten().filter(|t| !t.name.is_empty() && !t.by.is_empty() && seen.insert(plain(&(t.by.join("") + &t.name)))).collect();
    // each spelling once, and no more than the service takes at a time
    let mut asked = std::collections::HashSet::new();
    let rows: Vec<Value> = titles.iter().flat_map(|t| t.ways()).filter(|w| asked.insert(plain(&(w.0.clone() + &w.1)))).take(100).map(|w| json!({ "artist_name": w.0, "release_name": "", "track_name": w.1 })).collect();
    if rows.is_empty() { return if whole { Ok(vec![]) } else { Err(false) }; } // no answer does not mean there is nothing
    let found = brainz(|a, b| a.post(b + "/spotify-id-from-metadata/json").send_json(&rows)).ok_or(false)?;
    let ids: HashMap<String, String> = found.iter().filter_map(|f| Some((plain(&(s(&f["artist_name"]) + &s(&f["track_name"]))), f["spotify_track_ids"].get(0)?.as_str()?.to_string()))).collect();
    let mut seen = std::collections::HashSet::new();
    Ok(titles.into_iter().filter_map(|t| {
        let id = t.ways().iter().find_map(|w| ids.get(&plain(&(w.0.clone() + &w.1))))?.clone();
        if !seen.insert(id.clone()) { return None; }
        Some(Item { kind: Kind::Track, uri: format!("spotify:track:{id}"), id, name: t.name, artists: t.by.into_iter().chain(t.guests).map(|b| (b, String::new())).collect(), ms: t.ms, ..Default::default() })
    }).take(max).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn titles() {
        let t = |a: &str, n: &str| { let t = title(a, n, 0.); (t.by.join("|"), t.name, t.guests.join("|")) };
        let is = |a: &str, b: &str, c: &str| (a.to_string(), b.to_string(), c.to_string());
        assert_eq!(t("Nova", "Nova - BLOC 7"), is("Nova", "BLOC 7", ""));
        assert_eq!(t("Nova", "Nova x Ilie - HEI (Official Music Video)"), is("Nova|Ilie", "HEI", ""));
        assert_eq!(t("Nova", "Nova - Sticlă (feat. Ilie x Doru) [4K]"), is("Nova", "Sticlă", "Ilie|Doru"));
        assert_eq!(t("DORU feat. Nova", "Praf (feat. Nova)"), is("DORU", "Praf", "Nova"));
        assert_eq!(t("Some Band", "Night - Remastered 2011"), is("Some Band", "Night - Remastered 2011", ""));
        assert_eq!(t("Some Band", "(Intro)"), is("Some Band", "(Intro)", ""));
        assert_eq!(t("Some Band", "Broken (feat. "), is("Some Band", "Broken", ""));
        let w = title("Nova", "Sticlă (feat. Ilie & Doru)", 0.).ways();
        assert_eq!(plain(&(w[0].0.clone() + &w[0].1)), "novailiedorusticlăfeatiliedoru");
        assert_eq!((w.len(), plain(&(w[3].0.clone() + &w[3].1))), (4, "novasticlă".into()));
    }
    #[test]
    fn links() {
        let id = "4uLU6hMCjMI75M1A2tKUQC";
        for q in [format!("https://open.spotify.com/track/{id}?si=x"), format!(" https://open.spotify.com/intl-ro/track/{id} "), format!("spotify:track:{id}")] { assert_eq!(link(&q), Some((Kind::Track, id.to_string())), "{q}"); }
        assert_eq!(link(&format!("open.spotify.com/playlist/{id}")).unwrap().0, Kind::Playlist);
        for q in ["track", "https://open.spotify.com/track/short", "https://example.com/track/4uLU6hMCjMI75M1A2tKUQC", ""] { assert_eq!(link(q), None, "{q}"); }
    }
    /// Asks the real services: cargo test -- --ignored --nocapture really_there
    #[test]
    #[ignore]
    fn really_there() {
        for q in std::env::var("FIND").unwrap_or("daft punk one more time".into()).split('|') {
            let t = std::time::Instant::now();
            let l = songs(q, 20).unwrap_or_default();
            println!("== {q}: {} songs, {} ms", l.len(), t.elapsed().as_millis());
            for i in l { println!("   {} | {} | {}", i.name, i.by(), i.id); }
        }
    }
    #[test]
    fn local() {
        let i = Item { name: "Cold Start".into(), artists: vec![("Ghostlane".into(), String::new())], ..Default::default() };
        assert!(fits(&i, "ghost cold") && fits(&i, "START") && !fits(&i, "cold fusion") && !fits(&i, "  "));
    }
}
