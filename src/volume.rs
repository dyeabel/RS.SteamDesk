//! Mute, set or step the volume of an audio device. Changes made elsewhere show up immediately,
//! because Windows notifies us; nothing is polled.
use crate::deck::{num, text, Deck, Key, Msg};
use serde_json::{json, Value};
use std::sync::mpsc::Sender;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use windows::core::{implement, Result, HSTRING, PCWSTR};
use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
use windows::Win32::Foundation::PROPERTYKEY;
use windows::Win32::Media::Audio::Endpoints::*;
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::{CoCreateInstance, CoTaskMemFree, CLSCTX_ALL, STGM_READ};

const HOLD_DELAY: Duration = Duration::from_millis(500);
const HOLD_REPEAT: Duration = Duration::from_millis(120);

/// Forwards every Windows notification as "something about audio changed".
#[implement(IAudioEndpointVolumeCallback, IMMNotificationClient)]
struct Watcher(Mutex<Sender<Msg>>);

impl Watcher {
    fn notify(&self) -> Result<()> {
        if let Ok(tx) = self.0.lock() {
            let _ = tx.send(Msg::Audio);
        }
        Ok(())
    }
}

impl IAudioEndpointVolumeCallback_Impl for Watcher_Impl {
    fn OnNotify(&self, _: *mut AUDIO_VOLUME_NOTIFICATION_DATA) -> Result<()> {
        self.notify()
    }
}

impl IMMNotificationClient_Impl for Watcher_Impl {
    fn OnDeviceStateChanged(&self, _: &PCWSTR, _: DEVICE_STATE) -> Result<()> {
        self.notify()
    }
    fn OnDeviceAdded(&self, _: &PCWSTR) -> Result<()> {
        self.notify()
    }
    fn OnDeviceRemoved(&self, _: &PCWSTR) -> Result<()> {
        self.notify()
    }
    fn OnDefaultDeviceChanged(&self, _: EDataFlow, _: ERole, _: &PCWSTR) -> Result<()> {
        self.notify()
    }
    fn OnPropertyValueChanged(&self, _: &PCWSTR, _: &PROPERTYKEY) -> Result<()> {
        Ok(())
    }
}

fn device_id(d: &IMMDevice) -> Result<String> {
    // SAFETY: GetId returns a NUL-terminated string that we own and free.
    unsafe {
        let raw = d.GetId()?;
        let id = raw.to_string().unwrap_or_default();
        CoTaskMemFree(Some(raw.0 as _));
        Ok(id)
    }
}

fn device_name(d: &IMMDevice) -> Result<String> {
    // SAFETY: plain COM calls on valid interfaces.
    unsafe { Ok(d.OpenPropertyStore(STGM_READ)?.GetValue(&PKEY_Device_FriendlyName)?.to_string()) }
}

fn devices(all: &IMMDeviceEnumerator, flow: EDataFlow) -> Result<Vec<(String, String)>> {
    // SAFETY: plain COM calls on valid interfaces.
    unsafe {
        let list = all.EnumAudioEndpoints(flow, DEVICE_STATE_ACTIVE)?;
        (0..list.GetCount()?)
            .map(|i| list.Item(i).and_then(|d| Ok((device_id(&d)?, device_name(&d)?))))
            .collect()
    }
}

/// An opened device whose volume notifications we receive.
struct Endpoint {
    id: String,
    volume: IAudioEndpointVolume,
    callback: IAudioEndpointVolumeCallback,
}

impl Drop for Endpoint {
    fn drop(&mut self) {
        // SAFETY: the same callback was registered in `open`.
        let _ = unsafe { self.volume.UnregisterControlChangeNotify(&self.callback) };
    }
}

struct Audio {
    all: IMMDeviceEnumerator,
    client: IMMNotificationClient,
}

impl Drop for Audio {
    fn drop(&mut self) {
        // SAFETY: the same client was registered in `new`.
        let _ = unsafe { self.all.UnregisterEndpointNotificationCallback(&self.client) };
    }
}

impl Audio {
    fn new(tx: Sender<Msg>) -> Result<Audio> {
        // SAFETY: COM is initialised by main.
        unsafe {
            let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let client: IMMNotificationClient = Watcher(Mutex::new(tx)).into();
            all.RegisterEndpointNotificationCallback(&client)?;
            Ok(Audio { all, client })
        }
    }

    /// The configured device; falls back to its name because ids change with drivers and ports.
    fn find(&self, id: &str, name: &str, flow: EDataFlow) -> Result<IMMDevice> {
        // SAFETY: plain COM calls on valid interfaces.
        unsafe {
            match id {
                "default" => self.all.GetDefaultAudioEndpoint(flow, eConsole),
                "default-communication" => self.all.GetDefaultAudioEndpoint(flow, eCommunications),
                _ => {
                    let list = devices(&self.all, flow)?;
                    let known = list
                        .iter()
                        .find(|d| d.0 == id)
                        .or_else(|| list.iter().find(|d| !name.is_empty() && d.1 == name));
                    match known {
                        Some(d) => self.all.GetDevice(&HSTRING::from(&d.0)),
                        None => Err(windows::Win32::Foundation::ERROR_NOT_FOUND.into()),
                    }
                }
            }
        }
    }

    fn open(&self, id: &str, name: &str, flow: EDataFlow, tx: Sender<Msg>) -> Result<Endpoint> {
        let device = self.find(id, name, flow)?;
        // SAFETY: plain COM calls on valid interfaces.
        unsafe {
            let volume: IAudioEndpointVolume = device.Activate(CLSCTX_ALL, None)?;
            let callback: IAudioEndpointVolumeCallback = Watcher(Mutex::new(tx)).into();
            volume.RegisterControlChangeNotify(&callback)?;
            Ok(Endpoint { id: device_id(&device)?, volume, callback })
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Action {
    Mute,
    Set(f32),
    Step(f32),
}

pub struct Volume {
    audio: Option<Audio>,
    endpoint: Option<Endpoint>,
    device: String,
    name: String,
    flow: EDataFlow,
    action: Action,
    style: String,
    repeat: Option<Instant>,
    stale: bool,
}

impl Default for Volume {
    fn default() -> Self {
        Volume {
            audio: None,
            endpoint: None,
            device: String::new(),
            name: String::new(),
            flow: eRender,
            action: Action::Mute,
            style: String::new(),
            repeat: None,
            stale: true,
        }
    }
}

fn speaker(color: &str) -> String {
    format!(
        r#"<path d="M35 61 Q35 59 37 59 H48 Q51 59 53 57 L65 45 V99 L53 87 Q51 85 48 85 H37 Q35 85 35 83 Z" fill="none" stroke="{color}" stroke-width="6" stroke-linejoin="round"/>"#
    )
}

fn microphone(color: &str) -> String {
    format!(
        r#"<g fill="none" stroke="{color}" stroke-width="6" stroke-linecap="round" stroke-linejoin="round"><rect x="42" y="36" width="24" height="44" rx="12"/><path d="M32 68 A22 22 0 0 0 76 68 M54 91 V106 M42 106 H66"/></g>"#
    )
}

fn lines(d: &str, color: &str) -> String {
    format!(r#"<path d="{d}" fill="none" stroke="{color}" stroke-width="6" stroke-linecap="round"/>"#)
}

/// `state` is volume 0..=1 and mute; `None` when the device is not available.
fn render(action: Action, style: &str, input: bool, state: Option<(f32, bool)>) -> String {
    let color = if state.is_some() { "#FFFFFF" } else { "#454545" };
    let (level, muted) = state.unwrap_or((0.0, false));
    let base = if input { microphone(color) } else { speaker(color) };
    match action {
        Action::Mute if muted => {
            base + &lines("M84 58 L110 86 M110 58 L84 86", "#FF4B4B")
        }
        Action::Mute if input => base,
        Action::Mute => {
            base + &lines("M77 62 A14 14 0 0 1 77 82 M87 52 A28 28 0 0 1 87 92 M97 43 A41 41 0 0 1 97 101", color)
        }
        Action::Set(v) => {
            base + &format!(
                r#"<text x="102" y="82" font-family="Segoe UI, Arial" font-size="28" font-weight="bold" text-anchor="middle" fill="{color}">{:.0}</text>"#,
                v * 100.0
            )
        }
        Action::Step(step) if style == "static" => {
            base + &lines(if step > 0.0 { "M82 72 H112 M97 57 V87" } else { "M82 72 H112" }, color)
        }
        Action::Step(step) => {
            // One fader spans two neighbouring keys: the raising key shows its upper (right) half.
            let knob = 252.0 - 216.0 * level;
            let fill = if muted { "#6b6b6b" } else { color };
            let fader = format!(
                r##"<rect width="144" height="288" fill="#000000"/><rect x="58" y="22" width="28" height="244" rx="14" fill="#3c3c3c"/><rect x="58" y="{:.1}" width="28" height="{:.1}" rx="14" fill="{fill}"/><circle cx="72" cy="{knob:.1}" r="26" fill="#000000"/><circle cx="72" cy="{knob:.1}" r="17" fill="none" stroke="{fill}" stroke-width="6"/>"##,
                knob - 14.0,
                266.0 - knob + 14.0
            );
            let offset = if step > 0.0 { 0 } else { -144 };
            if style == "horizontal" {
                format!(r#"<g transform="rotate(90 72 72) translate(0 {offset})">{fader}</g>"#)
            } else {
                format!(r#"<g transform="translate(0 {offset})">{fader}</g>"#)
            }
        }
    }
}

impl Volume {
    fn state(&self) -> Option<(f32, bool)> {
        let v = &self.endpoint.as_ref()?.volume;
        // SAFETY: plain COM calls on a valid interface.
        unsafe { Some((v.GetMasterVolumeLevelScalar().ok()?, v.GetMute().ok()?.as_bool())) }
    }

    fn apply(&self) -> Option<()> {
        let v = &self.endpoint.as_ref()?.volume;
        let (level, muted) = self.state()?;
        // SAFETY: plain COM calls on a valid interface.
        unsafe {
            let target = match self.action {
                Action::Mute => return v.SetMute(!muted, std::ptr::null()).ok(),
                Action::Set(l) => l,
                Action::Step(s) => (level + s).clamp(0.0, 1.0),
            };
            v.SetMasterVolumeLevelScalar(target, std::ptr::null()).ok()?;
            let raising = !matches!(self.action, Action::Step(s) if s < 0.0);
            if muted && raising && target > 0.0 {
                v.SetMute(false, std::ptr::null()).ok()?;
            }
        }
        Some(())
    }

    /// Opens the device again if the configured one now resolves to something else.
    fn refresh(&mut self, deck: &Deck) {
        if self.audio.is_none() {
            self.audio = Audio::new(deck.tx.clone()).ok();
        }
        let Some(audio) = &self.audio else { return };
        let wanted = audio.find(&self.device, &self.name, self.flow).and_then(|d| device_id(&d)).ok();
        if wanted.as_deref() != self.endpoint.as_ref().map(|e| e.id.as_str()) || self.state().is_none() {
            self.endpoint = None;
            if wanted.is_some() {
                self.endpoint = audio.open(&self.device, &self.name, self.flow, deck.tx.clone()).ok();
            }
        }
    }
}

fn action(s: &Value) -> Action {
    let percent = |key: &str, default: f64| num(&s[key]).unwrap_or(default).clamp(-100.0, 100.0) as f32 / 100.0;
    match text(&s["action"], "mute") {
        "set" => Action::Set(percent("volume", 50.0).max(0.0)),
        "adjust" => Action::Step(percent("volumeStep", 5.0)),
        _ => Action::Mute,
    }
}

impl Key for Volume {
    fn settings(&mut self, _: &mut Deck, s: &Value) {
        self.device = text(&s["deviceId"], "default").into();
        self.name = text(&s["friendlyName"], "").into();
        self.flow = if s["flow"] == "input" { eCapture } else { eRender };
        self.action = action(s);
        self.style = text(&s["style"], "vertical").into();
        self.stale = true;
    }

    fn down(&mut self, deck: &mut Deck) {
        if self.apply().is_none() {
            deck.alert();
        } else if matches!(self.action, Action::Step(_)) {
            self.repeat = Some(Instant::now() + HOLD_DELAY);
        }
    }

    fn up(&mut self, _: &mut Deck) {
        self.repeat = None;
    }

    fn event(&mut self, _: &mut Deck, msg: &Msg) {
        self.stale |= matches!(msg, Msg::Audio);
    }

    fn inspector(&mut self, deck: &mut Deck, payload: &Value) {
        if payload["cmd"] == "devices" {
            let flow = if payload["flow"] == "input" { eCapture } else { eRender };
            let list = self.audio.as_ref().and_then(|a| devices(&a.all, flow).ok()).unwrap_or_default();
            let list: Vec<Value> = list.iter().map(|(id, name)| json!({"id": id, "name": name})).collect();
            deck.to_inspector(json!({"devices": list}));
        }
    }

    fn tick(&mut self, deck: &mut Deck, now: Instant) -> Option<Instant> {
        if !deck.visible {
            self.repeat = None;
            return None;
        }
        if self.repeat.is_some_and(|t| t <= now) {
            self.apply();
            self.repeat = Some(now + HOLD_REPEAT);
        }
        if std::mem::take(&mut self.stale) {
            self.refresh(deck);
        }
        deck.svg(&render(self.action, &self.style, self.flow == eCapture, self.state()));
        self.repeat
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_of_the_original_plugin() {
        assert_eq!(action(&json!({"action": "mute", "volume": "50"})), Action::Mute);
        assert_eq!(action(&json!({"action": "set", "volume": "50"})), Action::Set(0.5));
        assert_eq!(action(&json!({"action": "adjust", "volumeStep": "-5"})), Action::Step(-0.05));
        assert_eq!(action(&json!({})), Action::Mute);
    }

    #[test]
    fn unavailable_device_is_grey() {
        assert!(render(Action::Mute, "", false, None).contains("#454545"));
        assert!(!render(Action::Mute, "", false, Some((0.5, false))).contains("#454545"));
    }
}
