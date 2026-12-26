//! What a key can do with the Stream Deck application.
use crate::ws::Writer;
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::sync::mpsc::Sender;
use std::time::Instant;

/// Everything that can wake the main loop.
pub enum Msg {
    Deck(Value),
    /// Volume, mute state or the set of audio devices changed.
    Audio,
    Weather(crate::weather::Fetched),
    /// Reply of LibreHardwareMonitor for the given port.
    Sensors(u16, Option<Value>),
    /// CPU temperature read without LibreHardwareMonitor.
    CpuTemp(Option<f64>),
    /// What is playing, if anything.
    Media(Option<crate::media::Playing>),
    Closed,
}

pub fn hash(data: &[u8]) -> u64 {
    let mut h = DefaultHasher::new();
    data.hash(&mut h);
    h.finish()
}

/// Handle of one visible key.
pub struct Deck {
    writer: Writer,
    pub tx: Sender<Msg>,
    pub context: String,
    action: String,
    last_image: u64,
    pub visible: bool,
}

impl Deck {
    pub fn new(writer: Writer, tx: Sender<Msg>, context: &str, action: &str) -> Self {
        Deck { writer, tx, context: context.into(), action: action.into(), last_image: 0, visible: true }
    }

    fn send(&self, v: Value) {
        // A failed write means Stream Deck is gone; the reader thread reports that.
        let _ = self.writer.text(&v.to_string());
    }

    /// Sends the image unless the key already shows it.
    pub fn image(&mut self, data_uri: &str) {
        let hash = hash(data_uri.as_bytes());
        if self.visible && hash != self.last_image {
            self.last_image = hash;
            self.send(json!({"event": "setImage", "context": self.context,
                             "payload": {"image": data_uri, "target": 0}}));
        }
    }

    pub fn svg(&mut self, body: &str) {
        let svg = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="144" height="144" viewBox="0 0 144 144">{body}</svg>"#
        );
        self.image(&format!("data:image/svg+xml;base64,{}", STANDARD.encode(svg)));
    }

    pub fn save(&self, settings: &Value) {
        self.send(json!({"event": "setSettings", "context": self.context, "payload": settings}));
    }

    pub fn to_inspector(&self, payload: Value) {
        self.send(json!({"event": "sendToPropertyInspector", "action": self.action,
                         "context": self.context, "payload": payload}));
    }

    pub fn alert(&self) {
        self.send(json!({"event": "showAlert", "context": self.context}));
    }

    /// Forget what is displayed, e.g. after the key was hidden.
    pub fn invalidate(&mut self) {
        self.last_image = 0;
    }
}

pub trait Key {
    /// New settings, also called once right after creation.
    fn settings(&mut self, deck: &mut Deck, settings: &Value);
    fn down(&mut self, _deck: &mut Deck) {}
    fn up(&mut self, _deck: &mut Deck) {}
    /// Redraw if needed and say when to be called next.
    fn tick(&mut self, deck: &mut Deck, now: Instant) -> Option<Instant>;
    fn event(&mut self, _deck: &mut Deck, _msg: &Msg) {}
    fn inspector(&mut self, _deck: &mut Deck, _payload: &Value) {}
    /// A busy key is kept alive after it disappears (delayed or repeating functions).
    fn busy(&self) -> bool {
        false
    }
}

/// Property inspectors store numbers as strings or numbers; accept both.
pub fn num(v: &Value) -> Option<f64> {
    v.as_f64().or_else(|| v.as_str()?.trim().replace(',', ".").parse().ok()).filter(|n| n.is_finite())
}

pub fn text<'a>(v: &'a Value, default: &'a str) -> &'a str {
    v.as_str().filter(|s| !s.is_empty()).unwrap_or(default)
}
