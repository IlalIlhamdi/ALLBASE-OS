use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use thiserror::Error;
use tokio::io::AsyncWriteExt;

#[derive(Debug, Error)]
pub enum SystemPathsError {
    #[error("gagal mengakses direktori konfigurasi/data pengguna: {0}")]
    Io(#[from] std::io::Error),
}

/// Direktori konfigurasi XDG ALLBASE OS (`~/.config/allbase/`).
#[must_use]
pub fn config_dir() -> PathBuf {
    if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME")
        && !xdg.is_empty()
    {
        return PathBuf::from(xdg).join("allbase");
    }
    if let Some(home) = std::env::var_os("HOME")
        && !home.is_empty()
    {
        return PathBuf::from(home).join(".config").join("allbase");
    }
    if let Some(appdata) = std::env::var_os("APPDATA")
        && !appdata.is_empty()
    {
        return PathBuf::from(appdata).join("allbase");
    }
    PathBuf::from(".allbase-config")
}

/// Direktori data XDG ALLBASE OS (`~/.local/share/allbase/`).
#[must_use]
pub fn data_dir() -> PathBuf {
    if let Some(xdg) = std::env::var_os("XDG_DATA_HOME")
        && !xdg.is_empty()
    {
        return PathBuf::from(xdg).join("allbase");
    }
    if let Some(home) = std::env::var_os("HOME")
        && !home.is_empty()
    {
        return PathBuf::from(home)
            .join(".local")
            .join("share")
            .join("allbase");
    }
    if let Some(local_appdata) = std::env::var_os("LOCALAPPDATA")
        && !local_appdata.is_empty()
    {
        return PathBuf::from(local_appdata).join("allbase");
    }
    PathBuf::from(".allbase-data")
}

/// Direktori `.desktop` shortcut aplikasi pengguna (`~/.local/share/applications/`).
#[must_use]
pub fn applications_dir() -> PathBuf {
    if let Some(xdg) = std::env::var_os("XDG_DATA_HOME")
        && !xdg.is_empty()
    {
        return PathBuf::from(xdg).join("applications");
    }
    if let Some(home) = std::env::var_os("HOME")
        && !home.is_empty()
    {
        return PathBuf::from(home)
            .join(".local")
            .join("share")
            .join("applications");
    }
    data_dir().join("applications")
}

/// Lokasi berkas ledger rollback (`~/.local/share/allbase/installed_profiles.json`).
#[must_use]
pub fn installed_profiles_ledger_path() -> PathBuf {
    data_dir().join("installed_profiles.json")
}

/// Lokasi flag penanda onboarding selesai (`~/.config/allbase/onboarding_done`).
#[must_use]
pub fn onboarding_done_flag_path() -> PathBuf {
    config_dir().join("onboarding_done")
}

/// Mengecek apakah flag `onboarding_done` sudah ada.
#[must_use]
pub fn is_onboarding_done(flag_path: &Path) -> bool {
    flag_path.is_file()
}

/// Menulis flag `onboarding_done` secara atomik dengan timestamp penyelesaian.
pub async fn mark_onboarding_done_async(flag_path: &Path) -> Result<(), SystemPathsError> {
    let parent = flag_path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    tokio::fs::create_dir_all(parent).await?;

    let unix_secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);

    let tmp_path = parent.join(format!(".onboarding_done.tmp.{}.{nanos}", std::process::id()));
    let mut file = tokio::fs::File::create(&tmp_path).await?;
    file.write_all(format!("completed_at={unix_secs}\n").as_bytes())
        .await?;
    file.sync_all().await?;
    drop(file);

    if let Err(err) = tokio::fs::rename(&tmp_path, flag_path).await {
        #[cfg(windows)]
        {
            if flag_path.exists() {
                let _ = tokio::fs::remove_file(flag_path).await;
                tokio::fs::rename(&tmp_path, flag_path).await?;
                return Ok(());
            }
        }
        let _ = tokio::fs::remove_file(&tmp_path).await;
        return Err(SystemPathsError::Io(err));
    }

    Ok(())
}

/// Menghapus flag `onboarding_done` (berguna untuk pengujian ulang).
pub async fn clear_onboarding_done_async(flag_path: &Path) -> Result<(), SystemPathsError> {
    match tokio::fs::remove_file(flag_path).await {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(SystemPathsError::Io(e)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn marks_checks_and_clears_onboarding_flag() -> Result<(), Box<dyn std::error::Error>> {
        let stamp = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
        let flag = std::env::temp_dir()
            .join(format!("allbase_paths_{stamp}"))
            .join("onboarding_done");

        assert!(!is_onboarding_done(&flag));
        mark_onboarding_done_async(&flag).await?;
        assert!(is_onboarding_done(&flag));
        clear_onboarding_done_async(&flag).await?;
        assert!(!is_onboarding_done(&flag));

        if let Some(parent) = flag.parent() {
            let _ = std::fs::remove_dir_all(parent);
        }
        Ok(())
    }
}
