//! Interactive 2D PC case layout canvas showing real-time spatial glow & draggable component nodes.

use gpui::{
    canvas, div, prelude::*, px, relative, Bounds, Context, Div, DragMoveEvent, FontWeight,
    MouseButton, Pixels, Render, Window,
};

use rog_aura_core::backends::sync_engine;
use rog_aura_core::model::{
    eval_spatial_color, CaseLayout, CaseNode, CaseNodeKind, DeviceSyncMode, RgbColor,
    SpatialDirection, UnifiedEffect, PRESET_SWATCHES,
};

use crate::ui::app::{AuraStudioApp, SliderKind};
use crate::ui::theme::{
    c, ACCENT_INFO, ACCENT_OK, ACCENT_PRIMARY, BG_CARD, BG_CONTROL, BG_WINDOW, BORDER_STRONG,
    BORDER_SUBTLE, TEXT_MUTED, TEXT_PRIMARY,
};
use crate::ui::widgets::{card, choice_chip, primary_button, section_header, small_step_btn};

const CANVAS_W: f32 = 620.0;
const CANVAS_H: f32 = 276.0;

#[derive(Clone, Copy, PartialEq, Eq)]
struct CaseNodeDrag(usize);

struct CaseNodeGhost;

impl Render for CaseNodeGhost {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

fn clamp_pos(pos: Pixels, origin: Pixels, size: Pixels, min_v: f32, max_v: f32) -> f32 {
    let total: f32 = size.into();
    if total <= 1.0 {
        return 0.5;
    }
    let delta: f32 = (pos - origin).into();
    (delta / total).clamp(min_v, max_v)
}

fn node_box_size(kind: CaseNodeKind, scale: f32) -> (f32, f32) {
    let (bw, bh) = match kind {
        CaseNodeKind::TopArgb | CaseNodeKind::BottomArgb => (154.0, 34.0),
        CaseNodeKind::FrontArgb => (100.0, 78.0),
        CaseNodeKind::Motherboard => (112.0, 70.0),
        CaseNodeKind::Ram => (98.0, 56.0),
        CaseNodeKind::Gpu => (150.0, 38.0),
        CaseNodeKind::Mouse => (86.0, 46.0),
    };
    ((bw * scale).round(), bh)
}

impl AuraStudioApp {
    fn render_case_node(
        &self,
        idx: usize,
        node: CaseNode,
        bounds_ref: Bounds<Pixels>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let measured_w: f32 = bounds_ref.size.width.into();
        let cw = if measured_w > 120.0 {
            measured_w
        } else {
            CANVAS_W
        };
        let scale = (cw / CANVAS_W).clamp(0.72, 1.15);
        let (nw, nh) = node_box_size(node.kind, scale);
        let left = (node.x * cw - nw * 0.5).clamp(4.0, (cw - nw - 4.0).max(4.0));
        let top = (node.y * CANVAS_H - nh * 0.5).clamp(4.0, (CANVAS_H - nh - 4.0).max(4.0));

        let ov = self.case_overrides.get(node.kind);
        let (n_eff, n_col, n_br) = self.case_overrides.resolve_params(
            node.kind,
            self.sync_effect,
            self.sync_color,
            self.sync_brightness,
        );
        let n_phase = self.preview_phases[node.kind.index()];

        let samples: Vec<u32> = (0..5)
            .map(|i| {
                let frac = (i as f32 / 4.0) - 0.5;
                let sx = (node.x + frac * node.span_x).clamp(0.0, 1.0);
                let sy = (node.y + frac * node.span_y).clamp(0.0, 1.0);
                let (col, br, is_off, _) = eval_spatial_color(
                    n_eff,
                    n_col,
                    n_br,
                    n_phase,
                    self.sync_smoothness,
                    self.spatial_dir,
                    sx,
                    sy,
                );
                if is_off {
                    0x1E222D
                } else {
                    col.scaled(br.max(18)).to_u32()
                }
            })
            .collect();
        let center_rgb = samples[2];
        let is_vertical = matches!(node.kind, CaseNodeKind::FrontArgb | CaseNodeKind::Motherboard);
        let is_selected = self.selected_case_node == node.kind;
        let is_node_off = ov.mode == DeviceSyncMode::Off || n_eff == UnifiedEffect::Off || n_br == 0;
        let border_col = if is_selected {
            0xFFFFFF
        } else if is_node_off {
            BORDER_STRONG
        } else {
            center_rgb
        };
        let node_kind = node.kind;
        let title_str = match ov.mode {
            DeviceSyncMode::Off => format!("{} • выкл", node.label()),
            DeviceSyncMode::Custom => format!("{} • свой", node.label()),
            DeviceSyncMode::FollowSync => node.label().to_owned(),
        };

        div()
            .id(("case_node", idx as u64))
            .absolute()
            .left(px(left))
            .top(px(top))
            .w(px(nw))
            .h(px(nh))
            .px_2()
            .py(px(3.))
            .rounded_md()
            .overflow_hidden()
            .bg(c(BG_CARD))
            .border_2()
            .border_color(c(border_col))
            .cursor_pointer()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, _, cx| {
                    this.selected_case_node = node_kind;
                    cx.notify();
                }),
            )
            .on_drag(CaseNodeDrag(idx), |_, _, _, cx| cx.new(|_| CaseNodeGhost))
            .flex()
            .flex_col()
            .justify_between()
            .items_center()
            .child(
                div()
                    .text_xs()
                    .whitespace_nowrap()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(if is_node_off {
                        c(TEXT_MUTED)
                    } else {
                        c(TEXT_PRIMARY)
                    })
                    .child(title_str),
            )
            .child(
                div()
                    .flex()
                    .when(is_vertical, |d| d.flex_col())
                    .when(!is_vertical, |d| d.flex_row())
                    .gap(px(if is_vertical { 2. } else { 3. }))
                    .items_center()
                    .justify_center()
                    .children(samples.into_iter().map(|sc| {
                        let dot_color = RgbColor::new(
                            ((sc >> 16) & 0xFF) as u8,
                            ((sc >> 8) & 0xFF) as u8,
                            (sc & 0xFF) as u8,
                        );
                        div()
                            .w(px(if is_vertical { 14. } else { 11. }))
                            .h(px(if is_vertical { 4. } else { 5. }))
                            .rounded_full()
                            .bg(c(dot_color.to_u32()))
                    })),
            )
    }

    /// Renders interactive 2D PC chassis diagram with live effect preview & draggable component layout.
    pub fn render_case_canvas(&mut self, cx: &mut Context<Self>) -> Div {
        let bounds_pre = self.canvas_bounds.clone();
        let bounds_cur = self.canvas_bounds.get();

        let case_box = div()
            .id("pc_case_2d_canvas")
            .relative()
            .w_full()
            .max_w(px(820.))
            .h(px(CANVAS_H))
            .rounded_lg()
            .bg(c(BG_WINDOW))
            .border_1()
            .border_color(c(BORDER_STRONG))
            .overflow_hidden()
            .on_drag_move::<CaseNodeDrag>(cx.listener(
                |this, ev: &DragMoveEvent<CaseNodeDrag>, _, cx| {
                    let idx = ev.drag(cx).0;
                    if idx < this.case_layout.nodes.len() {
                        let nx = clamp_pos(
                            ev.event.position.x,
                            ev.bounds.origin.x,
                            ev.bounds.size.width,
                            0.07,
                            0.93,
                        );
                        let ny = clamp_pos(
                            ev.event.position.y,
                            ev.bounds.origin.y,
                            ev.bounds.size.height,
                            0.08,
                            0.92,
                        );
                        this.case_layout.nodes[idx].x = nx;
                        this.case_layout.nodes[idx].y = ny;
                        this.save_active_profile();
                        sync_engine::update_layout(this.case_layout.clone(), this.spatial_dir);
                        cx.notify();
                    }
                },
            ))
            // ATX Chassis internal silhouette
            .child(
                div()
                    .absolute()
                    .left(px(14.))
                    .top(px(12.))
                    .w(relative(0.775))
                    .h(px(252.))
                    .rounded_md()
                    .border_1()
                    .border_color(c(BORDER_SUBTLE))
                    .bg(c(BG_CONTROL)),
            )
            // Desk / mouse pad silhouette on right
            .child(
                div()
                    .absolute()
                    .right(px(12.))
                    .top(px(12.))
                    .w(relative(0.165))
                    .h(px(252.))
                    .rounded_md()
                    .border_1()
                    .border_color(c(BORDER_SUBTLE))
                    .flex()
                    .justify_center()
                    .pt_2()
                    .child(
                        div()
                            .text_xs()
                            .text_color(c(TEXT_MUTED))
                            .child("Стол"),
                    ),
            )
            // PSU shroud divider inside bottom of case
            .child(
                div()
                    .absolute()
                    .left(px(14.))
                    .top(px(208.))
                    .w(relative(0.775))
                    .h(px(1.))
                    .bg(c(BORDER_SUBTLE)),
            )
            .child(
                canvas(move |b, _, _| bounds_pre.set(b), |_, _, _, _| {})
                    .size_full()
                    .absolute(),
            )
            .children(
                self.case_layout
                    .nodes
                    .iter()
                    .copied()
                    .enumerate()
                    .map(|(idx, node)| self.render_case_node(idx, node, bounds_cur, cx)),
            );

        let sel_kind = self.selected_case_node;
        let sel_ov = self.case_overrides.get(sel_kind);
        let sel_rgb = sel_ov.color().scaled(sel_ov.brightness);
        let inspector = div()
            .w_full()
            .min_w_0()
            .p_3()
            .rounded_md()
            .bg(c(BG_CONTROL))
            .border_1()
            .border_color(c(BORDER_SUBTLE))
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
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .text_xs()
                            .text_color(c(TEXT_MUTED))
                            .child("Устройство:"),
                    )
                    .children(CaseNodeKind::ALL.into_iter().enumerate().map(|(i, k)| {
                        let k_ov = self.case_overrides.get(k);
                        let chip_lbl = match k_ov.mode {
                            DeviceSyncMode::FollowSync => k.default_label().to_owned(),
                            DeviceSyncMode::Custom => format!("{} (свой)", k.default_label()),
                            DeviceSyncMode::Off => format!("{} (выкл)", k.default_label()),
                        };
                        choice_chip(
                            ("case_pick", i as u64),
                            chip_lbl,
                            sel_kind == k,
                            ACCENT_INFO,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.selected_case_node = k;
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
                    .flex_wrap()
                    .items_center()
                    .justify_between()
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
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(c(TEXT_PRIMARY))
                                    .child(format!("Настройка: {}", sel_kind.default_label())),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(c(TEXT_MUTED))
                                    .child(match sel_ov.mode {
                                        DeviceSyncMode::FollowSync => {
                                            "Следует за общим режимом Aura Sync и координатами на карте".to_owned()
                                        }
                                        DeviceSyncMode::Custom => format!(
                                            "Свой режим: {} • {} • Ярк: {}%",
                                            sel_ov.effect.label_ru(),
                                            sel_rgb.to_hex(),
                                            sel_ov.brightness
                                        ),
                                        DeviceSyncMode::Off => {
                                            "Подсветка этого компонента принудительно отключена".to_owned()
                                        }
                                    }),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .flex_wrap()
                            .items_center()
                            .gap_2()
                            .child(
                                choice_chip(
                                    "ov_mode_sync",
                                    "Как у Aura Sync",
                                    sel_ov.mode == DeviceSyncMode::FollowSync,
                                    ACCENT_OK,
                                )
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.case_overrides.get_mut(sel_kind).mode =
                                        DeviceSyncMode::FollowSync;
                                    this.apply_selected_node_async(cx);
                                    cx.notify();
                                })),
                            )
                            .child(
                                choice_chip(
                                    "ov_mode_custom",
                                    "Свой режим и цвет",
                                    sel_ov.mode == DeviceSyncMode::Custom,
                                    ACCENT_PRIMARY,
                                )
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.case_overrides.get_mut(sel_kind).mode =
                                        DeviceSyncMode::Custom;
                                    sync_engine::update_overrides(this.case_overrides.clone());
                                    cx.notify();
                                })),
                            )
                            .child(
                                choice_chip(
                                    "ov_mode_off",
                                    "Выключить",
                                    sel_ov.mode == DeviceSyncMode::Off,
                                    BORDER_STRONG,
                                )
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.case_overrides.get_mut(sel_kind).mode = DeviceSyncMode::Off;
                                    this.apply_selected_node_async(cx);
                                    cx.notify();
                                })),
                            )
                            .child(
                                primary_button(
                                    "ov_apply_btn",
                                    "Применить к устройству",
                                    !self.busy,
                                )
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.apply_selected_node_async(cx);
                                })),
                            ),
                    ),
            )
            .when(sel_ov.mode == DeviceSyncMode::Custom, |d| {
                d.child(
                    div()
                        .w_full()
                        .min_w_0()
                        .flex()
                        .flex_row()
                        .flex_wrap()
                        .gap_1()
                        .children(UnifiedEffect::ALL.into_iter().enumerate().map(|(i, (eff, lbl))| {
                            choice_chip(
                                ("ov_eff", i as u64),
                                lbl,
                                sel_ov.effect == eff,
                                ACCENT_PRIMARY,
                            )
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.case_overrides.get_mut(sel_kind).effect = eff;
                                sync_engine::update_overrides(this.case_overrides.clone());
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
                        .flex_wrap()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .w(px(26.))
                                .h(px(26.))
                                .flex_shrink_0()
                                .rounded_full()
                                .bg(c(sel_rgb.to_u32()))
                                .border_2()
                                .border_color(c(BORDER_STRONG)),
                        )
                        .child(div().text_xs().text_color(c(TEXT_MUTED)).child("Быстрые цвета:"))
                        .children(PRESET_SWATCHES.into_iter().enumerate().map(|(i, (rgb_arr, _))| {
                            let col = RgbColor::new(rgb_arr[0], rgb_arr[1], rgb_arr[2]);
                            div()
                                .id(("ov_swatch", i as u64))
                                .w(px(20.))
                                .h(px(20.))
                                .rounded_full()
                                .bg(c(col.to_u32()))
                                .border_2()
                                .border_color(if sel_rgb == col {
                                    c(0xFFFFFF)
                                } else {
                                    c(BORDER_STRONG)
                                })
                                .cursor_pointer()
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    let (h, s, v) = col.to_hsv();
                                    this.case_overrides
                                        .get_mut(sel_kind)
                                        .set_from_hsv(h, s, v.max(100));
                                    sync_engine::update_overrides(this.case_overrides.clone());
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
                        .flex_col()
                        .gap_2()
                        .child(self.render_round_slider(
                            "ov_sl",
                            SliderKind::NodeHue,
                            format!("Оттенок устройства: {}°", sel_ov.hue),
                            f32::from(sel_ov.hue) / 359.0,
                            sel_ov.color().to_u32(),
                            RgbColor::from_hsv(sel_ov.hue, 100, 100).to_u32(),
                            300.0,
                            true,
                            None,
                            cx,
                        ))
                        .child(self.render_round_slider(
                            "ov_sl",
                            SliderKind::NodeSaturation,
                            format!("Насыщенность: {}%", sel_ov.saturation),
                            f32::from(sel_ov.saturation) / 100.0,
                            sel_ov.color().to_u32(),
                            sel_ov.color().to_u32(),
                            300.0,
                            false,
                            Some(sel_ov.hue),
                            cx,
                        ))
                        .child(self.render_round_slider(
                            "ov_sl",
                            SliderKind::NodeBrightness,
                            format!("Яркость: {}%", sel_ov.brightness),
                            f32::from(sel_ov.brightness) / 100.0,
                            sel_rgb.to_u32(),
                            sel_rgb.to_u32(),
                            300.0,
                            false,
                            None,
                            cx,
                        )),
                )
            });

        card()
            .child(section_header(
                "2D Карта расположения компонентов ПК",
                "Нажмите на компонент для отдельной настройки (выкл / свой цвет и режим) или перетащите блок мышкой",
                ACCENT_INFO,
            ))
            .child(
                div()
                    .w_full()
                    .min_w_0()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .flex_wrap()
                    .gap_2()
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .flex_wrap()
                            .items_center()
                            .gap_2()
                            .child(div().text_xs().text_color(c(TEXT_MUTED)).child("Направление:"))
                            .children(SpatialDirection::ALL.into_iter().enumerate().map(|(i, (dir, lbl))| {
                                choice_chip(
                                    ("sp_dir", i as u64),
                                    lbl,
                                    self.spatial_dir == dir,
                                    ACCENT_PRIMARY,
                                )
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.spatial_dir = dir;
                                    this.save_active_profile();
                                    sync_engine::update_layout(this.case_layout.clone(), dir);
                                    cx.notify();
                                }))
                            })),
                    )
                    .child(small_step_btn("reset_atx_btn", "Сбросить ATX").on_click(cx.listener(
                        |this, _, _, cx| {
                            this.case_layout = CaseLayout::atx_preset();
                            this.save_active_profile();
                            sync_engine::update_layout(this.case_layout.clone(), this.spatial_dir);
                            cx.notify();
                        },
                    ))),
            )
            .child(case_box)
            .child(inspector)
    }
}
