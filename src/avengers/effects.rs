//! The animated effects, drawn in software into a 144 x 144 buffer.
//! Timing follows the original: everything is a function of the time since the key press.
use super::seconds;
use crate::deck::{num, text};
use serde_json::Value;
use std::time::Instant;

pub const SIZE: usize = 144;
const PIXELS: usize = SIZE * SIZE;
const FADE: f64 = 0.2;
/// The border wave advances in fixed steps, 60 per second.
const WAVE_STEP: f64 = 1.0 / 60.0;
const WAVE_SIZE: i32 = 14;

type Rgba = [f32; 4]; // colour 0..=255, alpha 0..=1

enum Kind {
    Flash,
    ColorOverlay,
    CircleSpread,
    Pie { grow: bool, clockwise: bool },
    BorderWave { trail: Vec<f32>, steps: u32 },
    Grayscale(Vec<Rgba>),
}

struct Effect {
    kind: Kind,
    color: Rgba,
    delay: f64,
    duration: f64,
}

pub struct Scene {
    base: Vec<Rgba>,
    effects: Vec<Effect>,
    started: Instant,
}

pub struct Frame {
    pub png: Vec<u8>,
    pub running: bool,
    /// Nothing but the base image is left on the key.
    pub clean: bool,
}

fn over(dst: &mut Rgba, src: Rgba, alpha: f32) {
    let a = src[3] * alpha;
    if a <= 0.0 {
        return;
    }
    let out = a + dst[3] * (1.0 - a);
    for i in 0..3 {
        dst[i] = (src[i] * a + dst[i] * dst[3] * (1.0 - a)) / out;
    }
    dst[3] = out;
}

fn color(cfg: &Value) -> Rgba {
    let hex = text(&cfg["mHexRgb"], "#ffffff").trim_start_matches('#');
    let rgb = u32::from_str_radix(hex, 16).unwrap_or(0xffffff);
    let alpha = num(&cfg["mAlpha"]).unwrap_or(200.0).clamp(0.0, 255.0) / 255.0;
    [(rgb >> 16 & 255) as f32, (rgb >> 8 & 255) as f32, (rgb & 255) as f32, alpha as f32]
}

fn load(png: &[u8]) -> Vec<Rgba> {
    let mut out = vec![[0.0; 4]; PIXELS];
    if let Ok(img) = image::load_from_memory(png) {
        let img = img.resize_exact(SIZE as u32, SIZE as u32, image::imageops::FilterType::Triangle).to_rgba8();
        for (o, p) in out.iter_mut().zip(img.pixels()) {
            *o = [p[0] as f32, p[1] as f32, p[2] as f32, p[3] as f32 / 255.0];
        }
    }
    out
}

/// Top left corner of the wave's square after `distance` pixels along the border.
fn on_border(distance: i32) -> (i32, i32) {
    let side = SIZE as i32 - WAVE_SIZE;
    let d = distance.rem_euclid(4 * side);
    match d / side {
        0 => (d, 0),
        1 => (side, d - side),
        2 => (3 * side - d, side),
        _ => (0, 4 * side - d),
    }
}

impl Effect {
    fn parse(cfg: &Value, base: &[Rgba]) -> Option<Effect> {
        let kind = match cfg["mType"].as_str()? {
            "Flash" => Kind::Flash,
            "ColorOverlay" => Kind::ColorOverlay,
            "CircleSpread" => Kind::CircleSpread,
            "Pie" => {
                let mut flags = text(&cfg["mMetadata"], "").split(' ').map(|f| f == "true");
                Kind::Pie { grow: flags.next().unwrap_or(false), clockwise: flags.next().unwrap_or(false) }
            }
            "BorderWave" => Kind::BorderWave { trail: vec![0.0; PIXELS], steps: 0 },
            "BlendGrayscaleFiltering" => Kind::Grayscale(
                base.iter()
                    .map(|p| {
                        let g = 0.3 * p[0] + 0.59 * p[1] + 0.11 * p[2];
                        [g, g, g, p[3]]
                    })
                    .collect(),
            ),
            _ => return None,
        };
        Some(Effect { kind, color: color(cfg), delay: seconds(&cfg["mDelay"]), duration: seconds(&cfg["mDuration"]).max(0.001) })
    }

    /// Time from the key press until nothing changes any more.
    fn end(&self) -> f64 {
        self.delay
            + match self.kind {
                Kind::ColorOverlay => self.duration.max(0.1) + 0.1,
                Kind::Grayscale(_) => self.duration.max(2.0 * FADE),
                _ => self.duration,
            }
    }

    /// Draws the state at `t` seconds after the key press.
    fn draw(&mut self, canvas: &mut [Rgba], base: &[Rgba], t: f64) {
        let t = t - self.delay;
        if t < 0.0 {
            return;
        }
        let progress = (t / self.duration).min(1.0) as f32;
        let mut fill = |alpha: f32| canvas.iter_mut().for_each(|p| over(p, self.color, alpha.clamp(0.0, 1.0)));
        match &mut self.kind {
            Kind::Flash => fill(if progress < 0.25 { progress * 4.0 } else { (1.0 - progress) / 0.75 }),
            Kind::ColorOverlay => {
                let until = self.duration.max(0.1);
                fill(if t < until { t / 0.1 } else { 1.0 - (t - until) / 0.1 } as f32)
            }
            Kind::CircleSpread => {
                let full = SIZE as f32;
                let r = full / 10.0 + (full * 1.42 - full / 10.0) * progress;
                each_pixel(canvas, |x, y, p| {
                    let edge = r - (x * x + y * y).sqrt() + 0.5;
                    over(p, self.color, (1.0 - progress) * edge.clamp(0.0, 1.0));
                });
            }
            Kind::Pie { grow, clockwise } => {
                let swept = 360.0 * progress;
                let (grow, clockwise) = (*grow, *clockwise);
                each_pixel(canvas, |x, y, p| {
                    // Clockwise angle from the top.
                    let a = x.atan2(-y).to_degrees().rem_euclid(360.0);
                    let inside = match (grow, clockwise) {
                        (true, true) => a < swept,
                        (true, false) => 360.0 - a <= swept,
                        (false, true) => a >= swept,
                        (false, false) => a < 360.0 - swept,
                    };
                    if inside {
                        over(p, self.color, 1.0);
                    }
                });
            }
            Kind::BorderWave { trail, steps } => {
                let total = (self.duration / WAVE_STEP) as u32;
                let target = ((t / WAVE_STEP) as u32).min(total);
                while *steps < target {
                    *steps += 1;
                    let vanishing = self.duration - *steps as f64 * WAVE_STEP < 0.5;
                    trail.iter_mut().for_each(|a| *a *= if vanishing { 0.5 } else { 0.98 });
                    if !vanishing {
                        for side in 0..4 {
                            let (x, y) = on_border(side * (SIZE as i32 - WAVE_SIZE) + *steps as i32 * 3);
                            for row in y..y + WAVE_SIZE {
                                let i = row as usize * SIZE + x as usize;
                                trail[i..i + WAVE_SIZE as usize].fill(1.0);
                            }
                        }
                    }
                }
                if t < self.duration {
                    canvas.iter_mut().zip(trail).for_each(|(p, a)| over(p, self.color, *a));
                }
            }
            Kind::Grayscale(gray) => {
                let end = self.duration.max(2.0 * FADE);
                let k = (t / FADE).min((end - t) / FADE).clamp(0.0, 1.0) as f32;
                for ((p, g), b) in canvas.iter_mut().zip(gray).zip(base) {
                    let mix = |i: usize| b[i] + (g[i] - b[i]) * k;
                    *p = [mix(0), mix(1), mix(2), b[3]];
                }
            }
        }
    }
}

/// Calls `f` with coordinates relative to the centre.
fn each_pixel(canvas: &mut [Rgba], f: impl Fn(f32, f32, &mut Rgba)) {
    let half = SIZE as f32 / 2.0 - 0.5;
    for (i, p) in canvas.iter_mut().enumerate() {
        f((i % SIZE) as f32 - half, (i / SIZE) as f32 - half, p);
    }
}

impl Scene {
    pub fn new<'a>(png: &[u8], configs: impl Iterator<Item = &'a Value>) -> Scene {
        let base = load(png);
        let effects = configs.filter_map(|c| Effect::parse(c, &base)).collect();
        Scene { base, effects, started: Instant::now() }
    }

    pub fn start(&mut self, now: Instant) {
        self.started = now;
        for e in &mut self.effects {
            if let Kind::BorderWave { trail, steps } = &mut e.kind {
                trail.fill(0.0);
                *steps = 0;
            }
        }
    }

    fn compose(&mut self, t: f64) -> Vec<Rgba> {
        let mut canvas = self.base.clone();
        for e in &mut self.effects {
            e.draw(&mut canvas, &self.base, t);
        }
        canvas
    }

    pub fn frame(&mut self, now: Instant) -> Frame {
        let t = now.saturating_duration_since(self.started).as_secs_f64();
        let running = self.effects.iter().any(|e| t < e.end());
        // As in the original, a grown pie stays on the key.
        let clean = !self.effects.iter().any(|e| matches!(e.kind, Kind::Pie { grow: true, .. }));
        let raw = self
            .compose(t)
            .iter()
            .flat_map(|p| [p[0] as u8, p[1] as u8, p[2] as u8, (p[3] * 255.0) as u8])
            .collect();
        Frame { png: super::icon::encode(raw, SIZE as u32, SIZE as u32).unwrap_or_default(), running, clean }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn scene(cfg: Value) -> Scene {
        let png = super::super::icon::encode([10u8, 20, 30, 255].repeat(PIXELS), SIZE as u32, SIZE as u32).unwrap();
        Scene::new(&png, [cfg].iter())
    }

    fn at(s: &mut Scene, t: f64, x: usize, y: usize) -> [u8; 3] {
        let p = s.compose(t)[y * SIZE + x];
        [p[0].round() as u8, p[1].round() as u8, p[2].round() as u8]
    }

    const BASE: [u8; 3] = [10, 20, 30];

    #[test]
    fn flash_peaks_at_a_quarter() {
        let mut s = scene(json!({"mType": "Flash", "mHexRgb": "#ff0000", "mAlpha": "255", "mDelay": 1, "mDuration": 1.0}));
        assert_eq!(at(&mut s, 0.5, 5, 5), BASE);
        assert_eq!(at(&mut s, 1.25, 5, 5), [255, 0, 0]);
        assert_eq!(at(&mut s, 2.0, 5, 5), BASE);
    }

    #[test]
    fn overlay_holds_then_fades() {
        let mut s = scene(json!({"mType": "ColorOverlay", "mHexRgb": "#00ff00", "mAlpha": 255, "mDuration": "1"}));
        assert_eq!(at(&mut s, 0.5, 70, 70), [0, 255, 0]);
        assert_eq!(at(&mut s, 1.1, 70, 70), BASE);
    }

    #[test]
    fn pie_directions() {
        let pie = |meta: &str| scene(json!({"mType": "Pie", "mHexRgb": "#ffffff", "mAlpha": 255, "mDuration": 1, "mMetadata": meta}));
        let (right, left) = ((130, 72), (14, 72));
        for (meta, r, l) in [("true true", true, false), ("true false", false, true), ("false true", false, true), ("false false", true, false)] {
            let mut s = pie(meta);
            assert_eq!(at(&mut s, 0.5, right.0, right.1) != BASE, r, "{meta}");
            assert_eq!(at(&mut s, 0.5, left.0, left.1) != BASE, l, "{meta}");
        }
    }

    #[test]
    fn border_wave_stays_on_the_border_and_ends() {
        let mut s = scene(json!({"mType": "BorderWave", "mHexRgb": "#ffffff", "mAlpha": 255, "mDuration": 2}));
        let c = s.compose(1.0);
        assert!(c.iter().take(SIZE).any(|p| p[0] > 200.0));
        assert_eq!(c[72 * SIZE + 72][0].round(), 10.0);
        assert_eq!(at(&mut s, 2.0, 0, 0), BASE);
    }

    #[test]
    fn grayscale_returns_to_colour() {
        let mut s = scene(json!({"mType": "BlendGrayscaleFiltering", "mDuration": 1}));
        assert_eq!(at(&mut s, 0.5, 9, 9), [18, 18, 18]);
        assert_eq!(at(&mut s, 1.0, 9, 9), BASE);
    }

    #[test]
    fn border_path_is_closed() {
        let side = SIZE as i32 - WAVE_SIZE;
        assert_eq!(on_border(0), (0, 0));
        assert_eq!(on_border(side), (side, 0));
        assert_eq!(on_border(2 * side), (side, side));
        assert_eq!(on_border(3 * side), (0, side));
        assert_eq!(on_border(4 * side), (0, 0));
    }
}
