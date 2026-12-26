//! What Windows knows about playing media (System Media Transport Controls): one list shared by
//! desktop players and browsers.
use crate::avengers::icon;
use base64::{engine::general_purpose::STANDARD, Engine};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use windows::core::{Interface, Result as WinResult, RuntimeType};
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as Session, GlobalSystemMediaTransportControlsSessionManager as Manager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
};
use windows::Storage::Streams::{DataReader, IInputStream, IRandomAccessStreamReference};

/// A player that does not answer must not block the plugin.
const PATIENCE: Duration = Duration::from_secs(3);
/// Browsers announce the title first and the picture a little later.
const PICTURE_MAY_CHANGE: Duration = Duration::from_secs(8);
const PICTURE_LIMIT: u64 = 16 << 20;
/// Streams without an end have no sensible length: Edge reports an overflowed, negative one.
const ENDLESS: f64 = 30.0 * 86_400.0;
/// Seconds between 1601 (Windows) and 1970 (Unix).
const EPOCH_GAP: f64 = 11_644_473_600.0;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Length {
    /// The player does not tell.
    Unknown,
    Live,
    Seconds(f64),
}

#[derive(Clone, PartialEq, Debug)]
pub enum Picture {
    None,
    /// Data URI of a square cover or preview.
    Cover(Arc<str>),
    /// Data URI of the application icon.
    Icon(Arc<str>),
}

#[derive(Clone, PartialEq, Debug)]
pub struct Playing {
    pub app: String,
    pub running: bool,
    pub length: Length,
    /// Position in seconds, valid at the time `at` (seconds since 1601).
    pub position: f64,
    pub at: f64,
    pub rate: f64,
    pub picture: Picture,
}

impl Playing {
    /// Position now; players report it only from time to time.
    pub fn position_at(&self, now: f64) -> f64 {
        let age = now - self.at;
        // Some players leave the time of the report empty.
        let moved = if self.running && (0.0..ENDLESS).contains(&age) { age * self.rate } else { 0.0 };
        let end = if let Length::Seconds(s) = self.length { s } else { f64::MAX };
        (self.position + moved).clamp(0.0, end)
    }
}

pub fn now() -> f64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64()) + EPOCH_GAP
}

pub fn length(start: f64, end: f64) -> Length {
    match end - start {
        0.0 => Length::Unknown,
        s if !(0.0..ENDLESS).contains(&s) => Length::Live,
        s => Length::Seconds(s),
    }
}

/// 2 for playing, 1 for paused, 0 for sessions with nothing to show.
fn rank(status: Status) -> u8 {
    match status {
        Status::Playing | Status::Changing => 2,
        Status::Paused => 1,
        _ => 0,
    }
}

/// A playing session goes first; among equals the one Windows considers current.
pub fn choose(ranks: &[u8], current: Option<usize>) -> Option<usize> {
    let best = *ranks.iter().max().filter(|r| **r > 0)?;
    current.filter(|c| ranks.get(*c) == Some(&best)).or_else(|| ranks.iter().position(|r| *r == best))
}

fn finish<T: RuntimeType + 'static>(op: windows_future::IAsyncOperation<T>) -> Option<T> {
    let (tx, rx) = mpsc::channel();
    op.when(move |_| {
        let _ = tx.send(());
    })
    .ok()?;
    rx.recv_timeout(PATIENCE).ok()?;
    op.GetResults().ok()
}

fn bytes(reference: &IRandomAccessStreamReference) -> Option<Vec<u8>> {
    let stream = finish(reference.OpenReadAsync().ok()?)?;
    let size = stream.Size().ok().filter(|s| (1..=PICTURE_LIMIT).contains(s))?;
    let reader = DataReader::CreateDataReader(&stream.cast::<IInputStream>().ok()?).ok()?;
    let loaded: u32 = finish(reader.LoadAsync(size as u32).ok()?.cast().ok()?)?;
    let mut data = vec![0; loaded as usize];
    reader.ReadBytes(&mut data).ok()?;
    Some(data)
}

/// Names to look the icon up by. Browsers append the profile to theirs.
fn names(app: &str) -> impl Iterator<Item = &str> {
    std::iter::once(app).chain(app.split_once('.').map(|(name, _)| name))
}

/// The picture of the last track, so that it is decoded only once.
struct Cached {
    track: String,
    since: Instant,
    raw: u64,
    picture: Picture,
}

struct Source {
    manager: Manager,
    cached: Option<Cached>,
}

fn seconds(ticks: i64) -> f64 {
    ticks as f64 / 1e7
}

impl Source {
    fn open() -> Option<Source> {
        Some(Source { manager: finish(Manager::RequestAsync().ok()?)?, cached: None })
    }

    fn sessions(&self) -> Vec<Session> {
        self.manager.GetSessions().map(|s| s.into_iter().collect()).unwrap_or_default()
    }

    fn read(&mut self) -> Option<Playing> {
        let sessions = self.sessions();
        let ranks: Vec<u8> = sessions
            .iter()
            .map(|s| s.GetPlaybackInfo().and_then(|i| i.PlaybackStatus()).map_or(0, rank))
            .collect();
        let app = |s: &Session| s.SourceAppUserModelId().map(|a| a.to_string()).unwrap_or_default();
        let current = self.manager.GetCurrentSession().ok().map(|c| app(&c));
        let current = current.and_then(|c| sessions.iter().position(|s| app(s) == c));
        let Some(chosen) = choose(&ranks, current) else {
            self.cached = None;
            return None;
        };
        let session = &sessions[chosen];
        let info = session.GetPlaybackInfo().ok()?;
        let (start, end, position, at) = session
            .GetTimelineProperties()
            .and_then(|t| {
                Ok((
                    seconds(t.StartTime()?.Duration),
                    seconds(t.EndTime()?.Duration),
                    seconds(t.Position()?.Duration),
                    seconds(t.LastUpdatedTime()?.UniversalTime),
                ))
            })
            .unwrap_or_default();
        let app = app(session);
        Some(Playing {
            running: ranks[chosen] == 2,
            length: length(start, end),
            position: position - start,
            at,
            rate: info.PlaybackRate().and_then(|r| r.Value()).unwrap_or(1.0),
            picture: self.picture(session, &app),
            app,
        })
    }

    fn picture(&mut self, session: &Session, app: &str) -> Picture {
        let known = self.cached.as_ref().map(|c| c.picture.clone()).unwrap_or(Picture::None);
        let Some(media) = session.TryGetMediaPropertiesAsync().ok().and_then(finish) else { return known };
        let part = |r: WinResult<windows::core::HSTRING>| r.map(|s| s.to_string()).unwrap_or_default();
        let track = [app.to_string(), part(media.Title()), part(media.Artist()), part(media.AlbumTitle())].join("\n");
        let old = self.cached.take().filter(|c| c.track == track);
        if let Some(c) = &old {
            if c.since.elapsed() > PICTURE_MAY_CHANGE {
                self.cached = old;
                return known;
            }
        }
        let raw = media.Thumbnail().ok().and_then(|t| bytes(&t));
        let hash = raw.as_deref().map_or(0, crate::deck::hash);
        let since = old.as_ref().map_or_else(Instant::now, |c| c.since);
        let picture = match old {
            Some(c) if c.raw == hash => c.picture,
            _ => raw
                .and_then(|r| icon::cover(&r))
                .map(|jpeg| Picture::Cover(format!("data:image/jpeg;base64,{}", STANDARD.encode(jpeg)).into()))
                .or_else(|| {
                    let png = names(app).find_map(|n| icon::of_file(&format!(r"shell:AppsFolder\{n}")))?;
                    Some(Picture::Icon(format!("data:image/png;base64,{}", STANDARD.encode(png)).into()))
                })
                .unwrap_or(Picture::None),
        };
        self.cached = Some(Cached { track, since, raw: hash, picture: picture.clone() });
        picture
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Command {
    Toggle,
    Next,
}

static SOURCE: Mutex<Option<Source>> = Mutex::new(None);

fn with<T>(f: impl FnOnce(&mut Source) -> Option<T>) -> Option<T> {
    let mut source = SOURCE.lock().ok()?;
    if source.is_none() {
        *source = Source::open();
    }
    f(source.as_mut()?)
}

/// Blocks while players answer; call it from a background thread.
pub fn read() -> Option<Playing> {
    with(Source::read)
}

/// Controls the player shown on the key, even when another one became current meanwhile.
pub fn control(app: &str, command: Command) -> bool {
    with(|source| {
        let session = source.sessions().into_iter().find(|s| s.SourceAppUserModelId().is_ok_and(|a| a == app))?;
        let can = session.GetPlaybackInfo().ok()?.Controls().ok()?;
        finish(match command {
            Command::Toggle => session.TryTogglePlayPauseAsync().ok()?,
            Command::Next if can.IsNextEnabled().ok()? => session.TrySkipNextAsync().ok()?,
            Command::Next => return None,
        })
    })
    .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn playing(running: bool, length: Length) -> Playing {
        Playing { app: "a".into(), running, length, position: 10.0, at: 1000.0, rate: 2.0, picture: Picture::None }
    }

    #[test]
    fn playing_session_goes_first() {
        assert_eq!(choose(&[], None), None);
        assert_eq!(choose(&[0, 0], Some(0)), None);
        assert_eq!(choose(&[1, 2], Some(0)), Some(1));
        assert_eq!(choose(&[2, 2], Some(1)), Some(1));
        assert_eq!(choose(&[0, 1, 1], Some(0)), Some(1));
        assert_eq!(choose(&[2, 1], None), Some(0));
    }

    #[test]
    fn length_of_streams() {
        assert_eq!(length(0.0, 0.0), Length::Unknown);
        assert_eq!(length(5.0, 65.0), Length::Seconds(60.0));
        assert_eq!(length(0.0, i64::MAX as f64 / 1e7), Length::Live);
        assert_eq!(length(0.0, seconds(-10)), Length::Live); // as Edge reports it
    }

    #[test]
    fn application_names() {
        assert_eq!(names("Brave").collect::<Vec<_>>(), ["Brave"]);
        assert_eq!(names("MSEdge.Profile1").collect::<Vec<_>>(), ["MSEdge.Profile1", "MSEdge"]);
    }

    #[test]
    fn position_moves_only_while_playing() {
        assert_eq!(playing(true, Length::Seconds(100.0)).position_at(1005.0), 20.0);
        assert_eq!(playing(false, Length::Seconds(100.0)).position_at(1005.0), 10.0);
        assert_eq!(playing(true, Length::Seconds(100.0)).position_at(9000.0), 100.0);
        // A clock set back, or a player that does not say when it reported.
        assert_eq!(playing(true, Length::Seconds(100.0)).position_at(900.0), 10.0);
        let undated = Playing { at: 0.0, ..playing(true, Length::Seconds(100.0)) };
        assert_eq!(undated.position_at(now()), 10.0);
    }

    /// Needs something playing or paused: cargo test media -- --ignored --nocapture
    #[test]
    #[ignore]
    fn reads_this_computer() {
        let start = Instant::now();
        let p = read().expect("nothing is playing");
        println!("{} running={} {:?} at {:.1} in {:?}", p.app, p.running, p.length, p.position_at(now()), start.elapsed());
    }
}
