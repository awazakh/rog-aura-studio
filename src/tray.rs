//! Safe system tray integration for ROG Aura Studio using `tray-icon`.

use async_channel::Sender;
use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, MouseButton, TrayIcon, TrayIconBuilder, TrayIconEvent};

use crate::autostart;

static ICON_32_RGBA: &[u8] = include_bytes!("../assets/icon_32.rgba");

/// Commands dispatched between the system tray menu and GPUI event loop.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TrayCommand {
    /// Open or focus the Aura Studio window.
    OpenWindow,
    /// Toggle Windows autostart from tray right-click menu.
    ToggleAutostart,
    /// Refresh tray autostart checkbox after in-window change.
    SyncAutostart,
    /// Quit the application completely.
    Quit,
}

/// Holds the active system tray icon and autostart checkbox item.
pub struct TrayController {
    _tray: TrayIcon,
    autostart_item: CheckMenuItem,
}

impl TrayController {
    /// Builds and shows the system tray icon on the main GPUI thread.
    ///
    /// # Errors
    ///
    /// Returns an error if the icon or menu fails OS creation.
    pub fn install(tx: Sender<TrayCommand>) -> Result<Self, String> {
        let menu = Menu::new();
        let open_item = MenuItem::with_id("open", "Открыть ROG Aura Studio", true, None);
        let autostart_item = CheckMenuItem::with_id(
            "autostart",
            "Запускать вместе с Windows",
            true,
            autostart::is_enabled(),
            None,
        );
        let sep = PredefinedMenuItem::separator();
        let exit_item = MenuItem::with_id("exit", "Закрыть приложение", true, None);

        menu.append_items(&[&open_item, &autostart_item, &sep, &exit_item])
            .map_err(|e| format!("Tray menu error: {e}"))?;

        let icon = Icon::from_rgba(ICON_32_RGBA.to_vec(), 32, 32)
            .map_err(|e| format!("Tray icon load error: {e}"))?;

        let tray = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_tooltip("ROG Aura Studio")
            .with_icon(icon)
            .with_menu_on_left_click(false)
            .build()
            .map_err(|e| format!("TrayIconBuilder error: {e}"))?;

        let tx_click = tx.clone();
        TrayIconEvent::set_event_handler(Some(move |event| match event {
            TrayIconEvent::Click {
                button: MouseButton::Left,
                ..
            }
            | TrayIconEvent::DoubleClick {
                button: MouseButton::Left,
                ..
            } => {
                let _ = tx_click.try_send(TrayCommand::OpenWindow);
            }
            _ => {}
        }));

        MenuEvent::set_event_handler(Some(std::sync::Arc::new(move |event: MenuEvent| {
            match event.id().as_ref() {
                "open" => {
                    let _ = tx.try_send(TrayCommand::OpenWindow);
                }
                "autostart" => {
                    let _ = tx.try_send(TrayCommand::ToggleAutostart);
                }
                "exit" => {
                    let _ = tx.try_send(TrayCommand::Quit);
                }
                _ => {}
            }
        })));

        Ok(Self {
            _tray: tray,
            autostart_item,
        })
    }

    /// Updates checkmark on `Запускать вместе с Windows`.
    pub fn sync_autostart_checked(&self, enabled: bool) {
        self.autostart_item.set_checked(enabled);
    }
}
