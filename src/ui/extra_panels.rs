//! OpenRGB SDK (GPU / RAM / Peripherals) and Autostart/Tray panels for [`AuraStudioApp`].

use std::time::Instant;

use gpui::{div, prelude::*, px, Context, Div, FontWeight};

use rog_aura_core::backends::{nvapi_gpu, openrgb, system};
use rog_aura_core::model::{translate_orgb_mode_name, RgbColor, UnifiedEffect};

use crate::autostart;
use crate::tray::TrayCommand;
use crate::ui::app::AuraStudioApp;
use crate::ui::theme::{
    c, ACCENT_INFO, ACCENT_OK, ACCENT_PRIMARY, BG_CONTROL, BG_HOVER, BORDER_SUBTLE, TEXT_MUTED,
    TEXT_PRIMARY,
};
use crate::ui::widgets::{card, choice_chip, primary_button, section_header, small_step_btn};

impl AuraStudioApp {
    /// Native NVAPI GPU Illumination + OpenRGB SDK (`127.0.0.1:6742`) control panel for GPU and RAM.
    pub fn render_openrgb(&mut self, cx: &mut Context<Self>) -> Div {
        let mut root = div().w_full().min_w_0().flex().flex_col().gap_4();

        let gpu_sub = if self.gpu.ready {
            format!(
                "{}  •  {} зоны NVAPI (RGBW + подсветка логотипа)  •  Яркость: {}%",
                self.gpu.name, self.gpu.zone_count, self.gpu.brightness
            )
        } else {
            self.gpu
                .error
                .clone()
                .unwrap_or_else(|| "NVAPI Illumination недоступен".to_owned())
        };

        let gpu_card = card()
            .child(section_header(
                "Видеокарта NVIDIA (Прямое управление через NVAPI + программные эффекты)",
                &gpu_sub,
                if self.gpu.ready {
                    ACCENT_OK
                } else {
                    ACCENT_PRIMARY
                },
            ))
            .child(self.render_palette_and_brightness("gpu_fx", cx))
            .child(
                div()
                    .w_full()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .gap_2()
                    .child(
                        primary_button("gpu_apply_btn", "Применить на видеокарту", !self.busy)
                            .on_click(cx.listener(|this, _, _, cx| {
                                let col = this.sync_color;
                                let br = this.sync_brightness;
                                let eff = this.sync_effect;
                                let sp = this.sync_speed;
                                let sm = this.sync_smoothness;
                                this.run_async_write(
                                    move || {
                                        nvapi_gpu::apply_gpu_lighting(eff, col, br, sp, sm)?;
                                        Ok("Подсветка видеокарты (NVAPI) обновлена".to_owned())
                                    },
                                    cx,
                                );
                            })),
                    )
                    .child(small_step_btn("gpu_off_btn", "Выкл GPU").on_click(
                        cx.listener(|this, _, _, cx| {
                            this.run_async_write(
                                || {
                                    nvapi_gpu::apply_gpu_lighting(
                                        UnifiedEffect::Off,
                                        RgbColor::new(0, 0, 0),
                                        0,
                                        50,
                                        85,
                                    )?;
                                    Ok("Подсветка видеокарты отключена".to_owned())
                                },
                                cx,
                            );
                        }),
                    )),
            );

        root = root.child(gpu_card);

        let status_card = card()
            .child(section_header(
                "OpenRGB SDK Мост (Оперативная память Kingston FURY DDR5 и прочее)",
                "Доступ к ОЗУ на шине AMD SMBus требует драйвера ядра PawnIO (OpenRGB >= 1.0/1.1)",
                if self.sys.openrgb_connected {
                    ACCENT_OK
                } else {
                    ACCENT_INFO
                },
            ))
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
                    .p_3()
                    .rounded_md()
                    .bg(c(BG_CONTROL))
                    .border_1()
                    .border_color(c(BORDER_SUBTLE))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(220.))
                            .flex()
                            .flex_col()
                            .gap(px(2.))
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(c(TEXT_PRIMARY))
                                    .child(if self.sys.openrgb_connected {
                                        format!(
                                            "Подключено к OpenRGB Server — найдено контроллеров: {}",
                                            self.orgb_devices.len()
                                        )
                                    } else {
                                        "OpenRGB SDK Server (127.0.0.1:6742) не запущен".to_owned()
                                    }),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(c(TEXT_MUTED))
                                    .child(if let Some(p) = &self.sys.openrgb_exe_path {
                                        format!("Найден OpenRGB: {p}")
                                    } else {
                                        "Для ОЗУ Kingston DDR5 установите OpenRGB (winget install OpenRGB.OpenRGB) + PawnIO и включите SDK Server.".to_owned()
                                    }),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .flex_wrap()
                            .flex_shrink_0()
                            .gap_2()
                            .when(
                                !self.sys.openrgb_connected && self.sys.openrgb_exe_path.is_none(),
                                |d| {
                                    d.child(primary_button("install_orgb", "Установить OpenRGB + PawnIO (для ОЗУ)", !self.busy).on_click(
                                        cx.listener(|this, _, _, cx| {
                                            this.run_async_write(
                                                || {
                                                    system::launch_openrgb_winget_install()?;
                                                    Ok("Открыт установщик OpenRGB + PawnIO; после установки нажмите «Переподключить»".to_owned())
                                                },
                                                cx,
                                            );
                                        }),
                                    ))
                                },
                            )
                            .when(
                                !self.sys.openrgb_connected && self.sys.openrgb_exe_path.is_some(),
                                |d| {
                                    d.child(primary_button("start_orgb", "Запустить OpenRGB Server", !self.busy).on_click(
                                        cx.listener(|this, _, _, cx| {
                                            this.run_async_write(
                                                || {
                                                    system::launch_openrgb_server()?;
                                                    std::thread::sleep(std::time::Duration::from_millis(1200));
                                                    Ok("OpenRGB Server запущен".to_owned())
                                                },
                                                cx,
                                            );
                                        }),
                                    ))
                                },
                            )
                            .child(
                                small_step_btn("reconnect_orgb", "Переподключить").on_click(
                                    cx.listener(|this, _, _, cx| {
                                        this.refresh_async(Some("Статус OpenRGB обновлён"), cx);
                                    }),
                                ),
                            ),
                    ),
            );

        root = root.child(status_card);

        if self.orgb_devices.is_empty() {
            return root;
        }

        let sel_idx = self.selected_orgb_idx.min(self.orgb_devices.len() - 1);
        let dev = self.orgb_devices[sel_idx].clone();
        let dev_list = card()
            .child(section_header(
                "Обнаруженные контроллеры OpenRGB",
                "Выберите устройство (Видеокарта, ОЗУ, плата, гарнитура) для настройки режима и цвета",
                ACCENT_PRIMARY,
            ))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .gap_2()
                    .children(self.orgb_devices.iter().enumerate().map(|(i, d)| {
                        choice_chip(
                            ("orgb_dev", i as u64),
                            format!("[{}] {}", d.kind.label(), d.name),
                            sel_idx == i,
                            ACCENT_PRIMARY,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.selected_orgb_idx = i;
                            cx.notify();
                        }))
                    })),
            )
            .child(
                div()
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
                            .justify_between()
                            .items_center()
                            .gap_3()
                            .child(
                                div()
                                    .flex_1()
                                    .min_w(px(180.))
                                    .flex()
                                    .flex_col()
                                    .child(
                                        div()
                                            .text_sm()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(c(TEXT_PRIMARY))
                                            .child(dev.name.clone()),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(c(TEXT_MUTED))
                                            .child(format!(
                                                "{}  •  Зон: {}  •  Светодиодов: {}",
                                                dev.kind.label(),
                                                dev.zones.len(),
                                                dev.led_count
                                            )),
                                    ),
                            )
                            .child(
                                primary_button(
                                    "orgb_apply_color",
                                    "Залить выбранным цветом",
                                    !self.busy,
                                )
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    let idx = dev.index;
                                    let count = dev.led_count;
                                    let col = this.sync_color;
                                    let br = this.sync_brightness;
                                    this.run_async_write(
                                        move || {
                                            openrgb::apply_device_color(idx, count, col, br)
                                                .map_err(|e| format!("{e:?}"))?;
                                            Ok("Цвет OpenRGB применён".to_owned())
                                        },
                                        cx,
                                    );
                                })),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .flex_wrap()
                            .gap_1()
                            .children(dev.modes.iter().enumerate().map(|(m_idx, mode)| {
                                let is_cur = dev.active_mode == m_idx as i32;
                                let mode_clone = mode.clone();
                                let dev_index = dev.index;
                                div()
                                    .id(("orgb_m", m_idx as u64))
                                    .px_3()
                                    .py(px(5.))
                                    .rounded_md()
                                    .border_1()
                                    .border_color(if is_cur {
                                        c(ACCENT_INFO)
                                    } else {
                                        c(BORDER_SUBTLE)
                                    })
                                    .bg(c(BG_CONTROL))
                                    .text_xs()
                                    .text_color(if is_cur {
                                        c(0xFFFFFF)
                                    } else {
                                        c(TEXT_MUTED)
                                    })
                                    .cursor_pointer()
                                    .hover(|s| s.bg(c(BG_HOVER)))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        let m = mode_clone.clone();
                                        let label_ru = translate_orgb_mode_name(&m.name);
                                        let col = this.sync_color;
                                        let br = this.sync_brightness;
                                        let sp = this.sync_speed;
                                        this.run_async_write(
                                            move || {
                                                openrgb::apply_device_mode_with_speed(
                                                    dev_index,
                                                    m_idx as i32,
                                                    &m,
                                                    col,
                                                    br,
                                                    sp,
                                                )
                                                .map_err(|e| format!("{e:?}"))?;
                                                Ok(format!("Режим «{label_ru}» применён"))
                                            },
                                            cx,
                                        );
                                    }))
                                    .child(translate_orgb_mode_name(&mode.name))
                            })),
                    ),
            );

        root.child(dev_list)
    }

    /// Windows autostart and minimize-to-tray behavior settings panel.
    pub fn render_system(&mut self, cx: &mut Context<Self>) -> Div {
        card()
            .child(section_header(
                "Автозапуск Windows",
                "Настройка автоматического запуска ROG Aura Studio при входе в систему",
                ACCENT_INFO,
            ))
            .child(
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
                            .min_w(px(180.))
                            .text_sm()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(c(TEXT_PRIMARY))
                            .child("Запускать вместе с Windows"),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .flex_wrap()
                            .gap_2()
                            .child(
                                choice_chip("auto_on", "Включён", self.autostart_enabled, ACCENT_OK)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.autostart_enabled = true;
                                        autostart::set_autostart(true, this.start_minimized);
                                        let _ = this.tray_tx.try_send(TrayCommand::SyncAutostart);
                                        this.toast = Some((
                                            "Автозапуск с Windows включён".to_owned(),
                                            false,
                                            Instant::now(),
                                        ));
                                        cx.notify();
                                    })),
                            )
                            .child(
                                choice_chip(
                                    "auto_off",
                                    "Выключен",
                                    !self.autostart_enabled,
                                    ACCENT_PRIMARY,
                                )
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.autostart_enabled = false;
                                    autostart::set_autostart(false, this.start_minimized);
                                    let _ = this.tray_tx.try_send(TrayCommand::SyncAutostart);
                                    this.toast = Some((
                                        "Автозапуск с Windows отключён".to_owned(),
                                        false,
                                        Instant::now(),
                                    ));
                                    cx.notify();
                                })),
                            ),
                    ),
            )
            .child(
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
                            .min_w(px(180.))
                            .text_sm()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(c(TEXT_PRIMARY))
                            .child("Режим при автозапуске"),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .flex_wrap()
                            .gap_2()
                            .child(
                                choice_chip(
                                    "start_tray",
                                    "Свёрнутым в трей",
                                    self.start_minimized,
                                    ACCENT_INFO,
                                )
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.start_minimized = true;
                                    autostart::set_autostart(this.autostart_enabled, true);
                                    cx.notify();
                                })),
                            )
                            .child(
                                choice_chip(
                                    "start_win",
                                    "Открывать окно",
                                    !self.start_minimized,
                                    ACCENT_INFO,
                                )
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.start_minimized = false;
                                    autostart::set_autostart(this.autostart_enabled, false);
                                    cx.notify();
                                })),
                            ),
                    ),
            )
            .child(section_header(
                "Поведение окна и трея",
                "Правый клик по иконке в трее -> «Закрыть приложение» завершает работу",
                ACCENT_PRIMARY,
            ))
            .child(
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
                            .min_w(px(180.))
                            .text_sm()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(c(TEXT_PRIMARY))
                            .child("При закрытии окна (X):"),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .flex_wrap()
                            .gap_2()
                            .child(
                                choice_chip(
                                    "close_tray",
                                    "Сворачивать в трей",
                                    self.minimize_to_tray,
                                    ACCENT_OK,
                                )
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.minimize_to_tray = true;
                                    autostart::set_minimize_to_tray(true);
                                    cx.notify();
                                })),
                            )
                            .child(
                                choice_chip(
                                    "close_exit",
                                    "Закрывать полностью",
                                    !self.minimize_to_tray,
                                    ACCENT_PRIMARY,
                                )
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.minimize_to_tray = false;
                                    autostart::set_minimize_to_tray(false);
                                    cx.notify();
                                })),
                            ),
                    ),
            )
            .child(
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
                            .min_w(px(220.))
                            .flex()
                            .flex_col()
                            .gap(px(2.))
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(c(TEXT_PRIMARY))
                                    .child("Конфликтующие службы ASUS / SONiX / Armoury Crate"),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(c(TEXT_MUTED))
                                    .child(if self.sys.lighting_service_running {
                                        "Обнаружены активные службы (LightingService / SONiXDDRService) — нажмите кнопку для отключения с правами UAC."
                                    } else {
                                        "Все известные службы Armoury Crate и SONiX DDR отключены."
                                    }),
                            ),
                    )
                    .child(
                        primary_button(
                            "disable_asus_svcs_sys",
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
            )
            .child(
                div()
                    .text_xs()
                    .text_color(c(TEXT_MUTED))
                    .child(format!(
                        "Определённый цвет Aura Sync: RGB({}, {}, {})",
                        self.sync_color.r, self.sync_color.g, self.sync_color.b
                    )),
            )
    }
}
