//! Two-row clock: hours above minutes, with an alternative date view.
use crate::deck::{text, Deck, Key};
use serde_json::{json, Value};
use std::time::{Duration, Instant};
use windows::Win32::System::SystemInformation::GetLocalTime;

const LONG_PRESS: Duration = Duration::from_millis(500);

/// id, top colour, bottom colour
pub const PALETTES: &[(&str, &str, &str)] = &[
    ("ice-silver", "#bfd7ea", "#e8ecef"),
    ("steel-cyan-gray", "#7c8a99", "#b8d8e8"),
    ("navy-mist", "#3a506b", "#dde5ed"),
    ("blue-cyan", "#94a9ff", "#28e3ff"),
    ("cyan-lime", "#00f3ff", "#39ff14"),
    ("light-pink-guava", "#ffc8b4", "#ff4658"),
    ("cream-red", "#ffd6c4", "#ff2f5f"),
    ("peach-orange", "#ffc09b", "#ff8a2a"),
    ("sky-berry", "#9fb8cb", "#8f3b4f"),
    ("olive-cream", "#7b8663", "#f7f7c5"),
    ("mint-lime", "#a8f0d4", "#65ff4f"),
    ("violet-rose", "#c9a3ff", "#ff4b8c"),
    ("lemon-mint", "#fff600", "#00e5ff"),
    ("green-purple", "#39ff14", "#d500f9"),
    ("coral-ice", "#ff7e67", "#a2e8dd"),
    ("lavender-rose", "#e1b1ff", "#ff007f"),
    ("teal-orange", "#2af598", "#f36265"),
    ("pink-indigo", "#ffd2fc", "#2979ff"),
    ("graphite-silver", "#5f6368", "#d7d9dc"),
    ("ash-steel", "#8c8f94", "#c4c8ce"),
    ("smoke-pearl", "#6f7378", "#f1eee6"),
    ("slate-fog", "#48515a", "#bfc7cf"),
    ("sage-ivory", "#9caf88", "#f0ead6"),
    ("plum-dust-rose", "#6e5369", "#d8a7b1"),
    ("teal-sand", "#2a9d8f", "#e9c46a"),
    ("olive-warm-gray", "#7d8463", "#b8b2a3"),
    ("mono-pure-white", "#ffffff", "#ffffff"),
    ("mono-gold-yellow", "#ffea00", "#ffea00"),
    ("mono-charcoal", "#6b6f76", "#6b6f76"),
    ("mono-silver", "#d6d8dc", "#d6d8dc"),
    ("mono-warm-gray", "#b8b2aa", "#b8b2aa"),
];

/// Centre lines of the digits in a 100 x 140 box. Loops must end where they started, otherwise the
/// round line caps dent them. Straight tails of 6 and 9 and straight sides of 0 keep them apart;
/// 9 is 6 upside down.
const DIGITS: [&str; 10] = [
    "M50 17 C74 17 84 32 84 52 L84 88 C84 108 74 123 50 123 C26 123 16 108 16 88 L16 52 C16 32 26 17 50 17 Z",
    "M30 36 L54 17 L54 123",
    "M14 47 A36 30 0 0 1 86 47 C86 74 42 92 14 123 L87 123",
    "M17 17 L82 17 L50 57 A36 33 0 1 1 14 99",
    "M66 123 L66 17 L13 91 L87 91",
    "M80 17 L24 17 L20 64 A37 35 0 1 1 14 101",
    "M62 17 L19.7 71 A37 33 0 1 0 80.3 109 A37 33 0 1 0 19.7 71",
    "M14 17 L86 17 L42 123",
    "M50 17 A31 24 0 1 1 50 65 A31 24 0 1 1 50 17 Z M50 65 A37 29 0 1 1 50 123 A37 29 0 1 1 50 65 Z",
    "M38 123 L80.3 69 A37 33 0 1 0 19.7 31 A37 33 0 1 0 80.3 69",
];
/// Thin enough to keep the holes of 4, 6, 8 and 9 open on a small key.
const STROKE: f32 = 24.0;

const MONTHS: [[&str; 12]; 2] = [
    ["JAN", "FEB", "MAR", "APR", "MAY", "JUN", "JUL", "AUG", "SEP", "OCT", "NOV", "DEC"],
    ["LED", "ÚNO", "BŘE", "DUB", "KVĚ", "ČVN", "ČVC", "SRP", "ZÁŘ", "ŘÍJ", "LIS", "PRO"],
];
/// Sunday first, as in SYSTEMTIME.
pub const DAYS: [[&str; 7]; 2] =
    [["SUN", "MON", "TUE", "WED", "THU", "FRI", "SAT"], ["NE", "PO", "ÚT", "ST", "ČT", "PÁ", "SO"]];

pub fn lang(settings: &Value) -> usize {
    (settings["lang"] == "cs") as usize
}

struct Time {
    month: u16,
    weekday: u16,
    day: u16,
    hour: u16,
    minute: u16,
}

#[derive(Default)]
pub struct Clock {
    settings: Value,
    pressed: Option<Instant>,
}

fn digit(n: u16, x: f32, y: f32, sx: f32, sy: f32, color: &str, outline: bool) -> String {
    let path = DIGITS[n as usize % 10];
    let stroke = |c: &str, w: f32| {
        format!(r#"<path d="{path}" fill="none" stroke="{c}" stroke-width="{w:.2}" stroke-linecap="round" stroke-linejoin="round"/>"#)
    };
    let mut body = stroke(color, STROKE);
    if outline {
        // Leaves a 3 px contour regardless of the scale.
        body += &stroke("#000000", STROKE - 6.0 / sx);
    }
    format!(r#"<g transform="translate({x} {y}) scale({sx} {sy})">{body}</g>"#)
}

fn render(settings: &Value, t: &Time) -> String {
    let id = text(&settings["paletteId"], "light-pink-guava");
    let &(_, top, bottom) = PALETTES.iter().find(|p| p.0 == id).unwrap_or(&PALETTES[5]);
    let style = text(&settings["numeralStyle"], "solid");
    let (outline_top, outline_bottom) = (style == "outline", style != "solid");
    let mut out = String::from(r##"<rect width="144" height="144" fill="#000000"/>"##);
    if settings["showDate"] == true {
        let l = lang(settings);
        // The largest size at which the widest label (MAR MON, ÚNO PO) fits; Czech capitals need
        // room for accents. The digits fill the space below; 13 px stay free around the edges.
        let (size, baseline, digits_top) = [(22, 28, 38.0), (29, 36, 45.0)][l];
        out += &format!(
            r#"<text x="72" y="{baseline}" font-family="Segoe UI, Arial" font-size="{size}" font-weight="900" fill="{top}" text-anchor="middle">{} {}</text>"#,
            MONTHS[l][(t.month as usize + 11) % 12],
            DAYS[l][t.weekday as usize % 7]
        );
        // Including the stroke, digits reach from 5 to 135 in their box.
        let sy = (131.0 - digits_top) / 130.0;
        let y = digits_top - 5.0 * sy;
        if t.day >= 10 {
            out += &digit(t.day / 10, 12.5, y, 0.575, sy, bottom, outline_bottom);
            out += &digit(t.day, 74.0, y, 0.575, sy, bottom, outline_bottom);
        } else {
            out += &digit(t.day, 43.0, y, 0.575, sy, bottom, outline_bottom);
        }
        return out;
    }
    let hour = if settings["use24Hour"] == true { t.hour } else { (t.hour + 11) % 12 + 1 };
    out += &digit(t.minute / 10, 16.0, 69.0, 0.51, 0.4429, bottom, outline_bottom);
    out += &digit(t.minute, 77.0, 69.0, 0.51, 0.4429, bottom, outline_bottom);
    if hour >= 10 || settings["leadingZero"] == true {
        out += &digit(hour / 10, 48.0, 18.0, 0.38, 0.3429, top, outline_top);
    }
    out += &digit(hour, 91.0, 18.0, 0.38, 0.3429, top, outline_top);
    out
}

impl Key for Clock {
    fn settings(&mut self, _: &mut Deck, s: &Value) {
        self.settings = s.clone();
        if !self.settings.is_object() {
            self.settings = json!({});
        }
    }

    fn down(&mut self, _: &mut Deck) {
        self.pressed = Some(Instant::now());
    }

    fn up(&mut self, deck: &mut Deck) {
        let Some(at) = self.pressed.take() else { return };
        let date = self.settings["showDate"] == true;
        if date || at.elapsed() >= LONG_PRESS {
            self.settings["showDate"] = json!(!date);
        } else {
            let id = text(&self.settings["paletteId"], "light-pink-guava");
            let i = PALETTES.iter().position(|p| p.0 == id).unwrap_or(0);
            self.settings["paletteId"] = json!(PALETTES[(i + 1) % PALETTES.len()].0);
        }
        deck.save(&self.settings);
    }

    fn tick(&mut self, deck: &mut Deck, now: Instant) -> Option<Instant> {
        // SAFETY: no preconditions.
        let t = unsafe { GetLocalTime() };
        let time = Time { month: t.wMonth, weekday: t.wDayOfWeek, day: t.wDay, hour: t.wHour, minute: t.wMinute };
        deck.svg(&render(&self.settings, &time));
        // On the minute, but at least every 15 s to notice clock changes.
        let next = 60_000 - (t.wSecond as u64 * 1000 + t.wMilliseconds as u64).min(59_999) + 5;
        Some(now + Duration::from_millis(next.min(15_000)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn digits(s: &Value, hour: u16) -> usize {
        let t = Time { month: 12, weekday: 5, day: 25, hour, minute: 7 };
        render(s, &t).matches("<g ").count()
    }

    #[test]
    fn hour_formats() {
        assert_eq!(digits(&json!({"use24Hour": true}), 9), 3);
        assert_eq!(digits(&json!({"use24Hour": true, "leadingZero": true}), 9), 4);
        assert_eq!(digits(&json!({"use24Hour": true}), 13), 4);
        assert_eq!(digits(&json!({}), 13), 3); // 1 PM
        assert_eq!(digits(&json!({}), 0), 4); // 12 AM
    }

    #[test]
    fn settings_page_offers_the_same_palettes() {
        let page = include_str!("../plugin/pi/clock.html");
        for (id, top, bottom) in PALETTES {
            assert!(page.contains(&format!(r#"["{id}", "{top}", "{bottom}"]"#)), "{id}");
        }
    }

    #[test]
    fn date_view_is_localised() {
        let t = Time { month: 12, weekday: 5, day: 25, hour: 1, minute: 7 };
        assert!(render(&json!({"showDate": true}), &t).contains("DEC FRI"));
        assert!(render(&json!({"showDate": true, "lang": "cs"}), &t).contains("PRO PÁ"));
    }
}
