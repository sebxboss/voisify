//! The words of a song, from LRCLIB (lrclib.net), a free collection made by its users. Asked only while the lyrics are open; title,
//! artist, album and length of the song go there, nothing about the listener.
use crate::{spotify::{agent, Item}, store};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{fs, time::Duration};

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Line { pub ms: u32, pub text: String, /// where a word ends in `text`, and when it starts
    pub words: Vec<(usize, u32)> }
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Lyrics { pub lines: Vec<Line>, pub timed: bool, pub instrumental: bool }

/// "[01:23.45] words", several times per line allowed, "<01:23.45>" before single words where the collection has them.
pub fn parse(lrc: &str) -> Vec<Line> {
    let time = |s: &str| -> Option<u32> { let (m, s) = s.split_once(':')?; Some((m.trim().parse::<u32>().ok()? * 60_000) + (s.replace(':', ".").parse::<f32>().ok().filter(|v| (0. ..60.).contains(v))? * 1000.).round() as u32) };
    let mut out = vec![];
    for l in lrc.lines() {
        let (mut rest, mut at) = (l.trim(), vec![]);
        while let Some((t, more)) = rest.strip_prefix('[').and_then(|r| r.split_once(']')) { match time(t) { Some(t) => at.push(t), None => break } rest = more.trim_start(); }
        if at.is_empty() { continue; }
        let (mut text, mut words) = (String::new(), vec![]);
        let mut start = None;
        while let Some(i) = rest.find('<') {
            let Some((t, more)) = rest[i + 1..].split_once('>') else { break };
            let Some(t) = time(t) else { break };
            text.push_str(&rest[..i]);
            if let Some(s) = start.take() { words.push((text.len(), s)); }
            start = Some(t);
            rest = more;
        }
        text.push_str(rest);
        if let Some(s) = start { if !rest.trim().is_empty() { words.push((text.len(), s)); } }
        let lead = text.len() - text.trim_start().len();
        let text2 = text.trim().to_string();
        let words: Vec<_> = words.into_iter().map(|(e, t)| (e.saturating_sub(lead).min(text2.len()), t)).collect();
        for t in &at { out.push(Line { ms: *t, text: text2.clone(), words: if at.len() == 1 { words.clone() } else { vec![] } }); }
    }
    out.sort_by_key(|l| l.ms);
    out.dedup_by(|b, a| a.text.is_empty() && b.text.is_empty());
    out
}
fn read(v: &Value) -> Option<Lyrics> {
    let timed = v["syncedLyrics"].as_str().map(parse).unwrap_or_default();
    if timed.iter().any(|l| !l.text.is_empty()) { return Some(Lyrics { lines: timed, timed: true, instrumental: false }); }
    if v["instrumental"] == true { return Some(Lyrics { instrumental: true, ..Default::default() }); }
    let plain = v["plainLyrics"].as_str().filter(|p| !p.trim().is_empty())?;
    Some(Lyrics { lines: plain.lines().map(|l| Line { text: l.trim().into(), ..Default::default() }).collect(), ..Default::default() })
}
/// A title without what only Spotify adds: "Song (feat. X) - Remastered 2011" is "Song".
pub fn bare(title: &str) -> String {
    let t = title.split(" - ").next().unwrap_or(title);
    let low = t.to_lowercase();
    let cut = ["(feat", "(ft", "(with ", "[feat", "[ft", " feat. ", " ft. "].iter().filter_map(|m| low.find(m)).filter(|i| t.is_char_boundary(*i)).min().unwrap_or(t.len());
    let s = t[..cut].trim();
    if s.is_empty() { title.trim().into() } else { s.into() }
}

/// `Ok(None)`: nobody has written them down yet.
pub fn fetch(i: &Item) -> Result<Option<Lyrics>, String> {
    let artist = i.artists.first().map(|a| a.0.as_str()).unwrap_or("");
    if i.name.is_empty() || artist.is_empty() { return Ok(None); }
    let file = store::dir().join("cache/lyrics").join(Sha256::digest(i.uri.as_bytes())[..12].iter().map(|b| format!("{b:02x}")).collect::<String>());
    if let Ok(b) = fs::read(&file) {
        let v: Value = serde_json::from_slice(&b).unwrap_or_default();
        let old = fs::metadata(&file).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_none_or(|d| d > Duration::from_secs(3 * 86400));
        if !v.is_null() || !old { return Ok(read(&v)); } // "nobody has them" is asked again after some days
    }
    let base = if cfg!(debug_assertions) { std::env::var("VOISIFY_TEST_SERVER").map(|s| s + "/lyrics").unwrap_or("https://lrclib.net/api".into()) } else { "https://lrclib.net/api".into() };
    let ask = |path: &str, q: &[(&str, &str)]| -> Result<Option<Value>, String> {
        let mut r = agent(15).get(format!("{base}/{path}")).query_pairs(q.iter().copied()).call().map_err(|_| "The lyrics service cannot be reached.".to_string())?;
        match r.status().as_u16() { 200 => Ok(r.body_mut().with_config().limit(8 << 20).read_json().ok()), 404 | 400 => Ok(None), s => Err(format!("The lyrics service does not answer now (error {s}).")) }
    };
    let secs = (i.ms as f64 / 1000.).round().to_string();
    let mut v = ask("get", &[("track_name", &i.name), ("artist_name", artist), ("album_name", &i.album.0), ("duration", &secs)])?;
    if !v.as_ref().is_some_and(|v| v["syncedLyrics"].is_string()) {
        // the same song under a slightly different name: about as long, and with times if there is one
        let all = ask("search", &[("track_name", &bare(&i.name)), ("artist_name", artist)])?;
        let best = all.as_ref().and_then(|a| a.as_array()).into_iter().flatten()
            .filter(|x| (x["duration"].as_f64().unwrap_or(0.) - i.ms as f64 / 1000.).abs() < 4. && (x["syncedLyrics"].is_string() || x["plainLyrics"].is_string()))
            .min_by_key(|x| (!x["syncedLyrics"].is_string(), ((x["duration"].as_f64().unwrap_or(0.) - i.ms as f64 / 1000.).abs() * 100.) as i64)).cloned();
        if best.as_ref().is_some_and(|b| v.is_none() || b["syncedLyrics"].is_string()) { v = best; }
    }
    let _ = fs::create_dir_all(file.parent().unwrap());
    let kept = v.as_ref().map_or(Value::Null, |v| serde_json::json!({ "syncedLyrics": v["syncedLyrics"], "plainLyrics": if v["syncedLyrics"].is_string() { Value::Null } else { v["plainLyrics"].clone() }, "instrumental": v["instrumental"] }));
    let _ = fs::write(&file, kept.to_string());
    Ok(read(&kept))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn times() {
        let l = parse("[ar:Nobody]\n[00:12.00] First invented line\n[00:15.5][01:15.50]Comes twice\n\n[00:20.123]\n[00:21.00]\n[bad]no\n[01:00.00] <01:00.00> Lit <01:00.40> word <01:01.00> by word");
        assert_eq!(l.iter().map(|x| x.ms).collect::<Vec<_>>(), [12000, 15500, 20123, 60000, 75500]);
        assert_eq!((l[0].text.as_str(), l[4].text.as_str()), ("First invented line", "Comes twice"));
        let w = &l[3];
        assert_eq!(w.words.iter().map(|x| x.1).collect::<Vec<_>>(), [60000, 60400, 61000]);
        assert!(w.words.iter().all(|x| w.text.is_char_boundary(x.0)) && w.words[2].0 == w.text.len(), "{w:?}");
    }
    #[test]
    fn titles() {
        for (a, b) in [("Night Bus (feat. Somebody) - Remastered 2011", "Night Bus"), ("Ploaie ft. Cineva", "Ploaie"), ("(Intro)", "(Intro)"), ("Straße", "Straße")] { assert_eq!(bare(a), b); }
    }
}
