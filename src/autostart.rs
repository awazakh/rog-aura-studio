//! Windows Registry `HKCU` helpers for autostart and minimize-to-tray preferences.

use windows_registry::CURRENT_USER;

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const APP_KEY: &str = r"Software\RogAuraStudio";
const VALUE_NAME: &str = "RogAuraStudio";
const MINIMIZE_VALUE: &str = "MinimizeToTray";
const START_MINIMIZED_VALUE: &str = "StartMinimized";

fn current_run_cmd() -> Option<String> {
    CURRENT_USER
        .open(RUN_KEY)
        .and_then(|key| key.get_string(VALUE_NAME))
        .ok()
        .filter(|s| !s.trim().is_empty())
}

/// Returns `true` if Windows startup launch is registered.
#[must_use]
pub fn is_enabled() -> bool {
    current_run_cmd().is_some()
}

/// Returns `true` when Windows startup launches hidden in the system tray (`--startup`).
#[must_use]
pub fn is_start_minimized() -> bool {
    if let Ok(key) = CURRENT_USER.open(APP_KEY) {
        if let Ok(val) = key.get_u32(START_MINIMIZED_VALUE) {
            return val != 0;
        }
    }
    current_run_cmd().is_none_or(|cmd| cmd.to_ascii_lowercase().contains("--startup"))
}

/// Enables or disables Windows autostart while respecting `start_minimized`.
pub fn set_autostart(enabled: bool, start_minimized: bool) {
    if let Ok(app_key) = CURRENT_USER.create(APP_KEY) {
        let _ = app_key.set_u32(START_MINIMIZED_VALUE, u32::from(start_minimized));
    }

    let Ok(key) = CURRENT_USER.create(RUN_KEY) else {
        return;
    };
    if enabled {
        if let Ok(exe) = std::env::current_exe() {
            let cmd = if start_minimized {
                format!("\"{}\" --startup", exe.display())
            } else {
                format!("\"{}\"", exe.display())
            };
            let _ = key.set_string(VALUE_NAME, cmd);
        }
    } else {
        let _ = key.remove_value(VALUE_NAME);
    }
}

/// Toggles autostart preserving current `start_minimized` preference.
pub fn set_enabled(enabled: bool) {
    set_autostart(enabled, is_start_minimized());
}

/// Returns `true` when closing (`X`) minimizes to the tray instead of exiting.
#[must_use]
pub fn is_minimize_to_tray() -> bool {
    CURRENT_USER
        .open(APP_KEY)
        .and_then(|key| key.get_u32(MINIMIZE_VALUE))
        != Ok(0)
}

/// Stores close-to-tray preference.
pub fn set_minimize_to_tray(enabled: bool) {
    if let Ok(key) = CURRENT_USER.create(APP_KEY) {
        let _ = key.set_u32(MINIMIZE_VALUE, u32::from(enabled));
    }
}
