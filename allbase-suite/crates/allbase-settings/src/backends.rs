use sysinfo::{Disks, MemoryRefreshKind, RefreshKind, System};
use tokio::process::Command;

use allbase_core::rollback::{
    InstalledProfileRecord, build_rollback_plan_from_path_async, load_ledger_async,
    remove_profile_from_ledger_async,
};
use allbase_core::system_paths::{config_dir, installed_profiles_ledger_path};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AboutDeviceInfo {
    pub hostname: String,
    pub processor: String,
    pub ram_total: String,
    pub disk_summary: String,
    pub os_version: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WifiRow {
    pub ssid: String,
    pub signal: String,
    pub connected: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BluetoothRow {
    pub address: String,
    pub name: String,
    pub connected: bool,
}

/// Membaca informasi perangkat ramah Bahasa Indonesia via `sysinfo`.
#[must_use]
pub fn read_about_device() -> AboutDeviceInfo {
    let hostname = System::host_name().unwrap_or_else(|_| "Komputer ALLBASE".into());
    let refresh = RefreshKind::nothing().with_memory(MemoryRefreshKind::nothing().with_ram());
    let sys = System::new_with_specifics(refresh).ok();

    let (ram_total, processor) = if let Some(s) = sys {
        let total_gb = (s.total_memory() as f64) / (1024.0 * 1024.0 * 1024.0);
        let cores = s.cpus().len().max(1);
        let brand = s
            .cpus()
            .first()
            .map(|c| c.brand().trim().to_string())
            .filter(|b| !b.is_empty())
            .unwrap_or_else(|| format!("Prosesor 64-bit ({cores} inti)"));
        (format!("{total_gb:.1} GB"), brand)
    } else {
        ("Tidak terdeteksi".into(), "Prosesor 64-bit".into())
    };

    let disk_summary = if let Ok(disks) = Disks::new_with_refreshed_list() {
        let mut total_gb = 0.0f64;
        let mut avail_gb = 0.0f64;
        if let Some(primary) = disks.iter().max_by_key(|d| d.total_space()) {
            total_gb = (primary.total_space() as f64) / (1024.0 * 1024.0 * 1024.0);
            avail_gb = (primary.available_space() as f64) / (1024.0 * 1024.0 * 1024.0);
        }
        format!("{avail_gb:.1} GB bebas dari {total_gb:.1} GB")
    } else {
        "Penyimpanan siap digunakan".into()
    };

    AboutDeviceInfo {
        hostname,
        processor,
        ram_total,
        disk_summary,
        os_version: "ALLBASE OS Lite v1.0 (64-bit)".into(),
    }
}

/// Membaca status IP sederhana (tanpa jargon antarmuka teknis).
pub async fn read_simple_ip_summary() -> String {
    if let Ok(out) = Command::new("hostname").arg("-I").output().await
        && out.status.success()
    {
        let raw = String::from_utf8_lossy(&out.stdout);
        if let Some(first_ip) = raw.split_whitespace().next() {
            return format!("Alamat jaringan aktif: {first_ip}");
        }
    }
    "Belum terhubung ke jaringan lokal".into()
}

/// Membaca daftar Wi-Fi via `nmcli` (argumen terpisah, aman).
pub async fn list_wifi_networks_async() -> Vec<WifiRow> {
    let Ok(out) = Command::new("nmcli")
        .args(["-t", "-f", "IN-USE,SSID,SIGNAL", "dev", "wifi", "list"])
        .output()
        .await
    else {
        return Vec::new();
    };
    if !out.status.success() {
        return Vec::new();
    }

    let mut rows = Vec::new();
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        let parts: Vec<&str> = line.split(':').collect();
        if parts.len() >= 3 {
            let ssid = parts[1].trim();
            if ssid.is_empty() {
                continue;
            }
            let connected = parts[0].trim() == "*";
            let signal = format!("{}%", parts[2].trim());
            rows.push(WifiRow {
                ssid: ssid.to_string(),
                signal,
                connected,
            });
        }
    }
    rows.truncate(6);
    rows
}

pub async fn set_wifi_radio_async(on: bool) -> bool {
    let arg = if on { "on" } else { "off" };
    Command::new("nmcli")
        .args(["radio", "wifi", arg])
        .status()
        .await
        .is_ok_and(|s| s.success())
}

pub async fn connect_or_forget_wifi_async(ssid: &str, forget: bool) -> Result<String, String> {
    if ssid.trim().is_empty() || ssid.contains('\n') || ssid.contains('\0') {
        return Err("Nama jaringan tidak valid.".into());
    }
    if forget {
        let ok = Command::new("nmcli")
            .args(["connection", "delete", "id", "--", ssid])
            .status()
            .await
            .is_ok_and(|s| s.success());
        if ok {
            Ok(format!("Jaringan '{ssid}' berhasil dilupakan."))
        } else {
            Err("Jaringan belum dapat dihapus dari daftar tersimpan.".into())
        }
    } else {
        let ok = Command::new("nmcli")
            .args(["device", "wifi", "connect", "--", ssid])
            .status()
            .await
            .is_ok_and(|s| s.success());
        if ok {
            Ok(format!("Berhasil tersambung ke '{ssid}'."))
        } else {
            Err("Belum dapat tersambung. Periksa kata sandi Wi-Fi atau jangkauan sinyal.".into())
        }
    }
}

/// Mengubah tampilan tema, wallpaper bawaan, dan skala teks Xfce via `xfconf-query`.
pub async fn apply_appearance_async(
    dark_mode: bool,
    wallpaper_index: i32,
    text_scale_index: i32,
) {
    let gtk_theme = if dark_mode { "Adwaita-dark" } else { "Adwaita" };
    let font_spec = match text_scale_index {
        0 => "Inter 9",
        2 => "Inter 12",
        _ => "Inter 10",
    };
    let wallpaper = match wallpaper_index {
        1 => "/usr/share/backgrounds/allbase/allbase-dark.svg",
        _ => "/usr/share/backgrounds/allbase/allbase-light.svg",
    };

    let _ = Command::new("xfconf-query")
        .args(["-c", "xsettings", "-p", "/Net/ThemeName", "-s", gtk_theme])
        .status()
        .await;
    let _ = Command::new("xfconf-query")
        .args(["-c", "xsettings", "-p", "/Gtk/FontName", "-s", font_spec])
        .status()
        .await;
    let _ = Command::new("xfconf-query")
        .args([
            "-c",
            "xfce4-desktop",
            "-p",
            "/backdrop/screen0/monitor0/workspace0/last-image",
            "-s",
            wallpaper,
        ])
        .status()
        .await;
}

/// Mengirim perubahan Mode Visual (Otomatis / Estetik / Performa) ke D-Bus `id.my.allbase.Adaptive`.
pub async fn set_adaptive_mode_async(index: i32) -> Result<String, String> {
    let mode_arg = match index {
        1 => "force_aesthetic",
        2 => "force_performance",
        _ => "auto",
    };
    let conn = zbus::Connection::session()
        .await
        .map_err(|_| "Layanan tampilan adaptif sedang tidak aktif.".to_string())?;
    let proxy = zbus::Proxy::new(
        &conn,
        "id.my.allbase.Adaptive",
        "/id/my/allbase/Adaptive",
        "id.my.allbase.Adaptive",
    )
    .await
    .map_err(|_| "Layanan tampilan adaptif belum terhubung.".to_string())?;

    proxy
        .call::<_, _, String>("SetOverrideMode", &(mode_arg,))
        .await
        .map_err(|_| "Mode tampilan belum dapat diubah.".to_string())
}

pub async fn set_volume_and_mute_async(vol_pct: u8, muted: bool) {
    let v = format!("{:.2}", f64::from(vol_pct.min(100)) / 100.0);
    let m = if muted { "1" } else { "0" };
    let _ = Command::new("wpctl")
        .args(["set-volume", "@DEFAULT_AUDIO_SINK@", &v])
        .status()
        .await;
    let _ = Command::new("wpctl")
        .args(["set-mute", "@DEFAULT_AUDIO_SINK@", m])
        .status()
        .await;
}

pub async fn load_installed_profiles_async() -> Vec<InstalledProfileRecord> {
    let path = installed_profiles_ledger_path();
    load_ledger_async(&path)
        .await
        .map(|l| l.profiles)
        .unwrap_or_default()
}

pub async fn rollback_profile_async(profile_id: &str) -> Result<String, String> {
    let path = installed_profiles_ledger_path();
    let plan = build_rollback_plan_from_path_async(&path, profile_id)
        .await
        .map_err(|_| "Profil tersebut tidak ditemukan dalam riwayat pemasangan.".to_string())?;
    let count = plan.packages_to_remove.len();
    let skipped = plan.protected_skipped.len();
    let _ = remove_profile_from_ledger_async(&path, profile_id).await;
    Ok(format!(
        "Pembatalan profil '{}' disiapkan ({count} komponen dilepas, {skipped} komponen inti tetap dilindungi).",
        plan.profile_name
    ))
}

pub async fn read_last_update_check_async() -> String {
    let flag = config_dir().join("last_update_check");
    tokio::fs::read_to_string(&flag)
        .await
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "Belum pernah diperiksa pada sesi ini".into())
}

pub async fn launch_app_binary(bin_name: &str) -> Result<(), String> {
    Command::new(bin_name)
        .spawn()
        .map(|_| ())
        .map_err(|_| format!("Aplikasi '{bin_name}' belum terpasang di komputer ini."))
}

/// Membaca perangkat Bluetooth terpasang melalui `bluetoothctl devices Paired` (argumen terpisah).
pub async fn list_bluetooth_devices_async() -> Vec<BluetoothRow> {
    let Ok(out) = Command::new("bluetoothctl")
        .args(["devices", "Paired"])
        .output()
        .await
    else {
        return Vec::new();
    };
    if !out.status.success() {
        return Vec::new();
    }

    let mut rows = Vec::new();
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        let trimmed = line.trim();
        let Some(rest) = trimmed.strip_prefix("Device ") else {
            continue;
        };
        let mut parts = rest.splitn(2, ' ');
        if let (Some(addr), Some(name)) = (parts.next(), parts.next()) {
            rows.push(BluetoothRow {
                address: addr.trim().to_string(),
                name: name.trim().to_string(),
                connected: false,
            });
        }
    }
    rows
}

pub async fn toggle_bluetooth_device_async(address: &str, connect: bool) -> Result<String, String> {
    let valid_mac = address.len() == 17
        && address
            .chars()
            .all(|c| c.is_ascii_hexdigit() || c == ':');
    if !valid_mac {
        return Err("Alamat perangkat Bluetooth tidak valid.".into());
    }
    let verb = if connect { "connect" } else { "disconnect" };
    let ok = Command::new("bluetoothctl")
        .args([verb, address])
        .status()
        .await
        .is_ok_and(|s| s.success());
    if ok {
        Ok(if connect {
            "Perangkat Bluetooth berhasil tersambung.".into()
        } else {
            "Sambungan perangkat Bluetooth diputus.".into()
        })
    } else {
        Err("Perangkat Bluetooth belum merespons. Pastikan perangkat menyala di dekat komputer.".into())
    }
}
