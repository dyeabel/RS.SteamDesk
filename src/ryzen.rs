//! CPU temperature from the AMD Ryzen Master Monitoring SDK, when it is installed.
//!
//! The SDK has a C++ interface, so methods are called through their vtable slots, which follow
//! the declaration order in the SDK headers. It needs administrator rights and its own driver
//! running; without them `Init` fails and there is simply no temperature.
use std::ffi::c_void;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use windows::core::{s, w, HSTRING};
use windows::Win32::System::LibraryLoader::{
    GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR, LOAD_LIBRARY_SEARCH_SYSTEM32,
};
use windows::Win32::System::Registry::{RegGetValueW, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ};

/// AMD asks for at most one reading per second.
const MIN_INTERVAL: Duration = Duration::from_secs(1);

type Object = *mut c_void;

/// Start of `CPUParameters`; the SDK fills it in, including pointers to its own buffers.
#[repr(C)]
struct Parameters {
    mode_and_frequencies: [u64; 6],
    voltages: [f64; 3],
    temperature: f64,
    /// The rest is about 110 bytes; the reserve is for newer versions of the SDK.
    rest: [u64; 118],
}

/// # Safety
/// `object` must be a C++ object whose vtable has a method of type `F` in the given slot.
unsafe fn method<F: Copy>(object: Object, slot: usize) -> F {
    let vtable = *(object as *const *const F);
    *vtable.add(slot)
}

struct Sdk {
    platform: Object,
    /// Set after a successful initialisation.
    cpu: Option<Object>,
    last: Option<(Instant, f64)>,
}

// SAFETY: the SDK objects are process-wide singletons not bound to a thread; the mutex below
// makes sure only one thread uses them at a time.
unsafe impl Send for Sdk {}

impl Sdk {
    fn load() -> Option<Sdk> {
        // SAFETY: the buffer size is passed along; the library is loaded from the path that the
        // installer stored in HKLM, which only administrators can change.
        unsafe {
            let mut path = [0u16; 260];
            let mut size = size_of_val(&path) as u32;
            RegGetValueW(
                HKEY_LOCAL_MACHINE,
                w!(r"Software\AMD\RyzenMasterMonitoringSDK"),
                w!("InstallationPath"),
                RRF_RT_REG_SZ,
                None,
                Some(path.as_mut_ptr().cast()),
                Some(&mut size),
            )
            .ok()
            .ok()?;
            let end = path.iter().position(|c| *c == 0)?;
            let folder = String::from_utf16(&path[..end]).ok()?;
            let file = HSTRING::from(format!(r"{}\bin\Platform.dll", folder.trim_end_matches('\\')));
            let flags = LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32;
            let lib = LoadLibraryExW(&file, None, flags).ok()?;
            let get: unsafe extern "C" fn() -> Object = std::mem::transmute(GetProcAddress(lib, s!("GetPlatform"))?);
            let platform = get();
            (!platform.is_null()).then_some(Sdk { platform, cpu: None, last: None })
        }
    }

    fn init(&self) -> Option<Object> {
        // SAFETY: slots follow IPlatform.h and IDeviceManager.h.
        unsafe {
            // IPlatform::Init(board vendor, CPU only)
            let init: unsafe extern "C" fn(Object, *const u8, bool) -> bool = method(self.platform, 0);
            if !init(self.platform, std::ptr::null(), true) {
                return None;
            }
            let manager: unsafe extern "C" fn(Object) -> Object = method(self.platform, 2);
            let manager = manager(self.platform);
            // MSVC stores overloads in reverse order, so slot 3 is GetDevice(type, index).
            let device: unsafe extern "C" fn(Object, i32, u32) -> Object = method(manager, 3);
            let cpu = device(manager, 0, 0);
            (!cpu.is_null()).then_some(cpu)
        }
    }

    fn read(&mut self) -> Option<f64> {
        if let Some((at, t)) = self.last {
            if at.elapsed() < MIN_INTERVAL {
                return Some(t);
            }
        }
        if self.cpu.is_none() {
            self.cpu = self.init();
        }
        let cpu = self.cpu?;
        // SAFETY: slot 17 is ICPUEx::GetCPUParameters; the structure is larger than the SDK's and
        // all zeroes are valid for it.
        let (status, p) = unsafe {
            let mut p: Parameters = std::mem::zeroed();
            let get: unsafe extern "C" fn(Object, *mut Parameters) -> i32 = method(cpu, 17);
            (get(cpu, &mut p), p)
        };
        let t = Some(p.temperature).filter(|t| status == 0 && *t > 0.0 && *t < 150.0);
        self.last = t.map(|t| (Instant::now(), t));
        t
    }
}

/// Blocks while the SDK talks to the processor; call it from a background thread.
pub fn temperature() -> Option<f64> {
    static SDK: Mutex<Option<Sdk>> = Mutex::new(None);
    let mut sdk = SDK.lock().ok()?;
    if sdk.is_none() {
        *sdk = Sdk::load();
    }
    sdk.as_mut()?.read()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parameters_match_the_sdk_header() {
        assert_eq!(std::mem::offset_of!(Parameters, temperature), 72);
        assert!(size_of::<Parameters>() >= 192);
    }

    /// Needs the SDK and administrator rights: cargo test ryzen -- --ignored --nocapture
    #[test]
    #[ignore]
    fn reads_this_processor() {
        for _ in 0..20 {
            let start = Instant::now();
            let t = temperature();
            println!("{t:?} in {:?}", start.elapsed());
            assert!(t.is_some_and(|t| t > 15.0 && t < 110.0));
            std::thread::sleep(MIN_INTERVAL);
        }
    }
}
