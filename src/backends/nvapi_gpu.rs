//! Direct Windows user-mode NVIDIA GPU illumination (`nvapi64.dll`) backend.
//!
//! Uses `NvAPI_GPU_ClientIllumZonesGetControl` / `SetControl` via [`nvapi_illum`]
//! without kernel drivers or elevation (supports Palit RTX 4060 Ti `1569:F306` natively).
//! Animated modes (`Breathing`, `ColorCycle`, `Rainbow`, `Flashing`) use shared
//! continuous phase evaluation with configurable speed and smoothness.

use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};

use crate::model::{
    animation_cycle_secs, animation_frame_ms, eval_effect_wave, GpuIllumState, RgbColor,
    UnifiedEffect,
};

#[derive(Clone, Copy)]
struct GpuAnimState {
    active: bool,
    effect: UnifiedEffect,
    color: RgbColor,
    brightness: u8,
    speed: u8,
    smoothness: u8,
}

static ANIM_STATE: OnceLock<Arc<(Mutex<GpuAnimState>, Condvar)>> = OnceLock::new();

fn anim_shared() -> &'static Arc<(Mutex<GpuAnimState>, Condvar)> {
    ANIM_STATE.get_or_init(|| {
        let pair = Arc::new((
            Mutex::new(GpuAnimState {
                active: false,
                effect: UnifiedEffect::Static,
                color: RgbColor::new(255, 0, 0),
                brightness: 100,
                speed: 50,
                smoothness: 85,
            }),
            Condvar::new(),
        ));
        let worker_pair = Arc::clone(&pair);
        let _ = std::thread::Builder::new()
            .name("nvapi-gpu-anim".to_owned())
            .spawn(move || run_gpu_animator(worker_pair));
        pair
    })
}

fn run_gpu_animator(pair: Arc<(Mutex<GpuAnimState>, Condvar)>) {
    let (lock, cv) = &*pair;
    let mut phase: f32 = 0.0;
    let mut last_tick = Instant::now();

    loop {
        let state = {
            let mut guard = match lock.lock() {
                Ok(g) => g,
                Err(poisoned) => poisoned.into_inner(),
            };
            while !guard.active {
                guard = match cv.wait(guard) {
                    Ok(g) => g,
                    Err(poisoned) => poisoned.into_inner(),
                };
                phase = 0.0;
                last_tick = Instant::now();
            }
            *guard
        };

        let now = Instant::now();
        let dt = now.duration_since(last_tick).as_secs_f32();
        last_tick = now;
        let cycle = animation_cycle_secs(state.effect, state.speed).max(0.2);
        phase = (phase + dt / cycle).rem_euclid(1.0);

        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let (c, br, is_off, _) = eval_effect_wave(
                state.effect,
                state.color,
                state.brightness,
                phase,
                state.smoothness,
            );
            let _ = nvapi_illum::apply_primary_gpu(c.r, c.g, c.b, br, is_off);
        }));

        let frame_wait = Duration::from_millis(animation_frame_ms(state.smoothness));
        let guard = match lock.lock() {
            Ok(g) => g,
            Err(poisoned) => poisoned.into_inner(),
        };
        if guard.active {
            let _ = cv.wait_timeout(guard, frame_wait);
        }
    }
}

/// Stops any running software GPU animation loop (returns CPU usage to zero).
pub fn stop_animation() {
    let (lock, cv) = &**anim_shared();
    if let Ok(mut g) = lock.lock() {
        g.active = false;
        cv.notify_all();
    }
}

/// Live-updates speed & smoothness of an active GPU animation without resetting phase.
pub fn update_motion_params(speed_pct: u8, smoothness_pct: u8) {
    if let Some(pair) = ANIM_STATE.get() {
        if let Ok(mut g) = pair.0.lock() {
            if g.active {
                g.speed = speed_pct.clamp(10, 100);
                g.smoothness = smoothness_pct.min(100);
                pair.1.notify_all();
            }
        }
    }
}

/// Writes one immediate GPU illumination frame (used by both standalone and master sync).
///
/// # Errors
///
/// Returns an error if `nvapi64.dll` rejects the control request.
pub fn write_gpu_frame(color: RgbColor, brightness_pct: u8, is_off: bool) -> Result<(), String> {
    nvapi_illum::apply_primary_gpu(
        color.r,
        color.g,
        color.b,
        brightness_pct.min(100),
        is_off || brightness_pct == 0,
    )
}

/// Queries primary NVIDIA GPU illumination state via `nvapi64.dll`.
#[must_use]
pub fn read_gpu_state() -> GpuIllumState {
    match nvapi_illum::query_primary_gpu() {
        Ok(s) => GpuIllumState {
            ready: true,
            name: s.name,
            zone_count: s.zone_count,
            color: RgbColor::new(s.r, s.g, s.b),
            brightness: s.brightness,
            error: None,
        },
        Err(e) => GpuIllumState {
            ready: false,
            name: "NVIDIA GPU".to_owned(),
            zone_count: 0,
            color: RgbColor::default(),
            brightness: 0,
            error: Some(e),
        },
    }
}

/// Applies static, off, or animated software effect across all NVAPI illumination zones.
///
/// # Errors
///
/// Returns an error if `nvapi64.dll` rejects the control request.
pub fn apply_gpu_lighting(
    effect: UnifiedEffect,
    color: RgbColor,
    brightness_pct: u8,
    speed_pct: u8,
    smoothness_pct: u8,
) -> Result<(), String> {
    crate::backends::sync_engine::stop();
    let br = brightness_pct.min(100);
    let is_off = effect == UnifiedEffect::Off || br == 0;
    let animated = !is_off && !matches!(effect, UnifiedEffect::Static | UnifiedEffect::Off);

    if !animated {
        stop_animation();
        return nvapi_illum::apply_primary_gpu(color.r, color.g, color.b, br, is_off);
    }

    nvapi_illum::apply_primary_gpu(color.r, color.g, color.b, br, false)?;
    let (lock, cv) = &**anim_shared();
    if let Ok(mut g) = lock.lock() {
        g.effect = effect;
        g.color = color;
        g.brightness = br;
        g.speed = speed_pct.clamp(10, 100);
        g.smoothness = smoothness_pct.min(100);
        g.active = true;
        cv.notify_all();
    }
    Ok(())
}
