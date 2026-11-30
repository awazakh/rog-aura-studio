//! Clean, straightforward GPUI components with subtle `ease-in` / `linear` motion.

use std::time::Duration;

use gpui::{
    div, linear, prelude::*, px, relative, Animation, AnimationExt as _, Div, ElementId,
    FontWeight, SharedString, Stateful,
};

use crate::ui::theme::{
    c, ACCENT_INFO, ACCENT_PRIMARY, ACCENT_PRIMARY_HOVER, BG_CARD, BG_CONTROL, BG_HOVER,
    BG_WINDOW, BORDER_STRONG, BORDER_SUBTLE, TEXT_MUTED, TEXT_PRIMARY,
};

#[must_use]
pub fn card() -> Div {
    div()
        .w_full()
        .min_w_0()
        .flex()
        .flex_col()
        .gap_3()
        .p_4()
        .bg(c(BG_CARD))
        .border_1()
        .border_color(c(BORDER_SUBTLE))
        .rounded_lg()
}

#[must_use]
pub fn section_header(title: impl Into<SharedString>, subtitle: &str, accent_hex: u32) -> Div {
    div()
        .w_full()
        .min_w_0()
        .flex()
        .flex_row()
        .items_center()
        .gap_3()
        .child(
            div()
                .w(px(3.))
                .h(px(28.))
                .rounded_sm()
                .bg(c(accent_hex))
                .flex_shrink_0(),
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
                        .text_base()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(c(TEXT_PRIMARY))
                        .child(title.into()),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(c(TEXT_MUTED))
                        .child(subtitle.to_owned()),
                ),
        )
}

#[must_use]
pub fn primary_button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    enabled: bool,
) -> Stateful<Div> {
    let mut base = div()
        .id(id)
        .flex_shrink_0()
        .whitespace_nowrap()
        .px_4()
        .py_2()
        .rounded_md()
        .text_sm()
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(c(0xFFFFFF))
        .bg(if enabled { c(ACCENT_PRIMARY) } else { c(BG_CONTROL) });
    if enabled {
        base = base
            .cursor_pointer()
            .hover(|s| s.bg(c(ACCENT_PRIMARY_HOVER)));
    }
    base.child(label.into())
}

#[must_use]
pub fn secondary_button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    enabled: bool,
) -> Stateful<Div> {
    let mut base = div()
        .id(id)
        .flex_shrink_0()
        .whitespace_nowrap()
        .px_3()
        .py_1()
        .rounded_md()
        .border_1()
        .border_color(c(BORDER_SUBTLE))
        .text_sm()
        .font_weight(FontWeight::MEDIUM)
        .text_color(if enabled { c(TEXT_PRIMARY) } else { c(TEXT_MUTED) })
        .bg(c(BG_CONTROL));
    if enabled {
        base = base
            .cursor_pointer()
            .hover(|s| s.bg(c(BG_HOVER)));
    }
    base.child(label.into())
}

#[must_use]
pub fn choice_chip(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    selected: bool,
    accent_hex: u32,
) -> Stateful<Div> {
    let bg = if selected { c(accent_hex) } else { c(BG_CONTROL) };
    let border = if selected { c(accent_hex) } else { c(BORDER_SUBTLE) };
    let text = if selected { c(0xFFFFFF) } else { c(TEXT_MUTED) };

    div()
        .id(id)
        .flex_shrink_0()
        .whitespace_nowrap()
        .px_3()
        .py(px(6.))
        .rounded_md()
        .border_1()
        .border_color(border)
        .bg(bg)
        .text_xs()
        .font_weight(if selected {
            FontWeight::SEMIBOLD
        } else {
            FontWeight::MEDIUM
        })
        .text_color(text)
        .cursor_pointer()
        .hover(move |s| {
            if selected {
                s
            } else {
                s.bg(c(BG_HOVER)).border_color(c(BORDER_STRONG))
            }
        })
        .child(label.into())
}

#[must_use]
pub fn small_step_btn(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Stateful<Div> {
    div()
        .id(id)
        .flex_shrink_0()
        .whitespace_nowrap()
        .px(px(10.))
        .py(px(5.))
        .rounded_md()
        .border_1()
        .border_color(c(BORDER_SUBTLE))
        .bg(c(BG_CONTROL))
        .text_xs()
        .font_weight(FontWeight::MEDIUM)
        .text_color(c(TEXT_PRIMARY))
        .cursor_pointer()
        .hover(|s| s.bg(c(BG_HOVER)).border_color(c(BORDER_STRONG)))
        .child(label.into())
}

#[must_use]
pub fn progress_bar(width_px: f32, fraction: f32, fill_hex: u32) -> Div {
    let clamped = fraction.clamp(0.05, 1.0);
    div()
        .w_full()
        .max_w(px(width_px))
        .h(px(8.))
        .rounded_sm()
        .border_1()
        .border_color(c(BORDER_SUBTLE))
        .bg(c(BG_WINDOW))
        .overflow_hidden()
        .child(
            div()
                .h_full()
                .w(relative(clamped))
                .rounded_sm()
                .bg(c(fill_hex)),
        )
}

#[must_use]
pub fn status_banner(id: impl Into<ElementId>, text: &str, accent_hex: u32) -> impl IntoElement {
    div()
        .id(id)
        .w_full()
        .min_w_0()
        .px_3()
        .py_2()
        .rounded_md()
        .border_1()
        .border_color(c(accent_hex))
        .bg(c(BG_CARD))
        .text_xs()
        .font_weight(FontWeight::MEDIUM)
        .text_color(c(accent_hex))
        .child(text.to_owned())
        .with_animation(
            "toast_ease_in",
            Animation::new(Duration::from_millis(160)).with_easing(|t| t * t),
            |el, delta| el.opacity(0.35 + 0.65 * delta),
        )
}

#[must_use]
pub fn busy_pill() -> impl IntoElement {
    div()
        .id("busy_pill")
        .flex_shrink_0()
        .whitespace_nowrap()
        .px_2()
        .py(px(3.))
        .rounded_sm()
        .bg(c(BG_CONTROL))
        .border_1()
        .border_color(c(ACCENT_INFO))
        .text_xs()
        .text_color(c(ACCENT_INFO))
        .child("Обновление устройств...")
        .with_animation(
            "busy_linear",
            Animation::new(Duration::from_millis(900))
                .repeat()
                .with_easing(linear),
            |el, delta| {
                let alpha = 0.55 + 0.45 * (1.0 - (2.0 * delta - 1.0).abs());
                el.opacity(alpha)
            },
        )
}
