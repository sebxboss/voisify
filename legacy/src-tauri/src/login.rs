//! Spotify sends the browser back to this address after sign-in. PKCE, so there is no client secret anywhere.
use std::{
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    sync::{
        atomic::{AtomicU32, Ordering::SeqCst},
        mpsc,
    },
    time::{Duration, Instant},
};

/// Must match REDIRECT in ui/js/spotify.js and the address registered in the Spotify dashboard.
const ADDR: &str = "127.0.0.1:43127";
static ATTEMPT: AtomicU32 = AtomicU32::new(0);

#[tauri::command]
pub async fn login(app: tauri::AppHandle, url: String, state: String) -> Result<String, String> {
    if !url.starts_with("https://accounts.spotify.com/authorize?") {
        return Err("blocked link".into());
    }
    tauri::async_runtime::spawn_blocking(move || wait_for_code(&app, &url, &state)).await.map_err(|e| e.to_string())?
}

fn wait_for_code(app: &tauri::AppHandle, url: &str, state: &str) -> Result<String, String> {
    let me = ATTEMPT.fetch_add(1, SeqCst) + 1; // a second click replaces the first attempt
    let listener = (0..20)
        .find_map(|i| {
            if i > 0 { std::thread::sleep(Duration::from_millis(100)) }
            TcpListener::bind(ADDR).ok()
        })
        .ok_or_else(|| format!("Another program is using {ADDR}, so Spotify cannot report back."))?;
    listener.set_nonblocking(true).map_err(|e| e.to_string())?;
    // Windows may hand the link to the browser through COM, which only the main thread has set up.
    let (tx, rx) = mpsc::channel();
    let link = url.to_owned();
    app.run_on_main_thread(move || {
        let _ = tx.send(crate::os::open(&link));
    })
    .map_err(|e| e.to_string())?;
    rx.recv().map_err(|e| e.to_string())??;

    let end = Instant::now() + Duration::from_secs(300);
    while Instant::now() < end {
        if ATTEMPT.load(SeqCst) != me {
            return Err("replaced".into());
        }
        let Ok((mut stream, _)) = listener.accept() else {
            std::thread::sleep(Duration::from_millis(80));
            continue;
        };
        let target = read_target(&mut stream).unwrap_or_default();
        match parse_callback(&target, state) {
            Some(Ok(code)) => {
                reply(&mut stream, "200 OK", "VOISIFY is connected", "You can close this tab and go back to the app.");
                return Ok(code);
            }
            Some(Err(why)) => {
                reply(&mut stream, "200 OK", "Spotify was not connected", "Go back to VOISIFY and try again.");
                return Err(why);
            }
            None => reply(&mut stream, "404 Not Found", "Nothing here", ""),
        }
    }
    Err("Spotify sign-in timed out. Try again.".into())
}

fn read_target(s: &mut TcpStream) -> Option<String> {
    s.set_nonblocking(false).ok()?;
    s.set_read_timeout(Some(Duration::from_secs(2))).ok()?;
    let mut buf = [0u8; 8192]; // the whole request: closing with some of it unread makes Windows drop our answer
    let mut n = 0;
    while n < buf.len() && !buf[..n].windows(4).any(|w| w == b"\r\n\r\n") {
        match s.read(&mut buf[n..]) {
            Ok(k) if k > 0 => n += k,
            _ => break,
        }
    }
    let line = std::str::from_utf8(&buf[..n]).ok()?.lines().next()?;
    line.strip_prefix("GET ")?.split(' ').next().map(str::to_owned)
}

/// None: not the callback (favicon, or a page guessing the state). Some(Err): the user said no.
fn parse_callback(target: &str, state: &str) -> Option<Result<String, String>> {
    let query = target.strip_prefix("/callback?")?;
    let get = |k: &str| query.split('&').find_map(|p| p.split_once('=').filter(|(a, _)| *a == k).map(|(_, v)| v));
    if get("state")? != state {
        return None;
    }
    match (get("code"), get("error")) {
        (Some(c), _) if !c.is_empty() => Some(Ok(c.to_owned())),
        (_, Some("access_denied")) => Some(Err("You cancelled the Spotify sign-in.".into())),
        (_, e) => Some(Err(format!("Spotify said: {}", e.unwrap_or("no code")))),
    }
}

fn reply(s: &mut TcpStream, status: &str, title: &str, text: &str) {
    let body = format!(
        "<!doctype html><meta charset=utf-8><title>{title}</title><body style=\"margin:0;height:100vh;display:grid;\
         place-content:center;text-align:center;background:#07060B;color:#F5F3FF;font:16px system-ui\">\
         <h1 style=\"font-weight:600;margin:0 0 8px\">{title}</h1><p style=\"color:#9892A6;margin:0\">{text}</p>"
    );
    let _ = write!(
        s,
        "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
}

#[cfg(test)]
mod tests {
    use super::parse_callback as p;

    #[test]
    fn callback() {
        assert_eq!(p("/callback?code=AQ-b_1&state=xyz", "xyz"), Some(Ok("AQ-b_1".into())));
        assert_eq!(p("/callback?state=xyz&code=AQ", "xyz"), Some(Ok("AQ".into())));
        assert_eq!(p("/callback?code=AQ&state=other", "xyz"), None);
        assert_eq!(p("/callback?code=AQ", "xyz"), None);
        assert_eq!(p("/favicon.ico", "xyz"), None);
        assert!(p("/callback?error=access_denied&state=xyz", "xyz").unwrap().is_err());
        assert!(p("/callback?code=&state=xyz", "xyz").unwrap().is_err());
    }
}
