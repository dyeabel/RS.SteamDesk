#![windows_subsystem = "windows"]

mod avengers;
mod clock;
mod deck;
mod http;
mod legacy;
mod media;
mod ryzen;
mod sysmon;
mod volume;
mod weather;
mod ws;

use deck::{Deck, Key, Msg};
use serde_json::json;
use std::collections::HashMap;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::{Duration, Instant};
use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};

const PREFIX: &str = "com.rs.steamdesk.";

fn create(action: &str) -> Option<Box<dyn Key>> {
    Some(match action.strip_prefix(PREFIX)? {
        "clock" => Box::new(clock::Clock::default()),
        "sysmon" => Box::new(sysmon::SysMon::default()),
        "volume" => Box::new(volume::Volume::default()),
        "weather" => Box::new(weather::Weather::current()),
        "forecast" => Box::new(weather::Weather::forecast()),
        "media" => Box::new(media::Media::default()),
        "avengers" => Box::new(avengers::Avengers::default()),
        _ => return None,
    })
}

struct Slot {
    key: Box<dyn Key>,
    deck: Deck,
    due: Option<Instant>,
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let arg = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1));
    let (Some(port), Some(uuid), Some(register)) =
        (arg("-port").and_then(|p| p.parse().ok()), arg("-pluginUUID"), arg("-registerEvent"))
    else {
        return;
    };
    // SAFETY: called once, before any other COM use in the process.
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };

    let Ok((mut reader, writer)) = ws::connect(port) else { return };
    if writer.text(&json!({"event": register, "uuid": uuid}).to_string()).is_err() {
        return;
    }
    let (tx, rx) = mpsc::channel();
    let deck_tx = tx.clone();
    std::thread::spawn(move || {
        while let Ok(raw) = reader.next() {
            if let Ok(v) = serde_json::from_slice(&raw) {
                if deck_tx.send(Msg::Deck(v)).is_err() {
                    return;
                }
            }
        }
        let _ = deck_tx.send(Msg::Closed);
    });

    let mut keys: HashMap<String, Slot> = HashMap::new();
    loop {
        let now = Instant::now();
        for slot in keys.values_mut() {
            if slot.due.is_some_and(|t| t <= now) {
                slot.due = slot.key.tick(&mut slot.deck, now);
            }
        }
        keys.retain(|_, s| s.deck.visible || s.key.busy());

        let msg = match keys.values().filter_map(|s| s.due).min() {
            Some(t) => match rx.recv_timeout(t.saturating_duration_since(Instant::now())) {
                Ok(m) => m,
                Err(RecvTimeoutError::Timeout) => continue,
                Err(RecvTimeoutError::Disconnected) => return,
            },
            None => match rx.recv() {
                Ok(m) => m,
                Err(_) => return,
            },
        };
        match msg {
            Msg::Closed => return,
            Msg::Deck(v) => {
                let context = v["context"].as_str().unwrap_or_default();
                let event = v["event"].as_str().unwrap_or_default();
                if event == "systemDidWakeUp" {
                    keys.values_mut().for_each(|s| s.due = Some(Instant::now()));
                    continue;
                }
                if event == "willAppear" && !keys.contains_key(context) {
                    let action = v["action"].as_str().unwrap_or_default();
                    let Some(key) = create(action) else { continue };
                    let deck = Deck::new(writer.clone(), tx.clone(), context, action);
                    keys.insert(context.into(), Slot { key, deck, due: None });
                }
                let Some(Slot { key, deck, due }) = keys.get_mut(context) else { continue };
                let payload = &v["payload"];
                match event {
                    "willAppear" => {
                        deck.visible = true;
                        deck.invalidate();
                        key.settings(deck, &payload["settings"]);
                    }
                    "didReceiveSettings" => key.settings(deck, &payload["settings"]),
                    "willDisappear" => deck.visible = false,
                    "keyDown" => key.down(deck),
                    "keyUp" => key.up(deck),
                    "sendToPlugin" if payload["cmd"] == "legacy" => {
                        let kind = v["action"].as_str().unwrap_or_default();
                        deck.to_inspector(json!({"legacy": legacy::find(kind.trim_start_matches(PREFIX))}));
                    }
                    "sendToPlugin" => key.inspector(deck, payload),
                    _ => continue,
                }
                *due = Some(Instant::now());
            }
            other => {
                for s in keys.values_mut() {
                    s.key.event(&mut s.deck, &other);
                    s.due = Some(Instant::now());
                }
            }
        }
    }
}

/// Runs blocking work outside the main loop on a small-stack thread.
pub fn background(f: impl FnOnce() + Send + 'static) {
    let _ = std::thread::Builder::new().stack_size(512 * 1024).spawn(f);
}

pub fn secs(s: f64) -> Duration {
    Duration::from_secs_f64(s.clamp(0.0, 86_400.0))
}
