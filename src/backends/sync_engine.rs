//! Master-clock phase-locked 2D spatial animation engine synchronizing Motherboard HID,
//! ARGB Gen2 strips, Palit/NVIDIA GPU (`nvapi64.dll`), and OpenRGB RAM across [`CaseLayout`].

use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};

use hidapi::HidDevice;

use crate::backends::openrgb::OrgbSession;
use crate::backends::{aura_usb, keris_usb, nvapi_gpu, openrgb};
use crate::model::{
    animation_cycle_secs, animation_frame_ms, eval_spatial_color, AuraChannelInfo, CaseLayout,
    CaseNodeKind, CaseOverrides, DeviceSyncMode, OrgbDevice, OrgbDeviceKind, OrgbMode, RgbColor,
    SpatialDirection, UnifiedEffect,
};

#[derive(Clone)]
struct DramSyncTarget {
    dev_idx: u32,
    led_count: usize,
    static_mode: Option<(i32, OrgbMode)>,
}

#[derive(Clone)]
struct MasterSyncConfig {
    active: bool,
    generation: u64,
    ov_generation: u64,
    effect: UnifiedEffect,
    color: RgbColor,
    brightness: u8,
    speed: u8,
    smoothness: u8,
    direction: SpatialDirection,
    layout: CaseLayout,
    overrides: CaseOverrides,
    channels: Vec<AuraChannelInfo>,
    dram_devices: Vec<DramSyncTarget>,
}

impl Default for MasterSyncConfig {
    fn default() -> Self {
        Self {
            active: false,
            generation: 0,
            ov_generation: 0,
            effect: UnifiedEffect::Static,
            color: RgbColor::new(255, 0, 0),
            brightness: 100,
            speed: 50,
            smoothness: 85,
            direction: SpatialDirection::TopToBottom,
            layout: CaseLayout::atx_preset(),
            overrides: CaseOverrides::default(),
            channels: Vec::new(),
            dram_devices: Vec::new(),
        }
    }
}

static MASTER_SYNC: OnceLock<Arc<(Mutex<MasterSyncConfig>, Condvar)>> = OnceLock::new();

fn master_shared() -> &'static Arc<(Mutex<MasterSyncConfig>, Condvar)> {
    MASTER_SYNC.get_or_init(|| {
        let pair = Arc::new((Mutex::new(MasterSyncConfig::default()), Condvar::new()));
        let worker_pair = Arc::clone(&pair);
        let _ = std::thread::Builder::new()
            .name("aura-master-sync".to_owned())
            .spawn(move || run_master_loop(worker_pair));
        pair
    })
}

fn enter_board_direct_mode(dev: &HidDevice, channels: &[AuraChannelInfo]) {
    let _ = dev.write(&aura_usb::encode_set_gen1());
    for ch in channels {
        let mut pkt = [0u8; aura_usb::AURA_REPORT_LEN];
        pkt[0] = aura_usb::AURA_REPORT_ID;
        pkt[1] = 0x35;
        pkt[2] = ch.effect_channel;
        pkt[5] = 0xFF;
        let _ = dev.write(&pkt);
    }
}

fn eval_component(
    cfg: &MasterSyncConfig,
    kind: CaseNodeKind,
    phases: &[f32; 7],
    x: f32,
    y: f32,
) -> (RgbColor, u8, bool) {
    let (eff, col, br) = cfg
        .overrides
        .resolve_params(kind, cfg.effect, cfg.color, cfg.brightness);
    let (c, resolved_br, is_off, _) = eval_spatial_color(
        eff,
        col,
        br,
        phases[kind.index()],
        cfg.smoothness,
        cfg.direction,
        x,
        y,
    );
    (c, resolved_br, is_off)
}

fn send_board_direct_spatial(dev: &HidDevice, cfg: &MasterSyncConfig, phases: &[f32; 7]) {
    for ch in &cfg.channels {
        let kind = CaseNodeKind::from_aura_channel(ch.channel_id);
        let node = cfg.layout.node(kind);
        let total = ch.led_count.clamp(1, 120) as usize;
        let mut offset = 0usize;

        while offset < total {
            let chunk = (total - offset).min(20);
            let is_last = offset + chunk >= total;
            let mut pkt = [0u8; aura_usb::AURA_REPORT_LEN];
            pkt[0] = aura_usb::AURA_REPORT_ID;
            pkt[1] = 0x40;
            pkt[2] = if is_last {
                0x80 | ch.channel_id
            } else {
                ch.channel_id
            };
            pkt[3] = offset as u8;
            pkt[4] = chunk as u8;

            for i in 0..chunk {
                let led_frac = if total <= 1 {
                    0.0
                } else {
                    ((offset + i) as f32 / (total - 1) as f32) - 0.5
                };
                let lx = (node.x + led_frac * node.span_x).clamp(0.0, 1.0);
                let ly = (node.y + led_frac * node.span_y).clamp(0.0, 1.0);
                let (c, br, is_off) = eval_component(cfg, kind, phases, lx, ly);
                let scaled = if is_off { RgbColor::new(0, 0, 0) } else { c.scaled(br) };
                let p = 5 + i * 3;
                pkt[p] = scaled.r;
                pkt[p + 1] = scaled.g;
                pkt[p + 2] = scaled.b;
            }
            let _ = dev.write(&pkt);
            offset += chunk;
        }
    }
}

fn push_dram_frame(
    session: &mut Option<OrgbSession>,
    targets: &[DramSyncTarget],
    frame_color: RgbColor,
    frame_br: u8,
    is_off: bool,
    speed: u8,
) {
    if targets.is_empty() {
        return;
    }
    if session.is_none() {
        *session = OrgbSession::connect().ok();
    }
    let Some(s) = session.as_mut() else {
        return;
    };

    let br_effective = if is_off { 0 } else { frame_br };
    let scaled = if is_off {
        RgbColor::new(0, 0, 0)
    } else {
        frame_color.scaled(frame_br)
    };

    for t in targets {
        let res = if let Some((m_idx, ref m)) = t.static_mode {
            s.update_mode(t.dev_idx, m_idx, m, frame_color, br_effective, speed)
        } else {
            s.update_leds(t.dev_idx, t.led_count, scaled)
        };
        if res.is_err() {
            *session = None;
            break;
        }
    }
}

fn run_master_loop(pair: Arc<(Mutex<MasterSyncConfig>, Condvar)>) {
    let (lock, cv) = &*pair;
    let mut global_phase: f32 = 0.0;
    let mut phases: [f32; 7] = [0.0; 7];
    let mut last_tick = Instant::now();
    let mut last_dram = Instant::now() - Duration::from_secs(1);
    let mut last_dram_sent: Option<(RgbColor, u8, bool)> = None;
    let mut last_gpu_sent: Option<(RgbColor, u8, bool)> = None;
    let mut seen_gen: u64 = 0;
    let mut seen_ov_gen: u64 = 0;
    let mut hid_dev: Option<HidDevice> = None;
    let mut orgb_session: Option<OrgbSession> = None;

    loop {
        let cfg = {
            let mut guard = match lock.lock() {
                Ok(g) => g,
                Err(poisoned) => poisoned.into_inner(),
            };
            while !guard.active {
                hid_dev = None;
                orgb_session = None;
                last_dram_sent = None;
                last_gpu_sent = None;
                guard = match cv.wait(guard) {
                    Ok(g) => g,
                    Err(poisoned) => poisoned.into_inner(),
                };
                global_phase = 0.0;
                phases = [0.0; 7];
                last_tick = Instant::now();
            }
            guard.clone()
        };

        if cfg.generation != seen_gen {
            seen_gen = cfg.generation;
            seen_ov_gen = cfg.ov_generation;
            global_phase = 0.0;
            phases = [0.0; 7];
            last_tick = Instant::now();
            last_dram_sent = None;
            last_gpu_sent = None;
            if hid_dev.is_none() {
                hid_dev = aura_usb::open_aura_hid_device().ok();
            }
            if let Some(dev) = hid_dev.as_ref() {
                enter_board_direct_mode(dev, &cfg.channels);
            }
            if !cfg.dram_devices.is_empty() && orgb_session.is_none() {
                orgb_session = OrgbSession::connect().ok();
            }
            if let Some(s) = orgb_session.as_mut() {
                for t in &cfg.dram_devices {
                    if t.static_mode.is_none() {
                        let _ = s.set_custom_mode(t.dev_idx);
                    }
                }
            }
        } else if cfg.ov_generation != seen_ov_gen {
            seen_ov_gen = cfg.ov_generation;
            last_dram_sent = None;
            last_gpu_sent = None;
            let (m_eff, m_col, m_br) = cfg.overrides.resolve_params(
                CaseNodeKind::Mouse,
                cfg.effect,
                cfg.color,
                cfg.brightness,
            );
            let _ = keris_usb::apply_keris_lighting(m_eff, m_col, m_br);
        }

        let now = Instant::now();
        let dt = now.duration_since(last_tick).as_secs_f32();
        last_tick = now;
        let cycle = animation_cycle_secs(cfg.effect, cfg.speed).max(0.2);
        global_phase = (global_phase + dt / cycle).rem_euclid(1.0);
        for kind in CaseNodeKind::ALL {
            let ov = cfg.overrides.get(kind);
            if ov.mode == DeviceSyncMode::FollowSync {
                phases[kind.index()] = global_phase;
            } else {
                let k_cycle = animation_cycle_secs(ov.effect, cfg.speed).max(0.2);
                phases[kind.index()] = (phases[kind.index()] + dt / k_cycle).rem_euclid(1.0);
            }
        }

        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            if let Some(dev) = hid_dev.as_ref() {
                send_board_direct_spatial(dev, &cfg, &phases);
            }

            let gpu_node = cfg.layout.node(CaseNodeKind::Gpu);
            let (gpu_col, gpu_br, gpu_off) =
                eval_component(&cfg, CaseNodeKind::Gpu, &phases, gpu_node.x, gpu_node.y);
            let gpu_tuple = (gpu_col, gpu_br, gpu_off);
            if last_gpu_sent != Some(gpu_tuple) {
                last_gpu_sent = Some(gpu_tuple);
                let _ = nvapi_gpu::write_gpu_frame(gpu_col, gpu_br, gpu_off);
            }

            let ram_node = cfg.layout.node(CaseNodeKind::Ram);
            let (ram_col, ram_br, ram_off) =
                eval_component(&cfg, CaseNodeKind::Ram, &phases, ram_node.x, ram_node.y);

            let (ram_eff, _, _) = cfg.overrides.resolve_params(
                CaseNodeKind::Ram,
                cfg.effect,
                cfg.color,
                cfg.brightness,
            );
            let uses_color_stream = !matches!(
                ram_eff,
                UnifiedEffect::Breathing
                    | UnifiedEffect::Flashing
                    | UnifiedEffect::Slide
                    | UnifiedEffect::Wind
            );
            let dram_gap_ms = if !cfg.dram_devices.iter().all(|d| d.static_mode.is_some()) {
                220
            } else if uses_color_stream {
                animation_frame_ms(cfg.smoothness).max(90)
            } else {
                animation_frame_ms(cfg.smoothness).max(55)
            };
            let is_step_flash = ram_eff == UnifiedEffect::Flashing && cfg.smoothness <= 25;
            let state_tuple = (ram_col, ram_br, ram_off);
            if !cfg.dram_devices.is_empty()
                && last_dram_sent != Some(state_tuple)
                && (now.duration_since(last_dram) >= Duration::from_millis(dram_gap_ms)
                    || is_step_flash)
            {
                last_dram = now;
                last_dram_sent = Some(state_tuple);
                push_dram_frame(
                    &mut orgb_session,
                    &cfg.dram_devices,
                    ram_col,
                    ram_br,
                    ram_off,
                    cfg.speed,
                );
            }
        }));

        let frame_wait = Duration::from_millis(animation_frame_ms(cfg.smoothness));
        let guard = match lock.lock() {
            Ok(g) => g,
            Err(poisoned) => poisoned.into_inner(),
        };
        if guard.active {
            let _ = cv.wait_timeout(guard, frame_wait);
        }
    }
}

/// Stops any active master-clock sync loop cleanly (`0% CPU`).
pub fn stop() {
    let (lock, cv) = &**master_shared();
    if let Ok(mut g) = lock.lock() {
        g.active = false;
        cv.notify_all();
    }
}

/// Live-updates speed & smoothness of an active master-sync session without resetting phase.
pub fn update_motion_params(speed_pct: u8, smoothness_pct: u8) {
    if let Some(pair) = MASTER_SYNC.get() {
        if let Ok(mut g) = pair.0.lock() {
            if g.active {
                g.speed = speed_pct.clamp(10, 100);
                g.smoothness = smoothness_pct.min(100);
                pair.1.notify_all();
            }
        }
    }
}

/// Live-updates the 2D PC layout and spatial wave direction while sync is running.
pub fn update_layout(layout: CaseLayout, direction: SpatialDirection) {
    if let Some(pair) = MASTER_SYNC.get() {
        if let Ok(mut g) = pair.0.lock() {
            if g.active {
                g.layout = layout;
                g.direction = direction;
                pair.1.notify_all();
            }
        }
    }
}

/// Returns `true` if the master-clock 2D sync loop is currently running.
#[must_use]
pub fn is_active() -> bool {
    MASTER_SYNC
        .get()
        .and_then(|pair| pair.0.lock().ok().map(|g| g.active))
        .unwrap_or(false)
}

/// Live-updates per-device overrides (off / custom / follow sync) without resetting phase.
pub fn update_overrides(overrides: CaseOverrides) {
    if let Some(pair) = MASTER_SYNC.get() {
        if let Ok(mut g) = pair.0.lock() {
            if g.active {
                g.overrides = overrides;
                g.ov_generation = g.ov_generation.wrapping_add(1);
                pair.1.notify_all();
            }
        }
    }
}

/// Applies spatial synchronized lighting across Motherboard + ARGB, GPU, Mouse, and OpenRGB RAM.
///
/// # Errors
///
/// Returns an error if no connected RGB hardware succeeded.
#[allow(clippy::too_many_arguments)]
pub fn apply_unified_sync(
    channels: &[AuraChannelInfo],
    orgb_devices: &[OrgbDevice],
    effect: UnifiedEffect,
    color: RgbColor,
    brightness_pct: u8,
    speed_pct: u8,
    smoothness_pct: u8,
    direction: SpatialDirection,
    layout: CaseLayout,
    overrides: CaseOverrides,
) -> Result<String, String> {
    let br = brightness_pct.min(100);
    let sp = speed_pct.clamp(10, 100);
    let sm = smoothness_pct.min(100);
    let animated = overrides.any_animated(effect, br);

    let (g_eff, g_col, g_br) = overrides.resolve_params(CaseNodeKind::Gpu, effect, color, br);
    let (m_eff, m_col, m_br) = overrides.resolve_params(CaseNodeKind::Mouse, effect, color, br);
    let (r_eff, r_col, r_br) = overrides.resolve_params(CaseNodeKind::Ram, effect, color, br);

    if !animated {
        stop();
        nvapi_gpu::stop_animation();

        let mut parts = Vec::new();
        if aura_usb::apply_channels_with_overrides(channels, &overrides, effect, color, br).is_ok() {
            parts.push("Плата + ARGB");
        }
        if nvapi_gpu::apply_gpu_lighting(g_eff, g_col, g_br, sp, sm).is_ok() {
            parts.push("Видеокарта");
        }
        if keris_usb::apply_keris_lighting(m_eff, m_col, m_br).is_ok() {
            parts.push("Мышь");
        }
        if !orgb_devices.is_empty() {
            let col = if r_eff == UnifiedEffect::Off {
                RgbColor::new(0, 0, 0)
            } else {
                r_col
            };
            if openrgb::sync_all_devices(orgb_devices, col, r_br, sp) > 0 {
                parts.push("OpenRGB (ОЗУ)");
            }
        }
        if parts.is_empty() {
            return Err("Ни одно устройство не ответило на запись.".to_owned());
        }
        return Ok(format!("Синхронизировано: {}", parts.join(" + ")));
    }

    nvapi_gpu::stop_animation();

    let mut parts = Vec::new();
    let eff_channels = aura_usb::resolve_channels(channels);
    if aura_usb::open_aura_hid_device().is_ok() {
        parts.push("Плата + ARGB (2D)");
    }
    if nvapi_gpu::write_gpu_frame(g_col, g_br, g_eff == UnifiedEffect::Off || g_br == 0).is_ok() {
        parts.push("Видеокарта (2D)");
    }
    if keris_usb::apply_keris_lighting(m_eff, m_col, m_br).is_ok() {
        parts.push("Мышь");
    }

    let dram_devices: Vec<DramSyncTarget> = orgb_devices
        .iter()
        .filter(|d| !matches!(d.kind, OrgbDeviceKind::Motherboard | OrgbDeviceKind::Mouse))
        .map(|d| {
            let static_mode = d
                .modes
                .iter()
                .enumerate()
                .find(|(_, m)| m.name.eq_ignore_ascii_case("Static"))
                .map(|(i, m)| (i as i32, m.clone()));
            DramSyncTarget {
                dev_idx: d.index,
                led_count: d.led_count,
                static_mode,
            }
        })
        .collect();
    if !dram_devices.is_empty() {
        parts.push("ОЗУ (2D)");
    }

    if parts.is_empty() {
        return Err("Ни одно устройство не ответило на запись.".to_owned());
    }

    let (lock, cv) = &**master_shared();
    if let Ok(mut g) = lock.lock() {
        g.generation = g.generation.wrapping_add(1);
        g.effect = effect;
        g.color = color;
        g.brightness = br;
        g.speed = sp;
        g.smoothness = sm;
        g.direction = direction;
        g.layout = layout;
        g.overrides = overrides;
        g.channels = eff_channels;
        g.dram_devices = dram_devices;
        g.active = true;
        cv.notify_all();
    }

    Ok(format!("Пространственная 2D-синхронизация: {}", parts.join(" + ")))
}

/// Applies individual settings for one selected [`CaseNodeKind`] immediately.
///
/// Keeps live 2D animations synchronized if active (or starts 2D sync if the new override is animated);
/// otherwise writes directly only to the selected hardware device.
///
/// # Errors
///
/// Returns an error if the target device did not respond to configuration.
#[allow(clippy::too_many_arguments)]
pub fn apply_component_override(
    target: CaseNodeKind,
    channels: &[AuraChannelInfo],
    orgb_devices: &[OrgbDevice],
    global_effect: UnifiedEffect,
    global_color: RgbColor,
    global_brightness_pct: u8,
    speed_pct: u8,
    smoothness_pct: u8,
    direction: SpatialDirection,
    layout: CaseLayout,
    overrides: CaseOverrides,
) -> Result<String, String> {
    let br = global_brightness_pct.min(100);
    let sp = speed_pct.clamp(10, 100);
    let sm = smoothness_pct.min(100);
    let any_anim = overrides.any_animated(global_effect, br);

    if is_active() {
        if any_anim {
            update_overrides(overrides);
            return Ok(format!(
                "Настройка для «{}» применена в реальном времени",
                target.default_label()
            ));
        }
        return apply_unified_sync(
            channels,
            orgb_devices,
            global_effect,
            global_color,
            br,
            sp,
            sm,
            direction,
            layout,
            overrides,
        );
    }

    if any_anim {
        return apply_unified_sync(
            channels,
            orgb_devices,
            global_effect,
            global_color,
            br,
            sp,
            sm,
            direction,
            layout,
            overrides,
        );
    }

    let (eff, col, t_br) = overrides.resolve_params(target, global_effect, global_color, br);
    match target {
        CaseNodeKind::TopArgb
        | CaseNodeKind::FrontArgb
        | CaseNodeKind::BottomArgb
        | CaseNodeKind::Motherboard => {
            let list = aura_usb::resolve_channels(channels);
            let ch = list
                .into_iter()
                .find(|c| CaseNodeKind::from_aura_channel(c.channel_id) == target)
                .ok_or_else(|| format!("Канал «{}» не найден", target.default_label()))?;
            aura_usb::apply_channel(&ch, eff, col, t_br)?;
        }
        CaseNodeKind::Gpu => {
            nvapi_gpu::stop_animation();
            nvapi_gpu::apply_gpu_lighting(eff, col, t_br, sp, sm)?;
        }
        CaseNodeKind::Mouse => {
            keris_usb::apply_keris_lighting(eff, col, t_br)?;
        }
        CaseNodeKind::Ram => {
            let c = if eff == UnifiedEffect::Off {
                RgbColor::new(0, 0, 0)
            } else {
                col
            };
            if openrgb::sync_all_devices(orgb_devices, c, t_br, sp) == 0 {
                return Err("OpenRGB ОЗУ не ответила на запись".to_owned());
            }
        }
    }

    let suffix = if eff == UnifiedEffect::Off || t_br == 0 {
        "выключена"
    } else {
        "обновлена"
    };
    Ok(format!("Подсветка «{}» {suffix}", target.default_label()))
}
