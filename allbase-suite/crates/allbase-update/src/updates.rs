use allbase_core::error_translator::{FriendlyError, translate_error};
use allbase_core::polkit::{PKEXEC_PATH, SANDBOXED_PATH_ENV};
use allbase_core::security::is_protected_core_package;
use allbase_core::system_paths::config_dir;
use tokio::process::Command;

/// Estimasi ruang untuk snapshot Timeshift (margin preflight 2× -> butuh minimal 1500 MB bebas).
pub const SNAPSHOT_ESTIMATE_MB: u64 = 750;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct UpdateSummary {
    pub security_count: usize,
    pub app_count: usize,
    pub includes_core_system: bool,
}

impl UpdateSummary {
    #[must_use]
    pub const fn total(&self) -> usize {
        self.security_count + self.app_count
    }
}

/// Mem-parse output `apt list --upgradable` (dengan `LC_ALL=C`) lalu memisahkan
/// Pembaruan Keamanan (`-security`) dan Pembaruan Aplikasi tanpa menampilkan log mentah.
#[must_use]
pub fn parse_upgradable_packages(stdout: &str) -> UpdateSummary {
    let mut summary = UpdateSummary::default();

    for line in stdout.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty()
            || trimmed.starts_with("Listing")
            || trimmed.starts_with("WARNING:")
            || !trimmed.contains('/')
        {
            continue;
        }

        let Some((pkg_part, rest)) = trimmed.split_once('/') else {
            continue;
        };
        let pkg_name = pkg_part.trim();
        if pkg_name.is_empty() {
            continue;
        }

        let suites = rest.split_whitespace().next().unwrap_or("");
        if suites.to_ascii_lowercase().contains("-security") {
            summary.security_count += 1;
        } else {
            summary.app_count += 1;
        }

        if is_protected_core_package(pkg_name) {
            summary.includes_core_system = true;
        }
    }

    summary
}

/// Memeriksa pembaruan secara asinkron (menyegarkan daftar lalu membaca paket yang bisa diperbarui).
pub async fn check_updates_async() -> Result<UpdateSummary, FriendlyError> {
    let upd = Command::new(PKEXEC_PATH)
        .args(["/usr/bin/apt-get", "update"])
        .env_clear()
        .env("PATH", SANDBOXED_PATH_ENV)
        .env("LC_ALL", "C")
        .env("DEBIAN_FRONTEND", "noninteractive")
        .output()
        .await
        .map_err(|e| translate_error(None, &e.to_string()))?;

    if !upd.status.success() {
        let combined = format!(
            "{}\n{}",
            String::from_utf8_lossy(&upd.stderr),
            String::from_utf8_lossy(&upd.stdout)
        );
        return Err(translate_error(upd.status.code(), &combined));
    }

    let list_out = Command::new("/usr/bin/apt")
        .args(["list", "--upgradable"])
        .env_clear()
        .env("PATH", SANDBOXED_PATH_ENV)
        .env("LC_ALL", "C")
        .output()
        .await
        .map_err(|e| translate_error(None, &e.to_string()))?;

    let summary = parse_upgradable_packages(&String::from_utf8_lossy(&list_out.stdout));
    let _ = record_last_update_check_async(&summary).await;
    Ok(summary)
}

async fn record_last_update_check_async(summary: &UpdateSummary) -> Result<(), std::io::Error> {
    let dir = config_dir();
    tokio::fs::create_dir_all(&dir).await?;
    let note = if summary.total() == 0 {
        "Baru saja diperiksa — sistem sudah terbaru\n".to_string()
    } else {
        format!(
            "Baru saja diperiksa — {} pembaruan keamanan, {} pembaruan aplikasi tersedia\n",
            summary.security_count, summary.app_count
        )
    };
    tokio::fs::write(dir.join("last_update_check"), note).await
}

/// Menjalankan `pkexec /usr/bin/apt-get upgrade -y` dengan argumen terpisah.
pub async fn apply_system_upgrade_async() -> Result<(), FriendlyError> {
    let out = Command::new(PKEXEC_PATH)
        .args(["/usr/bin/apt-get", "upgrade", "-y"])
        .env_clear()
        .env("PATH", SANDBOXED_PATH_ENV)
        .env("LC_ALL", "C")
        .env("DEBIAN_FRONTEND", "noninteractive")
        .output()
        .await
        .map_err(|e| translate_error(None, &e.to_string()))?;

    if out.status.success() {
        Ok(())
    } else {
        let combined = format!(
            "{}\n{}",
            String::from_utf8_lossy(&out.stderr),
            String::from_utf8_lossy(&out.stdout)
        );
        Err(translate_error(out.status.code(), &combined))
    }
}

/// Memulai ulang komputer secara aman bila pengguna mencentang opsi mulai ulang otomatis.
pub async fn request_reboot_async() {
    let _ = Command::new("/usr/bin/systemctl")
        .arg("reboot")
        .status()
        .await;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn separates_security_and_application_updates_and_detects_core_packages() {
        let sample = "\
Listing...
firefox-esr/trixie-security 128.9.0esr-1~deb13u1 amd64 [upgradable from: 128.8.0esr-1~deb13u1]
linux-image-6.12.20-amd64/trixie-security 6.12.20-1 amd64 [upgradable from: 6.12.19-1]
libreoffice-writer/trixie 4:25.2.3-1 amd64 [upgradable from: 4:25.2.2-1]
celluloid/trixie 0.27-1 amd64 [upgradable from: 0.26-1]
";
        let summary = parse_upgradable_packages(sample);
        assert_eq!(summary.security_count, 2);
        assert_eq!(summary.app_count, 2);
        assert_eq!(summary.total(), 4);
        assert!(summary.includes_core_system);
    }

    #[test]
    fn handles_up_to_date_output_cleanly() {
        let summary = parse_upgradable_packages("Listing... Done\n");
        assert_eq!(summary.total(), 0);
        assert!(!summary.includes_core_system);
    }
}
