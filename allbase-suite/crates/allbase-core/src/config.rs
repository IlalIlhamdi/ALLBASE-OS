use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error_ux::{UiErrorMessage, map_io_error};
use crate::hardware::VisualModePreference;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UserPreferences {
    pub visual_mode: VisualModePreference,
    pub show_welcome_on_startup: bool,
}

impl Default for UserPreferences {
    fn default() -> Self {
        Self {
            visual_mode: VisualModePreference::Auto,
            show_welcome_on_startup: true,
        }
    }
}

/// Mengembalikan lokasi standar berkas preferensi pengguna (`preferences.toml`).
#[must_use]
pub fn default_config_path() -> PathBuf {
    if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME") {
        return PathBuf::from(xdg)
            .join("allbase-os")
            .join("preferences.toml");
    }

    if let Some(appdata) = std::env::var_os("APPDATA") {
        return PathBuf::from(appdata)
            .join("allbase-os")
            .join("preferences.toml");
    }

    if let Some(home) = std::env::var_os("HOME") {
        return PathBuf::from(home)
            .join(".config")
            .join("allbase-os")
            .join("preferences.toml");
    }

    PathBuf::from("allbase-preferences.toml")
}

/// Membaca preferensi pengguna secara asinkron. Jika belum ada atau rusak, kembalikan bawaan aman.
pub async fn load_preferences_async(path: &Path) -> UserPreferences {
    let Ok(raw) = tokio::fs::read_to_string(path).await else {
        return UserPreferences::default();
    };
    toml::from_str(&raw).unwrap_or_default()
}

/// Menyimpan preferensi pengguna ke berkas TOML secara asinkron.
pub async fn save_preferences_async(
    path: &Path,
    prefs: &UserPreferences,
) -> Result<(), UiErrorMessage> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        tokio::fs::create_dir_all(parent)
            .await
            .map_err(|e| map_io_error(&e, "menyiapkan folder pengaturan"))?;
    }

    let serialized = toml::to_string_pretty(prefs).map_err(|_| UiErrorMessage {
        title: "Pengaturan Tidak Dapat Disimpan".into(),
        description: "Terjadi kendala saat menyusun data pengaturan Anda.".into(),
        suggestion: "Coba ubah kembali pilihan Anda lalu simpan ulang.".into(),
        primary_action: "Coba Lagi",
    })?;

    tokio::fs::write(path, serialized)
        .await
        .map_err(|e| map_io_error(&e, "menyimpan pengaturan tampilan"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[tokio::test]
    async fn saves_and_loads_preferences_round_trip() -> Result<(), Box<dyn std::error::Error>> {
        let stamp = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
        let path = std::env::temp_dir()
            .join(format!("allbase_prefs_{stamp}"))
            .join("preferences.toml");

        let prefs = UserPreferences {
            visual_mode: VisualModePreference::Performance,
            show_welcome_on_startup: false,
        };

        save_preferences_async(&path, &prefs)
            .await
            .map_err(|e| e.description)?;
        let loaded = load_preferences_async(&path).await;
        assert_eq!(loaded, prefs);

        if let Some(parent) = path.parent() {
            let _ = std::fs::remove_dir_all(parent);
        }
        Ok(())
    }
}
