//! Synced lyrics for the track `MEDIA` holds: fetched once per track from LRCLIB on a worker thread and
//! reduced to the line that sings now. The island only ever reads the cache, so a slow answer never holds it up.
use super::{Media, wall_ms};
use std::sync::Mutex;
use windows::Data::Json::JsonObject;
use windows::Foundation::Uri;
use windows::Web::Http::{HttpClient, HttpStatusCode};
use windows::core::{HSTRING, h};

const MAX_OFF_MS: f64 = 10_000.0; // a cut whose length is further off than this is another recording
const RETRY_MS: u64 = 30_000; // an offline lookup is tried again half a minute later
/// An instrumental gap (a line without words) shows as a note.
const NOTE: &str = "♪";

#[derive(Debug, PartialEq)]
pub(super) struct Line {
    pub at_ms: i64,
    pub text: String,
}

#[derive(Debug)]
pub(super) enum State {
    Loading,
    Synced(Vec<Line>),
    NotFound,
    Offline,
}

#[derive(Clone, PartialEq, Eq)]
struct Key {
    title: String,
    artist: String,
    len: i64,
}

/// What we know about the track last asked for, and when an Offline answer came in.
static CACHE: Mutex<Option<(Key, State, u64)>> = Mutex::new(None);

/// "01:23.45" in ms. The fraction may have any number of digits.
fn stamp(s: &str) -> Option<i64> {
    let (min, rest) = s.split_once(':')?;
    let (sec, frac) = rest.split_once('.').unwrap_or((rest, "0"));
    let ms = format!("{frac:0<3}").get(..3)?.parse::<u32>().ok()?;
    Some((i64::from(min.parse::<u32>().ok()?) * 60 + i64::from(sec.parse::<u32>().ok()?)) * 1000 + i64::from(ms))
}

fn parse_lrc(text: &str) -> Vec<Line> {
    let mut out = Vec::new();
    for mut rest in text.lines() {
        let mut stamps = Vec::new(); // a repeated line carries several
        while let Some((at, tail)) = rest.strip_prefix('[').and_then(|r| r.split_once(']')).and_then(|(s, tail)| Some((stamp(s)?, tail))) {
            stamps.push(at);
            rest = tail;
        }
        let text = rest.trim();
        out.extend(stamps.into_iter().map(|at| Line { at_ms: at, text: if text.is_empty() { NOTE.into() } else { text.into() } }));
    }
    out.sort_by_key(|l| l.at_ms);
    out
}

/// The line that sings at this position; None before the first one.
fn line_at(lines: &[Line], pos_ms: i64) -> Option<&str> {
    let i = lines.partition_point(|l| l.at_ms <= pos_ms).checked_sub(1)?;
    Some(lines.get(i)?.text.as_str())
}

/// LRCLIB also has previews and live recordings, whose lines come at other times.
fn fits(song: &JsonObject, len_ms: i64) -> bool {
    len_ms == 0 || song.GetNamedNumber(h!("duration")).ok().is_none_or(|s| (s * 1000.0 - len_ms as f64).abs() <= MAX_OFF_MS)
}

fn escape(s: &str) -> String {
    Uri::EscapeComponent(&HSTRING::from(s)).unwrap_or_default().to_string()
}

fn get(url: &str) -> windows::core::Result<(HttpStatusCode, String)> {
    let client = HttpClient::new()?;
    client.DefaultRequestHeaders()?.UserAgent()?.TryParseAdd(&concat!("WinRust-topbar/", env!("CARGO_PKG_VERSION")).into())?;
    let answer = client.GetAsync(&Uri::CreateUri(&url.into())?)?.join()?;
    Ok((answer.StatusCode()?, answer.Content()?.ReadAsStringAsync()?.join()?.to_string()))
}

fn fetch(key: &Key) -> State {
    // the exact length first, then any that is close; all artist names first, then only the first one
    let exact = format!("&duration={}", (key.len + 500) / 1000);
    let artists: Vec<&str> = std::iter::once(key.artist.as_str()).chain(key.artist.split_once(", ").map(|(f, _)| f)).collect();
    for (len, artist) in [exact.as_str(), ""].into_iter().flat_map(|len| artists.iter().copied().map(move |a| (len, a))) {
        match get(&format!("https://lrclib.net/api/get?artist_name={}&track_name={}{len}", escape(artist), escape(&key.title))) {
            Ok((HttpStatusCode::Ok, body)) => {
                let Ok(song) = JsonObject::Parse(&body.into()) else { continue };
                let lines = parse_lrc(&song.GetNamedString(h!("syncedLyrics")).unwrap_or_default().to_string()); // null: only plain lyrics
                if !lines.is_empty() && fits(&song, key.len) {
                    return State::Synced(lines);
                }
            }
            // the service does not know the song (404) or cannot look for it (400: no artist)
            Ok((s, _)) if s.0 / 100 == 4 && s != HttpStatusCode::TooManyRequests => {}
            _ => return State::Offline,
        }
    }
    State::NotFound
}

/// A track was read: ask for its lyrics once. The answer lands in `CACHE` when it comes.
pub(super) fn note_track(m: &Media) {
    if m.title.trim().is_empty() {
        return;
    }
    let key = Key { title: m.title.clone(), artist: m.artist.clone(), len: m.len };
    let now = wall_ms();
    let job = {
        let mut c = CACHE.lock().unwrap();
        match c.as_mut() {
            Some(e) if e.0 == key => {
                let retry = matches!(e.1, State::Offline) && now.saturating_sub(e.2) >= RETRY_MS;
                if retry {
                    e.2 = now;
                }
                retry
            }
            _ => {
                *c = Some((key.clone(), State::Loading, 0));
                true
            }
        }
    };
    if !job {
        return;
    }
    crate::shared::spawn(move || {
        unsafe { let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED); }
        let state = fetch(&key);
        let at = if matches!(state, State::Offline) { wall_ms() } else { 0 };
        if let Ok(mut c) = CACHE.lock() {
            if c.as_ref().is_some_and(|e| e.0 == key) {
                *c = Some((key, state, at));
            }
        }
    });
}

/// The line singing under this track now, if the cache has lyrics for exactly it.
pub(super) fn current(m: &Media, pos_ms: i64) -> Option<String> {
    let c = CACHE.lock().ok()?;
    let (key, state, _) = c.as_ref()?;
    if key.title != m.title || key.artist != m.artist || key.len != m.len {
        return None;
    }
    match state {
        State::Synced(lines) => line_at(lines, pos_ms).map(ToOwned::to_owned),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn l(at_ms: i64, text: &str) -> Line {
        Line { at_ms, text: text.into() }
    }

    #[test]
    fn parses_lrc() {
        let s = "[ar:Test]\n[00:01.50] Hi\n[00:03.5][00:10.050]Yo\n[00:05.00]\n[xx:yy]broken\n";
        assert_eq!(parse_lrc(s), [l(1500, "Hi"), l(3500, "Yo"), l(5000, "♪"), l(10050, "Yo")]);
        assert_eq!(parse_lrc("[100:00.00][Chorus] Hey\r\n"), [l(6_000_000, "[Chorus] Hey")]);
    }

    #[test]
    fn the_line_follows_the_position() {
        let v = vec![l(1000, "a"), l(3000, "b"), l(5000, "c")];
        assert_eq!(line_at(&v, 0), None);
        assert_eq!(line_at(&v, 1000), Some("a"));
        assert_eq!(line_at(&v, 2999), Some("a"));
        assert_eq!(line_at(&v, 5000), Some("c"));
        assert_eq!(line_at(&v, 99_000), Some("c"));
    }
}
