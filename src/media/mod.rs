//! Cover or preview of what is playing, with progress. A short press plays or pauses, holding skips
//! to the next track.
mod source;

use crate::deck::{Deck, Key, Msg};
use serde_json::Value;
pub use source::Playing;
use source::{Command, Length, Picture};
use std::time::{Duration, Instant};

const LONG_PRESS: Duration = Duration::from_millis(500);
/// How often Windows is asked; between that the position is calculated.
const POLL: Duration = Duration::from_secs(1);
const POLL_IDLE: Duration = Duration::from_secs(2);
/// Players need a moment to report the result of a command.
const SETTLE: Duration = Duration::from_millis(300);

const GREEN: &str = "#4cc864";
const PAUSED: &str = "#888888";

/// Remaining time: -2:14 or -1:02:03.
fn remaining(seconds: f64) -> String {
    let s = seconds.max(0.0).ceil() as u64;
    match s / 3600 {
        0 => format!("-{}:{:02}", s / 60, s % 60),
        h => format!("-{h}:{:02}:{:02}", s / 60 % 60, s % 60),
    }
}

fn note() -> &'static str {
    r##"<path d="M58 96V48L96 40V88" fill="none" stroke="#555555" stroke-width="7" stroke-linejoin="round"/><ellipse cx="48" cy="97" rx="12" ry="9" fill="#555555"/><ellipse cx="86" cy="89" rx="12" ry="9" fill="#555555"/>"##
}

fn render(playing: Option<&Playing>, show_time: bool, now: f64) -> String {
    let mut out = String::from(r##"<rect width="144" height="144" fill="#101010"/>"##);
    let Some(p) = playing else { return out + note() };
    let image = |uri: &str, x: i32, y: i32, size: i32| {
        format!(r#"<image x="{x}" y="{y}" width="{size}" height="{size}" xmlns:xlink="http://www.w3.org/1999/xlink" xlink:href="{uri}"/>"#)
    };
    match &p.picture {
        Picture::Cover(uri) => out += &image(uri, 0, 0, 144),
        Picture::Icon(uri) => out += &image(uri, 32, 10, 80),
        Picture::None => out += note(),
    }
    if !p.running {
        out += r##"<rect width="144" height="144" fill="#000000" fill-opacity="0.55"/><rect x="54" y="32" width="12" height="44" rx="3" fill="#ffffff"/><rect x="78" y="32" width="12" height="44" rx="3" fill="#ffffff"/>"##;
    }
    let label = match p.length {
        Length::Unknown => return out,
        Length::Live => Some("LIVE".to_string()),
        Length::Seconds(s) => show_time.then(|| remaining(s - p.position_at(now))),
    };
    let top = if label.is_some() { 98 } else { 120 };
    out += &format!(r##"<rect y="{top}" width="144" height="{}" fill="#101010" fill-opacity="0.8"/>"##, 144 - top);
    if let Some(text) = label {
        // Without a bar the label sits in the middle of the strip.
        let y = if p.length == Length::Live { 129 } else { 121 };
        let color = if p.running { "#ffffff" } else { "#aaaaaa" };
        out += &format!(
            r#"<text x="72" y="{y}" font-family="Segoe UI, Arial" font-size="23" font-weight="bold" text-anchor="middle" fill="{color}">{text}</text>"#
        );
    }
    if let Length::Seconds(s) = p.length {
        let width = (120.0 * p.position_at(now) / s).round();
        let color = if p.running { GREEN } else { PAUSED };
        out += r##"<rect x="12" y="128" width="120" height="8" fill="#444444"/>"##;
        out += &format!(r#"<rect x="12" y="128" width="{width}" height="8" fill="{color}"/>"#);
    }
    out
}

#[derive(Default)]
pub struct Media {
    hide_time: bool,
    playing: Option<Playing>,
    pressed: Option<Instant>,
    asking: bool,
    ask_after: Option<Instant>,
}

impl Media {
    fn send(&mut self, deck: &Deck, command: Command) {
        let Some(app) = self.playing.as_ref().map(|p| p.app.clone()) else { return };
        let tx = deck.tx.clone();
        crate::background(move || {
            if source::control(&app, command) {
                std::thread::sleep(SETTLE);
                let _ = tx.send(Msg::Media(source::read()));
            }
        });
    }
}

impl Key for Media {
    fn settings(&mut self, _: &mut Deck, s: &Value) {
        self.hide_time = s["showTime"] == false;
        self.ask_after = None;
    }

    fn down(&mut self, _: &mut Deck) {
        self.pressed = Some(Instant::now());
    }

    fn up(&mut self, deck: &mut Deck) {
        // A long press was already handled while the key was held.
        if self.pressed.take().is_some() {
            self.send(deck, Command::Toggle);
        }
    }

    fn event(&mut self, _: &mut Deck, msg: &Msg) {
        if let Msg::Media(playing) = msg {
            self.asking = false;
            self.playing = playing.clone();
        }
    }

    fn tick(&mut self, deck: &mut Deck, now: Instant) -> Option<Instant> {
        if !deck.visible {
            return None;
        }
        if self.pressed.is_some_and(|p| now >= p + LONG_PRESS) {
            self.pressed = None;
            self.send(deck, Command::Next);
        }
        if !self.asking && self.ask_after.is_none_or(|t| t <= now) {
            self.asking = true;
            let running = self.playing.as_ref().is_some_and(|p| p.running);
            self.ask_after = Some(now + if running { POLL } else { POLL_IDLE });
            let tx = deck.tx.clone();
            crate::background(move || {
                let _ = tx.send(Msg::Media(source::read()));
            });
        }
        let time = source::now();
        deck.svg(&render(self.playing.as_ref(), !self.hide_time, time));

        // Redraw when the shown second changes, so that none is skipped.
        let second = self.playing.as_ref().filter(|p| p.running && !self.hide_time).and_then(|p| match p.length {
            Length::Seconds(s) if p.rate > 0.0 => {
                let left = (s - p.position_at(time)).fract() / p.rate;
                Some(now + Duration::from_secs_f64(left.clamp(0.05, 1.0) + 0.01))
            }
            _ => None,
        });
        let ask = if self.asking { None } else { self.ask_after };
        [second, ask, self.pressed.map(|p| p + LONG_PRESS)].into_iter().flatten().min()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn playing(running: bool, length: Length) -> Playing {
        let picture = Picture::Cover("data:image/jpeg;base64,AA==".into());
        Playing { app: "a".into(), running, length, position: 30.0, at: 100.0, rate: 1.0, picture }
    }

    #[test]
    fn remaining_time() {
        assert_eq!(remaining(134.0), "-2:14");
        assert_eq!(remaining(59.2), "-1:00");
        assert_eq!(remaining(3723.0), "-1:02:03");
        assert_eq!(remaining(-3.0), "-0:00");
    }

    #[test]
    fn shows_progress_and_time() {
        let p = playing(true, Length::Seconds(120.0));
        let svg = render(Some(&p), true, 130.0);
        assert!(svg.contains(">-1:00<") && svg.contains(r#"width="60" height="8""#) && svg.contains("data:image/jpeg"));
        let svg = render(Some(&p), false, 130.0);
        assert!(!svg.contains("<text") && svg.contains(r#"width="60" height="8""#));
    }

    #[test]
    fn other_states() {
        assert!(render(None, true, 0.0).contains("<ellipse"));
        let live = render(Some(&playing(true, Length::Live)), false, 130.0);
        assert!(live.contains(">LIVE<") && !live.contains(GREEN));
        let unknown = render(Some(&playing(true, Length::Unknown)), true, 130.0);
        assert!(!unknown.contains("<text") && !unknown.contains(GREEN));
        // Paused: darkened, and the time stands still.
        let paused = render(Some(&playing(false, Length::Seconds(120.0))), true, 130.0);
        assert!(paused.contains(">-1:30<") && paused.contains(r#"fill-opacity="0.55""#));
    }
}
