//! Finds buttons of the original plugins in the Stream Deck profiles (read only), so that their
//! settings can be taken over. All actions here use the same setting names as the originals.
use serde_json::{json, Value};
use std::path::Path;

fn original(kind: &str) -> &'static [&'static str] {
    match kind {
        "clock" => &["kr.co.postgresql.nova-clock.numeral-duo.key"],
        "sysmon" => &["com.squierstream.sysmon.status"],
        "volume" => &[
            "com.elgato.volume-controller.output-device-control",
            "com.elgato.volume-controller.input-device-control",
        ],
        "weather" => &["com.elgato.weather.weather"],
        "forecast" => &["com.elgato.weather.forecast"],
        "avengers" => &["com.artrointel.avengerskey"],
        _ => &[],
    }
}

fn describe(kind: &str, s: &Value) -> String {
    let part = |k: &str| s[k].as_str().unwrap_or_default().to_string();
    match kind {
        "clock" => format!("{} / {}", part("paletteId"), part("numeralStyle")),
        "volume" => format!("{} / {}", part("friendlyName"), part("action")),
        "weather" | "forecast" => part("city"),
        "avengers" => s["FunctionConfigurations"][0]["mMetadata"].as_str().unwrap_or("bez funkce").chars().take(60).collect(),
        _ => String::new(),
    }
}

fn collect(kind: &str, manifest: &Value, out: &mut Vec<Value>) {
    for controller in manifest["Controllers"].as_array().into_iter().flatten() {
        for (position, action) in controller["Actions"].as_object().into_iter().flatten() {
            let uuid = action["UUID"].as_str().unwrap_or_default();
            if original(kind).contains(&uuid) {
                let mut settings = action["Settings"].clone();
                if uuid.ends_with("input-device-control") {
                    settings["flow"] = "input".into();
                }
                let label = format!("[{position}] {}", describe(kind, &settings));
                out.push(json!({"label": label, "settings": settings}));
            }
        }
    }
}

fn walk(dir: &Path, depth: u8, visit: &mut impl FnMut(&Path)) {
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            if depth > 0 {
                walk(&path, depth - 1, visit);
            }
        } else if path.file_name().is_some_and(|n| n == "manifest.json") {
            visit(&path);
        }
    }
}

pub fn find(kind: &str) -> Vec<Value> {
    let mut out = Vec::new();
    let Some(appdata) = std::env::var_os("APPDATA") else { return out };
    let root = Path::new(&appdata).join("Elgato/StreamDeck");
    let dir = ["ProfilesV3", "ProfilesV2"].iter().map(|d| root.join(d)).find(|d| d.is_dir());
    if let Some(dir) = dir {
        walk(&dir, 6, &mut |p| {
            if let Some(v) = std::fs::read(p).ok().and_then(|raw| serde_json::from_slice(&raw).ok()) {
                collect(kind, &v, &mut out);
            }
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_only_matching_actions() {
        let m = json!({"Controllers": [{"Actions": {
            "0,1": {"UUID": "kr.co.postgresql.nova-clock.numeral-duo.key",
                    "Settings": {"paletteId": "ice-silver", "numeralStyle": "outline"}},
            "0,2": {"UUID": "com.elgato.volume-controller.input-device-control",
                    "Settings": {"friendlyName": "Mic", "action": "mute"}}}}, {"Actions": null}]});
        let mut out = vec![];
        collect("clock", &m, &mut out);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0]["label"], "[0,1] ice-silver / outline");
        out.clear();
        collect("volume", &m, &mut out);
        assert_eq!(out[0]["settings"]["flow"], "input");
    }
}
