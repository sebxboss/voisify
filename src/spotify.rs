//! Spotify Web API (Personal tier). Sign-in is OAuth with PKCE: no secret, no server. Everything here blocks and runs on worker threads.
use crate::{os, store};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD as B64, Engine};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{collections::HashMap, fs, sync::{Condvar, Mutex}, time::{Duration, Instant, SystemTime, UNIX_EPOCH}};

const REDIRECT: &str = "http://127.0.0.1:43127/callback"; // must match ADDR in login.rs
const SCOPES: &str = "user-read-playback-state user-modify-playback-state user-read-currently-playing user-read-recently-played user-top-read \
    user-library-read user-library-modify user-follow-read playlist-read-private playlist-read-collaborative playlist-modify-private playlist-modify-public";

#[derive(Clone, Debug, PartialEq)]
pub struct Error { pub status: u16, pub reason: String, pub text: String }
impl Error {
    pub fn new(status: u16, reason: &str, text: impl Into<String>) -> Self { Error { status, reason: reason.into(), text: text.into() } }
    /// The sign-in is over; only a new one helps.
    pub fn not_allowed(&self) -> bool { self.reason == "SCOPE" }
    pub fn signed_out(&self) -> bool { self.reason == "invalid_grant" }
    pub fn quota(&self) -> bool { self.reason == "QUOTA_EXCEEDED" }
}
type Result<T> = std::result::Result<T, Error>;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default, serde::Serialize, serde::Deserialize)]
pub enum Kind { #[default] Track, Album, Playlist, Artist }
#[derive(Clone, Default, Debug, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Item {
    pub kind: Kind, pub id: String, pub uri: String, pub name: String,
    pub artists: Vec<(String, String)>, // name, id
    pub images: Vec<(String, u32)>, pub album: (String, String), pub owner: String, pub owner_id: String,
    pub ms: u32, pub date: String, pub total: Option<u32>, pub played: u64, pub at: u32, pub added: u64,
    pub version: String, pub shared: bool, // of a playlist: changes with every change of its songs; whether friends may change it
}
impl Item {
    pub fn by(&self) -> String { self.artists.iter().map(|a| a.0.as_str()).collect::<Vec<_>>().join(", ") }
    /// The smallest picture that still looks sharp at `px` pixels.
    pub fn image(&self, px: f32) -> Option<&str> {
        let mut v: Vec<_> = self.images.iter().filter(|i| !i.0.is_empty()).collect();
        v.sort_by_key(|i| i.1);
        v.iter().find(|i| i.1 as f32 >= px * 0.9).or(v.last()).map(|i| i.0.as_str())
    }
    pub fn parse(v: &Value) -> Option<Item> {
        let s = |v: &Value| v.as_str().unwrap_or_default().to_string();
        let kind = match v["type"].as_str()? { "track" | "episode" => Kind::Track, "album" => Kind::Album, "playlist" => Kind::Playlist, "artist" => Kind::Artist, _ => return None };
        let images = |v: &Value| v.as_array().into_iter().flatten().map(|i| (s(&i["url"]), i["width"].as_u64().unwrap_or(300) as u32)).collect::<Vec<_>>();
        let al = if v["album"].is_object() { &v["album"] } else { &v["show"] };
        let mut im = images(&v["images"]);
        if im.is_empty() { im = images(&al["images"]); }
        let mut artists: Vec<_> = v["artists"].as_array().into_iter().flatten().map(|a| (s(&a["name"]), s(&a["id"]))).collect();
        if artists.is_empty() && v["show"].is_object() { artists.push((s(&v["show"]["name"]), String::new())); }
        Some(Item {
            kind, id: s(&v["id"]), uri: s(&v["uri"]), name: s(&v["name"]), artists, images: im,
            album: (s(&al["name"]), if v["album"].is_object() { s(&al["id"]) } else { String::new() }),
            owner: s(&v["owner"]["display_name"]), owner_id: s(&v["owner"]["id"]), ms: v["duration_ms"].as_u64().unwrap_or(0) as u32,
            date: s(&v["release_date"]), total: v["items"]["total"].as_u64().or(v["tracks"]["total"].as_u64()).or(v["total_tracks"].as_u64()).map(|n| n as u32), played: 0, at: 0, added: 0, version: s(&v["snapshot_id"]), shared: v["collaborative"] == true,
        })
    }
}

/// What a page or a row shows; also the key it is remembered under.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum What {
    Ready(usize), ForYou, Moods, Me, Jump, Recent, TopArtists, TopTracks, MadeFor, Fresh, New, Hidden, Playlists, Albums, Artists, Liked,
    Playlist(String), Album(String), Artist(String), ArtistSongs(String, String), ArtistAlbums(String, &'static str), Search(String, u8),
}
#[derive(Default, Clone, Debug)]
pub struct Page { pub head: Option<Item>, pub items: Vec<Item>, pub next: Option<u32>, pub total: Option<u32>, pub note: Option<String>, pub version: String, pub asked: bool }
// note: why this may be out of date; version: which state of the list this is; asked: Spotify was asked for it just now
/// A change to a playlist. Places are the ones Spotify counts, from 0.
#[derive(Clone, Debug)]
pub enum Edit { Move { from: u32, to: u32 }, Add(Item), Remove(String) }

/// A song that was played here, where it came from, and when.
#[derive(Clone, Default, Debug, serde::Serialize, serde::Deserialize)]
pub struct Heard { pub song: Item, pub context: String, pub at: u64 }

/// Spotify's own lists, for the places on the screen that would stay empty while Spotify answers no questions: the player takes them
/// straight from Spotify. Titles are the ones to show until Spotify has told the current ones.
pub const READY: [(&str, [(&str, &str); 8]); 4] = [
    ("For Your Game", [("Top Gaming Tracks", "37i9dQZF1DWTyiBJ6yEqeu"), ("Beast Mode", "37i9dQZF1DX76Wlfdnj7AP"), ("Phonk", "37i9dQZF1DWWY64wDtewQt"), ("Power Gaming", "37i9dQZF1DX6taq20FeuKj"), ("Bass Arcade", "37i9dQZF1DX0hvSv9Rf41p"), ("Dubstep Don", "37i9dQZF1DX5Q27plkaOQ3"), ("Massive Drum & Bass", "37i9dQZF1DX5wDmLW735Yd"), ("Kickass Metal", "37i9dQZF1DWTcqUzwhNmKv")]),
    ("Big Right Now", [("Today’s Top Hits", "37i9dQZF1DXcBWIGoYBM5M"), ("Top 50 Global", "37i9dQZEVXbMDoHDwVN2tF"), ("RapCaviar", "37i9dQZF1DX0XUsuxWHRQd"), ("mint", "37i9dQZF1DX4dyzvuaRJ0n"), ("Viva Latino", "37i9dQZF1DX10zKzsJ2jva"), ("Rock This", "37i9dQZF1DXcF6B6QPhFDv"), ("Viral 50 Global", "37i9dQZEVXbLiRSasKsNU9"), ("New Music Friday", "37i9dQZF1DX4JAvHpjipBk")]),
    ("Through the Decades", [("All Out 2010s", "37i9dQZF1DX5Ejj0EkURtP"), ("All Out 2000s", "37i9dQZF1DX4o1oenSJRJd"), ("All Out 90s", "37i9dQZF1DXbTxeAdrVG2l"), ("All Out 80s", "37i9dQZF1DX4UtSsGT1Sbe"), ("All Out 70s", "37i9dQZF1DWTJ7xPn4vNaz"), ("All Out 60s", "37i9dQZF1DXaKIA8E7WcJj"), ("Rock Classics", "37i9dQZF1DWXRqgorJj26U"), ("Songs to Sing in the Car", "37i9dQZF1DWWMOmoXKqHTD")]),
    ("After the Match", [("lofi beats", "37i9dQZF1DWWQRwui0ExPn"), ("Chill Hits", "37i9dQZF1DX4WYpdgoIcn6"), ("Deep Focus", "37i9dQZF1DWZeKCadgRdKQ"), ("Peaceful Piano", "37i9dQZF1DX4sWSpwq3LiO"), ("Jazz Vibes", "37i9dQZF1DX0SM0LYsmbMT"), ("Sleep", "37i9dQZF1DWZd79rJ6a7lp"), ("Late Night Vibes", "37i9dQZF1DXdQvOLqzNHSW"), ("Ambient Relaxation", "37i9dQZF1DX3Ogo9pFvBkY")]),
];

/// Which of them stands for a genre.
const GENRES: [(&str, &str); 9] = [("phonk", "37i9dQZF1DWWY64wDtewQt"), ("drum and bass", "37i9dQZF1DX5wDmLW735Yd"), ("metal", "37i9dQZF1DWTcqUzwhNmKv"), ("lo-fi", "37i9dQZF1DWWQRwui0ExPn"), ("dubstep", "37i9dQZF1DX5Q27plkaOQ3"), ("hip hop", "37i9dQZF1DX0XUsuxWHRQd"), ("trap", "37i9dQZF1DX0XUsuxWHRQd"), ("ambient", "37i9dQZF1DX3Ogo9pFvBkY"), ("jazz", "37i9dQZF1DX0SM0LYsmbMT")];

thread_local! {
    static FRESH: std::cell::Cell<bool> = const { std::cell::Cell::new(false) }; // the user asked for the newest state
    static ASKED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) }; // the last answer came from Spotify, not from memory
    static OLD: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) }; // an answer came from memory because Spotify gave none
}

struct Auth { access: String, until: Instant }
/// Two parts of the screen that need the same at the same moment share one question: the second waits for the first one's answer.
struct Turn(String);
static ASKING: (Mutex<Vec<String>>, Condvar) = (Mutex::new(vec![]), Condvar::new());
impl Turn {
    fn wait(key: String) -> Turn {
        let mut l = ASKING.0.lock().unwrap();
        while l.contains(&key) { l = ASKING.1.wait(l).unwrap(); }
        l.push(key.clone());
        Turn(key)
    }
}
impl Drop for Turn { fn drop(&mut self) { ASKING.0.lock().unwrap().retain(|k| *k != self.0); ASKING.1.notify_all(); } }
pub struct Api {
    agent: ureq::Agent,
    pub client_id: Mutex<String>,
    auth: Mutex<Option<Auth>>,
    blocked: Mutex<HashMap<String, u64>>, // groups of requests Spotify does not answer for now, and until when
    asked: Mutex<std::collections::VecDeque<u64>>,
    pub heard: Mutex<Vec<Heard>>,
    versions: Mutex<HashMap<String, String>>, // the state each open list was read in
    scope: std::sync::atomic::AtomicU8, // may VOISIFY change playlists? 0: not known yet, 1: no, 2: yes
    api: String, embed: String,
    accounts: String,
}
fn now() -> u64 { SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs()) }
fn enc(s: &str) -> String { s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect() }
fn random(n: usize) -> String { let mut b = vec![0u8; n]; getrandom::fill(&mut b).expect("no randomness"); B64.encode(b) }

fn dice(n: u32) -> u32 { let mut b = [0u8; 4]; let _ = getrandom::fill(&mut b); u32::from_le_bytes(b) % n.max(1) }

pub fn agent(seconds: u64) -> ureq::Agent { kept(seconds, 15) }
/// `idle`: for how many seconds a connection waits for the next request.
pub fn kept(seconds: u64, idle: u64) -> ureq::Agent {
    let tls = ureq::tls::TlsConfig::builder().provider(ureq::tls::TlsProvider::NativeTls).root_certs(ureq::tls::RootCerts::PlatformVerifier).build();
    ureq::Agent::config_builder().http_status_as_error(false).timeout_global(Some(Duration::from_secs(seconds))).max_idle_age(Duration::from_secs(idle)).tls_config(tls).user_agent("VOISIFY").build().into()
}

impl Api {
    pub fn new(client_id: &str) -> Self {
        // only builds for testing listen to this: a real one must never send a token anywhere but to Spotify
        let test = if cfg!(debug_assertions) { std::env::var("VOISIFY_TEST_SERVER").ok() } else { None };
        Api {
            agent: agent(20), client_id: Mutex::new(client_id.into()), auth: Mutex::new(None), asked: Default::default(), versions: Default::default(), scope: Default::default(),
            blocked: Mutex::new(fs::read(store::dir().join("cache/blocked.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()),
            heard: Mutex::new(fs::read(store::dir().join("history.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()),
            api: test.clone().map_or("https://api.spotify.com/v1/".into(), |t| t + "/v1/"), embed: test.clone().map_or("https://open.spotify.com/oembed".into(), |t| t + "/v1/oembed"), accounts: test.map_or("https://accounts.spotify.com/".into(), |t| t + "/accounts/"),
        }
    }

    fn token(&self, form: &[(&str, &str)]) -> Result<String> {
        let id = self.client_id.lock().unwrap().clone();
        let mut f: Vec<(&str, &str)> = form.to_vec();
        f.push(("client_id", &id));
        let mut r = self.agent.post(format!("{}api/token", self.accounts)).send_form(f).map_err(offline)?;
        let v: Value = r.body_mut().read_json().unwrap_or_default();
        if !r.status().is_success() {
            let e = v["error"].as_str().unwrap_or("");
            return Err(Error::new(r.status().as_u16(), e, match e {
                "invalid_client" => "Spotify does not know this Client ID. Copy it again from your app in the dashboard.".to_string(),
                "invalid_grant" => "Your Spotify sign-in has ended. Spotify ends it after 6 months, or when you remove the app’s access. Connect again to go on.".into(),
                _ => v["error_description"].as_str().unwrap_or("Spotify refused the sign-in.").into(),
            }));
        }
        if let Some(t) = v["refresh_token"].as_str() { os::secret_set(t).map_err(|e| Error::new(0, "", e))?; }
        if let Some(s) = v["scope"].as_str() { self.scope.store(1 + s.contains("playlist-modify-private") as u8, std::sync::atomic::Ordering::Relaxed); }
        let a = v["access_token"].as_str().unwrap_or_default().to_string();
        let secs = v["expires_in"].as_u64().unwrap_or(3600).saturating_sub(60);
        *self.auth.lock().unwrap() = Some(Auth { access: a.clone(), until: Instant::now() + Duration::from_secs(secs) });
        Ok(a)
    }
    fn access(&self) -> Result<String> {
        static ONE: Mutex<()> = Mutex::new(()); // Spotify may replace the refresh token on every use, so never two at once
        let _one = ONE.lock().unwrap();
        if let Some(a) = &*self.auth.lock().unwrap() { if a.until > Instant::now() { return Ok(a.access.clone()); } }
        let saved = os::secret_get().ok_or_else(|| Error::new(401, "invalid_grant", "The saved Spotify sign-in is missing on this PC. Connect again to go on."))?;
        self.token(&[("grant_type", "refresh_token"), ("refresh_token", &saved)])
    }

    /// `Some(false)`: this sign-in is from before VOISIFY could change playlists.
    pub fn may_edit(&self) -> Option<bool> { match self.scope.load(std::sync::atomic::Ordering::Relaxed) { 0 => None, n => Some(n == 2) } }
    /// Asks for what the present sign-in lacks. Everything remembered stays, unless somebody else signs in: then that is who it is now.
    pub fn allow(&self) -> Result<Option<Item>> {
        let (id, was) = (self.client_id.lock().unwrap().clone(), self.me()?.id);
        self.consent(&id)?;
        if self.call("GET", "me", &[], None)?["id"] == was.as_str() { return Ok(None); }
        self.forget();
        self.me().map(Some)
    }
    pub fn login(&self, client_id: &str) -> Result<Item> {
        *self.client_id.lock().unwrap() = client_id.into();
        self.consent(client_id)?;
        self.forget();
        // Signing in works for any account; only a real request shows whether the key accepts it.
        self.me().inspect_err(|_| self.logout())
    }
    fn consent(&self, client_id: &str) -> Result<()> {
        let (verifier, state) = (random(64), random(16));
        let challenge = B64.encode(Sha256::digest(verifier.as_bytes()));
        let url = format!("{}authorize?response_type=code&client_id={client_id}&scope={}&redirect_uri={}&state={state}&code_challenge_method=S256&code_challenge={challenge}&show_dialog=true", self.accounts, enc(SCOPES), enc(REDIRECT));
        let code = crate::login::wait_for_code(&url, &state).map_err(|e| Error::new(0, if e == "replaced" { "replaced" } else { "" }, e))?;
        self.token(&[("grant_type", "authorization_code"), ("code", &code), ("redirect_uri", REDIRECT), ("code_verifier", &verifier)]).map(|_| ())
    }
    pub fn logout(&self) { os::secret_clear(); *self.auth.lock().unwrap() = None; self.forget(); }
    fn forget(&self) { let _ = fs::remove_dir_all(store::dir().join("cache/api")); let _ = fs::remove_dir_all(store::dir().join("cache/found")); let _ = fs::remove_file(store::dir().join("history.json")); let _ = fs::remove_file(store::dir().join("cache/blocked.json")); self.blocked.lock().unwrap().clear(); self.heard.lock().unwrap().clear(); }
    /// Requests in the last hour.
    pub fn busy(&self) -> usize { let h = now() - 3600; self.asked.lock().unwrap().iter().filter(|t| **t > h).count() }
    /// Until when Spotify refuses at least one kind of request, as seconds since 1970.
    pub fn refused(&self) -> Option<u64> { self.blocked.lock().unwrap().values().copied().filter(|t| *t > now()).max() }
    /// A song was heard here: the lists of recent songs need no request to know it.
    pub fn hear(&self, song: &Item, context: &str) {
        let mut h = self.heard.lock().unwrap();
        if h.first().is_some_and(|x| x.song.uri == song.uri) { return; }
        h.insert(0, Heard { song: song.clone(), context: context.into(), at: now() });
        h.truncate(200);
        let _ = fs::write(store::dir().join("history.json"), serde_json::to_vec(&*h).unwrap_or_default());
    }

    pub fn call(&self, method: &str, path: &str, query: &[(&str, String)], body: Option<Value>) -> Result<Value> {
        // Spotify counts by groups of requests and does not say which belong together, so each kind is blocked on its own
        let kind = format!("{method} {}", path.split('/').map(|p| if p.len() >= 20 && p.bytes().all(|b| b.is_ascii_alphanumeric()) { "*" } else { p }).collect::<Vec<_>>().join("/"));
        if let Some(t) = self.blocked.lock().unwrap().get(&kind) { if *t > now() { return Err(quota(*t)); } }
        let q: String = query.iter().map(|(k, v)| format!("{k}={}", enc(v))).collect::<Vec<_>>().join("&");
        let url = format!("{}{path}{}{q}", self.api, if q.is_empty() { "" } else { "?" });
        for attempt in 0.. {
            let access = self.access()?;
            { let mut a = self.asked.lock().unwrap(); a.push_back(now()); if a.len() > 2000 { a.pop_front(); } }
            let auth = format!("Bearer {access}");
            let r = match (method, &body) {
                ("GET", _) => self.agent.get(&url).header("Authorization", auth).call(),
                ("DELETE", Some(b)) => self.agent.delete(&url).header("Authorization", auth).force_send_body().send_json(b),
                ("DELETE", _) => self.agent.delete(&url).header("Authorization", auth).call(),
                ("POST", b) => self.agent.post(&url).header("Authorization", auth).send_json(b.clone().unwrap_or(Value::Null)),
                (_, Some(b)) => self.agent.put(&url).header("Authorization", auth).send_json(b),
                _ => self.agent.put(&url).header("Authorization", auth).send_empty(),
            };
            let mut r = r.map_err(offline)?;
            let status = r.status().as_u16();
            let wait = r.headers().get("retry-after").and_then(|h| h.to_str().ok()?.parse::<u64>().ok());
            let text = r.body_mut().with_config().limit(20 << 20).read_to_string().unwrap_or_default();
            let v: Value = serde_json::from_str(&text).unwrap_or_default();
            let (reason, said) = (v["error"]["reason"].as_str().unwrap_or(""), v["error"]["message"].as_str().unwrap_or(""));
            return match status {
                200..=299 => Ok(v),
                401 if attempt == 0 => { *self.auth.lock().unwrap() = None; continue; }
                429 if reason == "QUOTA_EXCEEDED" => {
                    let until = now() + wait.unwrap_or(900).clamp(30, 3 * 86400);
                    let mut b = self.blocked.lock().unwrap();
                    b.retain(|_, t| *t > now());
                    b.insert(kind, until);
                    let _ = fs::create_dir_all(store::dir().join("cache"));
                    let _ = fs::write(store::dir().join("cache/blocked.json"), serde_json::to_vec(&*b).unwrap_or_default());
                    Err(quota(until))
                }
                429 if attempt < 2 && wait.unwrap_or(2) <= 15 => { std::thread::sleep(Duration::from_secs(wait.unwrap_or(2 + attempt * 3))); continue; }
                429 => Err(Error::new(429, "", "Spotify asked VOISIFY to slow down. Try again in a minute.")),
                403 if text.contains("not be registered") || text.contains("not registered") => Err(Error::new(403, "NOT_REGISTERED", "This Spotify account is not allowed to use this key. Sign in with the account that made the key, or have its owner add your email under User Management in the dashboard.")),
                403 if said.to_lowercase().contains("scope") => { self.scope.store(1, std::sync::atomic::Ordering::Relaxed); Err(Error::new(403, "SCOPE", "Spotify has not allowed VOISIFY to change playlists yet.")) }
                _ => Err(Error::new(status, reason, if !said.is_empty() { said.to_string() } else if v.is_null() && !text.trim().is_empty() && text.len() < 200 { text.trim().into() } else { format!("Spotify error {status}") })),
            };
        }
        unreachable!()
    }
    /// Answers are kept on the disk, not in memory. One that is too old is still better than none: when Spotify refuses or cannot be
    /// reached, it is used again, and the page says so.
    fn read(&self, path: &str, query: &[(&str, String)], minutes: u64) -> Result<Value> { self.read_as(path, query, minutes, "") }
    /// `version`: remembered apart from other states of the same list.
    fn read_as(&self, path: &str, query: &[(&str, String)], minutes: u64, version: &str) -> Result<Value> {
        let key = format!("{path} {query:?}{version}");
        let file = kept_in(&key);
        ASKED.set(false);
        let _turn = Turn::wait(key);
        let old = fs::read(&file).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok());
        let fresh = FRESH.with(|f| f.get());
        if let Some(v) = &old { if v["at"].as_u64().unwrap_or(0) + minutes * 60 > now() && !fresh { return Ok(old.unwrap()["data"].take()); } }
        match self.call("GET", path, query, None) {
            Ok(mut v) => {
                ASKED.set(true);
                slim(&mut v);
                let _ = fs::create_dir_all(file.parent().unwrap());
                let whole = serde_json::json!({ "at": now(), "data": v });
                let _ = fs::write(&file, whole.to_string());
                let Value::Object(mut o) = whole else { unreachable!() };
                Ok(o.remove("data").unwrap_or_default())
            }
            Err(e) if (e.quota() || e.reason == "offline" || e.status == 429 || e.status >= 500) && old.is_some() => {
                OLD.with(|o| *o.borrow_mut() = Some(e.text));
                Ok(old.unwrap()["data"].take())
            }
            Err(e) => Err(e),
        }
    }
    /// Answers nobody asked for in two months.
    pub fn sweep(&self) {
        for f in ["cache/api", "cache/found"].iter().filter_map(|d| fs::read_dir(store::dir().join(d)).ok()).flatten().flatten() {
            if f.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|d| d > Duration::from_secs(60 * 86400)) { let _ = fs::remove_file(f.path()); }
        }
    }
    pub fn me(&self) -> Result<Item> {
        let v = self.read("me", &[], 7 * DAY)?;
        Ok(Item { kind: Kind::Artist, id: v["id"].as_str().unwrap_or("").into(), name: v["display_name"].as_str().unwrap_or("").into(), images: v["images"].as_array().into_iter().flatten().map(|i| (i["url"].as_str().unwrap_or("").into(), i["width"].as_u64().unwrap_or(300) as u32)).collect(), ..Default::default() })
    }
    pub fn track(&self, id: &str) -> Result<Item> { Item::parse(&self.read(&format!("tracks/{id}"), &[], 60 * DAY)?).ok_or_else(|| Error::new(404, "", "Spotify does not know this song.")) }
    fn all(&self, path: &str, max: u32, minutes: u64) -> Result<Vec<Value>> {
        let (mut out, mut at) = (vec![], 0);
        while at < max {
            let p = self.read(path, &[("limit", "50".into()), ("offset", at.to_string())], minutes)?;
            out.extend(p["items"].as_array().into_iter().flatten().filter(|v| !v.is_null()).cloned());
            if p["next"].is_null() { break; }
            at += 50;
        }
        Ok(out)
    }
    fn playlists(&self) -> Result<Vec<Item>> { Ok(self.all("me/playlists", 200, 15)?.iter().filter_map(Item::parse).collect()) }
    /// What was played last: here, as VOISIFY itself knows, and on other devices, as Spotify tells every few hours.
    fn recent(&self) -> Result<Vec<(Item, String)>> {
        let mut l: Vec<(Item, String)> = self.heard.lock().unwrap().iter().map(|h| (Item { played: h.at, ..h.song.clone() }, h.context.clone())).collect();
        match self.read("me/player/recently-played", &[("limit", "50".into())], 3 * 60) {
            Ok(v) => l.extend(v["items"].as_array().into_iter().flatten().filter_map(|i| {
                let mut t = Item::parse(&i["track"])?;
                t.played = seconds(i["played_at"].as_str().unwrap_or(""));
                Some((t, i["context"]["uri"].as_str().unwrap_or("").to_string()))
            })),
            Err(e) => if l.is_empty() { return Err(e) },
        }
        l.sort_by_key(|x| std::cmp::Reverse(x.0.played));
        Ok(l)
    }
    /// What you play most, as Spotify counts it; while Spotify does not tell, as it was heard here.
    fn top(&self, what: &str, range: &str) -> Result<Vec<Item>> {
        match self.read(&format!("me/top/{what}"), &[("time_range", range.into()), ("limit", "20".into())], DAY) {
            Ok(v) => Ok(items(&v["items"])),
            Err(e) => { let l = most(&self.heard.lock().unwrap(), what == "artists"); if e.signed_out() || l.len() < 4 { Err(e) } else { Ok(l) } }
        }
    }
    /// Title and cover from Spotify's page for link previews. `None`: there is no such thing on Spotify.
    fn seen(&self, mut i: Item, told: &mut bool) -> Option<Item> {
        match self.agent.get(&self.embed).query("url", format!("https://open.spotify.com/{}", i.uri.trim_start_matches("spotify:").replace(':', "/"))).call() {
            Ok(r) if r.status() == 404 => return None,
            Ok(mut r) if r.status().is_success() => {
                let v: Value = r.body_mut().read_json().unwrap_or_default();
                if let Some(t) = v["title"].as_str().filter(|t| !t.is_empty()) { i.name = t.into(); }
                if let Some(p) = v["thumbnail_url"].as_str() { i.images = vec![(p.into(), 300)]; }
            }
            _ => *told = false,
        }
        Some(i)
    }
    /// Search while Spotify's own gives no answer: what VOISIFY has seen before, then songs found through others.
    fn elsewhere(&self, q: &str, e: Error) -> Result<Page> {
        let note = Some(match self.refused() { Some(t) => format!("Found without Spotify’s own search, which answers again {}.", clock(t)), None => e.text.clone() });
        if let Some(g) = q.strip_prefix("genre:\"") {
            // for some genres Spotify has a list of its own
            let id = GENRES.iter().find(|x| g.trim_end_matches('"') == x.0).map(|x| x.1).ok_or(e)?;
            return Ok(Page { items: (0..READY.len()).filter(|n| READY[*n].1.iter().any(|x| x.1 == id)).flat_map(|n| self.ready(n)).filter(|i| i.id == id).collect(), note, ..Default::default() });
        }
        Ok(Page { items: self.remembered(q), note, next: Some(1), ..Default::default() }) // the rest takes longer
    }
    /// Everything that fits and was on the screen or in the ears before.
    fn remembered(&self, q: &str) -> Vec<Item> {
        let mut l: Vec<Item> = self.heard.lock().unwrap().iter().map(|h| h.song.clone()).filter(|i| crate::find::fits(i, q)).collect();
        let first = q.split_whitespace().next().unwrap_or("").to_lowercase();
        for f in fs::read_dir(store::dir().join("cache/api")).into_iter().flatten().flatten() {
            let Ok(t) = fs::read_to_string(f.path()) else { continue };
            if !t.to_lowercase().contains(&first) { continue; } // reading them properly takes longer
            walk(&serde_json::from_str(&t).unwrap_or_default(), &mut |i| if crate::find::fits(&i, q) { l.push(i) });
        }
        let (mut n, mut same) = ([0; 4], std::collections::HashSet::new());
        l.into_iter().filter(|i| same.insert(once(i))).filter(|i| { n[i.kind as usize] += 1; n[i.kind as usize] <= 12 }).collect()
    }
    /// The slower half of `elsewhere`: songs found through others, without those that are there already.
    fn others(&self, q: &str) -> Result<Page> {
        let file = store::dir().join("cache/found").join(B64.encode(&Sha256::digest(q.to_lowercase().as_bytes())[..12]));
        let new = if let Some(l) = fs::read(&file).ok().and_then(|b| serde_json::from_slice::<Vec<Item>>(&b).ok()) { l } else {
            let l = match crate::find::songs(q, 20) { Ok(l) => l, Err(true) => return Ok(Page { next: Some(1), ..Default::default() }), Err(false) => return Err(Error::new(503, "", "The search outside Spotify did not answer.")) };
            let part = l.len().div_ceil(5).max(1);
            let l: Vec<Item> = std::thread::scope(|s| { let t: Vec<_> = l.chunks(part).map(|c| s.spawn(move || c.iter().filter_map(|i| self.seen(i.clone(), &mut true)).collect::<Vec<_>>())).collect(); t.into_iter().flat_map(|t| t.join().unwrap_or_default()).collect() });
            if !l.is_empty() { let _ = fs::create_dir_all(file.parent().unwrap()).and_then(|_| fs::write(&file, serde_json::to_vec(&l).unwrap_or_default())); }
            l
        };
        let mut same: std::collections::HashSet<_> = self.remembered(q).iter().map(once).collect();
        Ok(Page { items: new.into_iter().filter(|i| same.insert(once(i))).collect(), ..Default::default() })
    }
    /// One row of `READY` with today's titles and covers, from Spotify's page for link previews: open to everyone, no key, no quota.
    fn ready(&self, row: usize) -> Vec<Item> {
        let file = store::dir().join(format!("cache/ready{row}.json"));
        if fs::metadata(&file).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|d| d < Duration::from_secs(7 * 86400)) {
            if let Some(l) = fs::read(&file).ok().and_then(|b| serde_json::from_slice(&b).ok()) { return l; }
        }
        let mut whole = true;
        let l: Vec<Item> = READY[row].1.iter().filter_map(|(name, id)| {
            let i = Item { kind: Kind::Playlist, id: id.to_string(), uri: format!("spotify:playlist:{id}"), name: name.to_string(), owner: "Spotify".into(), owner_id: "ready".into(), ..Default::default() };
            self.seen(i, &mut whole)
        }).collect();
        if whole { let _ = fs::create_dir_all(file.parent().unwrap()).and_then(|_| fs::write(&file, serde_json::to_vec(&l).unwrap_or_default())); }
        l
    }
    /// Songs you do not play yet. Spotify no longer recommends anything to other apps, so VOISIFY looks at who makes music together with
    /// the artists you play, and at their genres. Without any history it starts from what is new in the big genres.
    fn for_you(&self) -> Result<Vec<Item>> {
        let mut mine = self.top("artists", "medium_term").unwrap_or_default();
        if mine.is_empty() { mine = items(&self.read("me/following", &[("type", "artist".into()), ("limit", "50".into())], DAY).unwrap_or_default()["artists"]["items"]); }
        let played: std::collections::HashSet<String> = self.recent().unwrap_or_default().into_iter().map(|r| r.0.uri).chain(self.top("tracks", "short_term").unwrap_or_default().into_iter().map(|t| t.uri)).collect();
        let known: std::collections::HashSet<&str> = mine.iter().map(|a| a.id.as_str()).collect();
        let new = |t: &Item| !played.contains(&t.uri) && !t.artists.iter().any(|a| known.contains(a.1.as_str()));
        let (mut rows, mut friends, mut last): (Vec<Vec<Item>>, Vec<(String, String)>, _) = (vec![], vec![], None);
        for a in mine.iter().take(4) {
            match self.find(&format!("artist:\"{}\"", a.name), "track", 10) {
                Ok(l) => for f in l.into_iter().filter(|t| t.artists.iter().any(|x| x.1 == a.id)).flat_map(|t| t.artists) { if !known.contains(f.1.as_str()) && !friends.contains(&f) { friends.push(f); } },
                Err(e) => last = Some(e),
            }
        }
        for (name, id) in friends.iter().take(6) {
            match self.find(&format!("artist:\"{name}\""), "track", 10) { Ok(l) => rows.push(l.into_iter().filter(|t| t.artists.first().is_some_and(|a| a.1 == *id) && new(t)).take(3).collect()), Err(e) => last = Some(e) }
        }
        let genres: Vec<String> = self.page(&What::Moods, 0).map(|p| p.items.into_iter().map(|i| i.name).collect()).unwrap_or_default();
        let year = 1970 + now() / 31_556_952;
        let asks: Vec<String> = if mine.is_empty() { ["pop", "hip hop", "dance", "rock"].iter().map(|g| format!("genre:\"{g}\" year:{}-{year}", year - 1)).collect() } else { genres.iter().take(2).map(|g| format!("genre:\"{g}\" year:{}-{year}", year - 2)).collect() };
        for q in asks { match self.find(&q, "track", 10) { Ok(l) => rows.push(l.into_iter().filter(|t| new(t)).take(5).collect()), Err(e) => last = Some(e) } }
        // one of each in turn, so no artist fills the row
        let mut out = vec![];
        for n in 0..5 { for r in &rows { if let Some(t) = r.get(n) { out.push(t.clone()); } } }
        let out = unique(out.into_iter(), 18);
        if out.is_empty() { if let Some(e) = last { return Err(e); } }
        Ok(out)
    }
    /// Lists VOISIFY makes itself: what you play a lot now, what you used to play, a draw from Liked Songs, one list or album at random.
    pub fn mix(&self, n: usize) -> Result<Vec<Item>> {
        self.mix_of(n).or_else(|e| {
            if e.signed_out() { return Err(e); }
            // from what was heard here, else one of Spotify's own lists
            let h = self.heard.lock().unwrap();
            let l = match n { 0 => most(&h, false), 1 => unique(h.iter().rev().map(|x| x.song.clone()), 50), _ => vec![] };
            if l.len() >= 8 { return Ok(l); }
            let (name, id) = READY[dice(4) as usize].1[dice(8) as usize];
            Ok(vec![Item { kind: Kind::Playlist, id: id.into(), uri: format!("spotify:playlist:{id}"), name: name.into(), owner: "Spotify".into(), owner_id: "ready".into(), ..Default::default() }])
        })
    }
    fn mix_of(&self, n: usize) -> Result<Vec<Item>> {
        let top = |range: &str| -> Result<Vec<Item>> { Ok(items(&self.read("me/top/tracks", &[("time_range", range.into()), ("limit", "50".into())], DAY)?["items"])) };
        let mut l = match n {
            0 => top("short_term")?,
            1 => { let new = top("short_term")?; top("long_term")?.into_iter().filter(|i| !new.iter().any(|n| n.uri == i.uri)).collect() }
            2 => {
                let page = |from: u32| -> Result<Value> { self.read("me/tracks", &[("limit", "50".into()), ("offset", from.to_string())], 7 * DAY) };
                let first = page(0)?;
                let total = first["total"].as_u64().unwrap_or(0) as u32;
                let mut l = if total <= 50 { numbered(&first, 0) } else { vec![] };
                if total > 50 { for _ in 0..2 { l.extend(numbered(&page(dice((total - 1) / 50 + 1) * 50)?, 0)); } }
                unique(l.into_iter(), 100)
            }
            _ => { let mut l = self.playlists()?; l.extend(self.page(&What::Albums, 0)?.items); let k = dice(l.len().max(1) as u32) as usize; return Ok(l.into_iter().skip(k).take(1).collect()); }
        };
        for i in (1..l.len()).rev() { l.swap(i, dice(i as u32 + 1) as usize); }
        Ok(l)
    }
    fn find(&self, q: &str, kinds: &str, limit: u8) -> Result<Vec<Item>> {
        let v = self.read("search", &[("q", q.into()), ("type", kinds.into()), ("limit", limit.to_string())], 7 * DAY)?;
        Ok(["tracks", "artists", "albums", "playlists"].iter().flat_map(|k| items(&v[*k]["items"])).collect())
    }

    /// What Spotify says about a playlist without its songs: small enough to be asked every minute.
    fn head(&self, id: &str, minutes: u64) -> Result<Value> {
        let path = format!("playlists/{id}");
        let v = self.read(&path, &HEAD.map(|h| (h.0, h.1.to_string())), minutes)?;
        if v["type"].is_string() && v["snapshot_id"].is_string() { Ok(v) } else { self.read(&path, &[], minutes) }
    }
    fn newest_liked(&self, minutes: u64) -> Result<Value> { self.read("me/tracks", &[("limit", "50".into()), ("offset", "0".into())], minutes) }
    /// Asks Spotify which state a list is in now.
    pub fn version(&self, what: &What) -> Result<String> {
        Ok(match what { What::Playlist(id) => self.head(id, 0)?["snapshot_id"].as_str().unwrap_or("").into(), What::Liked => state(&self.newest_liked(0)?), _ => String::new() })
    }
    /// Changes a playlist and returns the state it is in then. `version`: the state the places in `e` were counted in.
    pub fn edit(&self, id: &str, e: &Edit, version: &str) -> Result<String> {
        let (method, mut body) = match e {
            Edit::Move { from, to } => ("PUT", serde_json::json!({ "range_start": from, "insert_before": to, "range_length": 1 })),
            Edit::Add(i) => ("POST", serde_json::json!({ "uris": [i.uri] })),
            Edit::Remove(uri) => ("DELETE", serde_json::json!({ "items": [{ "uri": uri }] })),
        };
        if !version.is_empty() && method != "POST" { body["snapshot_id"] = version.into(); }
        let v = self.call(method, &format!("playlists/{id}/items"), &[], Some(body)).map_err(|e| if e.status == 403 && !e.not_allowed() { Error::new(403, "", "Spotify does not let you change this playlist.") } else { e })?;
        let new = v["snapshot_id"].as_str().unwrap_or("").to_string();
        let _ = fs::remove_file(kept_in(&format!("playlists/{id} {:?}", HEAD.map(|h| (h.0, h.1.to_string())))));
        self.versions.lock().unwrap().insert(id.into(), new.clone());
        Ok(new)
    }
    /// `fresh`: do not be content with what is remembered. `upto`: as many songs as were there before, so that nobody loses their place.
    pub fn load(&self, what: &What, from: u32, fresh: bool, upto: usize) -> Result<Page> {
        FRESH.with(|f| f.set(fresh));
        OLD.with(|o| *o.borrow_mut() = None);
        let mut r = self.page(what, from);
        if let (0, What::Playlist(_) | What::Liked, Ok(p)) = (from, what, &mut r) {
            while let (Some(n), true) = (p.next, p.items.len() < upto) { let Ok(more) = self.page(what, n) else { break }; p.items.extend(more.items); p.next = more.next; }
        }
        FRESH.with(|f| f.set(false));
        r.map(|p| Page { note: OLD.with(|o| o.borrow_mut().take()).or(p.note), ..p })
    }
    fn page(&self, what: &What, from: u32) -> Result<Page> {
        let list = |items| Page { items, ..Default::default() };
        let part = |v: &Value, items: Vec<Item>, from: u32| {
            let n = v["items"].as_array().map_or(0, |a| a.len()) as u32; // songs Spotify has removed come back empty but still count
            Page { items, next: (!v["next"].is_null() && n > 0).then_some(from + n), total: v["total"].as_u64().map(|n| n as u32), ..Default::default() }
        };
        let fifty = [("limit", "50".to_string()), ("offset", from.to_string())];
        Ok(match what {
            What::Me => list(vec![self.me()?]),
            What::Ready(n) => list(self.ready(*n)),
            What::ForYou => list(self.for_you()?),
            // the genres of the artists you play, the most frequent first
            What::Moods => {
                let v = self.read("me/top/artists", &[("time_range", "medium_term".into()), ("limit", "20".into())], DAY)?;
                let mut n: Vec<(String, u32)> = vec![];
                for g in v["items"].as_array().into_iter().flatten().flat_map(|a| a["genres"].as_array().into_iter().flatten()).filter_map(|g| g.as_str()) { match n.iter_mut().find(|x| x.0 == g) { Some(x) => x.1 += 1, None => n.push((g.into(), 1)) } }
                n.sort_by_key(|x| std::cmp::Reverse(x.1));
                list(n.into_iter().take(5).map(|x| Item { name: x.0, ..Default::default() }).collect())
            }
            What::Jump => {
                let (recent, mine) = (self.recent()?, self.playlists().unwrap_or_default());
                // Playlists we know keep their own cover; anything else falls back to the song's album.
                list(unique(recent.iter().filter_map(|(t, c)| mine.iter().find(|p| &p.uri == c).cloned().or_else(|| (!t.album.1.is_empty()).then(|| Item {
                    kind: Kind::Album, id: t.album.1.clone(), uri: format!("spotify:album:{}", t.album.1), name: t.album.0.clone(), artists: t.artists.clone(), images: t.images.clone(), ..Default::default()
                }))), 14))
            }
            What::Recent => list(unique(self.recent()?.into_iter().map(|r| r.0), 24)),
            What::TopArtists => list(self.top("artists", "medium_term")?),
            What::TopTracks => list(self.top("tracks", "short_term")?),
            // Spotify hides its own mixes from other apps. Only the ones saved to your library come through.
            What::MadeFor => list(self.playlists()?.into_iter().filter(|p| p.owner_id == "spotify").collect()),
            What::Fresh => {
                let mut v = vec![];
                for a in self.top("artists", "medium_term")?.iter().take(8) {
                    match self.read(&format!("artists/{}/albums", a.id), &[("include_groups", "album,single".into()), ("limit", "5".into())], DAY) {
                        Ok(p) => v.extend(items(&p["items"])),
                        Err(e) if e.quota() => return Err(e),
                        Err(_) => {}
                    }
                }
                let mut v = unique(v.into_iter(), 99);
                v.sort_by(|a, b| b.date.cmp(&a.date));
                v.truncate(20);
                list(v)
            }
            What::New => list(self.find("tag:new", "album", 10)?),
            What::Hidden => list(self.find(&format!("tag:hipster year:{}", 1970 + now() / 31_556_952), "album", 10)?),
            What::Playlists => list(self.playlists()?),
            What::Albums => list(self.all("me/albums", 300, 12 * 60)?.iter().filter_map(|v| Item::parse(&v["album"])).collect()),
            What::Artists => list(items(&self.read("me/following", &[("type", "artist".into()), ("limit", "50".into())], DAY)?["artists"]["items"])),
            What::Liked => {
                let (v, version, asked) = if from == 0 { let v = self.newest_liked(10)?; let s = state(&v); self.versions.lock().unwrap().insert("liked".into(), s.clone()); (v, s, ASKED.get()) }
                    else { let s = self.versions.lock().unwrap().get("liked").cloned().unwrap_or_default(); (self.read_as("me/tracks", &fifty, DAY, &s)?, s, false) };
                Page { version, asked, ..part(&v, numbered(&v, from), from) }
            }
            What::Playlist(id) => {
                let head = if from == 0 { Item::parse(&self.head(id, 10)?) } else { None };
                let asked = ASKED.get() && from == 0;
                let version = { let mut l = self.versions.lock().unwrap(); if let Some(h) = &head { l.insert(id.clone(), h.version.clone()); } l.get(id).cloned().unwrap_or_default() };
                match self.read_as(&format!("playlists/{id}/items"), &fifty, if version.is_empty() { 60 } else { 14 * DAY }, &version) {
                    Ok(v) => Page { head, version, asked, ..part(&v, numbered(&v, from), from) },
                    Err(e) if head.is_some() && (e.quota() || e.reason == "offline" || e.status == 429 || e.status >= 500) => { OLD.with(|o| *o.borrow_mut() = Some(e.text)); Page { head, ..Default::default() } } // later
                    Err(_) if head.is_some() => Page { head, total: Some(u32::MAX), ..Default::default() }, // playable, but not listed for other apps
                    Err(e) => return Err(e),
                }
            }
            What::Album(id) => {
                let (head, v) = if from == 0 { let a = self.read(&format!("albums/{id}"), &[], 14 * DAY)?; (Item::parse(&a), a["tracks"].clone()) } else { (None, self.read(&format!("albums/{id}/tracks"), &fifty, 14 * DAY)?) };
                let mut p = part(&v, numbered(&v, from), from);
                p.head = head;
                p
            }
            What::Artist(id) => Page { head: Item::parse(&self.read(&format!("artists/{id}"), &[], 14 * DAY)?), ..Default::default() },
            What::ArtistSongs(id, name) => list(self.find(&format!("artist:\"{name}\""), "track", 10)?.into_iter().filter(|t| t.artists.iter().any(|a| &a.1 == id)).take(6).collect()),
            What::ArtistAlbums(id, group) => list(items(&self.read(&format!("artists/{id}/albums"), &[("include_groups", group.to_string()), ("limit", "10".into())], 2 * DAY)?["items"])),
            What::Search(q, _) if from > 0 => self.others(q)?,
            What::Search(q, n) => {
                if let Some((kind, id)) = crate::find::link(q) {
                    let word = ["track", "album", "playlist", "artist"][kind as usize];
                    let i = Item { kind, uri: format!("spotify:{word}:{id}"), id, name: format!("This {word}"), owner_id: if kind == Kind::Playlist { "ready".into() } else { String::new() }, ..Default::default() };
                    return Ok(list(self.seen(i, &mut true).into_iter().collect()));
                }
                match self.find(q, if q.starts_with("genre:") { "track,artist" } else { "track,artist,album,playlist" }, *n) { Err(e) if !e.signed_out() => self.elsewhere(q, e)?, r => list(r?) }
            }
        })
    }
}
const DAY: u64 = 1440; // minutes
const HEAD: [(&str, &str); 1] = [("fields", "type,id,uri,name,images,owner(id,display_name),collaborative,snapshot_id,items(total),tracks(total)")];
fn kept_in(key: &str) -> std::path::PathBuf { store::dir().join("cache/api").join(B64.encode(&Sha256::digest(key.as_bytes())[..12])) }
/// Liked Songs have no version of their own; a new song or one less shows in these two.
fn state(v: &Value) -> String { format!("{} {}", v["total"], v["items"][0]["added_at"]) }
/// The same change on the screen, before Spotify has answered.
pub fn change(p: &mut Page, e: &Edit) {
    match e {
        Edit::Move { from, to } => {
            let (f, t) = (*from, *to);
            for i in &mut p.items { i.at = if i.at == f { if t > f { t - 1 } else { t } } else if f < i.at && i.at < t { i.at - 1 } else if t <= i.at && i.at < f { i.at + 1 } else { i.at }; }
            p.items.sort_by_key(|i| i.at);
        }
        Edit::Remove(uri) => {
            let gone: Vec<u32> = p.items.iter().filter(|i| i.uri == *uri).map(|i| i.at).collect();
            p.items.retain(|i| i.uri != *uri);
            for i in &mut p.items { i.at -= gone.iter().filter(|g| **g < i.at).count() as u32; }
            let n = gone.len() as u32;
            p.next = p.next.map(|x| x.saturating_sub(n));
            p.total = p.total.map(|x| x.saturating_sub(n));
            if let Some(h) = &mut p.head { h.total = h.total.map(|x| x.saturating_sub(n)); }
        }
        Edit::Add(_) => {} // the list is read again: only Spotify knows its end
    }
}
fn quota(until: u64) -> Error { Error::new(429, "QUOTA_EXCEEDED", format!("Spotify has had enough questions of this kind from your key and answers again {}. Music plays as always.", clock(until))) }
/// The same song can be on Spotify more than once; one of them is enough.
fn once(i: &Item) -> (Kind, String) { (i.kind, if i.kind == Kind::Track { crate::find::plain(&format!("{}{}", i.artists.first().map_or("", |a| &a.0), crate::lyrics::bare(&i.name))) } else { i.uri.clone() }) }
/// Everything in an answer of Spotify's that has a name of its own.
fn walk(v: &Value, f: &mut impl FnMut(Item)) {
    match v {
        Value::Object(o) => { if v["uri"].is_string() { if let Some(i) = Item::parse(v).filter(|i| !i.name.is_empty()) { f(i); } } o.values().for_each(|x| walk(x, f)); }
        Value::Array(a) => a.iter().for_each(|x| walk(x, f)),
        _ => {}
    }
}
/// The songs or artists heard most, the most frequent first. An artist looks like the cover of one of the songs.
fn most(heard: &[Heard], artists: bool) -> Vec<Item> {
    let mut n: Vec<(Item, u32)> = vec![];
    for h in heard {
        let i = if !artists { h.song.clone() } else {
            let Some((name, id)) = h.song.artists.first().filter(|a| !a.1.is_empty()).cloned() else { continue };
            Item { kind: Kind::Artist, uri: format!("spotify:artist:{id}"), id, name, images: h.song.images.clone(), ..Default::default() }
        };
        match n.iter_mut().find(|x| x.0.uri == i.uri) { Some(x) => x.1 += 1, None => n.push((i, 1)) }
    }
    n.sort_by_key(|x| std::cmp::Reverse(x.1));
    n.into_iter().take(20).map(|x| x.0).collect()
}
/// "at 14:35", or with the day when that is not today. In the PC's own time.
pub fn clock(at: u64) -> String {
    let zone = os::zone(); // seconds ahead of UTC
    let (t, n) = ((at as i64 + zone).max(0) as u64, (now() as i64 + zone).max(0) as u64);
    let hour = format!("{}:{:02}", t / 3600 % 24, t / 60 % 60);
    match t / 86400 - (n / 86400).min(t / 86400) { 0 => format!("at {hour}"), 1 => format!("tomorrow at {hour}"), d => format!("in {d} days") }
}
/// Leaves out what VOISIFY never shows; for some lists that is most of it.
fn slim(v: &mut Value) {
    match v {
        Value::Object(o) => { for k in ["available_markets", "external_ids", "external_urls", "href", "preview_url", "copyrights", "linked_from", "video_thumbnail", "added_by", "disc_number", "is_local", "popularity"] { o.remove(k); } o.values_mut().for_each(slim); }
        Value::Array(a) => a.iter_mut().for_each(slim),
        _ => {}
    }
}
/// Why the network failed last, for the report.
pub static NETWORK: Mutex<String> = Mutex::new(String::new());
fn offline(e: ureq::Error) -> Error { *NETWORK.lock().unwrap() = e.to_string(); Error::new(0, "offline", "Cannot reach Spotify. Check your connection.") }
fn items(v: &Value) -> Vec<Item> { v.as_array().into_iter().flatten().filter_map(Item::parse).collect() }
fn numbered(v: &Value, from: u32) -> Vec<Item> {
    v["items"].as_array().into_iter().flatten().enumerate().filter_map(|(i, e)| {
        // `item` is the current name of the field, `track` the old one; albums list their songs directly
        let mut t = Item::parse(&e["item"]).or_else(|| Item::parse(&e["track"])).or_else(|| Item::parse(e))?;
        t.at = from + i as u32;
        t.added = seconds(e["added_at"].as_str().unwrap_or(""));
        Some(t)
    }).collect()
}
/// Ways to sort the songs of a list; the first is the order the list has on Spotify.
pub const SORTS: [&str; 6] = ["List order", "Title", "Artist", "Album", "Added", "Length"];
/// The places of the songs in the order of `SORTS[by]`. Equal ones stay as they are in the list.
pub fn order(items: &[Item], by: u8, down: bool) -> Vec<u32> {
    let word = |s: &str| {
        let all: String = s.chars().flat_map(char::to_lowercase).map(|c| match c { 'à'..='å' | 'ā' | 'ă' | 'ą' => 'a', 'ç' | 'ć' | 'č' => 'c', 'è'..='ë' | 'ē' | 'ę' | 'ě' => 'e', 'ğ' => 'g', 'ì'..='ï' | 'ī' | 'ı' => 'i', 'ł' => 'l', 'ñ' | 'ń' | 'ň' => 'n', 'ò'..='ö' | 'ø' | 'ő' => 'o', 'ř' => 'r', 'ś' | 'ş' | 'š' | 'ș' => 's', 'ţ' | 'ț' | 'ť' => 't', 'ù'..='ü' | 'ū' | 'ů' | 'ű' => 'u', 'ý' | 'ÿ' => 'y', 'ź' | 'ż' | 'ž' => 'z', c => c }).collect();
        let bare = all.trim_start_matches(|c: char| !c.is_alphanumeric()); // “Song” belongs to S
        if bare.is_empty() { all } else { bare.to_string() }
    };
    let mut v: Vec<(String, u64, u32)> = items.iter().enumerate().map(|(n, i)| {
        let (w, x) = match by { 1 => (word(&i.name), 0), 2 => (word(i.artists.first().map_or("", |a| &a.0)), 0), 3 => (word(&i.album.0), 0), 4 => (String::new(), i.added), 5 => (String::new(), i.ms as u64), _ => (String::new(), n as u64) };
        (w, x, n as u32)
    }).collect();
    v.sort_by(|a, b| { let o = (&a.0, a.1).cmp(&(&b.0, b.1)); if down { o.reverse() } else { o } });
    v.into_iter().map(|x| x.2).collect()
}
fn unique(v: impl Iterator<Item = Item>, max: usize) -> Vec<Item> { let mut seen = std::collections::HashSet::new(); v.filter(|i| seen.insert(i.uri.clone())).take(max).collect() }
/// "2026-12-26T20:48:32.652Z" as Unix seconds.
fn seconds(iso: &str) -> u64 {
    let n = |a: usize, b: usize| iso.get(a..b).and_then(|s| s.parse::<i64>().ok()).unwrap_or(0);
    let (y, m, d) = (n(0, 4) - (n(5, 7) <= 2) as i64, n(5, 7), n(8, 10));
    let days = 365 * y + y / 4 - y / 100 + y / 400 + (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1 - 719_468;
    (days * 86400 + n(11, 13) * 3600 + n(14, 16) * 60 + n(17, 19)).max(0) as u64
}
pub fn ago(then: u64) -> String {
    let m = now().saturating_sub(then) / 60;
    match m { 0..=1 => "just now".into(), 2..=59 => format!("{m} min ago"), 60..=1439 => format!("{} h ago", (m + 30) / 60), 1440..=2879 => "yesterday".into(), _ => format!("{} days ago", (m + 720) / 1440) }
}
#[cfg(test)]
mod tests {
    #[test]
    fn changing() {
        use super::*;
        // place 2 is a song Spotify has removed: it is not shown but counts
        let page = || Page { items: [0, 1, 3, 4, 5].map(|n| Item { uri: ["a", "b", "x", "c", "a", "d"][n].into(), at: n as u32, ..Default::default() }).to_vec(), total: Some(9), next: Some(6), ..Default::default() };
        let after = |e: Edit| { let mut p = page(); change(&mut p, &e); (p.items.iter().map(|i| format!("{}{}", i.uri, i.at)).collect::<Vec<_>>().join(" "), p.total, p.next) };
        assert_eq!(after(Edit::Move { from: 0, to: 4 }).0, "b0 c2 a3 a4 d5");
        assert_eq!(after(Edit::Move { from: 5, to: 0 }).0, "d0 a1 b2 c4 a5");
        assert_eq!(after(Edit::Move { from: 1, to: 6 }).0, "a0 c2 a3 d4 b5");
        assert_eq!(after(Edit::Remove("a".into())), ("b0 c2 d3".into(), Some(7), Some(4)));
    }
    #[test]
    fn sorting() {
        use super::*;
        let i = |name: &str, by: &str, added, ms| Item { name: name.into(), artists: vec![(by.into(), String::new())], added, ms, ..Default::default() };
        let l = [i("Zorile", "Șuie", 30, 5), i("“Ăsta”", "Tei", 10, 9), i("asta 2", "sub", 20, 5), i("+", "Abba", 0, 1)];
        assert_eq!([0, 1, 2, 3, 4, 5].map(|by| order(&l, by, false)), [vec![0, 1, 2, 3], vec![3, 2, 1, 0], vec![3, 2, 0, 1], vec![0, 1, 2, 3], vec![3, 1, 2, 0], vec![3, 0, 2, 1]]);
        assert_eq!(order(&l, 5, true), [1, 0, 2, 3], "equal ones keep the order of the list");
        let v = serde_json::json!({ "items": [{ "added_at": "2026-12-26T20:48:32Z", "item": { "type": "track", "name": "x" } }] });
        assert_eq!(numbered(&v, 7).iter().map(|t| (t.at, ago(t.added).is_empty(), t.added)).next(), Some((7, false, 1_798_318_112)));
    }
    #[test]
    fn ready_and_most() {
        let mut ids: Vec<&str> = super::READY.iter().flat_map(|r| r.1.iter().map(|x| x.1)).collect();
        assert!(ids.iter().all(|i| i.len() == 22 && i.bytes().all(|b| b.is_ascii_alphanumeric())), "{ids:?}");
        ids.sort(); ids.dedup();
        assert_eq!(ids.len(), 32, "each list once");
        let h = |s: &str, a: &str| super::Heard { song: super::Item { uri: s.into(), artists: vec![(a.into(), a.into())], ..Default::default() }, ..Default::default() };
        let l = [h("1", "A"), h("2", "B"), h("3", "B"), h("2", "B"), h("4", "")];
        assert_eq!(super::most(&l, false).iter().map(|i| i.uri.as_str()).collect::<Vec<_>>(), ["2", "1", "3", "4"]);
        assert_eq!(super::most(&l, true).iter().map(|i| i.uri.as_str()).collect::<Vec<_>>(), ["spotify:artist:B", "spotify:artist:A"]);
    }
    #[test]
    fn dates() { assert_eq!(super::seconds("2026-12-26T20:48:32.652Z"), 1798318112); assert_eq!(super::seconds("2024-02-29T00:00:00Z"), 1709164800); }
}
