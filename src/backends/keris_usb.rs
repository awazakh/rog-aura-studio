//! Direct USB/RF HID lighting and telemetry backend for ASUS ROG Keris Wireless AimPoint.

use hidapi::{HidApi, HidDevice};

use crate::model::{KerisState, RgbColor, UnifiedEffect, ASUS_VID};

const KERIS_WIRELESS_PID: u16 = 0x1A68;
const KERIS_WIRED_PID: u16 = 0x1A66;
const REPORT_LEN: usize = 65;

fn open_keris_hid() -> Result<(HidDevice, &'static str), String> {
    let api = HidApi::new().map_err(|e| format!("HID init error: {e}"))?;
    let mut wired = None;
    let mut wireless = None;

    for info in api.device_list() {
        if info.vendor_id() != ASUS_VID || info.usage_page() < 0xFF00 {
            continue;
        }
        let pid = info.product_id();
        if pid != KERIS_WIRELESS_PID && pid != KERIS_WIRED_PID {
            continue;
        }
        let path_low = info.path().to_string_lossy().to_ascii_lowercase();
        if info.interface_number() != 0 && !path_low.contains("&mi_00") {
            continue;
        }
        if pid == KERIS_WIRED_PID {
            wired = Some((info.path().to_owned(), "USB-C"));
        } else {
            wireless = Some((info.path().to_owned(), "2.4 GHz RF"));
        }
    }

    let (path, transport) = wired
        .or(wireless)
        .ok_or_else(|| "Мышь ROG Keris (0B05:1A68 / 1A66) не найдена.".to_owned())?;
    let dev = api
        .open_path(&path)
        .map_err(|e| format!("Не удалось открыть HID мыши: {e}"))?;
    Ok((dev, transport))
}

fn exchange_keris(dev: &HidDevice, prefix: &[u8]) -> Option<[u8; REPORT_LEN]> {
    let mut req = [0u8; REPORT_LEN];
    let n = prefix.len().min(REPORT_LEN);
    req[..n].copy_from_slice(&prefix[..n]);
    if dev.write(&req).is_err() {
        return None;
    }

    let mut raw = [0u8; REPORT_LEN];
    for _ in 0..6 {
        let Ok(len) = dev.read_timeout(&mut raw, 350) else {
            return None;
        };
        if len == 0 {
            return None;
        }
        let norm = if raw[0] == 0x00 {
            raw
        } else {
            let mut b = [0u8; REPORT_LEN];
            let cp = len.min(REPORT_LEN - 1);
            b[1..1 + cp].copy_from_slice(&raw[..cp]);
            b
        };
        if norm[1] == req[1] && norm[2] == req[2] {
            return Some(norm);
        }
    }
    None
}

/// Reads live battery and logo RGB state from ROG Keris Wireless AimPoint.
#[must_use]
pub fn read_keris_state() -> KerisState {
    let Ok((dev, transport)) = open_keris_hid() else {
        return KerisState {
            ready: false,
            transport: "Не найдена".to_owned(),
            battery: 0,
            color: RgbColor::new(0xE1, 0x1D, 0x48),
            brightness: 100,
            error: Some("Мышь не подключена".to_owned()),
        };
    };

    let Some(pwr) = exchange_keris(&dev, &[0x00, 0x12, 0x07]) else {
        return KerisState {
            ready: false,
            transport: transport.to_owned(),
            battery: 0,
            color: RgbColor::new(0xE1, 0x1D, 0x48),
            brightness: 100,
            error: Some("Мышь спит (пошевелите мышь)".to_owned()),
        };
    };

    let battery = pwr[5].min(100);
    if battery == 0 && pwr[10] == 0 {
        return KerisState {
            ready: false,
            transport: transport.to_owned(),
            battery: 0,
            color: RgbColor::new(0xE1, 0x1D, 0x48),
            brightness: 100,
            error: Some("Мышь в режиме ожидания".to_owned()),
        };
    }

    let (color, brightness) = match exchange_keris(&dev, &[0x00, 0x12, 0x03, 0x00]) {
        Some(rgb) => (RgbColor::new(rgb[7], rgb[8], rgb[9]), rgb[6].min(100)),
        None => (RgbColor::new(0xE1, 0x1D, 0x48), 100),
    };

    KerisState {
        ready: true,
        transport: transport.to_owned(),
        battery,
        color,
        brightness,
        error: None,
    }
}

/// Writes unified RGB effect, color, and brightness to the ROG Keris logo LED.
///
/// # Errors
///
/// Returns an error if the mouse is unreachable or HID write fails.
pub fn apply_keris_lighting(
    effect: UnifiedEffect,
    color: RgbColor,
    brightness_pct: u8,
) -> Result<(), String> {
    let (dev, _) = open_keris_hid()?;
    let mut cmd = [0u8; REPORT_LEN];
    cmd[0] = 0x00;
    cmd[1] = 0x51;
    cmd[2] = 0x28;
    cmd[5] = effect.to_keris_mode();
    cmd[6] = brightness_pct.min(100);
    cmd[7] = color.r;
    cmd[8] = color.g;
    cmd[9] = color.b;
    cmd[13] = 0x07;

    dev.write(&cmd)
        .map_err(|e| format!("Ошибка записи RGB мыши: {e}"))?;
    let mut flush = [0u8; REPORT_LEN];
    flush[1] = 0x50;
    flush[2] = 0x03;
    dev.write(&flush)
        .map_err(|e| format!("Ошибка сохранения RGB мыши: {e}"))?;
    Ok(())
}
