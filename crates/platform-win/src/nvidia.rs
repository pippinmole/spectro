//! Every call into NVIDIA's driver, and the registry values that keep NVIDIA's
//! own sliders in step.
//!
//! Most of these functions are undocumented, so a driver update can break them.
//! IDs and layouts come from:
//! - NvidiaColorProfile, by Cristiaaaaan, GPL-3.0-or-later: the driver
//!   calls and the vibrance struct
//!   <https://github.com/Cristiaaaaan/NvidiaColorProfile>
//! - nvBrightness, copyright (C) 2025 Pete Batard, GPL-3.0-or-later: names and
//!   signatures of the undocumented calls
//!   <https://github.com/pbatard/nvBrightness>
//! - NVIDIA's public headers, MIT: error codes and the driver version call
//!   <https://github.com/NVIDIA/nvapi>
//!
//! Unverified on real hardware until the tests in ROADMAP.md are done.

use std::ffi::{CString, c_void};

use spectro_core::{
    Adjustment, Applied, BackendError, Display, DisplayBackend, DisplayId, DisplayState,
    NvidiaColor, RAMP_SIZE, Ramp, Vibrance, registry_device,
};
use windows::{
    Win32::{
        Foundation::ERROR_FILE_NOT_FOUND,
        System::LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW},
    },
    core::{PCWSTR, s, w},
};
use windows_registry::CURRENT_USER;

use crate::displays;

/// ARM drivers name their native library differently. `nvapi64.dll` is also there,
/// but only for x64 programs:
/// <https://docs.nvidia.com/rtx-spark/rtx-spark-porting-guide/0.1.0/porting/nvapi.html>
const LIBRARY: PCWSTR =
    if cfg!(target_arch = "aarch64") { w!("nvapia64.dll") } else { w!("nvapi64.dll") };

struct Function {
    name: &'static str,
    id: u32,
}

const fn function(name: &'static str, id: u32) -> Function {
    Function { name, id }
}

const INITIALIZE: Function = function("NvAPI_Initialize", 0x0150_E828);
const ERROR_MESSAGE: Function = function("NvAPI_GetErrorMessage", 0x6C2D_048C);
const DRIVER_VERSION: Function = function("NvAPI_SYS_GetDriverAndBranchVersion", 0x2926_AAAD);
const FIND_DISPLAY: Function = function("NvAPI_DISP_GetDisplayIdByDisplayName", 0xAE45_7190);
const SET_GAMMA: Function = function("NvAPI_DISP_SetTargetGammaCorrection", 0x7082_A053);
const GET_LUID: Function = function("NvAPI_SYS_GetLUIDFromDisplayID", 0xD4A8_59F2);
const GET_HANDLE: Function = function("NvAPI_DISP_GetDisplayHandleFromDisplayId", 0x9643_7923);
const GET_VIBRANCE: Function = function("NvAPI_GetDVCInfoEx", 0x0E45_002D);
const SET_VIBRANCE: Function = function("NvAPI_SetDVCLevelEx", 0x4A82_C2B1);

const FUNCTIONS: [&Function; 9] = [
    &INITIALIZE,
    &ERROR_MESSAGE,
    &DRIVER_VERSION,
    &FIND_DISPLAY,
    &SET_GAMMA,
    &GET_LUID,
    &GET_HANDLE,
    &GET_VIBRANCE,
    &SET_VIBRANCE,
];

type QueryInterface = unsafe extern "C" fn(u32) -> *const c_void;
type ShortString = [u8; 64];
type InitializeFn = unsafe extern "C" fn() -> i32;
type ErrorMessageFn = unsafe extern "C" fn(i32, *mut ShortString) -> i32;
type DriverVersionFn = unsafe extern "C" fn(*mut u32, *mut ShortString) -> i32;
type FindDisplayFn = unsafe extern "C" fn(*const i8, *mut u32) -> i32;
type SetGammaFn = unsafe extern "C" fn(u32, *mut GammaCorrection) -> i32;
type GetLuidFn = unsafe extern "C" fn(u32, u32, *mut [u32; 4]) -> i32;
type GetHandleFn = unsafe extern "C" fn(u32, *mut *mut c_void) -> i32;
type VibranceFn = unsafe extern "C" fn(*mut c_void, u32, *mut VibranceInfo) -> i32;

const LIBRARY_NOT_FOUND: i32 = -2;
const DEVICE_NOT_FOUND: i32 = -6;

#[repr(C)]
struct GammaCorrection {
    version: u32,
    ramp: Ramp,
    unknown: u32, // must be 1
}

#[repr(C)]
#[derive(Default)]
struct VibranceInfo {
    version: u32,
    current: i32,
    min: i32,
    max: i32,
    default: i32,
}

// The driver reads the struct size from `version`, so a wrong layout must not build.
const _: () = assert!(size_of::<GammaCorrection>() == 12296 && RAMP_SIZE == 1024);
const _: () = assert!(size_of::<VibranceInfo>() == 20);

/// NVAPI's struct version field: the size, with the version number above it.
const fn version<T>() -> u32 {
    size_of::<T>() as u32 | (1 << 16)
}

/// What `probe status` prints.
pub struct Report {
    pub driver: String,
    /// Name, ID, and whether this driver has it.
    pub functions: Vec<(&'static str, u32, bool)>,
}

pub struct NvidiaBackend {
    query: QueryInterface,
    driver: String,
}

impl NvidiaBackend {
    pub fn new() -> Result<Self, BackendError> {
        // SAFETY: this loads NVIDIA's own library, from System32 only, so a file
        // planted beside the exe is never used. It stays loaded until exit.
        let library = unsafe { LoadLibraryExW(LIBRARY, None, LOAD_LIBRARY_SEARCH_SYSTEM32) }
            .map_err(|_| BackendError::NoDriver)?;
        // SAFETY: `library` is a valid module and the name is null-terminated.
        let query = unsafe { GetProcAddress(library, s!("nvapi_QueryInterface")) }
            .ok_or(BackendError::NoDriver)?;
        // SAFETY: this is the documented signature of `nvapi_QueryInterface`.
        let query = unsafe {
            std::mem::transmute::<unsafe extern "system" fn() -> isize, QueryInterface>(query)
        };
        let mut backend = Self { query, driver: "unknown".into() };

        // SAFETY: the type matches the public header.
        let initialize: InitializeFn = unsafe { backend.resolve(&INITIALIZE) }?;
        // SAFETY: takes no arguments and may be called at any time.
        match unsafe { initialize() } {
            LIBRARY_NOT_FOUND | DEVICE_NOT_FOUND => return Err(BackendError::NoDriver),
            status => backend.check(&INITIALIZE, status)?,
        }
        if let Some(version) = backend.driver_version() {
            backend.driver = version;
        }
        Ok(backend)
    }

    pub fn report(&self) -> Report {
        let found = |f: &&Function| (f.name, f.id, !self.address(f).is_null());
        Report { driver: self.driver.clone(), functions: FUNCTIONS.iter().map(found).collect() }
    }

    fn address(&self, function: &Function) -> *const c_void {
        // SAFETY: accepts any ID and returns null for ones it does not know.
        unsafe { (self.query)(function.id) }
    }

    /// Looks up a function in the driver.
    ///
    /// # Safety
    /// `F` must be the function pointer type that belongs to `function`.
    unsafe fn resolve<F: Copy>(&self, function: &Function) -> Result<F, BackendError> {
        const { assert!(size_of::<F>() == size_of::<*const c_void>()) };
        let address = self.address(function);
        if address.is_null() {
            return Err(BackendError::MissingFunction {
                function: function.name.into(),
                driver: self.driver.clone(),
            });
        }
        // SAFETY: the address is not null, the sizes match, and the caller
        // promises that `F` is the right type.
        Ok(unsafe { std::mem::transmute_copy(&address) })
    }

    fn check(&self, function: &Function, status: i32) -> Result<(), BackendError> {
        if status == 0 {
            return Ok(());
        }
        Err(BackendError::Rejected {
            function: function.name.into(),
            message: self.error_message(status),
            driver: self.driver.clone(),
        })
    }

    fn error_message(&self, status: i32) -> String {
        let mut message: ShortString = [0; 64];
        // SAFETY: the type matches the public header.
        let known = match unsafe { self.resolve::<ErrorMessageFn>(&ERROR_MESSAGE) } {
            // SAFETY: the driver writes at most 64 bytes, the size of the buffer.
            Ok(describe) => unsafe { describe(status, &mut message) == 0 },
            Err(_) => false,
        };
        if known { format!("{} ({status})", short(&message)) } else { format!("error {status}") }
    }

    fn driver_version(&self) -> Option<String> {
        // SAFETY: the type matches the public header.
        let get: DriverVersionFn = unsafe { self.resolve(&DRIVER_VERSION) }.ok()?;
        let (mut version, mut branch) = (0, [0; 64]);
        // SAFETY: both pointers are to live buffers of the sizes in the header.
        let status = unsafe { get(&mut version, &mut branch) };
        (status == 0).then(|| format!("{}.{:02}", version / 100, version % 100))
    }

    /// NVIDIA's ID for a Windows display, or `None` if another card drives it.
    fn find_display(&self, device: &str) -> Result<Option<DisplayId>, BackendError> {
        // SAFETY: the type matches the public header.
        let find: FindDisplayFn = unsafe { self.resolve(&FIND_DISPLAY) }?;
        let Ok(device) = CString::new(device) else { return Ok(None) };
        let mut id = 0;
        // SAFETY: the name is null-terminated and `id` is a live `u32`.
        let status = unsafe { find(device.as_ptr().cast(), &mut id) };
        Ok((status == 0).then_some(DisplayId(id)))
    }

    /// The registry key where NVIDIA keeps this display's colours.
    fn registry_path(&self, id: DisplayId) -> Result<String, BackendError> {
        // SAFETY: the type matches both reference projects.
        let get: GetLuidFn = unsafe { self.resolve(&GET_LUID) }?;
        let mut guid = [0; 4];
        // SAFETY: the driver writes a 16-byte GUID, the size of the buffer. Both
        // reference projects pass 1 as the second argument.
        self.check(&GET_LUID, unsafe { get(id.0, 1, &mut guid) })?;
        Ok(registry_device(guid))
    }

    fn read_color(&self, id: DisplayId) -> Result<NvidiaColor, BackendError> {
        let key = match CURRENT_USER.open(self.registry_path(id)?) {
            Ok(key) => key,
            Err(e) if is_missing(&e) => return Ok(NvidiaColor::default()),
            Err(e) => return Err(registry_error("read NVIDIA's saved colours", &e)),
        };
        let read = |name: &str| match key.get_u32(name) {
            Ok(value) => Ok(Some(value)),
            Err(e) if is_missing(&e) => Ok(None),
            Err(e) => Err(registry_error("read NVIDIA's saved colours", &e)),
        };
        let mut color = NvidiaColor::default();
        for (index, value) in color.values.iter_mut().enumerate() {
            *value = read(&NvidiaColor::value_name(index))?;
        }
        color.gamma_set = read(NvidiaColor::GAMMA_SET)?;
        Ok(color)
    }

    /// Changes the screen, then records the values so NVIDIA's sliders follow.
    fn write_color(&self, id: DisplayId, color: &NvidiaColor) -> Result<(), BackendError> {
        let path = self.registry_path(id)?;
        // SAFETY: the type matches both reference projects, and the size of the
        // struct is checked above.
        let set: SetGammaFn = unsafe { self.resolve(&SET_GAMMA) }?;
        let mut correction = Box::new(GammaCorrection {
            version: version::<GammaCorrection>(),
            ramp: *color.ramp(),
            unknown: 1,
        });
        // SAFETY: the struct is live, and its version field gives its size.
        self.check(&SET_GAMMA, unsafe { set(id.0, &mut *correction) })?;

        let failed = |e: &_| registry_error("save colours where NVIDIA keeps them", e);
        let key = CURRENT_USER.create(path).map_err(|e| failed(&e))?;
        let write = |name: &str, value: Option<u32>| match value {
            Some(value) => key.set_u32(name, value).map_err(|e| failed(&e)),
            None => match key.remove_value(name) {
                Err(e) if !is_missing(&e) => Err(failed(&e)),
                _ => Ok(()),
            },
        };
        for (index, value) in color.values.iter().enumerate() {
            write(&NvidiaColor::value_name(index), *value)?;
        }
        write(NvidiaColor::GAMMA_SET, color.gamma_set)
    }

    fn display_handle(&self, id: DisplayId) -> Result<*mut c_void, BackendError> {
        // SAFETY: the type matches both reference projects.
        let get: GetHandleFn = unsafe { self.resolve(&GET_HANDLE) }?;
        let mut handle = std::ptr::null_mut();
        // SAFETY: `handle` is a live pointer that the driver fills in.
        self.check(&GET_HANDLE, unsafe { get(id.0, &mut handle) })?;
        Ok(handle)
    }

    fn read_vibrance(&self, id: DisplayId) -> Result<Vibrance, BackendError> {
        let handle = self.display_handle(id)?;
        // SAFETY: the type matches NvidiaColorProfile, and the size is checked above.
        let get: VibranceFn = unsafe { self.resolve(&GET_VIBRANCE) }?;
        let mut info =
            VibranceInfo { version: version::<VibranceInfo>(), ..VibranceInfo::default() };
        // SAFETY: the handle came from the driver, and the struct is live with its
        // size in the version field.
        self.check(&GET_VIBRANCE, unsafe { get(handle, 0, &mut info) })?;
        Ok(Vibrance { level: info.current, min: info.min, max: info.max, default: info.default })
    }

    fn write_vibrance(&self, id: DisplayId, vibrance: Vibrance) -> Result<(), BackendError> {
        let handle = self.display_handle(id)?;
        // SAFETY: the type matches NvidiaColorProfile, and the size is checked above.
        let set: VibranceFn = unsafe { self.resolve(&SET_VIBRANCE) }?;
        let mut info = VibranceInfo {
            version: version::<VibranceInfo>(),
            current: vibrance.level,
            min: vibrance.min,
            max: vibrance.max,
            default: vibrance.default,
        };
        // SAFETY: as in `read_vibrance`.
        self.check(&SET_VIBRANCE, unsafe { set(handle, 0, &mut info) })
    }
}

impl DisplayBackend for NvidiaBackend {
    fn displays(&self) -> Result<Vec<Display>, BackendError> {
        let mut displays: Vec<Display> = Vec::new();
        for active in displays::active()? {
            let Some(id) = self.find_display(&active.device)? else { continue };
            // Mirrored monitors share one Windows display, so list it once.
            if displays.iter().any(|display| display.id == id) {
                continue;
            }
            let name = if active.name.is_empty() {
                active.device.trim_start_matches(r"\\.\").into()
            } else {
                active.name
            };
            displays.push(Display { id, name, primary: active.primary });
        }
        if displays.is_empty() { Err(BackendError::NoDisplay) } else { Ok(displays) }
    }

    fn snapshot(&self, id: DisplayId) -> Result<DisplayState, BackendError> {
        // Colour must work without vibrance, so its failure only hides it.
        Ok(DisplayState { color: self.read_color(id)?, vibrance: self.read_vibrance(id).ok() })
    }

    fn apply(&mut self, id: DisplayId, adjustment: &Adjustment) -> Result<Applied, BackendError> {
        self.write_color(id, &NvidiaColor::from(adjustment))?;
        let vibrance = self
            .read_vibrance(id)
            .and_then(|range| self.write_vibrance(id, range.at(adjustment.vibrance)));
        Ok(Applied { vibrance })
    }

    fn restore(&mut self, id: DisplayId, state: &DisplayState) -> Result<(), BackendError> {
        let color = self.write_color(id, &state.color);
        let vibrance = state.vibrance.map_or(Ok(()), |v| self.write_vibrance(id, v));
        color.and(vibrance)
    }
}

/// Text from a null-terminated buffer.
fn short(text: &ShortString) -> String {
    let end = text.iter().position(|c| *c == 0).unwrap_or(text.len());
    String::from_utf8_lossy(&text[..end]).into_owned()
}

fn is_missing(error: &windows::core::Error) -> bool {
    error.code() == ERROR_FILE_NOT_FOUND.to_hresult()
}

fn registry_error(action: &'static str, error: &windows::core::Error) -> BackendError {
    BackendError::Windows { action: action.into(), code: error.code().0 as u32 }
}
