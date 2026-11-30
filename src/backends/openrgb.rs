//! Pure Safe Rust TCP client for OpenRGB SDK protocol (v0..4) on `127.0.0.1:6742`.
//!
//! Enables discovery and unified control over all OpenRGB devices including
//! NVIDIA/Palit GPU, Kingston FURY DDR5 RAM, Motherboard, and USB peripherals.

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::time::Duration;

use crate::model::{OrgbDevice, OrgbDeviceKind, OrgbMode, OrgbZone, RgbColor};

const ORGB_MAGIC: [u8; 4] = *b"ORGB";
const CLIENT_PROTOCOL_VERSION: u32 = 4;

const PKT_REQUEST_CONTROLLER_COUNT: u32 = 0;
const PKT_REQUEST_CONTROLLER_DATA: u32 = 1;
const PKT_REQUEST_PROTOCOL_VERSION: u32 = 40;
const PKT_SET_CLIENT_NAME: u32 = 50;
const PKT_UPDATE_LEDS: u32 = 1050;
const PKT_SET_CUSTOM_MODE: u32 = 1100;
const PKT_UPDATE_MODE: u32 = 1101;

/// OpenRGB SDK endpoint (`127.0.0.1:6742`).
pub const OPENRGB_ADDR: &str = "127.0.0.1:6742";

/// Errors raised while talking to or parsing binary frames from OpenRGB SDK Server.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum OrgbError {
    /// Server unreachable (`127.0.0.1:6742`).
    Disconnected(String),
    /// Malformed or truncated binary reply.
    MalformedPacket(&'static str),
}

struct Cursor<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl<'a> Cursor<'a> {
    fn new(buf: &'a [u8]) -> Self {
        Self { buf, pos: 0 }
    }

    fn take(&mut self, len: usize) -> Result<&'a [u8], OrgbError> {
        let end = self
            .pos
            .checked_add(len)
            .ok_or(OrgbError::MalformedPacket("overflow"))?;
        let slice = self
            .buf
            .get(self.pos..end)
            .ok_or(OrgbError::MalformedPacket("truncated"))?;
        self.pos = end;
        Ok(slice)
    }

    fn read_u16(&mut self) -> Result<u16, OrgbError> {
        let b = self.take(2)?;
        Ok(u16::from_le_bytes([b[0], b[1]]))
    }

    fn read_u32(&mut self) -> Result<u32, OrgbError> {
        let b = self.take(4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn read_i32(&mut self) -> Result<i32, OrgbError> {
        let b = self.take(4)?;
        Ok(i32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn read_string(&mut self) -> Result<String, OrgbError> {
        let len = usize::from(self.read_u16()?);
        let raw = self.take(len)?;
        let trimmed = raw.strip_suffix(&[0]).unwrap_or(raw);
        Ok(String::from_utf8_lossy(trimmed).into_owned())
    }

    fn read_rgb(&mut self) -> Result<RgbColor, OrgbError> {
        let b = self.take(4)?;
        Ok(RgbColor::new(b[0], b[1], b[2]))
    }
}

fn send_packet(
    stream: &mut TcpStream,
    dev_idx: u32,
    pkt_id: u32,
    payload: &[u8],
) -> Result<(), OrgbError> {
    let mut hdr = [0u8; 16];
    hdr[0..4].copy_from_slice(&ORGB_MAGIC);
    hdr[4..8].copy_from_slice(&dev_idx.to_le_bytes());
    hdr[8..12].copy_from_slice(&pkt_id.to_le_bytes());
    hdr[12..16].copy_from_slice(&(payload.len() as u32).to_le_bytes());
    stream
        .write_all(&hdr)
        .map_err(|e| OrgbError::Disconnected(e.to_string()))?;
    if !payload.is_empty() {
        stream
            .write_all(payload)
            .map_err(|e| OrgbError::Disconnected(e.to_string()))?;
    }
    Ok(())
}

fn recv_packet(stream: &mut TcpStream) -> Result<(u32, u32, Vec<u8>), OrgbError> {
    let mut hdr = [0u8; 16];
    stream
        .read_exact(&mut hdr)
        .map_err(|e| OrgbError::Disconnected(e.to_string()))?;
    if hdr[0..4] != ORGB_MAGIC {
        return Err(OrgbError::MalformedPacket("bad ORGB magic"));
    }
    let dev_idx = u32::from_le_bytes([hdr[4], hdr[5], hdr[6], hdr[7]]);
    let pkt_id = u32::from_le_bytes([hdr[8], hdr[9], hdr[10], hdr[11]]);
    let size = u32::from_le_bytes([hdr[12], hdr[13], hdr[14], hdr[15]]) as usize;
    if size > 16 * 1024 * 1024 {
        return Err(OrgbError::MalformedPacket("oversized ORGB packet"));
    }
    let mut payload = vec![0u8; size];
    if size > 0 {
        stream
            .read_exact(&mut payload)
            .map_err(|e| OrgbError::Disconnected(e.to_string()))?;
    }
    Ok((dev_idx, pkt_id, payload))
}

/// Parses an OpenRGB `REQUEST_CONTROLLER_DATA` binary payload safely.
///
/// # Errors
///
/// Returns [`OrgbError::MalformedPacket`] if bounds or string lengths are invalid.
///
/// # Examples
///
/// ```
/// use rog_aura_core::backends::openrgb::parse_controller_data;
/// assert!(parse_controller_data(0, &[], 4).is_err());
/// ```
pub fn parse_controller_data(
    index: u32,
    payload: &[u8],
    proto_ver: u32,
) -> Result<OrgbDevice, OrgbError> {
    let mut c = Cursor::new(payload);
    let _data_size = c.read_u32()?;
    let dev_type = c.read_i32()?;
    let name = c.read_string()?;
    let vendor = if proto_ver >= 1 {
        c.read_string()?
    } else {
        String::new()
    };
    let description = c.read_string()?;
    let _version = c.read_string()?;
    let _serial = c.read_string()?;
    let _location = c.read_string()?;

    let num_modes = usize::from(c.read_u16()?);
    let active_mode = c.read_i32()?;
    let mut modes = Vec::with_capacity(num_modes.min(64));
    for _ in 0..num_modes {
        let mode_name = c.read_string()?;
        let value = c.read_i32()?;
        let flags = c.read_u32()?;
        let speed_min = c.read_u32()?;
        let speed_max = c.read_u32()?;
        let (brightness_min, brightness_max) = if proto_ver >= 3 {
            (c.read_u32()?, c.read_u32()?)
        } else {
            (0, 100)
        };
        let colors_min = c.read_u32()?;
        let colors_max = c.read_u32()?;
        let speed = c.read_u32()?;
        let brightness = if proto_ver >= 3 { c.read_u32()? } else { 100 };
        let direction = c.read_u32()?;
        let color_mode = c.read_u32()?;
        let num_mode_colors = usize::from(c.read_u16()?);
        let mut mode_colors = Vec::with_capacity(num_mode_colors.min(64));
        for _ in 0..num_mode_colors {
            mode_colors.push(c.read_rgb()?);
        }
        modes.push(OrgbMode {
            name: mode_name,
            value,
            flags,
            speed_min,
            speed_max,
            brightness_min,
            brightness_max,
            colors_min,
            colors_max,
            speed,
            brightness,
            direction,
            color_mode,
            colors: mode_colors,
        });
    }

    let num_zones = usize::from(c.read_u16()?);
    let mut zones = Vec::with_capacity(num_zones.min(32));
    for _ in 0..num_zones {
        let zname = c.read_string()?;
        let zone_type = c.read_i32()?;
        let leds_min = c.read_u32()?;
        let leds_max = c.read_u32()?;
        let leds_count = c.read_u32()?;
        let matrix_len = c.read_u16()?;
        if matrix_len > 0 {
            let mh = c.read_u32()? as usize;
            let mw = c.read_u32()? as usize;
            let cells = mh.saturating_mul(mw).saturating_mul(4);
            let _ = c.take(cells)?;
        }
        if proto_ver >= 4 {
            let num_segments = usize::from(c.read_u16()?);
            for _ in 0..num_segments {
                let _seg_name = c.read_string()?;
                let _seg_type = c.read_i32()?;
                let _seg_start = c.read_u32()?;
                let _seg_leds = c.read_u32()?;
            }
        }
        if proto_ver >= 5 {
            let _zone_flags = c.read_u32()?;
        }
        zones.push(OrgbZone {
            name: zname,
            zone_type,
            leds_min,
            leds_max,
            leds_count,
        });
    }

    let num_leds = usize::from(c.read_u16()?);
    for _ in 0..num_leds {
        let _led_name = c.read_string()?;
        let _led_val = c.read_u32()?;
    }

    let num_colors = usize::from(c.read_u16()?);
    let mut first_color = RgbColor::new(0xE1, 0x1D, 0x48);
    for i in 0..num_colors {
        let col = c.read_rgb()?;
        if i == 0 {
            first_color = col;
        }
    }

    Ok(OrgbDevice {
        index,
        kind: OrgbDeviceKind::from_i32(dev_type),
        name,
        vendor,
        description,
        active_mode,
        modes,
        zones,
        led_count: num_colors.max(num_leds),
        current_color: first_color,
    })
}

fn connect_handshake() -> Result<(TcpStream, u32), OrgbError> {
    let addr: SocketAddr = OPENRGB_ADDR
        .parse()
        .map_err(|_| OrgbError::Disconnected("bad addr".to_owned()))?;
    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_millis(300))
        .map_err(|e| OrgbError::Disconnected(format!("OpenRGB SDK недоступен: {e}")))?;
    let _ = stream.set_read_timeout(Some(Duration::from_millis(800)));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(800)));

    send_packet(
        &mut stream,
        0,
        PKT_REQUEST_PROTOCOL_VERSION,
        &CLIENT_PROTOCOL_VERSION.to_le_bytes(),
    )?;
    let proto_ver = match recv_packet(&mut stream) {
        Ok((_, PKT_REQUEST_PROTOCOL_VERSION, data)) if data.len() >= 4 => {
            u32::from_le_bytes([data[0], data[1], data[2], data[3]]).min(CLIENT_PROTOCOL_VERSION)
        }
        _ => 2,
    };

    let _ = send_packet(&mut stream, 0, PKT_SET_CLIENT_NAME, b"ROG Aura Studio\0");
    Ok((stream, proto_ver))
}

/// Connects to OpenRGB SDK Server and enumerates all attached controllers.
///
/// # Errors
///
/// Returns [`OrgbError::Disconnected`] if OpenRGB SDK server is not running.
pub fn fetch_all_devices() -> Result<Vec<OrgbDevice>, OrgbError> {
    let (mut stream, proto_ver) = connect_handshake()?;
    send_packet(&mut stream, 0, PKT_REQUEST_CONTROLLER_COUNT, &[])?;
    let (_, _, count_buf) = recv_packet(&mut stream)?;
    if count_buf.len() < 4 {
        return Err(OrgbError::MalformedPacket("controller count"));
    }
    let count = u32::from_le_bytes([count_buf[0], count_buf[1], count_buf[2], count_buf[3]]);
    let mut list = Vec::with_capacity(count.min(32) as usize);

    for idx in 0..count {
        send_packet(
            &mut stream,
            idx,
            PKT_REQUEST_CONTROLLER_DATA,
            &proto_ver.to_le_bytes(),
        )?;
        let (_, _, payload) = recv_packet(&mut stream)?;
        if let Ok(dev) = parse_controller_data(idx, &payload, proto_ver) {
            list.push(dev);
        }
    }

    Ok(list)
}

/// Persistent OpenRGB SDK TCP session avoiding reconnect handshakes during synced loops.
pub struct OrgbSession {
    stream: TcpStream,
    proto_ver: u32,
}

impl OrgbSession {
    /// Opens an authenticated OpenRGB SDK v4 TCP session.
    ///
    /// # Errors
    ///
    /// Returns [`OrgbError::Disconnected`] if OpenRGB server is offline.
    pub fn connect() -> Result<Self, OrgbError> {
        let (stream, proto_ver) = connect_handshake()?;
        Ok(Self { stream, proto_ver })
    }

    /// Switches device into Custom (`Direct`) mode.
    ///
    /// # Errors
    ///
    /// Returns [`OrgbError`] on socket failure.
    pub fn set_custom_mode(&mut self, dev_idx: u32) -> Result<(), OrgbError> {
        send_packet(&mut self.stream, dev_idx, PKT_SET_CUSTOM_MODE, &[])
    }

    /// Sends a pre-scaled per-LED frame over the persistent TCP stream.
    ///
    /// # Errors
    ///
    /// Returns [`OrgbError`] on socket failure.
    pub fn update_leds(&mut self, dev_idx: u32, led_count: usize, scaled: RgbColor) -> Result<(), OrgbError> {
        send_leds_payload(&mut self.stream, dev_idx, led_count, scaled)
    }

    /// Updates hardware mode parameters (`Static`, brightness, color, speed) over the persistent TCP stream.
    ///
    /// # Errors
    ///
    /// Returns [`OrgbError`] on socket failure.
    pub fn update_mode(
        &mut self,
        dev_idx: u32,
        mode_idx: i32,
        mode: &OrgbMode,
        color: RgbColor,
        brightness_pct: u8,
        speed_pct: u8,
    ) -> Result<(), OrgbError> {
        let body = build_mode_packet_body(
            self.proto_ver,
            mode_idx,
            mode,
            color,
            brightness_pct,
            speed_pct,
        );
        send_packet(&mut self.stream, dev_idx, PKT_UPDATE_MODE, &body)
    }
}

/// Switches an OpenRGB device into `Custom` (`Direct` per-LED) mode once.
///
/// # Errors
///
/// Returns [`OrgbError`] if OpenRGB server is offline or rejects packet.
pub fn set_custom_mode(dev_idx: u32) -> Result<(), OrgbError> {
    let (mut stream, _) = connect_handshake()?;
    send_packet(&mut stream, dev_idx, PKT_SET_CUSTOM_MODE, &[])
}

/// Sends an already-scaled `RGB` color to all LEDs of a device already in Direct mode.
///
/// # Errors
///
/// Returns [`OrgbError`] if OpenRGB server is offline or rejects packet.
pub fn apply_device_color_raw(
    dev_idx: u32,
    led_count: usize,
    scaled: RgbColor,
) -> Result<(), OrgbError> {
    let (mut stream, _) = connect_handshake()?;
    send_leds_payload(&mut stream, dev_idx, led_count, scaled)
}

fn send_leds_payload(
    stream: &mut TcpStream,
    dev_idx: u32,
    led_count: usize,
    scaled: RgbColor,
) -> Result<(), OrgbError> {
    let n = led_count.max(1).min(u16::MAX as usize);
    let total_size = 4u32 + 2u32 + (n as u32) * 4u32;
    let mut buf = Vec::with_capacity(total_size as usize);
    buf.extend_from_slice(&total_size.to_le_bytes());
    buf.extend_from_slice(&(n as u16).to_le_bytes());
    for _ in 0..n {
        buf.extend_from_slice(&[scaled.r, scaled.g, scaled.b, 0]);
    }
    send_packet(stream, dev_idx, PKT_UPDATE_LEDS, &buf)
}

/// Updates all LEDs of a specific OpenRGB controller to a solid scaled color.
///
/// # Errors
///
/// Returns [`OrgbError`] if OpenRGB server is offline or rejects packet.
pub fn apply_device_color(
    dev_idx: u32,
    led_count: usize,
    color: RgbColor,
    brightness_pct: u8,
) -> Result<(), OrgbError> {
    let (mut stream, _) = connect_handshake()?;
    let _ = send_packet(&mut stream, dev_idx, PKT_SET_CUSTOM_MODE, &[]);
    let scaled = color.scaled(brightness_pct);
    send_leds_payload(&mut stream, dev_idx, led_count, scaled)
}

/// Updates a built-in hardware mode on an OpenRGB controller (`Direct`, `Breathing`, `Rainbow`, etc.).
///
/// # Errors
///
/// Returns [`OrgbError`] if OpenRGB server is offline or packet encoding fails.
pub fn apply_device_mode(
    dev_idx: u32,
    mode_idx: i32,
    mode: &OrgbMode,
    color: RgbColor,
    brightness_pct: u8,
) -> Result<(), OrgbError> {
    apply_device_mode_with_speed(dev_idx, mode_idx, mode, color, brightness_pct, 50)
}

fn build_mode_packet_body(
    proto_ver: u32,
    mode_idx: i32,
    mode: &OrgbMode,
    color: RgbColor,
    brightness_pct: u8,
    speed_pct: u8,
) -> Vec<u8> {
    // When controller mode supports hardware brightness, avoid double-darkening RGB channels
    // so animated brightness waves only rewrite the single hardware brightness register over SMBus.
    let has_hw_brightness = proto_ver >= 3
        && (mode.flags & 0x10 != 0 || mode.brightness_max > mode.brightness_min);
    let mode_rgb = if has_hw_brightness {
        color
    } else {
        color.scaled(brightness_pct)
    };

    let mut body = Vec::with_capacity(128);
    body.extend_from_slice(&[0u8; 4]); // placeholder data_size
    body.extend_from_slice(&mode_idx.to_le_bytes());

    let name_bytes = mode.name.as_bytes();
    let name_len = (name_bytes.len() + 1) as u16;
    body.extend_from_slice(&name_len.to_le_bytes());
    body.extend_from_slice(name_bytes);
    body.push(0);

    body.extend_from_slice(&mode.value.to_le_bytes());
    body.extend_from_slice(&mode.flags.to_le_bytes());
    body.extend_from_slice(&mode.speed_min.to_le_bytes());
    body.extend_from_slice(&mode.speed_max.to_le_bytes());
    if proto_ver >= 3 {
        body.extend_from_slice(&mode.brightness_min.to_le_bytes());
        body.extend_from_slice(&mode.brightness_max.to_le_bytes());
    }
    body.extend_from_slice(&mode.colors_min.to_le_bytes());
    body.extend_from_slice(&mode.colors_max.to_le_bytes());
    let mapped_speed = map_range_pct(mode.speed_min, mode.speed_max, speed_pct);
    body.extend_from_slice(&mapped_speed.to_le_bytes());
    if proto_ver >= 3 {
        let br = map_range_pct(mode.brightness_min, mode.brightness_max, brightness_pct);
        body.extend_from_slice(&br.to_le_bytes());
    }
    body.extend_from_slice(&mode.direction.to_le_bytes());
    body.extend_from_slice(&mode.color_mode.to_le_bytes());

    let col_count = if mode.colors_max == 0 {
        0u16
    } else {
        mode.colors.len().max(usize::from(mode.colors_min > 0)) as u16
    };
    body.extend_from_slice(&col_count.to_le_bytes());
    for _ in 0..col_count {
        body.extend_from_slice(&[mode_rgb.r, mode_rgb.g, mode_rgb.b, 0]);
    }

    let size = body.len() as u32;
    body[0..4].copy_from_slice(&size.to_le_bytes());
    body
}

/// Updates a built-in hardware mode on an OpenRGB controller with explicit `speed_pct` (`10..=100`).
///
/// # Errors
///
/// Returns [`OrgbError`] if OpenRGB server is offline or packet encoding fails.
pub fn apply_device_mode_with_speed(
    dev_idx: u32,
    mode_idx: i32,
    mode: &OrgbMode,
    color: RgbColor,
    brightness_pct: u8,
    speed_pct: u8,
) -> Result<(), OrgbError> {
    let (mut stream, proto_ver) = connect_handshake()?;
    let body = build_mode_packet_body(
        proto_ver,
        mode_idx,
        mode,
        color,
        brightness_pct,
        speed_pct,
    );
    send_packet(&mut stream, dev_idx, PKT_UPDATE_MODE, &body)
}

fn map_range_pct(min_v: u32, max_v: u32, pct: u8) -> u32 {
    let p = u32::from(pct.min(100));
    if min_v == max_v {
        min_v
    } else if min_v < max_v {
        min_v + ((max_v - min_v) * p) / 100
    } else {
        // Inverted speed ranges in OpenRGB (e.g. speed_min=60 slowest, speed_max=0 fastest)
        min_v - ((min_v - max_v) * p) / 100
    }
}

/// Applies solid color or matching OpenRGB hardware effect (`Static`) across DRAM/other devices.
///
/// Skips `Motherboard` and `Mouse` because ROG Aura Studio controls `0B05:19AF` and
/// ROG Keris directly over USB HID without clobbering their hardware modes.
pub fn sync_all_devices(
    devices: &[OrgbDevice],
    color: RgbColor,
    brightness_pct: u8,
    speed_pct: u8,
) -> usize {
    let mut updated = 0usize;
    for dev in devices {
        if matches!(dev.kind, OrgbDeviceKind::Motherboard | OrgbDeviceKind::Mouse) {
            continue;
        }
        if let Some((m_idx, m)) = dev
            .modes
            .iter()
            .enumerate()
            .find(|(_, m)| m.name.eq_ignore_ascii_case("Static"))
        {
            if apply_device_mode_with_speed(
                dev.index,
                m_idx as i32,
                m,
                color,
                brightness_pct,
                speed_pct,
            )
            .is_ok()
            {
                updated += 1;
                continue;
            }
        }
        if apply_device_color(dev.index, dev.led_count, color, brightness_pct).is_ok() {
            updated += 1;
        }
    }
    updated
}
