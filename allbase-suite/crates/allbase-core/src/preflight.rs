use std::path::Path;
use std::time::Duration;

use sysinfo::Disks;
use thiserror::Error;

/// Margin aman kapasitas ruang disk bebas (2× ukuran estimasi profil).
pub const DISK_SAFETY_MARGIN_MULTIPLIER: u64 = 2;

const BYTES_PER_MB: u64 = 1024 * 1024;

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum PreflightError {
    #[error("ruang disk tidak mencukupi: tersedia {available_mb} MB, dibutuhkan {required_mb} MB")]
    InsufficientDiskSpace { available_mb: u64, required_mb: u64 },
    #[error("sambungan internet tidak terdeteksi")]
    Offline,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreflightReport {
    pub available_disk_mb: u64,
    pub estimated_download_mb: u64,
    pub required_disk_mb: u64,
    pub disk_sufficient: bool,
    pub network_online: bool,
}

/// Menghitung kebutuhan disk dengan margin aman 2× dan memvalidasi terhadap kapasitas tersedia.
pub fn evaluate_disk_requirement(
    available_disk_mb: u64,
    estimasi_mb: u64,
) -> Result<u64, PreflightError> {
    let required_mb = estimasi_mb.saturating_mul(DISK_SAFETY_MARGIN_MULTIPLIER);
    if available_disk_mb < required_mb {
        return Err(PreflightError::InsufficientDiskSpace {
            available_mb: available_disk_mb,
            required_mb,
        });
    }
    Ok(required_mb)
}

/// Membaca ruang disk bebas (dalam MB) pada partisi yang memuat `target_path` melalui `sysinfo`.
#[must_use]
pub fn available_disk_mb_for_path(target_path: &Path) -> u64 {
    let Ok(disks) = Disks::new_with_refreshed_list() else {
        return 0;
    };
    let mut best_match_len = 0usize;
    let mut best_available: Option<u64> = None;

    for disk in &disks {
        let mount = disk.mount_point();
        if target_path.starts_with(mount) {
            let mount_len = mount.as_os_str().len();
            if mount_len >= best_match_len {
                best_match_len = mount_len;
                best_available = Some(disk.available_space() / BYTES_PER_MB);
            }
        }
    }

    best_available.unwrap_or_else(|| {
        disks
            .iter()
            .map(|d| d.available_space() / BYTES_PER_MB)
            .max()
            .unwrap_or(0)
    })
}

/// Memeriksa konektivitas jaringan ringan melalui koneksi TCP singkat (timeout pendek).
pub async fn check_network_connectivity(timeout: Duration) -> bool {
    let targets = [
        ("deb.debian.org", 443u16),
        ("1.1.1.1", 53u16),
        ("8.8.8.8", 53u16),
    ];

    for (host, port) in targets {
        if let Ok(Ok(_stream)) =
            tokio::time::timeout(timeout, tokio::net::TcpStream::connect((host, port))).await
        {
            return true;
        }
    }

    false
}

/// Menjalankan preflight lengkap (cek ruang disk bebas + konektivitas jaringan) tanpa blocking UI thread.
pub async fn run_preflight_check(
    estimasi_mb: u64,
    target_path: &Path,
    network_timeout: Duration,
) -> PreflightReport {
    let path_owned = target_path.to_path_buf();
    let available_disk_mb =
        tokio::task::spawn_blocking(move || available_disk_mb_for_path(&path_owned))
            .await
            .unwrap_or(0);

    let required_disk_mb = estimasi_mb.saturating_mul(DISK_SAFETY_MARGIN_MULTIPLIER);
    let disk_sufficient = evaluate_disk_requirement(available_disk_mb, estimasi_mb).is_ok();
    let network_online = check_network_connectivity(network_timeout).await;

    PreflightReport {
        available_disk_mb,
        estimated_download_mb: estimasi_mb,
        required_disk_mb,
        disk_sufficient,
        network_online,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disk_requirement_enforces_2x_safety_margin() {
        assert_eq!(evaluate_disk_requirement(640, 320), Ok(640));
        assert_eq!(evaluate_disk_requirement(2048, 680), Ok(1360));
        assert_eq!(
            evaluate_disk_requirement(639, 320),
            Err(PreflightError::InsufficientDiskSpace {
                available_mb: 639,
                required_mb: 640,
            })
        );
        assert_eq!(evaluate_disk_requirement(0, 0), Ok(0));
    }

    #[test]
    fn disk_requirement_saturates_safely_on_large_values() {
        assert!(matches!(
            evaluate_disk_requirement(1000, u64::MAX),
            Err(PreflightError::InsufficientDiskSpace {
                available_mb: 1000,
                required_mb: u64::MAX,
            })
        ));
    }

    #[test]
    fn reads_local_available_disk_space_cleanly() {
        let cwd = std::env::current_dir().unwrap_or_else(|_| std::path::PathBuf::from("."));
        let free_mb = available_disk_mb_for_path(&cwd);
        assert!(free_mb > 0, "expected positive available disk space on host");
    }
}
