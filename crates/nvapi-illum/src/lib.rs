//! Safe Rust wrapper for runtime `nvapi64.dll` NVIDIA Illumination zones.

use std::ffi::CStr;
use std::sync::Mutex;

static NVAPI_MUTEX: Mutex<()> = Mutex::new(());

extern "C" {
    fn rog_nvapi_query_gpu0(
        out_name: *mut u8,
        name_cap: u32,
        out_zones: *mut u32,
        out_rgb_br: *mut u8,
    ) -> i32;

    fn rog_nvapi_set_gpu0(r: u8, g: u8, b: u8, brightness: u8, is_off: u8) -> i32;
}

/// Snapshot of primary NVIDIA GPU RGB illumination capability via `nvapi64.dll`.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct NvGpuIllumSnapshot {
    pub name: String,
    pub zone_count: u32,
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub brightness: u8,
}

/// Queries primary GPU illumination zones (`NvAPI_GPU_ClientIllumZonesGetControl`).
///
/// # Errors
///
/// Returns an error if `nvapi64.dll` is unavailable or GPU exposes zero illumination zones.
pub fn query_primary_gpu() -> Result<NvGpuIllumSnapshot, String> {
    let _guard = NVAPI_MUTEX.lock().unwrap_or_else(|p| p.into_inner());
    let mut name_buf = [0u8; 64];
    let mut zones: u32 = 0;
    let mut rgb_br = [0u8; 4];

    // SAFETY: Valid fixed-size stack buffers matching the C helper bounds.
    let rc = unsafe {
        rog_nvapi_query_gpu0(
            name_buf.as_mut_ptr(),
            name_buf.len() as u32,
            &mut zones,
            rgb_br.as_mut_ptr(),
        )
    };
    if rc != 0 {
        return Err(format!("NVAPI код {rc}"));
    }
    if zones == 0 {
        return Err("Видеокарта не сообщила зон NVAPI Illumination".to_owned());
    }

    let name = CStr::from_bytes_until_nul(&name_buf)
        .ok()
        .and_then(|s| s.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("NVIDIA GPU")
        .to_owned();

    Ok(NvGpuIllumSnapshot {
        name,
        zone_count: zones,
        r: rgb_br[0],
        g: rgb_br[1],
        b: rgb_br[2],
        brightness: rgb_br[3],
    })
}

/// Applies manual color & brightness across all NVAPI Illumination zones on GPU 0.
///
/// # Errors
///
/// Returns an error if `NvAPI_GPU_ClientIllumZonesSetControl` fails.
pub fn apply_primary_gpu(r: u8, g: u8, b: u8, brightness: u8, is_off: bool) -> Result<(), String> {
    let _guard = NVAPI_MUTEX.lock().unwrap_or_else(|p| p.into_inner());
    // SAFETY: Pure value call to C wrapper serialized by `NVAPI_MUTEX`.
    let rc = unsafe { rog_nvapi_set_gpu0(r, g, b, brightness, u8::from(is_off)) };
    if rc != 0 {
        return Err(format!("Ошибка записи NVAPI Illumination: код {rc}"));
    }
    Ok(())
}
