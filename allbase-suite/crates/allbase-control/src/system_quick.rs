use std::path::Path;

use sysinfo::{MemoryRefreshKind, RefreshKind, System};
use tokio::process::Command;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BatteryInfo {
    pub present: bool,
    pub percent: u8,
    pub charging: bool,
    pub label: String,
}

impl Default for BatteryInfo {
    fn default() -> Self {
        Self {
            present: false,
            percent: 0,
            charging: false,
            label: "Daya Listrik".into(),
        }
    }
}

/// Membaca persentase RAM efektif `(total - available) / total` secara hemat memori.
#[must_use]
pub fn sample_ram_percent() -> u8 {
    let refresh = RefreshKind::nothing().with_memory(MemoryRefreshKind::nothing().with_ram());
    let Ok(sys) = System::new_with_specifics(refresh) else {
        return 0;
    };
    let total = sys.total_memory();
    if total == 0 {
        return 0;
    }
    let eff = total.saturating_sub(sys.available_memory());
    ((eff as f64 / total as f64) * 100.0).round().clamp(0.0, 100.0) as u8
}

/// Membaca informasi baterai laptop dari `/sys/class/power_supply/BAT*`.
pub async fn read_battery_info() -> BatteryInfo {
    let root = Path::new("/sys/class/power_supply");
    let Ok(mut entries) = tokio::fs::read_dir(root).await else {
        return BatteryInfo::default();
    };

    while let Ok(Some(entry)) = entries.next_entry().await {
        let name = entry.file_name();
        if let Some(name_str) = name.to_str()
            && name_str.starts_with("BAT")
        {
            let dir = entry.path();
            if let Ok(cap_raw) = tokio::fs::read_to_string(dir.join("capacity")).await
                && let Ok(pct) = cap_raw.trim().parse::<u8>()
            {
                let status_raw = tokio::fs::read_to_string(dir.join("status"))
                    .await
                    .unwrap_or_default();
                let charging = status_raw.trim().eq_ignore_ascii_case("charging");
                let label = if charging {
                    format!("Baterai {pct}% (Mengisi)")
                } else {
                    format!("Baterai {pct}%")
                };
                return BatteryInfo {
                    present: true,
                    percent: pct.min(100),
                    charging,
                    label,
                };
            }
        }
    }

    BatteryInfo::default()
}

/// Mengubah tema Gelap / Terang Xfce & GTK melalui `xfconf-query` (argumen terpisah, tanpa `sh -c`).
pub async fn apply_dark_mode_xfce(dark_mode: bool) {
    let gtk_theme = if dark_mode { "Adwaita-dark" } else { "Adwaita" };
    let panel_dark = if dark_mode { "true" } else { "false" };

    let _ = Command::new("xfconf-query")
        .args(["-c", "xsettings", "-p", "/Net/ThemeName", "-s", gtk_theme])
        .status()
        .await;

    let _ = Command::new("xfconf-query")
        .args([
            "-c",
            "xfce4-panel",
            "-p",
            "/panels/dark-mode",
            "-n",
            "-t",
            "bool",
            "-s",
            panel_dark,
        ])
        .status()
        .await;
}

/// Membuka `allbase-settings` (fallback `xfce4-settings-manager`) tanpa memblokir UI.
pub async fn launch_settings() {
    if Command::new("allbase-settings").spawn().is_ok() {
        return;
    }
    let _ = Command::new("xfce4-settings-manager").spawn();
}

/// Membuka `allbase-monitor` (fallback `xfce4-taskmanager`) tanpa memblokir UI.
pub async fn launch_monitor() {
    if Command::new("allbase-monitor").spawn().is_ok() {
        return;
    }
    let _ = Command::new("xfce4-taskmanager").spawn();
}
