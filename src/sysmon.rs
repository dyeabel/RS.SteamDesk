//! CPU, GPU and RAM load on one key. Temperatures come from LibreHardwareMonitor when it runs;
//! otherwise AMD's monitoring SDK gives the CPU temperature. NVIDIA load and temperature are
//! read directly from the driver library.
use crate::deck::{num, text, Deck, Key, Msg};
use serde_json::Value;
use std::ffi::{c_char, c_int, c_uint, c_void, CStr};
use std::time::{Duration, Instant};
use windows::core::{s, w, BSTR};
use windows::Win32::Foundation::{FILETIME, HMODULE, HWND};
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32};
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::Win32::System::Threading::GetSystemTimes;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, SetForegroundWindow, ShowWindow, SW_RESTORE, SW_SHOWNORMAL};

const DIM: &str = "#696969";
const GREEN: &str = "#4cc864";
const YELLOW: &str = "#ebbe3c";
const RED: &str = "#e65046";
/// Sensor sources are optional; when one does not answer, ask again only after this long.
const SENSOR_RETRY: Duration = Duration::from_secs(60);
/// Sensor replies cause extra ticks; the CPU load needs a longer period to be meaningful.
const MIN_SAMPLE: Duration = Duration::from_millis(400);

// ---------------------------------------------------------------- drawing

/// 5 x 7 glyphs, one byte per row, bit 4 is the leftmost pixel.
fn glyph(c: char) -> [u8; 7] {
    match c {
        '0' => [14, 17, 19, 21, 25, 17, 14],
        '1' => [4, 12, 4, 4, 4, 4, 14],
        '2' => [14, 17, 1, 6, 8, 16, 31],
        '3' => [14, 17, 1, 6, 1, 17, 14],
        '4' => [2, 6, 10, 18, 31, 2, 2],
        '5' => [31, 16, 30, 1, 1, 17, 14],
        '6' => [14, 16, 16, 30, 17, 17, 14],
        '7' => [31, 1, 2, 4, 4, 4, 4],
        '8' => [14, 17, 17, 14, 17, 17, 14],
        '9' => [14, 17, 17, 15, 1, 1, 14],
        'A' => [14, 17, 17, 31, 17, 17, 17],
        'C' => [14, 17, 16, 16, 16, 17, 14],
        'G' => [14, 17, 16, 23, 17, 17, 14],
        'M' => [17, 27, 21, 21, 17, 17, 17],
        'P' => [30, 17, 17, 30, 16, 16, 16],
        'R' => [30, 17, 17, 30, 20, 18, 17],
        'U' => [17, 17, 17, 17, 17, 17, 14],
        '-' => [0, 0, 0, 31, 0, 0, 0],
        '.' => [0, 0, 0, 0, 0, 12, 12],
        '°' => [6, 9, 9, 6, 0, 0, 0],
        _ => [0; 7],
    }
}

fn pixels(s: &str, x: i32, y: i32, scale: i32, color: &str) -> String {
    let mut d = String::new();
    for (i, c) in s.chars().enumerate() {
        for (row, bits) in glyph(c).into_iter().enumerate() {
            let mut col = 0;
            while col < 5 {
                let run = (col..5).take_while(|b| bits & (16 >> b) != 0).count() as i32;
                if run > 0 {
                    let (px, py) = (x + (i as i32 * 6 + col) * scale, y + row as i32 * scale);
                    d += &format!("M{px} {py}h{0}v{scale}h-{0}z", run * scale);
                }
                col += run.max(1);
            }
        }
    }
    format!(r#"<path fill="{color}" d="{d}"/>"#)
}

fn level(v: Option<f64>, red: f64, yellow: f64) -> &'static str {
    match v {
        None => DIM,
        Some(v) if v >= red => RED,
        Some(v) if v >= yellow => YELLOW,
        Some(_) => GREEN,
    }
}

fn row(top: i32, label: &str, load: Option<f64>, right: &str, right_color: &str) -> String {
    let value = load.map_or("--".into(), |v| format!("{v:.0}"));
    let width = right.chars().count() as i32 * 12 - 2;
    let mut out = pixels(label, 6, top + 4, 2, DIM)
        + &pixels(&value, 46, top + 1, 3, if load.is_some() { "#ebebeb" } else { DIM })
        + &pixels(right, 138 - width, top + 4, 2, right_color);
    out += &format!(r##"<rect x="6" y="{}" width="132" height="9" fill="#343434"/>"##, top + 26);
    if let Some(v) = load {
        let w = (132.0 * v.clamp(0.0, 100.0) / 100.0).round().max(2.0);
        out += &format!(r#"<rect x="6" y="{}" width="{w}" height="9" fill="{}"/>"#, top + 26, level(load, 85.0, 60.0));
    }
    out
}

fn degrees(t: Option<f64>) -> String {
    match t.map(f64::round) {
        None => "--".into(),
        Some(t) if t >= 100.0 => format!("{t}"),
        Some(t) => format!("{t}°"),
    }
}

fn gigabytes(gb: f64) -> String {
    match gb {
        g if g >= 100.0 => format!("{g:.0}"),
        g if g >= 10.0 => format!("{g:.0}G"),
        g => format!("{g:.1}"),
    }
}

// ---------------------------------------------------------------- measuring

fn cpu_times() -> Option<(u64, u64)> {
    let (mut idle, mut kernel, mut user) = (FILETIME::default(), FILETIME::default(), FILETIME::default());
    // SAFETY: all three pointers are valid for the duration of the call.
    unsafe { GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)) }.ok()?;
    let n = |t: FILETIME| (t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64;
    Some((n(idle), n(kernel) + n(user))) // kernel time includes idle time
}

fn memory() -> Option<(f64, f64)> {
    let mut m = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    // SAFETY: dwLength is set as the API requires.
    unsafe { GlobalMemoryStatusEx(&mut m) }.ok()?;
    let used = (m.ullTotalPhys - m.ullAvailPhys) as f64;
    Some((used * 100.0 / m.ullTotalPhys as f64, used / (1u64 << 30) as f64))
}

type Device = *mut c_void;

/// The few NVML entry points needed, loaded from the driver's nvml.dll.
struct Nvml {
    count: unsafe extern "C" fn(*mut c_uint) -> c_int,
    handle: unsafe extern "C" fn(c_uint, *mut Device) -> c_int,
    name: unsafe extern "C" fn(Device, *mut c_char, c_uint) -> c_int,
    load: unsafe extern "C" fn(Device, *mut [c_uint; 2]) -> c_int,
    temperature: unsafe extern "C" fn(Device, c_uint, *mut c_uint) -> c_int,
}

impl Nvml {
    fn open() -> Option<Nvml> {
        // SAFETY: loaded only from System32; signatures follow nvml.h.
        unsafe {
            let lib: HMODULE = LoadLibraryExW(w!("nvml.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?;
            let init: unsafe extern "C" fn() -> c_int = std::mem::transmute(GetProcAddress(lib, s!("nvmlInit_v2"))?);
            let n = Nvml {
                count: std::mem::transmute(GetProcAddress(lib, s!("nvmlDeviceGetCount_v2"))?),
                handle: std::mem::transmute(GetProcAddress(lib, s!("nvmlDeviceGetHandleByIndex_v2"))?),
                name: std::mem::transmute(GetProcAddress(lib, s!("nvmlDeviceGetName"))?),
                load: std::mem::transmute(GetProcAddress(lib, s!("nvmlDeviceGetUtilizationRates"))?),
                temperature: std::mem::transmute(GetProcAddress(lib, s!("nvmlDeviceGetTemperature"))?),
            };
            (init() == 0).then_some(n)
        }
    }

    /// Load and core temperature of the first card whose name contains the filter.
    fn read(&self, filter: &str) -> Option<(f64, Option<f64>)> {
        // SAFETY: out-pointers are valid and the name buffer length is passed along.
        unsafe {
            let mut count = 0;
            if (self.count)(&mut count) != 0 {
                return None;
            }
            for i in 0..count {
                let (mut dev, mut name) = (std::ptr::null_mut(), [0 as c_char; 96]);
                if (self.handle)(i, &mut dev) != 0 || (self.name)(dev, name.as_mut_ptr(), 96) != 0 {
                    continue;
                }
                let name = CStr::from_ptr(name.as_ptr()).to_string_lossy().to_lowercase();
                let (mut load, mut temp) = ([0; 2], 0);
                if name.contains(filter) && (self.load)(dev, &mut load) == 0 {
                    let ok = (self.temperature)(dev, 0, &mut temp) == 0;
                    return Some((load[0] as f64, ok.then_some(temp as f64)));
                }
            }
            None
        }
    }
}

/// Values picked from LibreHardwareMonitor's data.json.
#[derive(Default, Debug, PartialEq)]
struct Sensors {
    cpu_temp: Option<f64>,
    gpu_temp: Option<f64>,
    gpu_load: Option<f64>,
}

fn pick(sensors: &[(String, String, f64)], kind: &str, wanted: &[&str]) -> Option<f64> {
    let of_kind = || sensors.iter().filter(move |s| s.0 == kind);
    wanted
        .iter()
        .find_map(|w| of_kind().find(|s| s.1.contains(w)))
        .or_else(|| of_kind().next())
        .map(|s| s.2)
}

fn parse_sensors(root: &Value, filter: &str, gpu_sensor: &str) -> Sensors {
    /// Flattens a hardware node into (group, name, value).
    fn leaves(node: &Value, group: &str, out: &mut Vec<(String, String, f64)>) {
        let name = node["Text"].as_str().unwrap_or_default().to_lowercase();
        match node["Children"].as_array() {
            Some(c) if !c.is_empty() => c.iter().for_each(|n| leaves(n, &name, out)),
            _ => {
                let value = node["Value"].as_str().unwrap_or_default();
                if let Some(v) = value.split_whitespace().next().and_then(|v| v.replace(',', ".").parse().ok()) {
                    out.push((group.into(), name, v));
                }
            }
        }
    }
    fn hardware(node: &Value, visit: &mut impl FnMut(&str, &str, &Value)) {
        let icon = node["ImageURL"].as_str().unwrap_or_default().to_lowercase();
        let name = node["Text"].as_str().unwrap_or_default().to_lowercase();
        visit(&icon, &name, node);
        for c in node["Children"].as_array().into_iter().flatten() {
            hardware(c, visit);
        }
    }
    let mut out = Sensors::default();
    let mut gpu_found = false;
    hardware(root, &mut |icon, name, node| {
        let mut list = Vec::new();
        if icon.contains("cpu") && out.cpu_temp.is_none() {
            leaves(node, "", &mut list);
            out.cpu_temp = pick(&list, "temperatures", &["tctl", "package", "average", "core"]);
        } else if ["nvidia", "ati.", "amd.", "intel."].iter().any(|v| icon.contains(v))
            && !gpu_found
            && name.contains(filter)
        {
            leaves(node, "", &mut list);
            let wanted: &[&str] = match gpu_sensor {
                "core" => &["gpu core", "hot spot"],
                "memory" => &["memory junction", "gpu memory", "hot spot", "gpu core"],
                _ => &["hot spot", "hotspot", "gpu core"],
            };
            out.gpu_temp = pick(&list, "temperatures", wanted);
            out.gpu_load = pick(&list, "load", &["gpu core", "d3d 3d"]);
            gpu_found = out.gpu_temp.is_some() || out.gpu_load.is_some();
        }
    });
    out
}

// ---------------------------------------------------------------- key

#[derive(Default)]
pub struct SysMon {
    poll: Duration,
    port: u16,
    filter: String,
    gpu_sensor: String,
    no_cpu_temp: bool,
    previous: Option<(Instant, (u64, u64))>,
    cpu: Option<f64>,
    nvml: Option<Nvml>,
    nvml_tried: bool,
    sensors: Sensors,
    ask_after: Option<Instant>,
    asking: bool,
    cpu_temp: Option<f64>,
    ask_cpu_after: Option<Instant>,
    asking_cpu: bool,
}

impl Key for SysMon {
    fn settings(&mut self, _: &mut Deck, s: &Value) {
        self.poll = crate::secs(num(&s["pollSeconds"]).unwrap_or(3.0).max(1.0));
        self.port = num(&s["lhmPort"]).filter(|p| (1.0..65536.0).contains(p)).unwrap_or(8085.0) as u16;
        self.filter = text(&s["gpuFilter"], "").trim().to_lowercase();
        self.gpu_sensor = text(&s["gpuTempSensor"], "hotspot").into();
        self.no_cpu_temp = s["cpuTempOff"] == true;
        self.ask_after = None;
        self.ask_cpu_after = None;
        self.previous = self.previous.or_else(|| Some((Instant::now(), cpu_times()?)));
    }

    fn down(&mut self, _: &mut Deck) {
        crate::background(open_task_manager);
    }

    fn event(&mut self, _: &mut Deck, msg: &Msg) {
        if let Msg::Sensors(port, data) = msg {
            if *port == self.port {
                self.asking = false;
                if data.is_none() {
                    self.ask_after = Some(Instant::now() + SENSOR_RETRY);
                }
                self.sensors = data
                    .as_ref()
                    .map(|d| parse_sensors(d, &self.filter, &self.gpu_sensor))
                    .unwrap_or_default();
            }
        }
        if let Msg::CpuTemp(t) = msg {
            self.asking_cpu = false;
            self.cpu_temp = *t;
            if t.is_none() {
                self.ask_cpu_after = Some(Instant::now() + SENSOR_RETRY);
            }
        }
    }

    fn tick(&mut self, deck: &mut Deck, now: Instant) -> Option<Instant> {
        if let Some((at, prev)) = self.previous.filter(|p| now.saturating_duration_since(p.0) >= MIN_SAMPLE) {
            if let Some(cur) = cpu_times() {
                let total = cur.1.saturating_sub(prev.1);
                if total > 0 {
                    let idle = cur.0.saturating_sub(prev.0).min(total);
                    self.cpu = Some((total - idle) as f64 * 100.0 / total as f64);
                }
                self.previous = Some((now.max(at), cur));
            }
        }
        if !self.nvml_tried {
            self.nvml_tried = true;
            self.nvml = Nvml::open();
        }
        if !self.asking && self.ask_after.is_none_or(|t| t <= now) {
            self.asking = true;
            let (tx, port) = (deck.tx.clone(), self.port);
            crate::background(move || {
                let _ = tx.send(Msg::Sensors(port, crate::http::local_json(port, "/data.json")));
            });
            // The answer triggers another tick; nothing else needs scheduling here.
            self.ask_after = Some(now + self.poll);
        }
        // The first answer of LibreHardwareMonitor decides whether the SDK is needed at all.
        let sdk_needed = !self.no_cpu_temp && self.sensors.cpu_temp.is_none() && !self.asking;
        if sdk_needed && !self.asking_cpu && self.ask_cpu_after.is_none_or(|t| t <= now) {
            self.asking_cpu = true;
            self.ask_cpu_after = Some(now + self.poll);
            let tx = deck.tx.clone();
            crate::background(move || {
                let _ = tx.send(Msg::CpuTemp(crate::ryzen::temperature()));
            });
        }
        let nv = self.nvml.as_ref().and_then(|n| n.read(&self.filter));
        let gpu_load = nv.map(|n| n.0).or(self.sensors.gpu_load);
        let gpu_temp = self.sensors.gpu_temp.or(nv.and_then(|n| n.1));
        let cpu_temp = self.sensors.cpu_temp.or(self.cpu_temp).filter(|_| !self.no_cpu_temp);
        let ram = memory();
        deck.svg(&format!(
            r##"<rect width="144" height="144" fill="#181818"/>{}{}{}"##,
            row(4, "CPU", self.cpu, &degrees(cpu_temp), level(cpu_temp, 85.0, 70.0)),
            row(51, "GPU", gpu_load, &degrees(gpu_temp), level(gpu_temp, 83.0, 70.0)),
            row(98, "RAM", ram.map(|r| r.0), &ram.map_or("--".into(), |r| gigabytes(r.1)), DIM),
        ));
        Some(now + if self.cpu.is_none() { Duration::from_millis(500) } else { self.poll })
    }
}

/// Opens Task Manager on the Processes tab sorted by CPU, as far as Windows lets us control it.
fn open_task_manager() {
    // SAFETY: plain Win32 and UI Automation calls; COM is initialised on this thread first.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        ShellExecuteW(None, w!("open"), w!("taskmgr.exe"), None, None, SW_SHOWNORMAL);
        let mut window = HWND::default();
        for _ in 0..30 {
            std::thread::sleep(Duration::from_millis(200));
            if let Ok(h) = FindWindowW(w!("TaskManagerWindow"), None) {
                window = h;
                break;
            }
        }
        if window.is_invalid() {
            return;
        }
        let _ = ShowWindow(window, SW_RESTORE);
        let _ = SetForegroundWindow(window);
        std::thread::sleep(Duration::from_millis(500));
        let _ = sort_by_cpu(window);
    }
}

/// # Safety
/// COM must be initialised on the calling thread.
unsafe fn sort_by_cpu(window: HWND) -> windows::core::Result<()> {
    let uia: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)?;
    let root = uia.ElementFromHandle(window)?;
    let find = |kind: UIA_CONTROLTYPE_ID, names: &[&str]| -> windows::core::Result<Option<IUIAutomationElement>> {
        let condition = uia.CreatePropertyCondition(UIA_ControlTypePropertyId, &kind.0.into())?;
        let all = root.FindAll(TreeScope_Descendants, &condition)?;
        for i in 0..all.Length()? {
            let e = all.GetElement(i)?;
            let name: BSTR = e.CurrentName()?;
            if names.iter().any(|n| name.to_string().starts_with(n)) {
                return Ok(Some(e));
            }
        }
        Ok(None)
    };
    for kind in [UIA_TabItemControlTypeId, UIA_ListItemControlTypeId] {
        if let Some(tab) = find(kind, &["Procesy", "Processes"])? {
            let select: IUIAutomationSelectionItemPattern = tab.GetCurrentPatternAs(UIA_SelectionItemPatternId)?;
            select.Select()?;
            std::thread::sleep(Duration::from_millis(400));
            break;
        }
    }
    if let Some(header) = find(UIA_HeaderItemControlTypeId, &["CPU", "Procesor"])? {
        let invoke: IUIAutomationInvokePattern = header.GetCurrentPatternAs(UIA_InvokePatternId)?;
        invoke.Invoke()?;
        std::thread::sleep(Duration::from_millis(300));
        let state = format!("{} {}", header.CurrentName()?, header.CurrentItemStatus()?).to_lowercase();
        if state.contains("ascending") && !state.contains("descending") || state.contains("vzestup") {
            invoke.Invoke()?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn formats() {
        assert_eq!(degrees(Some(53.4)), "53°");
        assert_eq!(degrees(Some(101.0)), "101");
        assert_eq!(gigabytes(26.4), "26G");
        assert_eq!(gigabytes(7.96), "8.0");
        assert_eq!(level(Some(84.9), 85.0, 60.0), YELLOW);
    }

    #[test]
    fn local_measurements_are_sane() {
        let (pct, gb) = memory().unwrap();
        assert!(pct > 0.0 && pct <= 100.0 && gb > 0.5);
        assert!(cpu_times().unwrap().1 > 0);
    }

    #[test]
    fn reads_libre_hardware_monitor() {
        let leaf = |n: &str, v: &str| json!({"Text": n, "Value": v, "Children": []});
        let tree = json!({"Text": "Sensor", "Children": [{"Text": "PC", "ImageURL": "images_icon/computer.png", "Children": [
            {"Text": "AMD Ryzen", "ImageURL": "images_icon/cpu.png", "Children": [
                {"Text": "Temperatures", "Children": [leaf("Core (Tctl/Tdie)", "61,5 °C"), leaf("CCD1", "50,0 °C")]}]},
            {"Text": "NVIDIA RTX", "ImageURL": "images_icon/nvidia.png", "Children": [
                {"Text": "Temperatures", "Children": [leaf("GPU Core", "53.0 °C"), leaf("GPU Hot Spot", "66.0 °C")]},
                {"Text": "Load", "Children": [leaf("GPU Core", "42.0 %")]}]}]}]});
        let s = parse_sensors(&tree, "", "hotspot");
        assert_eq!(s, Sensors { cpu_temp: Some(61.5), gpu_temp: Some(66.0), gpu_load: Some(42.0) });
        assert_eq!(parse_sensors(&tree, "", "core").gpu_temp, Some(53.0));
        assert_eq!(parse_sensors(&tree, "radeon", "core").gpu_temp, None);
    }
}
