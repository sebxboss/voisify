//! The media keys and the small player Windows shows on the lock screen and next to the volume.
#[cfg(windows)]
mod imp {
    use crate::app::{Now, Source};
    use souvlaki::{MediaControlEvent as E, MediaControls, MediaMetadata, MediaPlayback, MediaPosition, PlatformConfig};
    use std::{cell::RefCell, time::Duration};
    thread_local!(static C: RefCell<Option<(MediaControls, String)>> = const { RefCell::new(None) });
    pub fn start(hwnd: isize, act: impl Fn(&'static str) + Send + 'static) {
        let Ok(mut m) = MediaControls::new(PlatformConfig { dbus_name: "voisify", display_name: "VOISIFY", hwnd: Some(hwnd as *mut _) }) else { return };
        let _ = m.attach(move |e| act(match e { E::Play | E::Pause | E::Toggle => "toggle", E::Next => "next", E::Previous => "previous", _ => return }));
        C.with(|c| *c.borrow_mut() = Some((m, String::new())));
    }
    pub fn show(n: &Now) {
        C.with(|c| {
            let mut c = c.borrow_mut();
            let Some((m, last)) = &mut *c else { return };
            if n.source != Source::Here { if !last.is_empty() { last.clear(); let _ = m.set_playback(MediaPlayback::Stopped); } return; }
            if *last != n.item.uri {
                *last = n.item.uri.clone();
                let by = n.item.by();
                let _ = m.set_metadata(MediaMetadata { title: Some(&n.item.name), artist: Some(&by), album: Some(&n.item.album.0), cover_url: n.item.image(300.), duration: Some(Duration::from_millis(n.item.ms as u64)) });
            }
            let p = Some(MediaPosition(Duration::from_millis(n.ms() as u64)));
            let _ = m.set_playback(if n.playing { MediaPlayback::Playing { progress: p } } else { MediaPlayback::Paused { progress: p } });
        });
    }
}
#[cfg(not(windows))]
mod imp { pub fn start(_: isize, _: impl Fn(&'static str) + Send + 'static) {} pub fn show(_: &crate::app::Now) {} }
pub use imp::*;
