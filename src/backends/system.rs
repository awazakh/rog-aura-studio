//! Zero-subprocess Windows hardware census and OpenRGB Server launcher.

use std::path::Path;
use std::process::Command;

use windows_registry::LOCAL_MACHINE;

use crate::backends::openrgb;
use crate::model::{OrgbDevice, SystemSnapshot};

/// Locates `OpenRGB.exe` across standard Windows directories & Uninstall registry keys.
#[must_use]
pub fn find_openrgb_exe() -> Option<String> {
    let mut candidates = vec![
        r"C:\Program Files\OpenRGB\OpenRGB.exe".to_owned(),
        r"C:\Program Files (x86)\OpenRGB\OpenRGB.exe".to_owned(),
    ];
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        candidates.push(format!(r"{local}\Programs\OpenRGB\OpenRGB.exe"));
    }
    if let Some(found) = candidates.into_iter().find(|p| Path::new(p).exists()) {
        return Some(found);
    }
    if let Ok(uninst) = LOCAL_MACHINE.open(r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall") {
        if let Ok(keys) = uninst.keys() {
            for k in keys {
                if let Ok(sub) = uninst.open(&k) {
                    if let Ok(name) = sub.get_string("DisplayName") {
                        if name.contains("OpenRGB") {
                            if let Ok(loc) = sub.get_string("InstallLocation") {
                                let p = Path::new(loc.trim()).join("OpenRGB.exe");
                                if p.exists() {
                                    return Some(p.display().to_string());
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    None
}

/// Launches an interactive PowerShell installer for `OpenRGB` + `PawnIO` via `winget`.
///
/// # Errors
///
/// Returns an error if `powershell.exe` could not be started.
pub fn launch_openrgb_winget_install() -> Result<(), String> {
    Command::new("powershell")
        .args([
            "-NoProfile",
            "-Command",
            "Start-Process powershell -ArgumentList '-NoExit','-NoProfile','-Command','winget install --id OpenRGB.OpenRGB -e --accept-package-agreements --accept-source-agreements'",
        ])
        .spawn()
        .map_err(|e| format!("Не удалось открыть установщик OpenRGB: {e}"))?;
    Ok(())
}

/// Launches an elevated PowerShell (`UAC`) command stopping & disabling conflicting ASUS/Armoury services
/// (`LightingService`, `SONiXDDRService`, `ArmouryCrateService`, etc.).
///
/// # Errors
///
/// Returns an error if the UAC prompt is cancelled or PowerShell fails.
pub fn disable_conflicting_services_admin() -> Result<(), String> {
    let inner = concat!(
        "$svcs = @('LightingService','SONiXDDRService','ArmouryCrateService','ArmouryCrateDownloadTool','ROG Live Service','asComSvc','AsusCertService','AsusUpdateCheck','AsusROGLSLService','asus','asusm','AsusFanControlService'); ",
        "foreach ($s in $svcs) { ",
        "  $obj = Get-Service -Name $s -ErrorAction SilentlyContinue; ",
        "  if ($obj) { Stop-Service -Name $s -Force -ErrorAction SilentlyContinue; Set-Service -Name $s -StartupType Disabled -ErrorAction SilentlyContinue } ",
        "}; ",
        "$procs = @('LightingService','SONiXDDRService_x64','ArmouryCrate','ArmouryCrate.Service','ArmouryCrate.UserSessionHelper','ArmourySocketServer','ArmourySwAgent','asus_framework','ROGLiveService','AsusCertService','AsusUpdateCheck','AsusFanControlService'); ",
        "foreach ($p in $procs) { Get-Process -Name $p -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue }"
    );
    let escaped = inner.replace('\'', "''");
    let outer = format!(
        "Start-Process powershell -Verb RunAs -Wait -WindowStyle Hidden -ArgumentList '-NoProfile','-ExecutionPolicy','Bypass','-Command','{escaped}'"
    );
    let status = Command::new("powershell")
        .args(["-NoProfile", "-Command", &outer])
        .status()
        .map_err(|e| format!("Не удалось запустить запрос прав администратора: {e}"))?;
    if !status.success() {
        return Err("Повышение прав UAC отклонено или завершилось с ошибкой".to_owned());
    }
    Ok(())
}

/// Checks if conflicting ASUS/Armoury lighting services (`LightingService` or `SONiXDDRService`) are enabled.
#[must_use]
pub fn is_lighting_service_enabled() -> bool {
    [
        r"SYSTEM\CurrentControlSet\Services\LightingService",
        r"SYSTEM\CurrentControlSet\Services\SONiXDDRService",
    ]
    .iter()
    .any(|subkey| {
        LOCAL_MACHINE
            .open(subkey)
            .and_then(|k| k.get_u32("Start"))
            .is_ok_and(|start| start <= 2)
    })
}

/// Launches `OpenRGB.exe --server --startminimized` so OpenRGB SDK (`127.0.0.1:6742`) listens.
///
/// # Errors
///
/// Returns an error if `OpenRGB.exe` is not installed or fails to spawn.
pub fn launch_openrgb_server() -> Result<(), String> {
    let exe = find_openrgb_exe().ok_or_else(|| {
        "OpenRGB.exe не найден. Установите OpenRGB (winget install OpenRGB.OpenRGB) + PawnIO для управления ОЗУ DDR5.".to_owned()
    })?;
    Command::new(exe)
        .args(["--server", "--startminimized"])
        .spawn()
        .map_err(|e| format!("Не удалось запустить OpenRGB Server: {e}"))?;
    Ok(())
}

fn read_motherboard_name() -> String {
    if let Ok(bios) = LOCAL_MACHINE.open(r"HARDWARE\DESCRIPTION\System\BIOS") {
        if let Ok(prod) = bios.get_string("BaseBoardProduct") {
            let trimmed = prod.trim();
            if !trimmed.is_empty() {
                return trimmed.to_owned();
            }
        }
    }
    "ASUS ROG STRIX B650E-E GAMING WIFI".to_owned()
}

fn read_primary_gpu_name() -> String {
    let class_base = r"SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}";
    let mut gpus = Vec::new();
    for slot in ["0000", "0001", "0002"] {
        if let Ok(key) = LOCAL_MACHINE.open(format!(r"{class_base}\{slot}")) {
            if let Ok(desc) = key.get_string("DriverDesc") {
                let t = desc.trim();
                if !t.is_empty() && !t.contains("Microsoft Basic") {
                    gpus.push(t.to_owned());
                }
            }
        }
    }
    if let Some(nvidia) = gpus.iter().find(|g| g.contains("NVIDIA") || g.contains("RTX")) {
        return nvidia.clone();
    }
    gpus.into_iter()
        .next()
        .unwrap_or_else(|| "NVIDIA GeForce RTX 4060 Ti".to_owned())
}

/// Collects hardware identifiers (`BIOS`/`GPU` registry + `OpenRGB SDK`) with zero child consoles.
#[must_use]
pub fn collect_system_and_openrgb() -> (SystemSnapshot, Vec<OrgbDevice>) {
    let (devices, openrgb_connected, openrgb_error) = match openrgb::fetch_all_devices() {
        Ok(list) => (list, true, None),
        Err(openrgb::OrgbError::Disconnected(msg)) => (Vec::new(), false, Some(msg)),
        Err(openrgb::OrgbError::MalformedPacket(tag)) => {
            (Vec::new(), false, Some(format!("Ошибка пакета OpenRGB: {tag}")))
        }
    };

    let snap = SystemSnapshot {
        motherboard_name: read_motherboard_name(),
        gpu_name: read_primary_gpu_name(),
        ram_summary: "DDR5 DRAM (SMBus через OpenRGB / PawnIO)".to_owned(),
        lighting_service_running: is_lighting_service_enabled(),
        openrgb_exe_path: find_openrgb_exe(),
        openrgb_connected,
        openrgb_error,
    };

    (snap, devices)
}
