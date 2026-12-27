//! Other systems have no such copy. For the tests the panel behaves as if there were one, and writes down what it was asked for.
use std::sync::Mutex;
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Wish { pub on: bool, pub pid: u32, pub bands: [f32; 10], pub boost: f32, pub watch: bool }
#[derive(Clone, PartialEq, Debug)]
#[allow(dead_code)]
pub enum State { Off, Waiting, On, Failed(String) }
pub struct Sound { wish: Mutex<Option<Wish>> }
impl Sound {
    pub fn new(_: impl Fn() + Send + 'static, _: impl Fn(&str) + Send + 'static) -> Self { Sound { wish: Mutex::new(None) } }
    pub fn set(&self, w: Wish) {
        let mut o = self.wish.lock().unwrap();
        if *o == Some(w) { return; }
        if cfg!(debug_assertions) { if let Some(d) = std::env::var_os("VOISIFY_TEST_DIR") { let _ = std::fs::write(std::path::Path::new(&d).join("sound"), serde_json::json!({ "on": w.on, "pid": w.pid, "bands": w.bands, "boost": w.boost }).to_string()); } }
        *o = Some(w);
    }
    pub fn state(&self) -> State { if self.wish.lock().unwrap().is_some_and(|w| w.on) { State::On } else { State::Off } }
    pub fn meters(&self) -> [f32; 10] {
        if !self.wish.lock().unwrap().is_some_and(|w| w.on && w.watch) { return [0.; 10]; }
        let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0., |d| (d.as_millis() % 100_000) as f32 / 1000.);
        std::array::from_fn(|n| (0.72 - n as f32 * 0.045 + 0.16 * (t * (3. + n as f32 * 0.7) + n as f32).sin()).clamp(0., 1.))
    }
    pub fn end(&mut self) {}
}
