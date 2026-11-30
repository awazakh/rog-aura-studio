//! Safe Rust core library for ROG Aura Studio.
//!
//! Enforces `#![forbid(unsafe_code)]` across every module and provides direct
//! HID backends (`0B05:19AF` ASUS Aura Motherboard + `0B05:1A68/1A66` ROG Keris
//! mouse) as well as a pure Rust TCP client for OpenRGB SDK v4.

#![forbid(unsafe_code)]

pub mod backends;
pub mod model;
pub mod profiles;
