use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use thiserror::Error;
use tokio::io::AsyncWriteExt;

use crate::state_machine::{AdaptiveMode, OverrideMode, SystemMetrics};

#[derive(Debug, Error)]
pub enum RuntimeStateError {
    #[error("gagal menulis state runtime adaptif: {0}")]
    Io(#[from] std::io::Error),
    #[error("gagal serialisasi JSON state runtime adaptif: {0}")]
    Json(#[from] serde_json::Error),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RuntimeAdaptiveState {
    pub current_mode: AdaptiveMode,
    pub override_mode: OverrideMode,
    pub ram_pct: f64,
    pub swap_pct: f64,
    pub cpu_pct: f64,
    pub updated_at_unix: u64,
}

impl RuntimeAdaptiveState {
    #[must_use]
    pub fn from_snapshot(
        current_mode: AdaptiveMode,
        override_mode: OverrideMode,
        metrics: SystemMetrics,
    ) -> Self {
        let updated_at_unix = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        Self {
            current_mode,
            override_mode,
            ram_pct: (metrics.ram_pct * 10.0).round() / 10.0,
            swap_pct: (metrics.swap_pct * 10.0).round() / 10.0,
            cpu_pct: (metrics.cpu_pct * 10.0).round() / 10.0,
            updated_at_unix,
        }
    }
}

/// Lokasi berkas fallback runtime JSON: `$XDG_RUNTIME_DIR/allbase-adaptive.json`.
#[must_use]
pub fn default_runtime_state_path() -> PathBuf {
    if let Some(runtime_dir) = std::env::var_os("XDG_RUNTIME_DIR")
        && !runtime_dir.is_empty()
    {
        return PathBuf::from(runtime_dir).join("allbase-adaptive.json");
    }
    std::env::temp_dir().join("allbase-adaptive.json")
}

/// Menulis state runtime JSON secara atomik agar klien (`allbase-control`) tidak pernah membaca data terpotong.
pub async fn write_runtime_state_atomic(
    path: &Path,
    state: &RuntimeAdaptiveState,
) -> Result<(), RuntimeStateError> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    tokio::fs::create_dir_all(parent).await?;

    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let tmp_path = parent.join(format!(
        ".allbase-adaptive.json.tmp.{}.{nanos}",
        std::process::id()
    ));

    let payload = serde_json::to_string(state)?;
    let mut file = tokio::fs::File::create(&tmp_path).await?;
    file.write_all(payload.as_bytes()).await?;
    file.write_all(b"\n").await?;
    file.sync_all().await?;
    drop(file);

    if let Err(err) = tokio::fs::rename(&tmp_path, path).await {
        #[cfg(windows)]
        {
            if path.exists() {
                let _ = tokio::fs::remove_file(path).await;
                tokio::fs::rename(&tmp_path, path).await?;
                return Ok(());
            }
        }
        let _ = tokio::fs::remove_file(&tmp_path).await;
        return Err(RuntimeStateError::Io(err));
    }

    Ok(())
}
