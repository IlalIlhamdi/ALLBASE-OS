use serde::{Deserialize, Serialize};
use sysinfo::{CpuRefreshKind, MemoryRefreshKind, RefreshKind, System};

/// Ambang kapasitas RAM (3,5 GiB = 3584 MiB) agar laptop 4 GB dengan RAM usable ~3,7–3,9 GiB
/// otomatis mendapatkan Mode Estetik, sedangkan perangkat 2–3 GB otomatis menggunakan Mode Performa.
pub const AESTHETIC_RAM_THRESHOLD_MIB: u64 = 3584;

const BYTES_PER_MIB: u64 = 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum VisualMode {
    Aesthetic,
    Performance,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum VisualModePreference {
    #[default]
    Auto,
    Aesthetic,
    Performance,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HardwareProfile {
    pub total_ram_mib: u64,
    pub available_ram_mib: u64,
    pub cpu_cores: usize,
    pub recommended_mode: VisualMode,
}

impl HardwareProfile {
    /// Ringkasan RAM ramah pengguna dalam Bahasa Indonesia tanpa jargon teknis.
    #[must_use]
    pub fn ram_summary_id(&self) -> String {
        let total_gb = (self.total_ram_mib as f64) / 1024.0;
        let available_gb = (self.available_ram_mib as f64) / 1024.0;
        format!(
            "{:.1} GB memori terpasang ({:.1} GB siap digunakan)",
            total_gb, available_gb
        )
    }

    /// Ringkasan prosesor ramah pengguna.
    #[must_use]
    pub fn cpu_summary_id(&self) -> String {
        format!("{} inti prosesor aktif", self.cpu_cores.max(1))
    }

    /// Rekomendasi singkat sesuai kapasitas RAM perangkat.
    #[must_use]
    pub fn recommendation_note_id(&self) -> &'static str {
        match self.recommended_mode {
            VisualMode::Aesthetic => {
                "Perangkat Anda memiliki memori memadai untuk tampilan kaca lembut (Mode Estetik)."
            }
            VisualMode::Performance => {
                "Mode Performa disarankan agar komputer tetap ringan, dingin, dan responsif setiap saat."
            }
        }
    }
}

/// Membaca profil perangkat keras secara hemat memori (hanya RAM dan jumlah inti CPU).
/// Jika sistem gagal dibaca, mengembalikan profil aman konservatif (Mode Performa).
#[must_use]
pub fn detect_hardware_profile() -> HardwareProfile {
    let refresh = RefreshKind::nothing()
        .with_memory(MemoryRefreshKind::nothing().with_ram())
        .with_cpu(CpuRefreshKind::nothing());

    let Ok(system) = System::new_with_specifics(refresh) else {
        return HardwareProfile {
            total_ram_mib: 2048,
            available_ram_mib: 1024,
            cpu_cores: 2,
            recommended_mode: VisualMode::Performance,
        };
    };

    let total_ram_mib = system.total_memory() / BYTES_PER_MIB;
    let available_ram_mib = system.available_memory() / BYTES_PER_MIB;
    let cpu_cores = system.cpus().len().max(1);
    let recommended_mode = resolve_visual_mode(VisualModePreference::Auto, total_ram_mib);

    HardwareProfile {
        total_ram_mib,
        available_ram_mib,
        cpu_cores,
        recommended_mode,
    }
}

/// Menentukan mode visual akhir berdasarkan preferensi pengguna dan total RAM perangkat.
#[must_use]
pub const fn resolve_visual_mode(
    preference: VisualModePreference,
    total_ram_mib: u64,
) -> VisualMode {
    match preference {
        VisualModePreference::Auto => {
            if total_ram_mib >= AESTHETIC_RAM_THRESHOLD_MIB {
                VisualMode::Aesthetic
            } else {
                VisualMode::Performance
            }
        }
        VisualModePreference::Aesthetic => VisualMode::Aesthetic,
        VisualModePreference::Performance => VisualMode::Performance,
    }
}

#[must_use]
pub const fn mode_label_id(mode: VisualMode) -> &'static str {
    match mode {
        VisualMode::Aesthetic => "Mode Estetik",
        VisualMode::Performance => "Mode Performa",
    }
}

#[must_use]
pub const fn mode_description_id(mode: VisualMode) -> &'static str {
    match mode {
        VisualMode::Aesthetic => {
            "Menampilkan efek kaca lembut dan transisi halus. Cocok untuk komputer dengan memori 4 GB atau lebih."
        }
        VisualMode::Performance => {
            "Menggunakan permukaan bersih tanpa efek buram agar baterai lebih awet dan aplikasi terbuka lebih cepat."
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auto_mode_uses_performance_for_2gb_and_3gb_devices() {
        assert_eq!(
            resolve_visual_mode(VisualModePreference::Auto, 2048),
            VisualMode::Performance
        );
        assert_eq!(
            resolve_visual_mode(VisualModePreference::Auto, 3072),
            VisualMode::Performance
        );
    }

    #[test]
    fn auto_mode_uses_aesthetic_for_4gb_devices() {
        assert_eq!(
            resolve_visual_mode(VisualModePreference::Auto, 3840),
            VisualMode::Aesthetic
        );
        assert_eq!(
            resolve_visual_mode(VisualModePreference::Auto, 4096),
            VisualMode::Aesthetic
        );
    }

    #[test]
    fn manual_preference_overrides_auto_detection() {
        assert_eq!(
            resolve_visual_mode(VisualModePreference::Performance, 8192),
            VisualMode::Performance
        );
        assert_eq!(
            resolve_visual_mode(VisualModePreference::Aesthetic, 2048),
            VisualMode::Aesthetic
        );
    }

    #[test]
    fn hardware_summary_contains_no_forbidden_jargon() {
        let profile = HardwareProfile {
            total_ram_mib: 2048,
            available_ram_mib: 1400,
            cpu_cores: 2,
            recommended_mode: VisualMode::Performance,
        };
        assert!(crate::error_ux::find_forbidden_ui_jargon(&profile.ram_summary_id()).is_empty());
        assert!(crate::error_ux::find_forbidden_ui_jargon(&profile.cpu_summary_id()).is_empty());
        assert!(
            crate::error_ux::find_forbidden_ui_jargon(profile.recommendation_note_id()).is_empty()
        );
        assert!(
            crate::error_ux::find_forbidden_ui_jargon(mode_description_id(VisualMode::Aesthetic))
                .is_empty()
        );
        assert!(
            crate::error_ux::find_forbidden_ui_jargon(mode_description_id(VisualMode::Performance))
                .is_empty()
        );
    }
}
