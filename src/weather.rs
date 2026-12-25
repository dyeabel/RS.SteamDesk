//! Current weather and a two-day forecast from Open-Meteo.
use crate::clock::{lang, DAYS};
use crate::deck::{num, text, Deck, Key, Msg};
use serde_json::{json, Value};
use std::sync::Mutex;
use std::time::{Duration, Instant};

const REFRESH: Duration = Duration::from_secs(15 * 60);
const RETRY: Duration = Duration::from_secs(60);
const DETAILS: Duration = Duration::from_secs(5);
const SLIDE: Duration = Duration::from_millis(400);
const FRAME: Duration = Duration::from_millis(33);

/// name, gradient start, gradient end, text colour
const THEMES: &[(&str, &str, &str, &str)] = &[
    ("default", "#0652CC", "#068DCC", "#FFFFFF"),
    ("dark", "#36505C", "#19243A", "#FFFFFF"),
    ("blue", "#5C0298", "#4347FD", "#FFFFFF"),
    ("red", "#A00536", "#EE333C", "#FFFFFF"),
    ("orange", "#FF6613", "#FFAE00", "#FFFFFF"),
    ("pink", "#E300BA", "#FF64D8", "#FFFFFF"),
    ("lightgreen", "#00AD62", "#7AFF32", "#FFFFFF"),
    ("neo", "#AFAFAF", "#FFFFFF", "#000000"),
];

/// Request path (identifies place and units) and its result.
#[derive(Clone)]
pub struct Fetched {
    path: String,
    at: Instant,
    ok: bool,
    data: Option<Value>,
}

/// Latest results and running requests, shared by all weather keys.
static CACHE: Mutex<Vec<Fetched>> = Mutex::new(Vec::new());
static RUNNING: Mutex<Vec<String>> = Mutex::new(Vec::new());

pub struct Weather {
    forecast: bool,
    settings: Value,
    path: Option<String>,
    details: bool,
    changed: Option<Instant>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Sky {
    Clear,
    PartlyCloudy,
    Cloudy,
    Fog,
    Drizzle,
    Rain,
    Snow,
    Thunder,
}

/// WMO weather interpretation codes.
fn sky(code: i64) -> Sky {
    match code {
        0 | 1 => Sky::Clear,
        2 => Sky::PartlyCloudy,
        45 | 48 => Sky::Fog,
        51..=57 => Sky::Drizzle,
        61..=67 | 80..=82 => Sky::Rain,
        71..=77 | 85 | 86 => Sky::Snow,
        95..=99 => Sky::Thunder,
        _ => Sky::Cloudy,
    }
}

/// Icon in a 72 x 72 box.
fn icon(sky: Sky, day: bool, color: &str) -> String {
    let sun = |cx: f32, cy: f32, r: f32| {
        let mut s = format!(r#"<circle cx="{cx}" cy="{cy}" r="{r}" fill="{color}"/>"#);
        for i in 0..8 {
            let (sin, cos) = (i as f32 * std::f32::consts::FRAC_PI_4).sin_cos();
            s += &format!(
                r#"<line x1="{:.1}" y1="{:.1}" x2="{:.1}" y2="{:.1}" stroke="{color}" stroke-width="4" stroke-linecap="round"/>"#,
                cx + cos * (r + 6.0), cy + sin * (r + 6.0), cx + cos * (r + 11.0), cy + sin * (r + 11.0)
            );
        }
        s
    };
    let moon = |x: f32, y: f32, k: f32| {
        format!(r#"<path transform="translate({x} {y}) scale({k})" d="M20 2 A18 18 0 1 0 36 26 A15 15 0 0 1 20 2 Z" fill="{color}"/>"#)
    };
    let cloud = |x: f32, y: f32, k: f32| {
        format!(
            r#"<path transform="translate({x} {y}) scale({k})" d="M14 36 A11 11 0 0 1 13 14 A16 16 0 0 1 43 10 A13 13 0 0 1 46 36 Z" fill="{color}"/>"#
        )
    };
    let strokes = |d: &str, w: f32| {
        format!(r#"<path d="{d}" fill="none" stroke="{color}" stroke-width="{w}" stroke-linecap="round" stroke-linejoin="round"/>"#)
    };
    match sky {
        Sky::Clear if day => sun(36.0, 36.0, 14.0),
        Sky::Clear => moon(13.0, 14.0, 1.2),
        Sky::PartlyCloudy => {
            let back = if day { sun(46.0, 25.0, 10.0) } else { moon(34.0, 6.0, 0.8) };
            // A thin gap separates the cloud from what is behind it only when drawn over it.
            back + &cloud(3.0, 26.0, 0.95)
        }
        Sky::Cloudy => cloud(6.0, 17.0, 1.0),
        Sky::Fog => cloud(10.0, 9.0, 0.85) + &strokes("M12 49 H58 M18 59 H52", 5.0),
        Sky::Drizzle => cloud(8.0, 9.0, 0.95) + &strokes("M24 53 L22 58 M42 53 L40 58", 5.0),
        Sky::Rain => cloud(8.0, 9.0, 0.95) + &strokes("M21 52 L16 63 M35 52 L30 63 M49 52 L44 63", 5.0),
        Sky::Snow => cloud(8.0, 9.0, 0.95) + &strokes("M20 54 h.1 M36 54 h.1 M50 54 h.1 M28 63 h.1 M43 63 h.1", 6.0),
        Sky::Thunder => cloud(8.0, 9.0, 0.95) + &strokes("M37 47 L28 57 L38 57 L30 68", 5.0),
    }
}

/// Thermometer with an arrow, up for the daily maximum and down for the minimum.
fn extreme(x: i32, y: i32, high: bool, color: &str) -> String {
    let arrow = if high { "M22 19 V5 M17 10 L22 5 L27 10" } else { "M22 5 V19 M17 14 L22 19 L27 14" };
    let mercury = if high { 6 } else { 14 };
    format!(
        r#"<g transform="translate({x} {y})" fill="none" stroke="{color}" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"><path d="M4 13 V4 A3.5 3.5 0 0 1 11 4 V13 A6 6 0 1 1 4 13 Z"/><path d="M7.5 {mercury} V18" stroke-width="3.4"/><path d="{arrow}"/></g>"#
    )
}

/// Day of week (0 = Sunday) of an ISO date.
fn weekday(date: &str) -> Option<usize> {
    let mut p = date.split('-').map(|n| n.parse::<i64>().ok());
    let (y, m, d) = (p.next()??, p.next()??, p.next()??);
    const T: [i64; 12] = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
    let y = if m < 3 { y - 1 } else { y };
    Some((y + y / 4 - y / 100 + y / 400 + T.get(m as usize - 1)? + d).rem_euclid(7) as usize)
}

impl Weather {
    pub fn current() -> Self {
        Weather { forecast: false, settings: json!({}), path: None, details: false, changed: None }
    }

    pub fn forecast() -> Self {
        Weather { forecast: true, ..Self::current() }
    }

    fn degrees(&self, v: &Value) -> String {
        let unit = match (self.settings["show_units"] == true, self.settings["units"] == "imperial") {
            (false, _) => "",
            (true, true) => "F",
            (true, false) => "C",
        };
        // Adding zero turns -0 into 0.
        v.as_f64().map_or("–".into(), |t| format!("{}°{unit}", t.round() + 0.0))
    }

    fn theme(&self) -> (&'static str, String) {
        let name = text(&self.settings["theme"], "default");
        let &(_, from, to, color) = THEMES.iter().find(|t| t.0 == name).unwrap_or(&THEMES[0]);
        if self.settings["backgroundTransparent"] != false {
            return ("#FFFFFF", String::new());
        }
        let background = format!(
            r##"<defs><linearGradient id="bg" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="{from}"/><stop offset="1" stop-color="{to}"/></linearGradient></defs><rect width="144" height="144" fill="url(#bg)"/>"##
        );
        (color, background)
    }

    /// Main view and details view.
    fn views(&self, data: &Value, color: &str) -> (String, String) {
        let daily = &data["daily"];
        let l = lang(&self.settings);
        let day_name = |i: usize| daily["time"][i].as_str().and_then(weekday).map_or("", |d| DAYS[l][d]);
        let code = |v: &Value| sky(v.as_i64().unwrap_or(3));
        if !self.forecast {
            let now = &data["current"];
            let temperature = self.degrees(&now["temperature_2m"]);
            let size = if temperature.chars().count() > 4 { 40 } else { 50 };
            let main = format!(
                r#"<g fill="{color}" font-weight="bold"><text x="8" y="66" font-size="{size}">{temperature}</text><text x="8" y="103" font-size="24" letter-spacing="1">{}</text></g><g transform="translate(68 66)">{}</g>"#,
                day_name(0),
                icon(code(&now["weather_code"]), now["is_day"] != 0, color)
            );
            let details = format!(
                r#"<g fill="none" stroke="{color}" stroke-width="2.4" stroke-linecap="round"><circle cx="35" cy="36" r="10.5"/><path d="M35 29 V36 L40 40"/></g>{}{}<g fill="{color}" font-size="21" font-weight="bold" text-anchor="end"><text x="122" y="43">{temperature}</text><text x="122" y="81">{}</text><text x="122" y="119">{}</text></g>"#,
                extreme(24, 60, true, color),
                extreme(24, 98, false, color),
                self.degrees(&daily["temperature_2m_max"][0]),
                self.degrees(&daily["temperature_2m_min"][0]),
            );
            return (main, details);
        }
        let start = num(&self.settings["forecastStartDateOffset"]).unwrap_or(1.0).clamp(0.0, 5.0) as usize;
        let (mut main, mut details) = (String::new(), String::new());
        for column in 0..2 {
            let (i, x) = (start + column, 72 * column as i32);
            let high = self.degrees(&daily["temperature_2m_max"][i]);
            main += &format!(
                r#"<g transform="translate({x} 2)">{}</g><g fill="{color}" font-weight="bold" text-anchor="middle"><text x="{}" y="92" font-size="25">{high}</text><text x="{}" y="124" font-size="22" opacity="0.9">{}</text></g>"#,
                icon(code(&daily["weather_code"][i]), true, color), x + 36, x + 36, day_name(i)
            );
            details += &format!(
                r#"{}{}<g fill="{color}" font-size="19" font-weight="bold" text-anchor="middle"><text x="{}" y="61">{high}</text><text x="{}" y="127">{}</text></g><rect x="{}" y="71" width="32" height="1" fill="{color}"/>"#,
                extreme(x + 22, 17, true, color),
                extreme(x + 22, 83, false, color),
                x + 36,
                x + 36,
                self.degrees(&daily["temperature_2m_min"][i]),
                x + 20
            );
        }
        (main, details)
    }

    fn request(&self) -> Option<String> {
        let place = &self.settings["location"];
        let (lat, lon) = (num(&place["lat"])?, num(&place["lon"])?);
        let units = if self.settings["units"] == "imperial" { "&temperature_unit=fahrenheit" } else { "" };
        Some(format!(
            "/v1/forecast?latitude={lat:.4}&longitude={lon:.4}&current=temperature_2m,weather_code,is_day\
             &daily=weather_code,temperature_2m_max,temperature_2m_min&timezone=auto&forecast_days=8{units}"
        ))
    }
}

/// Starts a request unless one for the same place is already running.
fn fetch(path: &str, deck: &Deck) {
    let mut running = RUNNING.lock().unwrap();
    if running.iter().any(|p| p == path) {
        return;
    }
    running.push(path.into());
    let (tx, path) = (deck.tx.clone(), path.to_string());
    crate::background(move || {
        let data = crate::http::https_json("api.open-meteo.com", &path).filter(|d| d["current"].is_object());
        RUNNING.lock().unwrap().retain(|p| *p != path);
        let _ = tx.send(Msg::Weather(Fetched { path, at: Instant::now(), ok: data.is_some(), data }));
    });
}

impl Key for Weather {
    fn settings(&mut self, _: &mut Deck, s: &Value) {
        self.settings = s.clone();
        self.path = self.request();
    }

    fn down(&mut self, _: &mut Deck) {
        self.details = !self.details;
        self.changed = Some(Instant::now());
    }

    fn event(&mut self, _: &mut Deck, msg: &Msg) {
        let Msg::Weather(f) = msg else { return };
        let mut cache = CACHE.lock().unwrap();
        match cache.iter_mut().find(|c| c.path == f.path) {
            // Several keys receive the same message; a failure keeps the older data.
            Some(c) => {
                c.at = f.at;
                c.ok = f.ok;
                if f.data.is_some() {
                    c.data = f.data.clone();
                }
            }
            None => cache.push(f.clone()),
        }
    }

    fn tick(&mut self, deck: &mut Deck, now: Instant) -> Option<Instant> {
        let (color, background) = self.theme();
        let Some(path) = &self.path else {
            deck.svg(&format!(
                r#"{background}<text x="72" y="80" font-size="22" font-weight="bold" font-family="Arial" text-anchor="middle" fill="{color}">Místo?</text>"#
            ));
            return None;
        };
        let cached = CACHE.lock().unwrap().iter().find(|c| c.path == *path).cloned();
        let mut next = match &cached {
            Some(c) => c.at + if c.ok { REFRESH } else { RETRY },
            None => now,
        };
        if next <= now {
            fetch(path, deck);
            next = now + RETRY;
        }
        let since = self.changed.map(|t| now.saturating_duration_since(t));
        if self.details {
            if since.is_none_or(|s| s >= DETAILS) {
                self.details = false;
                self.changed = Some(now);
            } else {
                next = next.min(self.changed.unwrap_or(now) + DETAILS);
            }
        }
        // 0 = the target view just starts to slide in, 1 = in place
        let progress = match self.changed.map(|t| now.saturating_duration_since(t)) {
            Some(s) if s < SLIDE => {
                next = now + FRAME;
                1.0 - (1.0 - s.as_secs_f32() / SLIDE.as_secs_f32()).powi(3)
            }
            _ => 1.0,
        };
        let empty = Value::Null;
        let data = cached.as_ref().and_then(|c| c.data.as_ref()).unwrap_or(&empty);
        let (main, details) = if data.is_null() {
            let wait = format!(r#"<text x="72" y="82" font-size="40" font-weight="bold" text-anchor="middle" fill="{color}">…</text>"#);
            (wait.clone(), wait)
        } else {
            self.views(data, color)
        };
        let (showing, leaving) = if self.details { (details, main) } else { (main, details) };
        let mut body = format!(
            r#"{background}<g font-family="Arial"><g transform="translate(0 {:.0})">{showing}</g>"#,
            144.0 * (1.0 - progress)
        );
        if progress < 1.0 {
            body += &format!(r#"<g transform="translate(0 {:.0})">{leaving}</g>"#, -144.0 * progress);
        }
        deck.svg(&(body + "</g>"));
        Some(next)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn weekdays() {
        assert_eq!(weekday("2026-12-25"), Some(5));
        assert_eq!(weekday("2024-02-29"), Some(4));
        assert_eq!(weekday("nonsense"), None);
    }

    #[test]
    fn units_and_negative_zero() {
        let mut w = Weather::current();
        assert_eq!(w.degrees(&json!(-0.4)), "0°");
        w.settings = json!({"show_units": true, "units": "imperial"});
        assert_eq!(w.degrees(&json!(41.6)), "42°F");
        assert_eq!(w.degrees(&Value::Null), "–");
    }

    #[test]
    fn request_needs_a_place() {
        let mut w = Weather::forecast();
        assert!(w.request().is_none());
        w.settings = json!({"location": {"lat": 50.9951, "lon": "14.5691"}});
        assert!(w.request().unwrap().contains("latitude=50.9951&longitude=14.5691"));
    }

    #[test]
    fn codes() {
        assert_eq!(sky(3), Sky::Cloudy);
        assert_eq!(sky(81), Sky::Rain);
        assert_eq!(sky(86), Sky::Snow);
    }
}
