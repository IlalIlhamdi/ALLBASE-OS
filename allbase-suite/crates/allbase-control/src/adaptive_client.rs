use std::path::PathBuf;

use serde::Deserialize;

pub const ADAPTIVE_BUS_NAME: &str = "id.my.allbase.Adaptive";
pub const ADAPTIVE_OBJECT_PATH: &str = "/id/my/allbase/Adaptive";

#[derive(Debug, Clone, PartialEq)]
pub struct AdaptiveStatus {
    pub current_mode: String,
    pub override_mode: String,
    pub ram_pct: f64,
    pub swap_pct: f64,
    pub cpu_pct: f64,
    pub daemon_connected: bool,
}

impl Default for AdaptiveStatus {
    fn default() -> Self {
        Self {
            current_mode: "performance".into(),
            override_mode: "auto".into(),
            ram_pct: 0.0,
            swap_pct: 0.0,
            cpu_pct: 0.0,
            daemon_connected: false,
        }
    }
}

#[derive(Debug, Deserialize)]
struct RuntimeJsonFallback {
    current_mode: String,
    override_mode: String,
    ram_pct: f64,
    swap_pct: f64,
    cpu_pct: f64,
}

fn runtime_json_path() -> PathBuf {
    if let Some(dir) = std::env::var_os("XDG_RUNTIME_DIR")
        && !dir.is_empty()
    {
        return PathBuf::from(dir).join("allbase-adaptive.json");
    }
    std::env::temp_dir().join("allbase-adaptive.json")
}

/// Membaca status mode adaptif via D-Bus `id.my.allbase.Adaptive` dengan fallback `$XDG_RUNTIME_DIR/allbase-adaptive.json`.
pub async fn read_adaptive_status() -> AdaptiveStatus {
    if let Ok(conn) = zbus::Connection::session().await
        && let Ok(proxy) = zbus::Proxy::new(
            &conn,
            ADAPTIVE_BUS_NAME,
            ADAPTIVE_OBJECT_PATH,
            ADAPTIVE_BUS_NAME,
        )
        .await
        && let Ok(current_mode) = proxy.get_property::<String>("CurrentMode").await
    {
        let override_mode = proxy
            .get_property::<String>("OverrideMode")
            .await
            .unwrap_or_else(|_| "auto".into());
        let ram_pct = proxy.get_property::<f64>("RamPercent").await.unwrap_or(0.0);
        let swap_pct = proxy
            .get_property::<f64>("SwapPercent")
            .await
            .unwrap_or(0.0);
        let cpu_pct = proxy.get_property::<f64>("CpuPercent").await.unwrap_or(0.0);

        return AdaptiveStatus {
            current_mode,
            override_mode,
            ram_pct,
            swap_pct,
            cpu_pct,
            daemon_connected: true,
        };
    }

    if let Ok(raw) = tokio::fs::read_to_string(runtime_json_path()).await
        && let Ok(parsed) = serde_json::from_str::<RuntimeJsonFallback>(&raw)
    {
        return AdaptiveStatus {
            current_mode: parsed.current_mode,
            override_mode: parsed.override_mode,
            ram_pct: parsed.ram_pct,
            swap_pct: parsed.swap_pct,
            cpu_pct: parsed.cpu_pct,
            daemon_connected: true,
        };
    }

    AdaptiveStatus::default()
}

/// Memanggil `SetOverrideMode(mode)` pada service D-Bus `id.my.allbase.Adaptive`.
pub async fn set_adaptive_override(mode: &str) -> Result<String, String> {
    let conn = zbus::Connection::session()
        .await
        .map_err(|_| "Layanan adaptif belum terhubung.".to_string())?;
    let proxy = zbus::Proxy::new(
        &conn,
        ADAPTIVE_BUS_NAME,
        ADAPTIVE_OBJECT_PATH,
        ADAPTIVE_BUS_NAME,
    )
    .await
    .map_err(|_| "Layanan adaptif belum aktif.".to_string())?;

    proxy
        .call::<_, _, String>("SetOverrideMode", &(mode,))
        .await
        .map_err(|_| "Perubahan mode tampilan belum dapat diterapkan.".to_string())
}

#[must_use]
pub fn override_str_to_index(override_mode: &str) -> i32 {
    match override_mode {
        "force_aesthetic" | "aesthetic" => 1,
        "force_performance" | "performance" => 2,
        _ => 0,
    }
}

#[must_use]
pub const fn index_to_override_str(index: i32) -> &'static str {
    match index {
        1 => "force_aesthetic",
        2 => "force_performance",
        _ => "auto",
    }
}
