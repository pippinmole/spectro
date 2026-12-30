//! Lists the active displays through Windows.

use spectro_core::BackendError;
use windows::Win32::{
    Devices::Display::{
        DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME, DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME,
        DISPLAYCONFIG_MODE_INFO, DISPLAYCONFIG_MODE_INFO_TYPE_SOURCE, DISPLAYCONFIG_PATH_INFO,
        DISPLAYCONFIG_SOURCE_DEVICE_NAME, DISPLAYCONFIG_TARGET_DEVICE_NAME,
        DisplayConfigGetDeviceInfo, GetDisplayConfigBufferSizes, QDC_ONLY_ACTIVE_PATHS,
        QueryDisplayConfig,
    },
    Foundation::{ERROR_INSUFFICIENT_BUFFER, ERROR_SUCCESS, WIN32_ERROR},
};

pub struct ActiveDisplay {
    /// Such as `\\.\DISPLAY1`.
    pub device: String,
    /// The monitor's own name, or empty if it has none.
    pub name: String,
    pub primary: bool,
}

pub fn active() -> Result<Vec<ActiveDisplay>, BackendError> {
    let (paths, modes) = query()?;
    Ok(paths
        .iter()
        .filter_map(|path| {
            Some(ActiveDisplay {
                device: device_name(path)?,
                name: monitor_name(path).unwrap_or_default(),
                primary: is_primary(path, &modes),
            })
        })
        .collect())
}

type Config = (Vec<DISPLAYCONFIG_PATH_INFO>, Vec<DISPLAYCONFIG_MODE_INFO>);

fn query() -> Result<Config, BackendError> {
    let failed = |error: WIN32_ERROR| BackendError::Windows {
        action: "list the displays".into(),
        code: error.0,
    };
    // A display can appear between the two calls, so allow a few tries.
    for _ in 0..5 {
        let (mut path_count, mut mode_count) = (0, 0);
        // SAFETY: both pointers are to live `u32`s that Windows writes counts to.
        let status = unsafe {
            GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut path_count, &mut mode_count)
        };
        if status != ERROR_SUCCESS {
            return Err(failed(status));
        }
        let mut paths = vec![DISPLAYCONFIG_PATH_INFO::default(); path_count as usize];
        let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); mode_count as usize];
        // SAFETY: each buffer holds as many elements as the count beside it says,
        // and Windows writes no more than that.
        let status = unsafe {
            QueryDisplayConfig(
                QDC_ONLY_ACTIVE_PATHS,
                &mut path_count,
                paths.as_mut_ptr(),
                &mut mode_count,
                modes.as_mut_ptr(),
                None,
            )
        };
        if status == ERROR_SUCCESS {
            paths.truncate(path_count as usize);
            modes.truncate(mode_count as usize);
            return Ok((paths, modes));
        }
        if status != ERROR_INSUFFICIENT_BUFFER {
            return Err(failed(status));
        }
    }
    Err(failed(ERROR_INSUFFICIENT_BUFFER))
}

fn device_name(path: &DISPLAYCONFIG_PATH_INFO) -> Option<String> {
    let mut source = DISPLAYCONFIG_SOURCE_DEVICE_NAME::default();
    source.header.r#type = DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME;
    source.header.size = size_of_val(&source) as u32;
    source.header.adapterId = path.sourceInfo.adapterId;
    source.header.id = path.sourceInfo.id;
    // SAFETY: the pointer is to the whole struct, whose type and size are in the
    // header, so Windows writes only inside it.
    let status = unsafe { DisplayConfigGetDeviceInfo((&raw mut source).cast()) };
    (status == 0).then(|| text(&source.viewGdiDeviceName))
}

fn monitor_name(path: &DISPLAYCONFIG_PATH_INFO) -> Option<String> {
    let mut target = DISPLAYCONFIG_TARGET_DEVICE_NAME::default();
    target.header.r#type = DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME;
    target.header.size = size_of_val(&target) as u32;
    target.header.adapterId = path.targetInfo.adapterId;
    target.header.id = path.targetInfo.id;
    // SAFETY: as in `device_name`.
    let status = unsafe { DisplayConfigGetDeviceInfo((&raw mut target).cast()) };
    (status == 0).then(|| text(&target.monitorFriendlyDeviceName))
}

/// The primary display is the one whose top left corner is the origin.
fn is_primary(path: &DISPLAYCONFIG_PATH_INFO, modes: &[DISPLAYCONFIG_MODE_INFO]) -> bool {
    // SAFETY: without `QDC_VIRTUAL_MODE_AWARE`, this union always holds an index.
    let index = unsafe { path.sourceInfo.Anonymous.modeInfoIdx };
    let Some(mode) = modes.get(index as usize) else { return false };
    if mode.infoType != DISPLAYCONFIG_MODE_INFO_TYPE_SOURCE {
        return false;
    }
    // SAFETY: `infoType` says the union holds a source mode.
    let position = unsafe { mode.Anonymous.sourceMode.position };
    (position.x, position.y) == (0, 0)
}

fn text(wide: &[u16]) -> String {
    let end = wide.iter().position(|c| *c == 0).unwrap_or(wide.len());
    String::from_utf16_lossy(&wide[..end])
}
