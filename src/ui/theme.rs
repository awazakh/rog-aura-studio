//! Purposeful dark neutral palette with accent colors for hardware sections.

use gpui::{rgb, Rgba};

pub const BG_WINDOW: u32 = 0x0E1015;
pub const BG_SIDEBAR: u32 = 0x12151C;
pub const BG_CARD: u32 = 0x171B24;
pub const BG_CONTROL: u32 = 0x1F2430;
pub const BG_HOVER: u32 = 0x272D3C;
pub const BORDER_SUBTLE: u32 = 0x262C3A;
pub const BORDER_STRONG: u32 = 0x3B4358;

pub const TEXT_PRIMARY: u32 = 0xEDF0F7;
pub const TEXT_MUTED: u32 = 0x8E98AD;

pub const ACCENT_PRIMARY: u32 = 0xE11D48;
pub const ACCENT_PRIMARY_HOVER: u32 = 0xF43F5E;
pub const ACCENT_INFO: u32 = 0x3B82F6;
pub const ACCENT_OK: u32 = 0x22C55E;
pub const ACCENT_WARN: u32 = 0xF59E0B;

/// Converts `0xRRGGBB` to GPUI [`Rgba`].
#[must_use]
pub fn c(hex: u32) -> Rgba {
    rgb(hex)
}
