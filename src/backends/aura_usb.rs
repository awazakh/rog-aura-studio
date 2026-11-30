//! Direct USB HID protocol codec & transport for ASUS Aura USB Motherboard (`0B05:19AF`).
//!
//! Verified against live `ROG STRIX B650E-E GAMING WIFI` (`AULA3-AR32-0304`,
//! UsagePage `0xFF72`, 65-byte reports). Operates purely on `[u8; 65]` stack arrays.

use hidapi::{HidApi, HidDevice};

use crate::model::{
    AuraBoardState, AuraChannelInfo, CaseNodeKind, CaseOverrides, RgbColor, UnifiedEffect, ASUS_VID,
};

/// USB Product ID for ASUS Aura LED Controller (`AURA LED Controller`).
pub const AURA_MB_PID: u16 = 0x19AF;
/// Fixed report size (`65` bytes including `0xEC` report ID).
pub const AURA_REPORT_LEN: usize = 65;
/// ASUS Aura USB HID Report ID (`0xEC`).
pub const AURA_REPORT_ID: u8 = 0xEC;
/// ASUS motherboard fixed + 12V RGB channel ID in `0xEC 0x35/0x36`.
pub const AURA_MAINBOARD_CHANNEL: u8 = 0x04;

/// Codec validation errors on `0xEC` HID responses.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AuraCodecError {
    /// Reply buffer had wrong length or mismatched `0xEC` reply opcode.
    InvalidReply(&'static str),
}

/// Decodes firmware ASCII string from `[0xEC, 0x82]` reply (`[0xEC, 0x02, ...]` ).
///
/// # Errors
///
/// Returns [`AuraCodecError::InvalidReply`] if buffer header is not `0xEC 0x02`.
///
/// # Examples
///
/// ```
/// use rog_aura_core::backends::aura_usb::decode_firmware;
/// let mut pkt = [0u8; 65];
/// pkt[0] = 0xEC;
/// pkt[1] = 0x02;
/// pkt[2..17].copy_from_slice(b"AULA3-AR32-0304");
/// assert_eq!(decode_firmware(&pkt).unwrap(), "AULA3-AR32-0304");
/// ```
pub fn decode_firmware(pkt: &[u8]) -> Result<String, AuraCodecError> {
    if pkt.len() < 18 || pkt[0] != AURA_REPORT_ID || pkt[1] != 0x02 {
        return Err(AuraCodecError::InvalidReply("0xEC 0x02"));
    }
    let slice = &pkt[2..18];
    let end = slice.iter().position(|&b| b == 0).unwrap_or(slice.len());
    Ok(String::from_utf8_lossy(&slice[..end]).trim().to_owned())
}

/// Decodes `0xEC 0xB0` config table (`0xEC 0x30`) for `AULA3-AR32` or legacy Aura boards.
///
/// Follows OpenRGB `AuraMainboardController` layout:
/// - `config_table` begins at `pkt[4]`: `cfg[0x02]` (`pkt[6]`) = addressable headers,
///   `cfg[0x1B]` (`pkt[31]`) = mainboard effect LEDs, `cfg[0x1D]` (`pkt[33]`) = 12V RGB headers.
/// - On `AULA3-AR32*` firmware, ARGB effect channels start at `0..N-1` and mainboard effect channel is `N`,
///   while `0xEC 0x36` LED mask slots start with mainboard (`0..mb_leds`) followed by each ARGB (`1` slot each).
///
/// # Errors
///
/// Returns [`AuraCodecError::InvalidReply`] if header bytes mismatch or length `< 36`.
pub fn decode_config_table_for_firmware(
    pkt: &[u8],
    firmware: &str,
) -> Result<Vec<AuraChannelInfo>, AuraCodecError> {
    if pkt.len() < 36 || pkt[0] != AURA_REPORT_ID || pkt[1] != 0x30 {
        return Err(AuraCodecError::InvalidReply("0xEC 0x30"));
    }

    let cfg = &pkt[4..];
    let argb_count = usize::from(cfg[0x02]).min(4);
    let mb_effect_leds = cfg[0x1B].max(1);
    let rgb_headers = u16::from(cfg[0x1D]);
    let argb_from_zero = firmware.starts_with("AULA3-AR32");

    let mut channels = Vec::new();
    let mb_effect_channel = if argb_from_zero {
        argb_count as u8
    } else {
        0
    };

    channels.push(AuraChannelInfo {
        channel_id: AURA_MAINBOARD_CHANNEL,
        effect_channel: mb_effect_channel,
        effect_start_led: 0,
        effect_led_count: mb_effect_leds,
        name: format!("Зоны платы + 12V RGB ({rgb_headers} коннект.)"),
        led_count: u16::from(mb_effect_leds),
        max_leds: u16::from(mb_effect_leds),
    });

    let mut next_argb_effect_ch: u8 = if argb_from_zero { 0 } else { 1 };
    for idx in 0..argb_count {
        let base = 7 + idx * 6;
        if base + 5 >= pkt.len() {
            break;
        }
        let max_leds = u16::from(pkt[base + 3]).max(1);
        let cur_leds = u16::from(pkt[base + 4]).min(max_leds).max(1);
        channels.push(AuraChannelInfo {
            channel_id: idx as u8,
            effect_channel: next_argb_effect_ch,
            effect_start_led: mb_effect_leds.saturating_add(idx as u8),
            effect_led_count: 1,
            name: format!("ARGB Gen2 разъём #{}", idx + 1),
            led_count: cur_leds,
            max_leds,
        });
        next_argb_effect_ch = next_argb_effect_ch.saturating_add(1);
    }

    Ok(channels)
}

/// Decodes `0xEC 0xB0` config table (`0xEC 0x30`) assuming modern `AULA3-AR32` channel mapping.
///
/// # Errors
///
/// Returns [`AuraCodecError::InvalidReply`] if header bytes mismatch or length `< 36`.
pub fn decode_config_table(pkt: &[u8]) -> Result<Vec<AuraChannelInfo>, AuraCodecError> {
    decode_config_table_for_firmware(pkt, "AULA3-AR32")
}

/// Builds `[0xEC, 0x52, 0x53, 0x00, 0x01]` Gen1 compatibility setup packet.
#[must_use]
pub fn encode_set_gen1() -> [u8; AURA_REPORT_LEN] {
    let mut buf = [0u8; AURA_REPORT_LEN];
    buf[0] = AURA_REPORT_ID;
    buf[1] = 0x52;
    buf[2] = 0x53;
    buf[4] = 0x01;
    buf
}

/// Builds `[0xEC, 0x3F, 0x55]` EEPROM commit packet so effect settings persist across reboots.
#[must_use]
pub fn encode_commit() -> [u8; AURA_REPORT_LEN] {
    let mut buf = [0u8; AURA_REPORT_LEN];
    buf[0] = AURA_REPORT_ID;
    buf[1] = 0x3F;
    buf[2] = 0x55;
    buf
}

/// Builds `[0xEC, 0x35, effect_channel, 0x00, shutdown, mode]` hardware effect command.
#[must_use]
pub fn encode_effect_mode(effect_channel: u8, effect: UnifiedEffect) -> [u8; AURA_REPORT_LEN] {
    let mut buf = [0u8; AURA_REPORT_LEN];
    buf[0] = AURA_REPORT_ID;
    buf[1] = 0x35;
    buf[2] = effect_channel;
    buf[5] = effect.to_aura_usb_mode();
    buf
}

/// Builds `[0xEC, 0x36, mask_hi, mask_lo, shutdown, ...RGB_at_5_plus_3_times_start_led]` packet.
#[must_use]
pub fn encode_effect_color(
    start_led: u8,
    led_count: u8,
    color: RgbColor,
    shutdown_effect: bool,
) -> [u8; AURA_REPORT_LEN] {
    let mut buf = [0u8; AURA_REPORT_LEN];
    buf[0] = AURA_REPORT_ID;
    buf[1] = 0x36;

    let count = u32::from(led_count.max(1));
    let ones = if count >= 16 {
        0xFFFFu16
    } else {
        (1u16 << count) - 1
    };
    let mask = ones.checked_shl(u32::from(start_led)).unwrap_or(0);
    let [hi, lo] = mask.to_be_bytes();
    buf[2] = hi;
    buf[3] = lo;
    buf[4] = u8::from(shutdown_effect);

    for i in 0..usize::from(led_count.max(1)) {
        let off = 5 + (usize::from(start_led) + i) * 3;
        if off + 2 < AURA_REPORT_LEN {
            buf[off] = color.r;
            buf[off + 1] = color.g;
            buf[off + 2] = color.b;
        }
    }
    buf
}

/// Builds `[0xEC, 0x40, apply|channel, 0x00, count, RGB...]` direct-frame packet.
#[must_use]
pub fn encode_direct_frame(
    channel_id: u8,
    start_led: u8,
    color: RgbColor,
    count: u8,
    apply: bool,
) -> [u8; AURA_REPORT_LEN] {
    let mut buf = [0u8; AURA_REPORT_LEN];
    let n = count.clamp(1, 20);
    buf[0] = AURA_REPORT_ID;
    buf[1] = 0x40;
    buf[2] = if apply { 0x80 | channel_id } else { channel_id };
    buf[3] = start_led;
    buf[4] = n;
    for i in 0..usize::from(n) {
        let off = 5 + i * 3;
        buf[off] = color.r;
        buf[off + 1] = color.g;
        buf[off + 2] = color.b;
    }
    buf
}

/// Opens the ASUS Aura USB HID (`0B05:19AF`, usage page `>= 0xFF00`) handle.
///
/// # Errors
///
/// Returns an error if the motherboard HID controller cannot be opened.
pub fn open_aura_hid_device() -> Result<HidDevice, String> {
    open_aura_hid()
}

fn open_aura_hid() -> Result<HidDevice, String> {
    let api = HidApi::new().map_err(|e| format!("HID init error: {e}"))?;
    let info = api
        .device_list()
        .find(|d| {
            d.vendor_id() == ASUS_VID
                && d.product_id() == AURA_MB_PID
                && d.usage_page() >= 0xFF00
        })
        .ok_or_else(|| "Контроллер материнской платы ASUS Aura (0B05:19AF) не найден.".to_owned())?;

    api.open_path(info.path())
        .map_err(|e| format!("Не удалось открыть HID 0B05:19AF: {e}"))
}

fn exchange_aura(dev: &HidDevice, req: &[u8; AURA_REPORT_LEN]) -> Option<[u8; AURA_REPORT_LEN]> {
    if dev.write(req).is_err() {
        return None;
    }
    let mut raw = [0u8; AURA_REPORT_LEN];
    let n = dev.read_timeout(&mut raw, 400).ok()?;
    if n == 0 {
        return None;
    }
    if raw[0] == AURA_REPORT_ID {
        return Some(raw);
    }
    let mut aligned = [0u8; AURA_REPORT_LEN];
    aligned[0] = AURA_REPORT_ID;
    let copy_len = n.min(AURA_REPORT_LEN - 1);
    aligned[1..1 + copy_len].copy_from_slice(&raw[..copy_len]);
    Some(aligned)
}

/// Reads motherboard Aura controller firmware and channel layout directly over HID.
#[must_use]
pub fn read_aura_board_state() -> AuraBoardState {
    let dev = match open_aura_hid() {
        Ok(d) => d,
        Err(e) => {
            return AuraBoardState {
                connected: false,
                firmware: String::new(),
                channels: Vec::new(),
                error: Some(e),
            }
        }
    };

    let mut fw_req = [0u8; AURA_REPORT_LEN];
    fw_req[0] = AURA_REPORT_ID;
    fw_req[1] = 0x82;
    let firmware = exchange_aura(&dev, &fw_req)
        .and_then(|p| decode_firmware(&p).ok())
        .unwrap_or_else(|| "AULA3".to_owned());

    let mut cfg_req = [0u8; AURA_REPORT_LEN];
    cfg_req[0] = AURA_REPORT_ID;
    cfg_req[1] = 0xB0;
    let channels = exchange_aura(&dev, &cfg_req)
        .and_then(|p| decode_config_table_for_firmware(&p, &firmware).ok())
        .unwrap_or_default();

    AuraBoardState {
        connected: true,
        firmware,
        channels,
        error: None,
    }
}

fn send_channel_effect(
    dev: &HidDevice,
    ch: &AuraChannelInfo,
    effect: UnifiedEffect,
    color: RgbColor,
    shutdown_effect: bool,
) -> Result<(), String> {
    let mut mode_pkt = encode_effect_mode(ch.effect_channel, effect);
    if shutdown_effect {
        mode_pkt[4] = 0x01;
    }
    dev.write(&mode_pkt)
        .map_err(|e| format!("Ошибка записи режима канала {}: {e}", ch.channel_id))?;

    let eff_col = if effect == UnifiedEffect::Off {
        RgbColor::new(0, 0, 0)
    } else {
        color
    };
    let color_pkt = encode_effect_color(
        ch.effect_start_led,
        ch.effect_led_count,
        eff_col,
        shutdown_effect,
    );
    dev.write(&color_pkt)
        .map_err(|e| format!("Ошибка записи цвета канала {}: {e}", ch.channel_id))?;
    Ok(())
}

/// Writes an effect + scaled color to a specific Aura USB motherboard/ARGB channel.
///
/// # Errors
///
/// Returns an error if `0B05:19AF` cannot be opened or HID write fails.
pub fn apply_channel(
    channel: &AuraChannelInfo,
    effect: UnifiedEffect,
    color: RgbColor,
    brightness_pct: u8,
) -> Result<(), String> {
    crate::backends::sync_engine::stop();
    let dev = open_aura_hid()?;
    let scaled = color.scaled(brightness_pct);
    let _ = dev.write(&encode_set_gen1());
    send_channel_effect(&dev, channel, effect, scaled, false)?;
    if channel.channel_id == AURA_MAINBOARD_CHANNEL {
        let _ = send_channel_effect(&dev, channel, effect, scaled, true);
    }
    let _ = dev.write(&encode_commit());
    Ok(())
}

/// Returns either detected channels or default `ROG STRIX B650E-E` channel map if empty.
#[must_use]
pub fn resolve_channels(channels: &[AuraChannelInfo]) -> Vec<AuraChannelInfo> {
    if !channels.is_empty() {
        return channels.to_vec();
    }
    vec![
        AuraChannelInfo {
            channel_id: AURA_MAINBOARD_CHANNEL,
            effect_channel: 3,
            effect_start_led: 0,
            effect_led_count: 3,
            name: "Зоны платы + 12V RGB".to_owned(),
            led_count: 3,
            max_leds: 3,
        },
        AuraChannelInfo {
            channel_id: 0,
            effect_channel: 0,
            effect_start_led: 3,
            effect_led_count: 1,
            name: "ARGB Gen2 #1".to_owned(),
            led_count: 20,
            max_leds: 120,
        },
        AuraChannelInfo {
            channel_id: 1,
            effect_channel: 1,
            effect_start_led: 4,
            effect_led_count: 1,
            name: "ARGB Gen2 #2".to_owned(),
            led_count: 20,
            max_leds: 120,
        },
        AuraChannelInfo {
            channel_id: 2,
            effect_channel: 2,
            effect_start_led: 5,
            effect_led_count: 1,
            name: "ARGB Gen2 #3".to_owned(),
            led_count: 20,
            max_leds: 120,
        },
    ]
}

/// Applies one effect and color across every motherboard zone and ARGB Gen2 header.
///
/// # Errors
///
/// Returns an error if `0B05:19AF` cannot be opened or any HID write fails.
pub fn apply_all_board_channels(
    channels: &[AuraChannelInfo],
    effect: UnifiedEffect,
    color: RgbColor,
    brightness_pct: u8,
) -> Result<(), String> {
    crate::backends::sync_engine::stop();
    let dev = open_aura_hid()?;
    let scaled = color.scaled(brightness_pct);
    let _ = dev.write(&encode_set_gen1());

    let list = resolve_channels(channels);
    for ch in &list {
        send_channel_effect(&dev, ch, effect, scaled, false)?;
    }
    for ch in &list {
        if ch.channel_id == AURA_MAINBOARD_CHANNEL {
            let _ = send_channel_effect(&dev, ch, effect, scaled, true);
        }
    }
    let _ = dev.write(&encode_commit());
    Ok(())
}

/// Applies resolved per-channel modes/colors from [`CaseOverrides`] across the motherboard and ARGB headers.
///
/// # Errors
///
/// Returns an error if `0B05:19AF` cannot be opened or any HID write fails.
pub fn apply_channels_with_overrides(
    channels: &[AuraChannelInfo],
    overrides: &CaseOverrides,
    global_effect: UnifiedEffect,
    global_color: RgbColor,
    global_brightness_pct: u8,
) -> Result<(), String> {
    crate::backends::sync_engine::stop();
    let dev = open_aura_hid()?;
    let _ = dev.write(&encode_set_gen1());

    let list = resolve_channels(channels);
    for ch in &list {
        let kind = CaseNodeKind::from_aura_channel(ch.channel_id);
        let (eff, col, br) =
            overrides.resolve_params(kind, global_effect, global_color, global_brightness_pct);
        send_channel_effect(&dev, ch, eff, col.scaled(br), false)?;
    }
    for ch in &list {
        if ch.channel_id == AURA_MAINBOARD_CHANNEL {
            let kind = CaseNodeKind::from_aura_channel(ch.channel_id);
            let (eff, col, br) =
                overrides.resolve_params(kind, global_effect, global_color, global_brightness_pct);
            let _ = send_channel_effect(&dev, ch, eff, col.scaled(br), true);
        }
    }
    let _ = dev.write(&encode_commit());
    Ok(())
}
