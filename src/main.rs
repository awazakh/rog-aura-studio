//! ROG Aura Studio native GPUI entrypoint with `#![forbid(unsafe_code)]`, tray, and autostart.

#![forbid(unsafe_code)]
#![windows_subsystem = "windows"]

mod autostart;
mod tray;
mod ui;

use std::cell::RefCell;
use std::rc::Rc;

use async_channel::Sender;
use gpui::{
    div, point, px, size, App, AppContext, Application, AsyncApp, Bounds, Context, IntoElement,
    Render, TitlebarOptions, Window, WindowBounds, WindowHandle, WindowKind, WindowOptions,
};
use single_instance::SingleInstance;

use crate::tray::{TrayCommand, TrayController};
use crate::ui::app::{AuraStudioApp, StudioTab};
use rog_aura_core::backends::{aura_usb, keris_usb, nvapi_gpu, sync_engine, system};

struct KeepAliveView;

impl Render for KeepAliveView {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

fn handle_velopack_hooks(args: &[String]) -> Option<i32> {
    if args.iter().any(|a| a.eq_ignore_ascii_case("--veloapp-install")) {
        autostart::set_autostart(true, true);
        autostart::set_minimize_to_tray(true);
        return Some(0);
    }
    if args.iter().any(|a| {
        a.eq_ignore_ascii_case("--veloapp-updated") || a.eq_ignore_ascii_case("--veloapp-obsolete")
    }) {
        return Some(0);
    }
    if args.iter().any(|a| a.eq_ignore_ascii_case("--veloapp-uninstall")) {
        autostart::set_autostart(false, true);
        return Some(0);
    }
    None
}

fn parse_initial_tab(args: &[String]) -> StudioTab {
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        if arg.eq_ignore_ascii_case("--tab") {
            if let Some(val) = it.next() {
                return match val.to_ascii_lowercase().as_str() {
                    "mb" | "motherboard" | "argb" => StudioTab::Motherboard,
                    "openrgb" | "gpu" | "ram" => StudioTab::OpenRgb,
                    "mouse" | "keris" => StudioTab::Mouse,
                    "system" | "autostart" | "tray" => StudioTab::System,
                    _ => StudioTab::SyncAll,
                };
            }
        }
    }
    StudioTab::SyncAll
}

fn open_or_focus_window(
    active_win: &Rc<RefCell<Option<WindowHandle<AuraStudioApp>>>>,
    tray_tx: &Sender<TrayCommand>,
    initial_tab: StudioTab,
    cx: &mut App,
) {
    if let Some(handle) = active_win.borrow().as_ref() {
        if handle
            .update(cx, |_, window, _| {
                window.activate_window();
            })
            .is_ok()
        {
            cx.activate(true);
            return;
        }
    }

    let bounds = Bounds::centered(None, size(px(1180.0), px(770.0)), cx);
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: Some(TitlebarOptions {
            title: Some("ROG Aura Studio".into()),
            appears_transparent: false,
            traffic_light_position: None,
        }),
        ..Default::default()
    };

    let tx_clone = tray_tx.clone();
    if let Ok(handle) = cx.open_window(options, move |window, cx| {
        window.on_window_should_close(cx, |_window, cx| {
            if !autostart::is_minimize_to_tray() {
                sync_engine::stop();
                nvapi_gpu::stop_animation();
                cx.quit();
            }
            true
        });
        cx.new(move |cx| AuraStudioApp::new(initial_tab, tx_clone, cx))
    }) {
        *active_win.borrow_mut() = Some(handle);
        cx.activate(true);
    }
}

fn spawn_background_startup_sync(cx: &mut App) {
    cx.spawn(async move |_| {
        std::thread::spawn(|| {
            for attempt in 1..=6 {
                let store = rog_aura_core::profiles::ProfileStore::load();
                let active = store.active().clone();

                let board = aura_usb::read_aura_board_state();
                let (_, orgb_devices) = system::collect_system_and_openrgb();

                if board.connected || !orgb_devices.is_empty() || attempt >= 3 {
                    let _ = sync_engine::apply_unified_sync(
                        &board.channels,
                        &orgb_devices,
                        active.effect,
                        active.color,
                        active.brightness,
                        active.speed,
                        active.smoothness,
                        active.spatial_dir,
                        active.case_layout,
                        active.case_overrides,
                    );
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(1500));
            }
        });
    })
    .detach();
}

fn install_panic_logger() {
    std::panic::set_hook(Box::new(|info| {
        let base = std::env::var_os("LOCALAPPDATA")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(std::env::temp_dir)
            .join("RogAuraStudio");
        let _ = std::fs::create_dir_all(&base);
        let path = base.join("crash.log");
        let thread = std::thread::current()
            .name()
            .unwrap_or("unnamed")
            .to_owned();
        let bt = std::backtrace::Backtrace::force_capture();
        let entry = format!("=== PANIC on thread '{thread}' ===\n{info}\n{bt}\n\n");
        let _ = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .and_then(|mut f| std::io::Write::write_all(&mut f, entry.as_bytes()));
    }));
}

fn main() {
    install_panic_logger();
    let args: Vec<String> = std::env::args().collect();

    if let Some(code) = handle_velopack_hooks(&args) {
        std::process::exit(code);
    }

    if args.iter().any(|a| a.eq_ignore_ascii_case("--probe")) {
        let board = aura_usb::read_aura_board_state();
        let keris = keris_usb::read_keris_state();
        let (sys, orgb) = system::collect_system_and_openrgb();
        println!(
            "board_connected={} fw={} channels={} keris_ready={} battery={} gpu=\"{}\" openrgb_connected={} orgb_devices={}",
            board.connected,
            board.firmware,
            board.channels.len(),
            keris.ready,
            keris.battery,
            sys.gpu_name,
            sys.openrgb_connected,
            orgb.len()
        );
        std::process::exit(0);
    }

    let started_by_windows = args.iter().any(|a| {
        a.eq_ignore_ascii_case("--startup")
            || a.eq_ignore_ascii_case("--minimized")
            || a.eq_ignore_ascii_case("--tray")
    });
    let initial_tab = parse_initial_tab(&args);

    let Ok(instance) = SingleInstance::new("Local\\RogAuraStudio_SingleInstance_v1") else {
        return;
    };
    if !instance.is_single() {
        return;
    }

    let (tray_tx, tray_rx) = async_channel::unbounded::<TrayCommand>();

    Application::new().run(move |cx: &mut App| {
        let tray_holder: Rc<RefCell<Option<TrayController>>> = Rc::new(RefCell::new(None));
        let active_win: Rc<RefCell<Option<WindowHandle<AuraStudioApp>>>> =
            Rc::new(RefCell::new(None));
        let keepalive_win: Rc<RefCell<Option<WindowHandle<KeepAliveView>>>> =
            Rc::new(RefCell::new(None));

        if let Ok(tray) = TrayController::install(tray_tx.clone()) {
            *tray_holder.borrow_mut() = Some(tray);
        }

        let keepalive_bounds =
            Bounds::new(point(px(-10000.), px(-10000.)), size(px(16.), px(16.)));
        if let Ok(kh) = cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(keepalive_bounds)),
                kind: WindowKind::PopUp,
                show: false,
                is_movable: false,
                is_resizable: false,
                is_minimizable: false,
                ..Default::default()
            },
            |_, cx| cx.new(|_| KeepAliveView),
        ) {
            *keepalive_win.borrow_mut() = Some(kh);
        }

        let win_close_ref = Rc::clone(&active_win);
        let kh_ref = Rc::clone(&keepalive_win);
        cx.on_window_closed(move |cx| {
            let keep_alive_open = kh_ref
                .borrow()
                .as_ref()
                .is_some_and(|kh| cx.windows().iter().any(|w| w.window_id() == kh.window_id()));
            if keep_alive_open && cx.windows().len() <= 1 {
                *win_close_ref.borrow_mut() = None;
            }
        })
        .detach();

        if !started_by_windows {
            open_or_focus_window(&active_win, &tray_tx, initial_tab, cx);
        } else {
            spawn_background_startup_sync(cx);
        }

        let tray_ref = Rc::clone(&tray_holder);
        let win_ref = Rc::clone(&active_win);
        let tx_loop = tray_tx.clone();
        cx.spawn(async move |cx: &mut AsyncApp| {
            while let Ok(cmd) = tray_rx.recv().await {
                let _ = cx.update(|cx| match cmd {
                    TrayCommand::OpenWindow => {
                        open_or_focus_window(&win_ref, &tx_loop, StudioTab::SyncAll, cx);
                    }
                    TrayCommand::ToggleAutostart => {
                        let next = !autostart::is_enabled();
                        autostart::set_enabled(next);
                        let now = autostart::is_enabled();
                        if let Some(tray) = tray_ref.borrow().as_ref() {
                            tray.sync_autostart_checked(now);
                        }
                        if let Some(handle) = win_ref.borrow().as_ref() {
                            let _ = handle.update(cx, |app, _, cx| app.sync_system_prefs(cx));
                        }
                    }
                    TrayCommand::SyncAutostart => {
                        if let Some(tray) = tray_ref.borrow().as_ref() {
                            tray.sync_autostart_checked(autostart::is_enabled());
                        }
                    }
                    TrayCommand::Quit => {
                        sync_engine::stop();
                        nvapi_gpu::stop_animation();
                        *tray_ref.borrow_mut() = None;
                        cx.quit();
                    }
                });
            }
        })
        .detach();
    });
}
