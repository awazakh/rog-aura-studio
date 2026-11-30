# Architectural Blueprint: ROG Aura Studio (`Safe Rust + GPUI + OpenRGB`)

## 1. Codebase Audit, Hardware Census & Latent Issues Discovered

- **Target System Hardware**:
  - **Motherboard**: `ASUSTeK ROG STRIX B650E-E GAMING WIFI` -> `AURA LED Controller` (`USB\VID_0B05&PID_19AF`, `UP=0xFF72`, `In=65`, `Out=65`, Firmware `AULA3-AR32-0304`, Config `EC 30`: `3` Gen2 ARGB channels `60/120` LEDs + onboard/12V RGB zones).
  - **Mouse**: `ASUS ROG Keris Wireless AimPoint` (`0B05:1A68` RF / `0B05:1A66` USB-C, `UP=0xFF01`, `65`-byte vendor reports).
  - **RAM**: `4x Kingston KF560C36-16` DDR5 (SMBus/I2C controlled via OpenRGB + PawnIO).
  - **GPU**: `NVIDIA GeForce RTX 4060 Ti` (`PCI\VEN_10DE&DEV_2803&SUBSYS_F3061569`, Palit Microsystems; via OpenRGB SDK).
- **Latent Hazards Discovered in Legacy ASUS Ecosystem (`LightingService` / `ArmouryCrate` + C# WebView2)**:
  1. **Out-of-process COM crash (`aura.sdk.1`, `0xc0000409`)**: Invoking ASUS `aura.sdk.1` COM object loads `MyAacLedDeviceHal`, which attempts an IPC call to `SONiXDDRService` and aborts the host process (`STATUS_STACK_BUFFER_OVERRUN`) when missing/faulty.
  2. **Heavy Armoury Crate / WebView2 Tax**: Proprietary Armoury Crate + Chromium runtime consumes hundreds of MB RSS and stalls startup.
  3. **Unchecked HID bounds & raw P/Invoke**: Legacy C# transport indexed packet bytes without bounds checks and relied on `Marshal.AllocHGlobal`.

## 2. Target Safe Rust Architecture & Module Graph

100% `#![forbid(unsafe_code)]`, `<= 400 LOC` per file target, full `rustdoc` with runnable doc-tests, no web server, no Chromium/WebView, and no unstable ASUS COM DLLs.

| Legacy Component / Protocol | Target Rust Module & Symbol | Purpose & LOC Target |
| :--- | :--- | :--- |
| `KerisProtocol` RGB subset | `src/model/mod.rs` | Unified `RgbColor`, `UnifiedEffect`, `ZoneTarget`, `AuraDeviceSummary`, SoA LED buffers `[u8; 3]`; `<= 220` LOC |
| `AsusAuraMainboardController` (`0B05:19AF`) | `src/backends/aura_usb.rs` | Pure `[u8; 65]` stack codec + `hidapi` transport for `0xEC 0x82/0xB0/0x35/0x36/0x40`; `<= 280` LOC |
| `ROG Keris` RGB + Battery (`0B05:1A68`) | `src/backends/keris_usb.rs` | Safe `hidapi` reader/writer for `0x12 0x07/0x03` and `0x51 0x28` + `0x50 0x03`; `<= 160` LOC |
| `OpenRGB SDK` (`127.0.0.1:6742`) | `src/backends/openrgb.rs` | Safe `std::net::TcpStream` binary `ORGB` protocol v0..4 client (Motherboard, GPU, RAM, Peripherals); `<= 360` LOC |
| System / Service / Discovery | `src/backends/system.rs` | Detects GPU, RAM, `LightingService` status, local `OpenRGB.exe` path, and launches OpenRGB SDK server; `<= 160` LOC |
| Tray & Windows Autostart | `src/autostart.rs`, `src/tray.rs` | `windows-registry` HKCU autostart + `tray-icon` minimize-to-tray + «Закрыть приложение»; `<= 160` LOC each |
| Native GPUI Studio UI | `src/ui/{mod,theme,widgets,app,panels}.rs` | Straightforward dark GPUI UI with accent hierarchy and `ease-in`/`linear` micro-feedback; `<= 380` LOC per file |

## 3. API Ergonomics & Protocol Safety

All wire decoders/encoders live in pure functions taking `&[u8]` and returning `Result<T, CodecError>` or `[u8; 65]` stack arrays:
- `decode_aura_config(&[u8]) -> Result<AuraBoardConfig, CodecError>` parses `0xEC 0x30` channel descriptors without unchecked indexing.
- `encode_aura_mode(channel, mode)` / `encode_aura_color(channel, rgb)` build 65-byte `[0xEC, ...]` commands cleanly with zero heap allocation.
- `parse_orgb_controller_data(&[u8], u32) -> Result<OrgbDevice, CodecError>` safely decodes length-prefixed UTF-8 strings, zones, modes, and LEDs using checked cursor slices.

## 4. Verification, Property Fuzzing & Parity Strategy

- **Unit + Doc-tests**: Test `0xEC 0x82` / `0xEC 0xB0` decoding on the captured `ROG STRIX B650E-E GAMING WIFI` (`AULA3-AR32-0304`) packets, OpenRGB `ORGB` header/controller binary decoding, and `ROG Keris` RGB encoding.
- **Property Tests (`proptest`)**: Fuzz `decode_aura_config`, `parse_orgb_controller_data`, and RGB scaling across arbitrary byte streams (0 panics) + round-trip color scaling.
- **Strict Linting**: `cargo clippy --all-targets -- -D warnings` with `0` warnings and `#![forbid(unsafe_code)]`.

## 5. Benchmarking & Release Plan

Compare baseline legacy discovery (`PowerShell` + `ArmouryCrate`/`Aura` COM failure) against Safe Rust release binary (`opt-level = 3`, `lto = "thin"`, `codegen-units = 1`, `-Ctarget-cpu=native`), measure live `--probe` execution time and Peak RSS, package `RogAuraStudio-Setup.exe` (Velopack), verify tray close-to-tray + live UI screenshots, and generate `migration_infographic.html`.
