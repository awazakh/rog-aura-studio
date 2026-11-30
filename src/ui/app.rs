//! Root GPUI view orchestrating Aura Sync, Direct HID, OpenRGB SDK, and tray state.

use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use async_channel::Sender;
use gpui::{
    div, prelude::*, px, Bounds, Context, FontWeight, InteractiveElement, Pixels, Render, Window,
};

use rog_aura_core::backends::{aura_usb, keris_usb, nvapi_gpu, sync_engine, system};
use rog_aura_core::model::{
    animation_cycle_secs, AuraBoardState, CaseLayout, CaseNodeKind, CaseOverrides, DeviceSyncMode,
    GpuIllumState, KerisState, OrgbDevice, RgbColor, SpatialDirection, SystemSnapshot,
    UnifiedEffect,
};
use rog_aura_core::profiles::{LightingProfile, ProfileStore};

use crate::autostart;
use crate::tray::TrayCommand;
use crate::ui::theme::{
    c, ACCENT_INFO, ACCENT_OK, ACCENT_PRIMARY, ACCENT_WARN, BG_CARD, BG_CONTROL, BG_HOVER,
    BG_SIDEBAR, BG_WINDOW, BORDER_STRONG, BORDER_SUBTLE, TEXT_MUTED, TEXT_PRIMARY,
};
use crate::ui::widgets::{busy_pill, progress_bar, status_banner};

/// Top-level studio views.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum StudioTab {
    SyncAll,
    Motherboard,
    OpenRgb,
    Mouse,
    System,
}

/// Interactive slider identifiers supporting circular-thumb click & mouse drag.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum SliderKind {
    Hue = 0,
    Saturation = 1,
    Brightness = 2,
    Speed = 3,
    Smoothness = 4,
    Red = 5,
    Green = 6,
    Blue = 7,
    NodeHue = 8,
    NodeSaturation = 9,
    NodeBrightness = 10,
}

/// Drag payload carried by GPUI during slider thumb drag-and-drop.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct SliderDrag(pub SliderKind);

/// Empty zero-size drag preview so dragging a slider thumb shows no floating box.
pub struct SliderDragGhost;

impl Render for SliderDragGhost {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

/// Complete live snapshot loaded off the UI thread.
pub struct FullSnapshot {
    pub board: AuraBoardState,
    pub gpu: GpuIllumState,
    pub keris: KerisState,
    pub sys: SystemSnapshot,
    pub orgb_devices: Vec<OrgbDevice>,
}

/// Interactive root view for ROG Aura Studio.
pub struct AuraStudioApp {
    pub tab: StudioTab,
    pub board: AuraBoardState,
    pub gpu: GpuIllumState,
    pub keris: KerisState,
    pub sys: SystemSnapshot,
    pub orgb_devices: Vec<OrgbDevice>,
    pub selected_orgb_idx: usize,
    pub sync_color: RgbColor,
    pub sync_hue: u16,
    pub sync_saturation: u8,
    pub sync_effect: UnifiedEffect,
    pub sync_brightness: u8,
    pub sync_speed: u8,
    pub sync_smoothness: u8,
    pub spatial_dir: SpatialDirection,
    pub case_layout: CaseLayout,
    pub case_overrides: CaseOverrides,
    pub selected_case_node: CaseNodeKind,
    pub preview_phase: f32,
    pub preview_phases: [f32; 7],
    pub preview_last_tick: Instant,
    pub canvas_bounds: Rc<Cell<Bounds<Pixels>>>,
    pub slider_bounds: [Rc<Cell<Bounds<Pixels>>>; 11],
    pub autostart_enabled: bool,
    pub start_minimized: bool,
    pub minimize_to_tray: bool,
    pub tray_tx: Sender<TrayCommand>,
    pub profile_store: ProfileStore,
    pub busy: bool,
    pub toast: Option<(String, bool, Instant)>,
}

impl AuraStudioApp {
    /// Initializes UI defaults from active profile and launches async discovery of HID & OpenRGB hardware.
    pub fn new(initial_tab: StudioTab, tray_tx: Sender<TrayCommand>, cx: &mut Context<Self>) -> Self {
        let profile_store = ProfileStore::load();
        let active = profile_store.active().clone();

        let mut app = Self {
            tab: initial_tab,
            board: AuraBoardState {
                connected: false,
                firmware: String::new(),
                channels: Vec::new(),
                error: Some("Сканирование платы Aura...".to_owned()),
            },
            gpu: GpuIllumState::default(),
            keris: KerisState {
                ready: false,
                transport: "-".to_owned(),
                battery: 0,
                color: RgbColor::new(0xFF, 0x00, 0x00),
                brightness: 100,
                error: Some("Поиск мыши...".to_owned()),
            },
            sys: SystemSnapshot::default(),
            orgb_devices: Vec::new(),
            selected_orgb_idx: 0,
            sync_color: active.color,
            sync_hue: active.hue,
            sync_saturation: active.saturation,
            sync_effect: active.effect,
            sync_brightness: active.brightness,
            sync_speed: active.speed,
            sync_smoothness: active.smoothness,
            spatial_dir: active.spatial_dir,
            case_layout: active.case_layout,
            case_overrides: active.case_overrides,
            selected_case_node: CaseNodeKind::Gpu,
            preview_phase: 0.0,
            preview_phases: [0.0; 7],
            preview_last_tick: Instant::now(),
            canvas_bounds: Rc::new(Cell::new(Bounds::default())),
            slider_bounds: std::array::from_fn(|_| Rc::new(Cell::new(Bounds::default()))),
            autostart_enabled: autostart::is_enabled(),
            start_minimized: autostart::is_start_minimized(),
            minimize_to_tray: autostart::is_minimize_to_tray(),
            tray_tx,
            profile_store,
            busy: false,
            toast: None,
        };
        app.refresh_async(None, cx);
        cx.spawn(async move |this, cx| loop {
            cx.background_executor().timer(Duration::from_millis(66)).await;
            let keep_going = this
                .update(cx, |app, cx| {
                    let animated = app.tab == StudioTab::SyncAll
                        && app
                            .case_overrides
                            .any_animated(app.sync_effect, app.sync_brightness);
                    let now = Instant::now();
                    let dt = now.duration_since(app.preview_last_tick).as_secs_f32();
                    app.preview_last_tick = now;
                    if animated {
                        let cycle = animation_cycle_secs(app.sync_effect, app.sync_speed).max(0.2);
                        app.preview_phase = (app.preview_phase + dt / cycle).rem_euclid(1.0);
                        for kind in CaseNodeKind::ALL {
                            let ov = app.case_overrides.get(kind);
                            if ov.mode == DeviceSyncMode::FollowSync {
                                app.preview_phases[kind.index()] = app.preview_phase;
                            } else {
                                let k_cycle = animation_cycle_secs(ov.effect, app.sync_speed).max(0.2);
                                app.preview_phases[kind.index()] =
                                    (app.preview_phases[kind.index()] + dt / k_cycle).rem_euclid(1.0);
                            }
                        }
                        cx.notify();
                    }
                })
                .is_ok();
            if !keep_going {
                break;
            }
        })
        .detach();
        app
    }

    /// Updates active hue/saturation/brightness cleanly without losing hue at 0% saturation.
    pub fn set_from_hsv(&mut self, hue: u16, sat: u8, brightness: u8) {
        self.sync_hue = hue % 360;
        self.sync_saturation = sat.min(100);
        self.sync_brightness = brightness.min(100);
        self.sync_color = RgbColor::from_hsv(self.sync_hue, self.sync_saturation, 100);
        self.save_active_profile();
    }

    /// Sets color directly from final sRGB (`0..=255`) while keeping brightness & HSV synced.
    pub fn set_from_rgb(&mut self, rgb: RgbColor) {
        let (h, s, v) = rgb.to_hsv();
        if s > 0 && v > 0 {
            self.sync_hue = h;
        }
        self.sync_saturation = if v == 0 { self.sync_saturation } else { s };
        self.sync_brightness = v;
        self.sync_color = RgbColor::from_hsv(self.sync_hue, self.sync_saturation, 100);
        self.save_active_profile();
    }

    /// Returns the effective brightness-scaled color sent to hardware LEDs.
    #[must_use]
    pub fn effective_color(&self) -> RgbColor {
        self.sync_color.scaled(self.sync_brightness)
    }

    /// Updates speed (`10..=100%`) and smoothness (`0..=100%`) with instant live engine update.
    pub fn set_motion_params(&mut self, speed: u8, smoothness: u8) {
        self.sync_speed = speed.clamp(10, 100);
        self.sync_smoothness = smoothness.min(100);
        sync_engine::update_motion_params(self.sync_speed, self.sync_smoothness);
        nvapi_gpu::update_motion_params(self.sync_speed, self.sync_smoothness);
        self.save_active_profile();
    }

    /// Persists current active lighting configuration to `%LOCALAPPDATA%\RogAuraStudio\profiles.json`.
    pub fn save_active_profile(&mut self) {
        let current = LightingProfile {
            name: self.profile_store.active_profile.clone(),
            effect: self.sync_effect,
            color: self.sync_color,
            hue: self.sync_hue,
            saturation: self.sync_saturation,
            brightness: self.sync_brightness,
            speed: self.sync_speed,
            smoothness: self.sync_smoothness,
            spatial_dir: self.spatial_dir,
            case_layout: self.case_layout.clone(),
            case_overrides: self.case_overrides.clone(),
        };
        self.profile_store.update_active(current);
    }

    /// Switches the active profile and applies all associated parameters to UI and hardware.
    pub fn switch_profile(&mut self, name: &str, cx: &mut Context<Self>) {
        if let Some(prof) = self.profile_store.switch_to(name).cloned() {
            self.sync_effect = prof.effect;
            self.sync_color = prof.color;
            self.sync_hue = prof.hue;
            self.sync_saturation = prof.saturation;
            self.sync_brightness = prof.brightness;
            self.sync_speed = prof.speed;
            self.sync_smoothness = prof.smoothness;
            self.spatial_dir = prof.spatial_dir;
            self.case_layout = prof.case_layout;
            self.case_overrides = prof.case_overrides;
            self.set_motion_params(self.sync_speed, self.sync_smoothness);
            sync_engine::update_overrides(self.case_overrides.clone());
            sync_engine::update_layout(self.case_layout.clone(), self.spatial_dir);
            self.apply_sync_async(cx);
            self.toast = Some((
                format!("Профиль «{}» активирован", name),
                false,
                Instant::now(),
            ));
            cx.notify();
        }
    }

    /// Duplicates current lighting configuration into a newly created named profile.
    pub fn create_new_profile_from_current(&mut self, cx: &mut Context<Self>) {
        let idx = self.profile_store.profiles.len() + 1;
        let mut name = format!("Профиль {}", idx);
        let mut counter = idx;
        while self.profile_store.profiles.iter().any(|p| p.name == name) {
            counter += 1;
            name = format!("Профиль {}", counter);
        }
        let current = LightingProfile {
            name: name.clone(),
            effect: self.sync_effect,
            color: self.sync_color,
            hue: self.sync_hue,
            saturation: self.sync_saturation,
            brightness: self.sync_brightness,
            speed: self.sync_speed,
            smoothness: self.sync_smoothness,
            spatial_dir: self.spatial_dir,
            case_layout: self.case_layout.clone(),
            case_overrides: self.case_overrides.clone(),
        };
        match self.profile_store.create_profile(name.clone(), current) {
            Ok(()) => {
                self.toast = Some((
                    format!("Создан новый профиль «{}»", name),
                    false,
                    Instant::now(),
                ));
            }
            Err(e) => {
                self.toast = Some((e, true, Instant::now()));
            }
        }
        cx.notify();
    }

    /// Removes the current active profile (provided at least one other profile exists).
    pub fn delete_active_profile(&mut self, cx: &mut Context<Self>) {
        let to_delete = self.profile_store.active_profile.clone();
        match self.profile_store.delete_profile(&to_delete) {
            Ok(()) => {
                let active = self.profile_store.active().clone();
                self.sync_effect = active.effect;
                self.sync_color = active.color;
                self.sync_hue = active.hue;
                self.sync_saturation = active.saturation;
                self.sync_brightness = active.brightness;
                self.sync_speed = active.speed;
                self.sync_smoothness = active.smoothness;
                self.spatial_dir = active.spatial_dir;
                self.case_layout = active.case_layout;
                self.case_overrides = active.case_overrides;
                self.set_motion_params(self.sync_speed, self.sync_smoothness);
                sync_engine::update_overrides(self.case_overrides.clone());
                self.apply_sync_async(cx);
                self.toast = Some((
                    format!("Профиль «{}» удалён", to_delete),
                    false,
                    Instant::now(),
                ));
            }
            Err(err) => {
                self.toast = Some((err, true, Instant::now()));
            }
        }
        cx.notify();
    }

    /// Saves the active profile explicitly and displays feedback.
    pub fn explicit_save_profile(&mut self, cx: &mut Context<Self>) {
        self.save_active_profile();
        let name = self.profile_store.active_profile.clone();
        self.toast = Some((
            format!("Профиль «{}» успешно сохранён", name),
            false,
            Instant::now(),
        ));
        cx.notify();
    }

    /// Sends current active spatial configuration to all connected hardware asynchronously.
    pub fn apply_sync_async(&mut self, cx: &mut Context<Self>) {
        self.save_active_profile();
        let channels = self.board.channels.clone();
        let orgb = self.orgb_devices.clone();
        let eff = self.sync_effect;
        let col = self.sync_color;
        let br = self.sync_brightness;
        let sp = self.sync_speed;
        let sm = self.sync_smoothness;
        let dir = self.spatial_dir;
        let layout = self.case_layout.clone();
        let overrides = self.case_overrides.clone();
        self.run_async_write(
            move || {
                sync_engine::apply_unified_sync(
                    &channels,
                    &orgb,
                    eff,
                    col,
                    br,
                    sp,
                    sm,
                    dir,
                    layout,
                    overrides,
                )
            },
            cx,
        );
    }

    /// Maps normalized drag fraction (`0.0..=1.0`) directly onto the target slider state.
    pub fn apply_slider_frac(&mut self, kind: SliderKind, frac: f32) {
        let t = frac.clamp(0.0, 1.0);
        match kind {
            SliderKind::Hue => {
                let h = (t * 359.0).round() as u16;
                self.set_from_hsv(
                    h,
                    self.sync_saturation.max(15),
                    self.sync_brightness.max(20),
                );
            }
            SliderKind::Saturation => {
                self.set_from_hsv(
                    self.sync_hue,
                    (t * 100.0).round() as u8,
                    self.sync_brightness,
                );
            }
            SliderKind::Brightness => {
                self.set_from_hsv(
                    self.sync_hue,
                    self.sync_saturation,
                    (t * 100.0).round() as u8,
                );
            }
            SliderKind::Speed => {
                let sp = 10 + (t * 90.0).round() as u8;
                self.set_motion_params(sp, self.sync_smoothness);
            }
            SliderKind::Smoothness => {
                let sm = (t * 100.0).round() as u8;
                self.set_motion_params(self.sync_speed, sm);
            }
            SliderKind::Red => {
                let mut rgb = self.effective_color();
                rgb.r = (t * 255.0).round() as u8;
                self.set_from_rgb(rgb);
            }
            SliderKind::Green => {
                let mut rgb = self.effective_color();
                rgb.g = (t * 255.0).round() as u8;
                self.set_from_rgb(rgb);
            }
            SliderKind::Blue => {
                let mut rgb = self.effective_color();
                rgb.b = (t * 255.0).round() as u8;
                self.set_from_rgb(rgb);
            }
            SliderKind::NodeHue => {
                let ov = self.case_overrides.get_mut(self.selected_case_node);
                let h = (t * 359.0).round() as u16;
                ov.set_from_hsv(h, ov.saturation.max(15), ov.brightness.max(20));
                sync_engine::update_overrides(self.case_overrides.clone());
                self.save_active_profile();
            }
            SliderKind::NodeSaturation => {
                let ov = self.case_overrides.get_mut(self.selected_case_node);
                ov.set_from_hsv(ov.hue, (t * 100.0).round() as u8, ov.brightness);
                sync_engine::update_overrides(self.case_overrides.clone());
                self.save_active_profile();
            }
            SliderKind::NodeBrightness => {
                let ov = self.case_overrides.get_mut(self.selected_case_node);
                ov.set_from_hsv(ov.hue, ov.saturation, (t * 100.0).round() as u8);
                sync_engine::update_overrides(self.case_overrides.clone());
                self.save_active_profile();
            }
        }
    }

    /// Applies the selected component's individual override to hardware without blocking the UI thread.
    pub(crate) fn apply_selected_node_async(&mut self, cx: &mut Context<Self>) {
        self.save_active_profile();
        if self.busy {
            sync_engine::update_overrides(self.case_overrides.clone());
            return;
        }
        let target = self.selected_case_node;
        let channels = self.board.channels.clone();
        let orgb = self.orgb_devices.clone();
        let eff = self.sync_effect;
        let col = self.sync_color;
        let br = self.sync_brightness;
        let sp = self.sync_speed;
        let sm = self.sync_smoothness;
        let dir = self.spatial_dir;
        let layout = self.case_layout.clone();
        let overrides = self.case_overrides.clone();
        self.run_async_write(
            move || {
                sync_engine::apply_component_override(
                    target,
                    &channels,
                    &orgb,
                    eff,
                    col,
                    br,
                    sp,
                    sm,
                    dir,
                    layout,
                    overrides,
                )
            },
            cx,
        );
    }

    /// Refreshes autostart preferences when changed via tray menu.
    pub fn sync_system_prefs(&mut self, cx: &mut Context<Self>) {
        self.autostart_enabled = autostart::is_enabled();
        self.start_minimized = autostart::is_start_minimized();
        self.minimize_to_tray = autostart::is_minimize_to_tray();
        cx.notify();
    }

    /// Scans all HID & OpenRGB controllers on a background thread.
    pub fn refresh_async(&mut self, ok_msg: Option<&'static str>, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        self.busy = true;
        cx.notify();

        let bg = cx.background_executor().spawn(async move {
            let board = aura_usb::read_aura_board_state();
            let gpu = nvapi_gpu::read_gpu_state();
            let keris = keris_usb::read_keris_state();
            let (sys, orgb_devices) = system::collect_system_and_openrgb();
            FullSnapshot {
                board,
                gpu,
                keris,
                sys,
                orgb_devices,
            }
        });

        cx.spawn(async move |this, cx| {
            let snap = bg.await;
            let _ = this.update(cx, |app, cx| {
                app.apply_snapshot(snap);
                if let Some(msg) = ok_msg {
                    app.toast = Some((msg.to_owned(), false, Instant::now()));
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn apply_snapshot(&mut self, snap: FullSnapshot) {
        self.busy = false;
        self.board = snap.board;
        self.gpu = snap.gpu;
        self.keris = snap.keris;
        self.sys = snap.sys;
        self.orgb_devices = snap.orgb_devices;
        if self.selected_orgb_idx >= self.orgb_devices.len() {
            self.selected_orgb_idx = 0;
        }
    }

    /// Runs a hardware write closure on a background thread and refreshes discovery snapshot.
    pub fn run_async_write<F>(&mut self, work: F, cx: &mut Context<Self>)
    where
        F: FnOnce() -> Result<String, String> + Send + 'static,
    {
        if self.busy {
            return;
        }
        self.busy = true;
        cx.notify();

        let bg = cx.background_executor().spawn(async move {
            let res = work();
            let board = aura_usb::read_aura_board_state();
            let gpu = nvapi_gpu::read_gpu_state();
            let keris = keris_usb::read_keris_state();
            let (sys, orgb_devices) = system::collect_system_and_openrgb();
            (
                res,
                FullSnapshot {
                    board,
                    gpu,
                    keris,
                    sys,
                    orgb_devices,
                },
            )
        });

        cx.spawn(async move |this, cx| {
            let (res, snap) = bg.await;
            let _ = this.update(cx, |app, cx| {
                app.apply_snapshot(snap);
                app.toast = match res {
                    Ok(ok) => Some((ok, false, Instant::now())),
                    Err(err) => Some((err, true, Instant::now())),
                };
                cx.notify();
            });
        })
        .detach();
    }

    fn nav_item(
        &self,
        tab: StudioTab,
        id: &'static str,
        label: &'static str,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let active = self.tab == tab;
        div()
            .id(id)
            .w_full()
            .px_3()
            .py_2()
            .rounded_md()
            .border_1()
            .border_color(if active { c(ACCENT_PRIMARY) } else { c(BG_SIDEBAR) })
            .bg(if active { c(BG_CARD) } else { c(BG_SIDEBAR) })
            .flex()
            .flex_row()
            .items_center()
            .gap_2()
            .cursor_pointer()
            .hover(move |s| if active { s } else { s.bg(c(BG_HOVER)) })
            .on_click(cx.listener(move |this, _, _, cx| {
                this.tab = tab;
                cx.notify();
            }))
            .child(div().w(px(6.)).h(px(6.)).rounded_full().bg(if active {
                c(ACCENT_PRIMARY)
            } else {
                c(BORDER_STRONG)
            }))
            .child(
                div()
                    .text_sm()
                    .font_weight(if active {
                        FontWeight::SEMIBOLD
                    } else {
                        FontWeight::MEDIUM
                    })
                    .text_color(if active {
                        c(TEXT_PRIMARY)
                    } else {
                        c(TEXT_MUTED)
                    })
                    .child(label),
            )
    }

    fn status_row(&self, label: &str, ok: bool, detail: &str) -> impl IntoElement {
        let accent = if ok { ACCENT_OK } else { ACCENT_WARN };
        div()
            .flex()
            .flex_row()
            .justify_between()
            .items_center()
            .text_xs()
            .child(div().text_color(c(TEXT_MUTED)).child(label.to_owned()))
            .child(
                div()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(c(accent))
                    .child(detail.to_owned()),
            )
    }

    fn render_sidebar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let board_txt = if self.board.connected {
            format!("{} кан.", self.board.channels.len())
        } else {
            "Нет".to_owned()
        };
        let gpu_txt = if self.gpu.ready {
            format!("{} зоны", self.gpu.zone_count)
        } else {
            "Нет".to_owned()
        };
        let mouse_txt = if self.keris.ready {
            format!("{}%", self.keris.battery)
        } else {
            "Спит/Нет".to_owned()
        };
        let orgb_txt = if self.sys.openrgb_connected {
            format!("{} устр.", self.orgb_devices.len())
        } else {
            "Выкл".to_owned()
        };

        div()
            .w(px(264.))
            .flex_shrink_0()
            .h_full()
            .flex()
            .flex_col()
            .justify_between()
            .p_4()
            .bg(c(BG_SIDEBAR))
            .border_r_1()
            .border_color(c(BORDER_SUBTLE))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_4()
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_3()
                            .child(
                                div()
                                    .px_2()
                                    .py_1()
                                    .rounded_md()
                                    .bg(c(ACCENT_PRIMARY))
                                    .text_xs()
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(c(0xFFFFFF))
                                    .child("AURA"),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .child(
                                        div()
                                            .text_sm()
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(c(TEXT_PRIMARY))
                                            .child("ROG AURA STUDIO"),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(c(TEXT_MUTED))
                                            .child("Safe Rust + GPUI + OpenRGB"),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_2()
                            .p_3()
                            .rounded_lg()
                            .bg(c(BG_CARD))
                            .border_1()
                            .border_color(c(BORDER_SUBTLE))
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(c(TEXT_PRIMARY))
                                    .child("Подключённые шины RGB"),
                            )
                            .child(self.status_row("Плата (0B05:19AF)", self.board.connected, &board_txt))
                            .child(self.status_row("Видеокарта (NVAPI)", self.gpu.ready, &gpu_txt))
                            .child(self.status_row("Мышь (ROG Keris)", self.keris.ready, &mouse_txt))
                            .child(self.status_row("OpenRGB (ОЗУ DDR5)", self.sys.openrgb_connected, &orgb_txt))
                            .child(progress_bar(
                                214.0,
                                if self.board.connected || self.gpu.ready || self.sys.openrgb_connected {
                                    1.0
                                } else {
                                    0.15
                                },
                                self.sync_color.to_u32(),
                            )),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(self.nav_item(
                                StudioTab::SyncAll,
                                "tab_sync",
                                "Aura Sync (Все устройства)",
                                cx,
                            ))
                            .child(self.nav_item(
                                StudioTab::Motherboard,
                                "tab_mb",
                                "Материнская плата и ARGB",
                                cx,
                            ))
                            .child(self.nav_item(
                                StudioTab::OpenRgb,
                                "tab_orgb",
                                "Видеокарта / ОЗУ / OpenRGB",
                                cx,
                            ))
                            .child(self.nav_item(
                                StudioTab::Mouse,
                                "tab_mouse",
                                "Мышь ROG Keris",
                                cx,
                            ))
                            .child(self.nav_item(
                                StudioTab::System,
                                "tab_sys",
                                "Автозапуск и трей",
                                cx,
                            )),
                    ),
            )
            .child(
                div()
                    .id("refresh_devices_btn")
                    .w_full()
                    .py_2()
                    .rounded_md()
                    .border_1()
                    .border_color(c(BORDER_SUBTLE))
                    .bg(c(BG_CONTROL))
                    .flex()
                    .justify_center()
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(c(TEXT_PRIMARY))
                    .cursor_pointer()
                    .hover(|s| s.bg(c(BG_HOVER)).border_color(c(ACCENT_INFO)))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.refresh_async(Some("Список устройств обновлён"), cx);
                    }))
                    .child(if self.busy {
                        "Сканирование..."
                    } else {
                        "Обновить устройства"
                    }),
            )
    }
}

impl Render for AuraStudioApp {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let Some((_, _, at)) = &self.toast {
            if at.elapsed() > Duration::from_secs(4) {
                self.toast = None;
            }
        }

        let heading = match self.tab {
            StudioTab::SyncAll => "Aura Sync — единое управление ПК",
            StudioTab::Motherboard => "Материнская плата и разъёмы ARGB",
            StudioTab::OpenRgb => "Видеокарта, ОЗУ и устройства OpenRGB",
            StudioTab::Mouse => "Подсветка мыши ROG Keris",
            StudioTab::System => "Автозапуск и системный трей",
        };

        div()
            .flex()
            .flex_row()
            .size_full()
            .bg(c(BG_WINDOW))
            .text_color(c(TEXT_PRIMARY))
            .child(self.render_sidebar(cx))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .flex()
                    .flex_col()
                    .p_6()
                    .gap_4()
                    .overflow_hidden()
                    .child(
                        div()
                            .w_full()
                            .min_w_0()
                            .flex()
                            .flex_row()
                            .flex_wrap()
                            .justify_between()
                            .items_center()
                            .gap_3()
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .flex_col()
                                    .gap(px(3.))
                                    .child(
                                        div()
                                            .text_xl()
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(c(TEXT_PRIMARY))
                                            .child(heading),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(c(TEXT_MUTED))
                                            .child(format!(
                                                "{}  •  {}  •  {}",
                                                self.sys.motherboard_name,
                                                self.sys.gpu_name,
                                                self.sys.ram_summary
                                            )),
                                    ),
                            )
                            .when(self.busy, |d| d.child(busy_pill())),
                    )
                    .when_some(self.toast.as_ref(), |d, (msg, is_err, _)| {
                        let accent = if *is_err { ACCENT_PRIMARY } else { ACCENT_OK };
                        d.child(status_banner("studio_toast", msg, accent))
                    })
                    .child(
                        div()
                            .id("studio_scroll")
                            .flex_1()
                            .w_full()
                            .min_w_0()
                            .overflow_y_scroll()
                            .flex()
                            .flex_col()
                            .gap_4()
                            .child(match self.tab {
                                StudioTab::SyncAll => self.render_sync_all(cx).into_any_element(),
                                StudioTab::Motherboard => {
                                    self.render_motherboard(cx).into_any_element()
                                }
                                StudioTab::OpenRgb => self.render_openrgb(cx).into_any_element(),
                                StudioTab::Mouse => self.render_mouse(cx).into_any_element(),
                                StudioTab::System => self.render_system(cx).into_any_element(),
                            }),
                    ),
            )
    }
}
