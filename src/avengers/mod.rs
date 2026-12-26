//! Port of "Avengers Key" by Artrointel (MIT, see plugin/THIRD-PARTY.txt): one key with any number
//! of functions and animated effects, both started by pressing it.
mod effects;
mod functions;
pub mod icon;

use crate::deck::{num, text, Deck, Key};
use base64::{engine::general_purpose::STANDARD, Engine};
use effects::Scene;
use functions::Function;
use serde_json::{json, Value};
use std::time::{Duration, Instant};

const FRAME: Duration = Duration::from_millis(33);

#[derive(Default)]
pub struct Avengers {
    settings: Value,
    functions: Vec<Function>,
    /// Exists only while effects run, or stay visible after finishing.
    scene: Option<Scene>,
    animating: bool,
}

fn list(v: &Value) -> impl Iterator<Item = &Value> {
    v.as_array().into_iter().flatten()
}

impl Avengers {
    fn still_image(&self, deck: &mut Deck) {
        match text(&self.settings["Base64ImageString"], "") {
            "" => deck.svg(
                r##"<rect width="144" height="144" rx="16" fill="#20242c"/><path d="M80 22 L44 80 H68 L60 122 L100 62 H74 Z" fill="#ffc83d"/>"##,
            ),
            png => deck.image(&format!("data:image/png;base64,{png}")),
        }
    }

    fn use_image(&mut self, deck: &mut Deck, png: Option<Vec<u8>>) {
        let Some(png) = png else { return deck.alert() };
        if !self.settings.is_object() {
            self.settings = json!({});
        }
        self.settings["Base64ImageString"] = STANDARD.encode(png).into();
        self.scene = None;
        deck.save(&self.settings);
        deck.to_inspector(json!({"settings": self.settings}));
    }
}

impl Key for Avengers {
    fn settings(&mut self, _: &mut Deck, s: &Value) {
        if self.settings != *s {
            self.settings = s.clone();
            self.scene = None;
            self.functions = list(&s["FunctionConfigurations"]).filter_map(Function::parse).collect();
        }
    }

    fn down(&mut self, _: &mut Deck) {
        let now = Instant::now();
        self.functions.iter_mut().for_each(|f| f.start(now));
        let effects = &self.settings["EffectConfigurations"];
        if list(effects).next().is_some() {
            if self.scene.is_none() {
                let png = STANDARD.decode(text(&self.settings["Base64ImageString"], "")).unwrap_or_default();
                self.scene = Some(Scene::new(&png, list(effects)));
            }
            if let Some(s) = &mut self.scene {
                s.start(now);
                self.animating = true;
            }
        }
    }

    fn inspector(&mut self, deck: &mut Deck, payload: &Value) {
        let path = text(&payload["path"], "");
        match payload["cmd"].as_str() {
            Some("image") => {
                let png = std::fs::read(path).ok().and_then(|raw| icon::to_png(&raw));
                self.use_image(deck, png);
            }
            Some("icon") => self.use_image(deck, icon::of_file(&functions::expand(path))),
            _ => {}
        }
    }

    fn busy(&self) -> bool {
        self.functions.iter().any(Function::pending)
    }

    fn tick(&mut self, deck: &mut Deck, now: Instant) -> Option<Instant> {
        let functions = self.functions.iter_mut().filter_map(|f| f.run(now)).min();
        if !deck.visible {
            self.scene = None;
            self.animating = false;
            return functions;
        }
        let mut next = None;
        match &mut self.scene {
            Some(scene) if self.animating => {
                let frame = scene.frame(now);
                deck.image(&format!("data:image/png;base64,{}", STANDARD.encode(&frame.png)));
                self.animating = frame.running;
                if frame.running {
                    next = Some(now + FRAME);
                } else if frame.clean {
                    // Back to the plain image; frees the pixel buffers.
                    self.scene = None;
                    self.still_image(deck);
                }
            }
            Some(_) => {}
            None => self.still_image(deck),
        }
        [next, functions].into_iter().flatten().min()
    }
}

/// Seconds from settings, never negative.
fn seconds(v: &Value) -> f64 {
    num(v).unwrap_or(0.0).max(0.0)
}
