//! What pressing the key does.
use super::seconds;
use crate::deck::text;
use crate::secs;
use serde_json::Value;
use std::os::windows::process::CommandExt;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};
use windows::core::{w, HSTRING};
use windows::Win32::Media::Multimedia::mciSendStringW;
use windows::Win32::System::Threading::CREATE_NO_WINDOW;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

#[derive(Clone, Debug, PartialEq)]
enum Kind {
    Keycode,
    Text,
    Command,
    File,
    Webpage,
    Sound,
}

/// Delay and repetition apply to keys and text; a sound honours only the delay and the rest
/// starts at once, exactly like in the original.
pub struct Function {
    kind: Kind,
    data: String,
    delay: Duration,
    duration: Duration,
    interval: Duration,
    next: Option<Instant>,
    until: Option<Instant>,
}

impl Function {
    pub fn parse(cfg: &Value) -> Option<Function> {
        let kind = match cfg["mType"].as_str()? {
            "Keycode" => Kind::Keycode,
            "Text" => Kind::Text,
            "ExecuteCommand" => Kind::Command,
            "OpenFile" => Kind::File,
            "OpenWebpage" => Kind::Webpage,
            "PlaySound" => Kind::Sound,
            _ => return None,
        };
        let repeats = matches!(kind, Kind::Keycode | Kind::Text);
        let delayed = repeats || kind == Kind::Sound;
        Some(Function {
            data: text(&cfg["mMetadata"], "").into(),
            delay: if delayed { secs(seconds(&cfg["mDelay"])) } else { Duration::ZERO },
            duration: if repeats { secs(seconds(&cfg["mDuration"])) } else { Duration::ZERO },
            interval: secs(seconds(&cfg["mInterval"])).max(Duration::from_millis(10)),
            kind,
            next: None,
            until: None,
        })
    }

    pub fn start(&mut self, now: Instant) {
        let first = now + self.delay;
        self.next = Some(first);
        self.until = (!self.duration.is_zero()).then(|| first + self.duration);
    }

    pub fn pending(&self) -> bool {
        self.next.is_some()
    }

    /// Performs what is due; returns when to come back.
    pub fn run(&mut self, now: Instant) -> Option<Instant> {
        if self.next? <= now {
            self.perform();
            self.next = self.until.map(|_| now + self.interval).filter(|n| Some(*n) <= self.until);
        }
        self.next
    }

    fn perform(&self) {
        match self.kind {
            Kind::Keycode => {
                let codes = self.data.split(' ').filter_map(|c| c.parse().ok()).map(VIRTUAL_KEY);
                chord(&codes.collect::<Vec<_>>());
            }
            Kind::Text => type_text(&self.data),
            Kind::Command => command(&self.data),
            Kind::File => open(&expand(&self.data)),
            Kind::Webpage => open(&webpage(&self.data)),
            Kind::Sound => sound(expand(&self.data)),
        }
    }
}

/// Replaces %VARIABLES%.
pub fn expand(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(start) = rest.find('%') {
        let Some(len) = rest[start + 1..].find('%') else { break };
        let name = &rest[start + 1..start + 1 + len];
        match std::env::var(name) {
            Ok(v) if !name.is_empty() => {
                out += &rest[..start];
                out += &v;
                rest = &rest[start + len + 2..];
            }
            _ => {
                out += &rest[..=start];
                rest = &rest[start + 1..];
            }
        }
    }
    out + rest
}

fn webpage(address: &str) -> String {
    if address.contains("http://") || address.contains("https://") {
        address.into()
    } else {
        format!("http://{address}")
    }
}

fn command(cmd: &str) {
    // raw_arg: cmd.exe has its own quoting rules, so pass the line exactly as written.
    let _ = std::process::Command::new("cmd").raw_arg("/c ").raw_arg(cmd).creation_flags(CREATE_NO_WINDOW.0).spawn();
}

fn open(target: &str) {
    // SAFETY: strings are valid for the duration of the call.
    unsafe { ShellExecuteW(None, w!("open"), &HSTRING::from(target), None, None, SW_SHOWNORMAL) };
}

/// Plays a file in the background; a newer sound stops the previous one.
fn sound(path: String) {
    static CURRENT: AtomicU32 = AtomicU32::new(0);
    let id = CURRENT.fetch_add(1, Ordering::SeqCst) + 1;
    if path.contains('"') {
        return;
    }
    // An MCI device belongs to the thread that opened it, so it is played and closed here.
    crate::background(move || {
        let mci = |command: String, reply: Option<&mut [u16]>| {
            // SAFETY: the reply buffer length is passed by the slice.
            unsafe { mciSendStringW(&HSTRING::from(command), reply, None) == 0 }
        };
        let opened = mci(format!("open \"{path}\" type mpegvideo alias s{id}"), None)
            || mci(format!("open \"{path}\" alias s{id}"), None);
        if opened && mci(format!("play s{id}"), None) {
            while CURRENT.load(Ordering::SeqCst) == id {
                std::thread::sleep(Duration::from_millis(100));
                let mut mode = [0u16; 32];
                if !mci(format!("status s{id} mode"), Some(&mut mode)) || !String::from_utf16_lossy(&mode).starts_with("playing") {
                    break;
                }
            }
        }
        if opened {
            mci(format!("close s{id}"), None);
        }
    });
}

// ---------------------------------------------------------------- keyboard

fn send(keys: impl Iterator<Item = KEYBDINPUT>) {
    let inputs: Vec<INPUT> =
        keys.map(|ki| INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki } }).collect();
    if !inputs.is_empty() {
        // SAFETY: size matches the INPUT structure.
        unsafe { SendInput(&inputs, size_of::<INPUT>() as i32) };
    }
}

fn key(vk: VIRTUAL_KEY, up: bool) -> KEYBDINPUT {
    let extended = matches!(
        vk,
        VK_LEFT | VK_RIGHT | VK_UP | VK_DOWN | VK_HOME | VK_END | VK_PRIOR | VK_NEXT | VK_INSERT | VK_DELETE | VK_LWIN | VK_RWIN
            | VK_APPS | VK_DIVIDE | VK_NUMLOCK | VK_SNAPSHOT
    ) || (0xA6..=0xB7).contains(&vk.0); // browser and media keys
    let mut flags = KEYBD_EVENT_FLAGS(0);
    if extended {
        flags |= KEYEVENTF_EXTENDEDKEY;
    }
    if up {
        flags |= KEYEVENTF_KEYUP;
    }
    // SAFETY: no preconditions.
    let scan = unsafe { MapVirtualKeyW(vk.0 as u32, MAPVK_VK_TO_VSC) } as u16;
    KEYBDINPUT { wVk: vk, wScan: scan, dwFlags: flags, ..Default::default() }
}

/// Presses all keys together. Modifiers go first: the recorder stores codes sorted by number.
fn chord(codes: &[VIRTUAL_KEY]) {
    let mut codes = codes.to_vec();
    codes.sort_by_key(|k| !matches!(*k, VK_SHIFT | VK_CONTROL | VK_MENU | VK_LWIN | VK_RWIN));
    send(codes.iter().map(|&k| key(k, false)).chain(codes.iter().rev().map(|&k| key(k, true))));
}

#[derive(Debug, PartialEq, Clone)]
enum Stroke {
    Char(char),
    Key(VIRTUAL_KEY),
}

/// Text in the .NET SendKeys notation the original used: `+ ^ %` are Shift, Ctrl and Alt for the
/// next key or (group), `~` is Enter and `{NAME count}` a special or literal key.
fn parse_keys(s: &str) -> Vec<(Vec<VIRTUAL_KEY>, Stroke)> {
    let mut out = Vec::new();
    let mut groups: Vec<Vec<VIRTUAL_KEY>> = vec![vec![]];
    let mut pending: Vec<VIRTUAL_KEY> = vec![];
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        let mut strokes = vec![];
        match c {
            '+' => pending.push(VK_SHIFT),
            '^' => pending.push(VK_CONTROL),
            '%' => pending.push(VK_MENU),
            '(' => {
                let mut group = groups.last().cloned().unwrap_or_default();
                group.append(&mut pending);
                groups.push(group);
            }
            ')' => {
                if groups.len() > 1 {
                    groups.pop();
                }
            }
            '~' => strokes.push(Stroke::Key(VK_RETURN)),
            '{' => {
                let mut name = String::from(chars.next().unwrap_or_default());
                name.extend(std::iter::from_fn(|| chars.next_if(|&c| c != '}')));
                chars.next();
                let (name, count) = match name.rsplit_once(' ') {
                    Some((n, c)) if !n.is_empty() && c.parse::<u16>().is_ok() => (n, c.parse().unwrap_or(1)),
                    _ => (name.as_str(), 1),
                };
                let stroke = named(name).map(Stroke::Key).or_else(|| name.chars().next().map(Stroke::Char));
                strokes.extend(stroke.into_iter().cycle().take(count as usize));
            }
            '\r' => {}
            '\n' => strokes.push(Stroke::Key(VK_RETURN)),
            c => strokes.push(Stroke::Char(c)),
        }
        if !strokes.is_empty() {
            let mut held = groups.last().cloned().unwrap_or_default();
            held.append(&mut pending);
            out.extend(strokes.into_iter().map(|s| (held.clone(), s)));
        }
    }
    out
}

fn named(name: &str) -> Option<VIRTUAL_KEY> {
    let name = name.to_ascii_uppercase();
    Some(match name.as_str() {
        "ENTER" => VK_RETURN,
        "TAB" => VK_TAB,
        "ESC" | "ESCAPE" => VK_ESCAPE,
        "BACKSPACE" | "BS" | "BKSP" => VK_BACK,
        "DELETE" | "DEL" => VK_DELETE,
        "INSERT" | "INS" => VK_INSERT,
        "HOME" => VK_HOME,
        "END" => VK_END,
        "PGUP" => VK_PRIOR,
        "PGDN" => VK_NEXT,
        "UP" => VK_UP,
        "DOWN" => VK_DOWN,
        "LEFT" => VK_LEFT,
        "RIGHT" => VK_RIGHT,
        "BREAK" => VK_CANCEL,
        "CAPSLOCK" => VK_CAPITAL,
        "NUMLOCK" => VK_NUMLOCK,
        "SCROLLLOCK" => VK_SCROLL,
        "HELP" => VK_HELP,
        "PRTSC" => VK_SNAPSHOT,
        "ADD" => VK_ADD,
        "SUBTRACT" => VK_SUBTRACT,
        "MULTIPLY" => VK_MULTIPLY,
        "DIVIDE" => VK_DIVIDE,
        _ => {
            let n: u16 = name.strip_prefix('F')?.parse().ok()?;
            (1..=24).contains(&n).then(|| VIRTUAL_KEY(VK_F1.0 + n - 1))?
        }
    })
}

fn type_text(s: &str) {
    for (held, stroke) in parse_keys(s) {
        match stroke {
            Stroke::Key(k) => chord(&[held, vec![k]].concat()),
            Stroke::Char(c) if held.is_empty() => {
                let mut units = [0; 2];
                let unit = |&u: &u16, up: bool| KEYBDINPUT {
                    wScan: u,
                    dwFlags: if up { KEYEVENTF_UNICODE | KEYEVENTF_KEYUP } else { KEYEVENTF_UNICODE },
                    ..Default::default()
                };
                send(c.encode_utf16(&mut units).iter().flat_map(|u| [unit(u, false), unit(u, true)]));
            }
            // A shortcut needs the real key of the current keyboard layout.
            Stroke::Char(c) => {
                // SAFETY: no preconditions.
                let scan = unsafe { VkKeyScanW(c as u32 as u16) };
                if scan != -1 {
                    chord(&[held, vec![VIRTUAL_KEY(scan as u16 & 0xff)]].concat());
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn send_keys_notation() {
        let plain = |c| (vec![], Stroke::Char(c));
        assert_eq!(parse_keys("a("), vec![plain('a')]);
        assert_eq!(parse_keys("{+}{}}{{}"), vec![plain('+'), plain('}'), plain('{')]);
        assert_eq!(parse_keys("~x"), vec![(vec![], Stroke::Key(VK_RETURN)), plain('x')]);
        assert_eq!(parse_keys("^(ab)c")[1], (vec![VK_CONTROL], Stroke::Char('b')));
        assert_eq!(parse_keys("^(ab)c")[2], plain('c'));
        assert_eq!(parse_keys("+^{F5}"), vec![(vec![VK_SHIFT, VK_CONTROL], Stroke::Key(VK_F5))]);
        assert_eq!(parse_keys("{LEFT 3}").len(), 3);
        assert_eq!(parse_keys("příliš").len(), 6);
    }

    #[test]
    fn variables_and_addresses() {
        std::env::set_var("RS_TEST", "ok");
        assert_eq!(expand("a%RS_TEST%b 100% %nic_takoveho%"), "aokb 100% %nic_takoveho%");
        assert_eq!(webpage("google.com"), "http://google.com");
        assert_eq!(webpage("https://a.b"), "https://a.b");
    }

    #[test]
    fn delay_and_repetition() {
        // Empty text: exercises the timing without pressing anything.
        let mut f = Function::parse(&json!({"mType": "Text", "mDelay": 1, "mDuration": "1", "mInterval": 0.5})).unwrap();
        let t0 = Instant::now();
        assert!(!f.pending());
        f.start(t0);
        assert_eq!(f.run(t0), Some(t0 + secs(1.0)));
        assert_eq!(f.run(t0 + secs(1.0)), Some(t0 + secs(1.5)));
        assert_eq!(f.run(t0 + secs(1.5)), Some(t0 + secs(2.0)));
        assert_eq!(f.run(t0 + secs(2.0)), None);
        assert!(!f.pending());
    }

    #[test]
    fn commands_ignore_delay_like_the_original() {
        let f = Function::parse(&json!({"mType": "ExecuteCommand", "mDelay": 5, "mDuration": 5})).unwrap();
        assert!(f.delay.is_zero() && f.duration.is_zero());
        assert!(Function::parse(&json!({"mType": "Select"})).is_none());
    }
}
