use std::path::{Path, PathBuf};

use thiserror::Error;

use crate::state_machine::AdaptiveMode;

#[derive(Debug, Error)]
pub enum PicomError {
    #[error("berkas konfigurasi Picom tidak ditemukan: {0}")]
    MissingConfig(String),
    #[error("gagal memperbarui konfigurasi Picom secara atomik: {0}")]
    Io(#[from] std::io::Error),
}

fn user_picom_dir() -> PathBuf {
    if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME")
        && !xdg.is_empty()
    {
        return PathBuf::from(xdg).join("picom");
    }
    if let Some(home) = std::env::var_os("HOME")
        && !home.is_empty()
    {
        return PathBuf::from(home).join(".config").join("picom");
    }
    std::env::temp_dir().join("allbase-picom")
}

fn resolve_source_config(mode: AdaptiveMode) -> Option<PathBuf> {
    let file_name = match mode {
        AdaptiveMode::Aesthetic => "picom-aesthetic.conf",
        AdaptiveMode::Performance => "picom-performance.conf",
    };

    let user_candidate = user_picom_dir().join(file_name);
    if user_candidate.is_file() {
        return Some(user_candidate);
    }

    let skel_candidate = Path::new("/etc/skel/.config/picom").join(file_name);
    if skel_candidate.is_file() {
        return Some(skel_candidate);
    }

    None
}

/// Menerapkan perubahan mode Picom secara atomik (salin temp + rename ke `picom.conf`)
/// lalu mengirim sinyal reload `SIGUSR1` yang aman tanpa membunuh sesi desktop.
pub async fn apply_picom_mode(mode: AdaptiveMode, dry_run: bool) -> Result<(), PicomError> {
    if dry_run {
        return Ok(());
    }

    let Some(src) = resolve_source_config(mode) else {
        return Err(PicomError::MissingConfig(mode.as_str().to_string()));
    };

    let dest_dir = user_picom_dir();
    tokio::fs::create_dir_all(&dest_dir).await?;

    let active_conf = dest_dir.join("picom.conf");
    let tmp_conf = dest_dir.join(format!(".picom.conf.tmp.{}", std::process::id()));

    let bytes = tokio::fs::read(&src).await?;
    tokio::fs::write(&tmp_conf, bytes).await?;

    if let Err(err) = tokio::fs::rename(&tmp_conf, &active_conf).await {
        #[cfg(windows)]
        {
            if active_conf.exists() {
                let _ = tokio::fs::remove_file(&active_conf).await;
                tokio::fs::rename(&tmp_conf, &active_conf).await?;
            } else {
                let _ = tokio::fs::remove_file(&tmp_conf).await;
                return Err(PicomError::Io(err));
            }
        }
        #[cfg(not(windows))]
        {
            let _ = tokio::fs::remove_file(&tmp_conf).await;
            return Err(PicomError::Io(err));
        }
    }

    #[cfg(target_os = "linux")]
    reload_picom_linux(mode).await;

    Ok(())
}

#[cfg(target_os = "linux")]
async fn reload_picom_linux(mode: AdaptiveMode) {
    use tokio::process::Command;

    // Prioritas 1: sinyal USR1 aman agar Picom memuat ulang picom.conf tanpa kedip keras.
    let signaled = Command::new("/usr/bin/pkill")
        .args(["-USR1", "-x", "picom"])
        .status()
        .await
        .is_ok_and(|s| s.success());

    if !signaled && Path::new("/usr/local/bin/allbase-picom-toggle").is_file() {
        let _ = Command::new("/usr/local/bin/allbase-picom-toggle")
            .arg(mode.as_str())
            .status()
            .await;
    }
}
