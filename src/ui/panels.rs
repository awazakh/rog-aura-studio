//! Aura Sync, Motherboard ARGB HID, and ROG Keris panels for [`AuraStudioApp`].

use gpui::{
    canvas, div, prelude::*, px, relative, Bounds, Context, Div, DragMoveEvent, FontWeight,
    MouseButton, MouseDownEvent, Pixels,
};

use rog_aura_core::backends::{aura_usb, keris_usb, system};
use rog_aura_core::model::{RgbColor, UnifiedEffect, PRESET_SWATCHES};

use crate::ui::app::{AuraStudioApp, SliderDrag, SliderDragGhost, SliderKind};
use crate::ui::theme::{
    c, ACCENT_OK, ACCENT_PRIMARY, ACCENT_WARN, BG_CARD, BG_CONTROL, BG_HOVER, BORDER_STRONG,
    BORDER_SUBTLE, TEXT_MUTED, TEXT_PRIMARY,
};
use crate::ui::widgets::{card, choice_chip, primary_button, section_header, secondary_button};

fn frac_from_mouse_x(mouse_x: Pixels, bounds: Bounds<Pixels>) -> f32 {
    let w: f32 = bounds.size.width.into();
    if w <= 1.0 {
        return 0.0;
    }
    let dx: f32 = (mouse_x - bounds.origin.x).into();
    (dx / w).clamp(0.0, 1.0)
}

impl AuraStudioApp {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn render_round_slider(
        &self,
        prefix: &'static str,
        kind: SliderKind,
        label: String,
        frac: f32,
        fill_color: u32,
        thumb_color: u32,
        track_w: f32,
        rainbow_hue: bool,
        sat_grad_hue: Option<u16>,
        cx: &mut Context<Self>,
    ) -> Div {
        let clamped = frac.clamp(0.0, 1.0);
        let bounds_cell = self.slider_bounds[kind as usize].clone();
        let bounds_pre = bounds_cell.clone();
        let bounds_click = bounds_cell.clone();
        let measured_w: f32 = bounds_cell.get().size.width.into();
        let eff_w = if measured_w > 32.0 { measured_w } else { track_w };
        let thumb_left = (clamped * (eff_w - 16.0)).clamp(0.0, (eff_w - 16.0).max(0.0));

        let track_inner = if rainbow_hue {
            div()
                .w_full()
                .h(px(8.))
                .rounded_full()
                .overflow_hidden()
                .border_1()
                .border_color(c(BORDER_STRONG))
                .flex()
                .flex_row()
                .children((0u16..36).map(|step| {
                    let seg = RgbColor::from_hsv(step * 10, 100, 100);
                    div().flex_1().h_full().bg(c(seg.to_u32()))
                }))
        } else if let Some(hue) = sat_grad_hue {
            div()
                .w_full()
                .h(px(8.))
                .rounded_full()
                .overflow_hidden()
                .border_1()
                .border_color(c(BORDER_SUBTLE))
                .flex()
                .flex_row()
                .children((0u8..=10).map(|step| {
                    let seg = RgbColor::from_hsv(hue, step * 10, 100);
                    div().flex_1().h_full().bg(c(seg.to_u32()))
                }))
        } else {
            div()
                .w_full()
                .h(px(8.))
                .rounded_full()
                .overflow_hidden()
                .bg(c(BG_CONTROL))
                .border_1()
                .border_color(c(BORDER_SUBTLE))
                .child(div().h_full().w(relative(clamped)).bg(c(fill_color)))
        };

        let slider = div()
            .id((prefix, 800 + kind as u64))
            .relative()
            .flex_1()
            .min_w(px(140.))
            .max_w(px(460.))
            .h(px(22.))
            .flex()
            .items_center()
            .cursor_pointer()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, ev: &MouseDownEvent, _, cx| {
                    let f = frac_from_mouse_x(ev.position.x, bounds_click.get());
                    this.apply_slider_frac(kind, f);
                    cx.notify();
                }),
            )
            .on_drag(SliderDrag(kind), |_, _, _, cx| cx.new(|_| SliderDragGhost))
            .on_drag_move::<SliderDrag>(cx.listener(
                move |this, ev: &DragMoveEvent<SliderDrag>, _, cx| {
                    if ev.drag(cx).0 == kind {
                        let f = frac_from_mouse_x(ev.event.position.x, ev.bounds);
                        this.apply_slider_frac(kind, f);
                        cx.notify();
                    }
                },
            ))
            .child(track_inner)
            .child(
                canvas(move |bounds, _, _| bounds_pre.set(bounds), |_, _, _, _| {})
                    .size_full()
                    .absolute(),
            )
            .child(
                div()
                    .absolute()
                    .left(px(thumb_left))
                    .top(px(3.))
                    .w(px(16.))
                    .h(px(16.))
                    .rounded_full()
                    .bg(c(thumb_color))
                    .border_2()
                    .border_color(c(0xFFFFFF)),
            );

        div()
            .w_full()
            .min_w_0()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap_3()
            .child(
                div()
                    .w(px(136.))
                    .flex_shrink_0()
                    .text_xs()
                    .text_color(c(TEXT_MUTED))
                    .child(label),
            )
            .child(slider)
    }

    pub(crate) fn render_palette_and_brightness(
        &mut self,
        prefix: &'static str,
        cx: &mut Context<Self>,
    ) -> Div {
        let eff_rgb = self.effective_color();
        let hue = self.sync_hue;
        let sat = self.sync_saturation;
        let br = self.sync_brightness;
        let speed = self.sync_speed;
        let smooth = self.sync_smoothness;
        let track_w = 340.0;

        div()
            .w_full()
            .min_w_0()
            .flex()
            .flex_col()
            .gap_3()
            .child(
                div()
                    .w_full()
                    .min_w_0()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .gap_2()
                    .children(UnifiedEffect::ALL.into_iter().enumerate().map(|(i, (eff, lbl))| {
                        choice_chip(
                            (prefix, u64::from(i as u32)),
                            lbl,
                            self.sync_effect == eff,
                            ACCENT_PRIMARY,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.sync_effect = eff;
                            this.save_active_profile();
                            cx.notify();
                        }))
                    })),
            )
            .child(
                div()
                    .w_full()
                    .min_w_0()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .flex_wrap()
                    .gap_3()
                    .p_3()
                    .rounded_md()
                    .bg(c(BG_CONTROL))
                    .border_1()
                    .border_color(c(BORDER_SUBTLE))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(210.))
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_3()
                            .child(
                                div()
                                    .w(px(38.))
                                    .h(px(38.))
                                    .flex_shrink_0()
                                    .rounded_full()
                                    .bg(c(eff_rgb.to_u32()))
                                    .border_2()
                                    .border_color(c(BORDER_STRONG)),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .flex_col()
                                    .gap(px(2.))
                                    .child(
                                        div()
                                            .text_sm()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(c(TEXT_PRIMARY))
                                            .child(format!(
                                                "{}  •  RGB({}, {}, {})",
                                                eff_rgb.to_hex(),
                                                eff_rgb.r,
                                                eff_rgb.g,
                                                eff_rgb.b
                                            )),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(c(TEXT_MUTED))
                                            .child(format!(
                                                "Тон: {hue}° • Насыщ: {sat}% • Ярк: {br}% • Скор: {speed}% • Плавн: {smooth}%"
                                            )),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .flex_wrap()
                            .items_center()
                            .gap_2()
                            .child(div().text_xs().text_color(c(TEXT_MUTED)).child("Быстрые:"))
                            .children(PRESET_SWATCHES.into_iter().enumerate().map(|(i, (rgb_arr, _))| {
                                let col = RgbColor::new(rgb_arr[0], rgb_arr[1], rgb_arr[2]);
                                let cur = eff_rgb == col;
                                div()
                                    .id((prefix, 100 + i as u64))
                                    .w(px(22.))
                                    .h(px(22.))
                                    .rounded_full()
                                    .bg(c(col.to_u32()))
                                    .border_2()
                                    .border_color(if cur { c(0xFFFFFF) } else { c(BORDER_STRONG) })
                                    .cursor_pointer()
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        let (h, s, v) = col.to_hsv();
                                        this.set_from_hsv(h, s, v.max(100));
                                        cx.notify();
                                    }))
                            })),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(self.render_round_slider(
                        prefix,
                        SliderKind::Hue,
                        format!("Оттенок: {hue}°"),
                        f32::from(hue) / 359.0,
                        self.sync_color.to_u32(),
                        RgbColor::from_hsv(hue, 100, 100).to_u32(),
                        track_w,
                        true,
                        None,
                        cx,
                    ))
                    .child(self.render_round_slider(
                        prefix,
                        SliderKind::Saturation,
                        format!("Насыщенность: {sat}%"),
                        f32::from(sat) / 100.0,
                        self.sync_color.to_u32(),
                        self.sync_color.to_u32(),
                        track_w,
                        false,
                        Some(hue),
                        cx,
                    ))
                    .child(self.render_round_slider(
                        prefix,
                        SliderKind::Brightness,
                        format!("Яркость: {br}%"),
                        f32::from(br) / 100.0,
                        eff_rgb.to_u32(),
                        eff_rgb.to_u32(),
                        track_w,
                        false,
                        None,
                        cx,
                    ))
                    .child(self.render_round_slider(
                        prefix,
                        SliderKind::Speed,
                        format!("Скорость: {speed}%"),
                        f32::from(speed.saturating_sub(10)) / 90.0,
                        ACCENT_PRIMARY,
                        ACCENT_PRIMARY,
                        track_w,
                        false,
                        None,
                        cx,
                    ))
                    .child(self.render_round_slider(
                        prefix,
                        SliderKind::Smoothness,
                        format!("Плавность: {smooth}%"),
                        f32::from(smooth) / 100.0,
                        0x06B6D4,
                        0x06B6D4,
                        track_w,
                        false,
                        None,
                        cx,
                    ))
                    .child(self.render_round_slider(
                        prefix,
                        SliderKind::Red,
                        format!("Красный R: {}", eff_rgb.r),
                        f32::from(eff_rgb.r) / 255.0,
                        0xFF2828,
                        0xFF2828,
                        track_w,
                        false,
                        None,
                        cx,
                    ))
                    .child(self.render_round_slider(
                        prefix,
                        SliderKind::Green,
                        format!("Зелёный G: {}", eff_rgb.g),
                        f32::from(eff_rgb.g) / 255.0,
                        0x22FF44,
                        0x22FF44,
                        track_w,
                        false,
                        None,
                        cx,
                    ))
                    .child(self.render_round_slider(
                        prefix,
                        SliderKind::Blue,
                        format!("Синий B: {}", eff_rgb.b),
                        f32::from(eff_rgb.b) / 255.0,
                        0x3070FF,
                        0x3070FF,
                        track_w,
                        false,
                        None,
                        cx,
                    )),
            )
    }

    /// Renders the profile management card with active indicator, switcher chips, save, new, and delete actions.
    pub(crate) fn render_profiles_card(&self, cx: &mut Context<Self>) -> Div {
        let active_name = self.profile_store.active_profile.clone();
        let can_delete = self.profile_store.profiles.len() > 1;

        card()
            .child(section_header(
                "Профили подсветки",
                "Быстрое переключение пресетов и автозагрузка активного профиля при перезагрузке ПК",
                ACCENT_PRIMARY,
            ))
            .child(
                div()
                    .w_full()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap_3()
                    .child({
                        let mut row = div().flex().flex_row().flex_wrap().items_center().gap_2();
                        for (i, prof) in self.profile_store.profiles.iter().enumerate() {
                            let is_active = prof.name == active_name;
                            let name = prof.name.clone();
                            let name_click = name.clone();
                            let bg_color = if is_active { c(BG_CONTROL) } else { c(BG_CARD) };
                            let border_color = if is_active { c(ACCENT_PRIMARY) } else { c(BORDER_SUBTLE) };
                            let text_color = if is_active { c(TEXT_PRIMARY) } else { c(TEXT_MUTED) };

                            row = row.child(
                                div()
                                    .id(("prof_btn", i as u64))
                                    .px_3()
                                    .py_1()
                                    .rounded_md()
                                    .border_1()
                                    .border_color(border_color)
                                    .bg(bg_color)
                                    .cursor_pointer()
                                    .hover(|s| s.bg(c(BG_HOVER)))
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap_2()
                                    .child(
                                        div()
                                            .w(px(8.0))
                                            .h(px(8.0))
                                            .rounded_full()
                                            .bg(if is_active { c(ACCENT_PRIMARY) } else { c(BORDER_SUBTLE) }),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(13.0))
                                            .font_weight(if is_active { FontWeight::SEMIBOLD } else { FontWeight::NORMAL })
                                            .text_color(text_color)
                                            .child(name),
                                    )
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.switch_profile(&name_click, cx);
                                    })),
                            );
                        }
                        row
                    })
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_2()
                            .child(
                                secondary_button("prof_save", "💾 Сохранить", !self.busy)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.explicit_save_profile(cx);
                                    })),
                            )
                            .child(
                                secondary_button("prof_new", "➕ Новый", !self.busy)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.create_new_profile_from_current(cx);
                                    })),
                            )
                            .child(
                                secondary_button("prof_delete", "🗑 Удалить", !self.busy && can_delete)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.delete_active_profile(cx);
                                    })),
                            ),
                    ),
            )
    }

    /// Unified Aura Sync page applying spatial 2D lighting across Motherboard HID, GPU, RAM, and Mouse.
    pub fn render_sync_all(&mut self, cx: &mut Context<Self>) -> Div {
        div()
            .w_full()
            .min_w_0()
            .flex()
            .flex_col()
            .gap_4()
            .child(self.render_profiles_card(cx))
            .child(self.render_case_canvas(cx))
            .child(
                card()
                    .child(section_header(
                        "Синхронный эффект для всех устройств",
                        "20 пространственных режимов (Волна, Комета, Дождь, Пламя, Змейка, Телепорт и др.) по 2D-карте ПК",
                        ACCENT_PRIMARY,
                    ))
                    .child(self.render_palette_and_brightness("sync", cx))
                    .child(
                        primary_button("apply_sync_all", "Синхронизировать все устройства", !self.busy)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.apply_sync_async(cx);
                            })),
                    ),
            )
            .child(
                card()
                    .child(section_header(
                        "Статус конфликтующих служб",
                        "ASUS LightingService и SONiXDDRService (Kingston AURA DRAM) могут перебивать подсветку и шину SMBus",
                        if self.sys.lighting_service_running {
                            ACCENT_WARN
                        } else {
                            ACCENT_OK
                        },
                    ))
                    .child(
                        div()
                            .w_full()
                            .min_w_0()
                            .flex()
                            .flex_row()
                            .flex_wrap()
                            .items_center()
                            .justify_between()
                            .gap_3()
                            .child(
                                div()
                                    .flex_1()
                                    .min_w(px(220.))
                                    .text_xs()
                                    .text_color(c(TEXT_MUTED))
                                    .child(if self.sys.lighting_service_running {
                                        "Обнаружена активная служба Armoury Crate (LightingService или SONiXDDRService от Kingston AURA DRAM Component). Нажмите кнопку справа — она запросит права администратора (UAC), остановит и отключит все конфликтующие процессы ASUS / SONiX."
                                    } else {
                                        "Конфликтующие службы ASUS LightingService / SONiXDDRService отключены."
                                    }),
                            )
                            .child(
                                primary_button(
                                    "disable_asus_svcs_sync",
                                    "Отключить службы (Админ)",
                                    !self.busy,
                                )
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.run_async_write(
                                        || {
                                            system::disable_conflicting_services_admin()?;
                                            Ok("Конфликтующие службы ASUS / SONiX остановлены и отключены".to_owned())
                                        },
                                        cx,
                                    );
                                })),
                            ),
                    ),
            )
    }

    /// Direct ASUS Aura USB (`0B05:19AF`) Motherboard & ARGB Gen2 headers panel.
    pub fn render_motherboard(&mut self, cx: &mut Context<Self>) -> Div {
        let fw_text = if self.board.connected {
            format!("Прошивка: {}  •  HID 0B05:19AF", self.board.firmware)
        } else {
            self.board
                .error
                .clone()
                .unwrap_or_else(|| "Контроллер не найден".to_owned())
        };

        card()
            .child(section_header(
                self.sys.motherboard_name.clone(),
                &fw_text,
                if self.board.connected {
                    ACCENT_OK
                } else {
                    ACCENT_WARN
                },
            ))
            .child(self.render_palette_and_brightness("mb", cx))
            .child(
                primary_button("mb_apply_all", "Применить на всю плату и ARGB", !self.busy).on_click(
                    cx.listener(|this, _, _, cx| {
                        let channels = this.board.channels.clone();
                        let eff = this.sync_effect;
                        let col = this.sync_color;
                        let br = this.sync_brightness;
                        this.run_async_write(
                            move || {
                                aura_usb::apply_all_board_channels(&channels, eff, col, br)?;
                                Ok("Подсветка платы и ARGB разъёмов обновлена".to_owned())
                            },
                            cx,
                        );
                    }),
                ),
            )
            .children(self.board.channels.iter().map(|ch| {
                let ch_clone = ch.clone();
                let cid = ch.channel_id;
                let ech = ch.effect_channel;
                let leds = ch.led_count;
                div()
                    .w_full()
                    .min_w_0()
                    .p_3()
                    .rounded_md()
                    .bg(c(BG_CONTROL))
                    .border_1()
                    .border_color(c(BORDER_SUBTLE))
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .justify_between()
                    .items_center()
                    .gap_3()
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(200.))
                            .flex()
                            .flex_col()
                            .gap(px(2.))
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(c(TEXT_PRIMARY))
                                    .child(ch.name.clone()),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(c(TEXT_MUTED))
                                    .child(format!("Канал 0x{cid:02X} (эффект #{ech})  •  LED: {leds} / max {}", ch.max_leds)),
                            ),
                    )
                    .child(
                        primary_button(("mb_ch", u64::from(cid)), "Задать этот канал", !self.busy)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                let target = ch_clone.clone();
                                let eff = this.sync_effect;
                                let col = this.sync_color;
                                let br = this.sync_brightness;
                                this.run_async_write(
                                    move || {
                                        aura_usb::apply_channel(&target, eff, col, br)?;
                                        Ok(format!("Канал 0x{cid:02X} обновлён"))
                                    },
                                    cx,
                                );
                            })),
                    )
            }))
    }

    /// Direct ROG Keris Wireless AimPoint mouse lighting panel.
    pub fn render_mouse(&mut self, cx: &mut Context<Self>) -> Div {
        let sub = if self.keris.ready {
            format!(
                "Подключено ({})  •  Заряд батареи: {}%",
                self.keris.transport, self.keris.battery
            )
        } else {
            self.keris
                .error
                .clone()
                .unwrap_or_else(|| "Мышь не обнаружена".to_owned())
        };

        card()
            .child(section_header(
                "ASUS ROG Keris Wireless AimPoint",
                &sub,
                if self.keris.ready {
                    ACCENT_OK
                } else {
                    ACCENT_WARN
                },
            ))
            .child(self.render_palette_and_brightness("mouse", cx))
            .child(
                primary_button("mouse_apply", "Применить на мышь", !self.busy).on_click(
                    cx.listener(|this, _, _, cx| {
                        let eff = this.sync_effect;
                        let col = this.sync_color;
                        let br = this.sync_brightness;
                        this.run_async_write(
                            move || {
                                keris_usb::apply_keris_lighting(eff, col, br)?;
                                Ok("Подсветка ROG Keris обновлена".to_owned())
                            },
                            cx,
                        );
                    }),
                ),
            )
    }
}
