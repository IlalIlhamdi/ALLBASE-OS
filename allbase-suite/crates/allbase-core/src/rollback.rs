use std::collections::BTreeSet;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use thiserror::Error;
use tokio::io::AsyncWriteExt;
use tokio::process::Command;

use crate::security::is_protected_core_package;

pub const DPKG_QUERY_PATH: &str = "/usr/bin/dpkg-query";
pub const LEDGER_SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Error)]
pub enum RollbackError {
    #[error("gagal mengakses berkas ledger rollback: {0}")]
    Io(#[from] std::io::Error),
    #[error("format JSON ledger rollback tidak valid: {0}")]
    Json(#[from] serde_json::Error),
    #[error("profil '{0}' belum tercatat pada riwayat pemasangan")]
    ProfileNotFound(String),
    #[error("gagal membaca daftar paket terpasang sistem")]
    DpkgQueryFailed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstalledProfileRecord {
    pub profile_id: String,
    pub profile_name: String,
    pub installed_at_unix: u64,
    pub newly_installed_packages: Vec<String>,
    #[serde(default)]
    pub created_webapp_files: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstalledProfilesLedger {
    pub schema_version: u32,
    pub profiles: Vec<InstalledProfileRecord>,
}

impl Default for InstalledProfilesLedger {
    fn default() -> Self {
        Self {
            schema_version: LEDGER_SCHEMA_VERSION,
            profiles: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RollbackPlan {
    pub profile_id: String,
    pub profile_name: String,
    pub packages_to_remove: Vec<String>,
    pub protected_skipped: Vec<String>,
    pub webapps_to_remove: Vec<String>,
}

/// Mem-parse output `dpkg-query -W -f='${Status}\t${Package}\n'` dan mengambil paket yang benar-benar terpasang.
#[must_use]
pub fn parse_dpkg_query_output(output: &str) -> BTreeSet<String> {
    let mut installed = BTreeSet::new();
    for line in output.lines() {
        if let Some((status, pkg)) = line.split_once('\t')
            && status.trim() == "install ok installed"
        {
            let pkg_clean = pkg.trim();
            if !pkg_clean.is_empty() {
                installed.insert(pkg_clean.to_string());
            }
        }
    }
    installed
}

/// Menghitung daftar paket yang benar-benar *baru* terpasang (`after \ before`).
#[must_use]
pub fn diff_newly_installed(
    before: &BTreeSet<String>,
    after: &BTreeSet<String>,
) -> Vec<String> {
    after.difference(before).cloned().collect()
}

/// Mengambil snapshot paket terpasang saat ini secara non-blocking melalui `dpkg-query`.
pub async fn snapshot_installed_packages_async() -> Result<BTreeSet<String>, RollbackError> {
    let output = Command::new(DPKG_QUERY_PATH)
        .args(["-W", "-f=${Status}\t${Package}\n"])
        .output()
        .await?;

    if !output.status.success() {
        return Err(RollbackError::DpkgQueryFailed);
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    Ok(parse_dpkg_query_output(&stdout))
}

/// Membaca ledger `~/.local/share/allbase/installed_profiles.json` secara asinkron.
/// Bila berkas belum ada, mengembalikan ledger kosong yang valid.
pub async fn load_ledger_async(path: &Path) -> Result<InstalledProfilesLedger, RollbackError> {
    match tokio::fs::read_to_string(path).await {
        Ok(raw) => Ok(serde_json::from_str(&raw)?),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(InstalledProfilesLedger::default()),
        Err(e) => Err(RollbackError::Io(e)),
    }
}

/// Menyimpan ledger secara atomik (tulis ke file sementara, `sync_all`, lalu rename ke target).
pub async fn save_ledger_atomic_async(
    path: &Path,
    ledger: &InstalledProfilesLedger,
) -> Result<(), RollbackError> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    tokio::fs::create_dir_all(parent).await?;

    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("installed_profiles.json");
    let tmp_path = parent.join(format!(".{file_name}.tmp.{}.{stamp}", std::process::id()));

    let json = serde_json::to_string_pretty(ledger)?;
    let mut file = tokio::fs::File::create(&tmp_path).await?;
    file.write_all(json.as_bytes()).await?;
    file.write_all(b"\n").await?;
    file.sync_all().await?;
    drop(file);

    // Rename atomik di POSIX; di Windows lakukan penggantian aman bila target sudah ada.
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
        return Err(RollbackError::Io(err));
    }

    Ok(())
}

/// Mencatat atau memperbarui snapshot profil yang baru dipasang ke ledger secara atomik.
pub async fn record_profile_install_async(
    ledger_path: &Path,
    record: InstalledProfileRecord,
) -> Result<(), RollbackError> {
    let mut ledger = load_ledger_async(ledger_path).await?;
    ledger
        .profiles
        .retain(|existing| existing.profile_id != record.profile_id);
    ledger.profiles.push(record);
    save_ledger_atomic_async(ledger_path, &ledger).await
}

/// Menghapus entri profil dari ledger setelah rollback berhasil dijalankan.
pub async fn remove_profile_from_ledger_async(
    ledger_path: &Path,
    profile_id: &str,
) -> Result<(), RollbackError> {
    let mut ledger = load_ledger_async(ledger_path).await?;
    ledger.profiles.retain(|p| p.profile_id != profile_id);
    save_ledger_atomic_async(ledger_path, &ledger).await
}

/// Menyusun rencana rollback untuk satu `profile_id` dengan tetap melindungi paket inti sistem.
pub fn build_rollback_plan(
    ledger: &InstalledProfilesLedger,
    profile_id: &str,
) -> Result<RollbackPlan, RollbackError> {
    let record = ledger
        .profiles
        .iter()
        .find(|p| p.profile_id == profile_id)
        .ok_or_else(|| RollbackError::ProfileNotFound(profile_id.to_string()))?;

    let mut packages_to_remove = Vec::new();
    let mut protected_skipped = Vec::new();

    for pkg in &record.newly_installed_packages {
        if is_protected_core_package(pkg) {
            protected_skipped.push(pkg.clone());
        } else {
            packages_to_remove.push(pkg.clone());
        }
    }

    Ok(RollbackPlan {
        profile_id: record.profile_id.clone(),
        profile_name: record.profile_name.clone(),
        packages_to_remove,
        protected_skipped,
        webapps_to_remove: record.created_webapp_files.clone(),
    })
}

/// Membaca ledger dari disk lalu menyusun `RollbackPlan` untuk `profile_id`.
pub async fn build_rollback_plan_from_path_async(
    ledger_path: &Path,
    profile_id: &str,
) -> Result<RollbackPlan, RollbackError> {
    let ledger = load_ledger_async(ledger_path).await?;
    build_rollback_plan(&ledger, profile_id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_dpkg_query_and_computes_exact_newly_installed_diff() {
        let before_raw = "\
install ok installed\tbase-files
install ok installed\tzram-tools
deinstall ok config-files\told-pkg
";
        let after_raw = "\
install ok installed\tbase-files
install ok installed\tzram-tools
install ok installed\tgit
install ok installed\tnmap
install ok installed\tpreload
";

        let before = parse_dpkg_query_output(before_raw);
        let after = parse_dpkg_query_output(after_raw);

        assert!(!before.contains("old-pkg"));
        let diff = diff_newly_installed(&before, &after);
        assert_eq!(diff, vec!["git", "nmap", "preload"]);
    }

    #[tokio::test]
    async fn atomic_ledger_save_reload_and_rollback_plan_protect_core_packages()
    -> Result<(), Box<dyn std::error::Error>> {
        let stamp = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
        let dir = std::env::temp_dir().join(format!("allbase_rollback_{stamp}"));
        let ledger_path = dir.join("installed_profiles.json");

        let rec1 = InstalledProfileRecord {
            profile_id: "ultra_lite".into(),
            profile_name: "Mode Ultra Ringan (RAM 2 GB)".into(),
            installed_at_unix: 1_766_500_000,
            newly_installed_packages: vec![
                "zram-tools".into(),
                "earlyoom".into(),
                "preload".into(),
            ],
            created_webapp_files: vec![],
        };
        record_profile_install_async(&ledger_path, rec1).await?;

        let rec2 = InstalledProfileRecord {
            profile_id: "kantor".into(),
            profile_name: "Kantor & Pelajar".into(),
            installed_at_unix: 1_766_500_100,
            newly_installed_packages: vec!["libreoffice-writer".into(), "atril".into()],
            created_webapp_files: vec!["allbase-webapp-whatsapp-web.desktop".into()],
        };
        record_profile_install_async(&ledger_path, rec2).await?;

        let loaded = load_ledger_async(&ledger_path).await?;
        assert_eq!(loaded.profiles.len(), 2);

        let ultra_plan = build_rollback_plan(&loaded, "ultra_lite")?;
        assert_eq!(ultra_plan.packages_to_remove, vec!["earlyoom", "preload"]);
        assert_eq!(ultra_plan.protected_skipped, vec!["zram-tools"]);

        let kantor_plan = build_rollback_plan_from_path_async(&ledger_path, "kantor").await?;
        assert_eq!(
            kantor_plan.packages_to_remove,
            vec!["libreoffice-writer", "atril"]
        );
        assert_eq!(
            kantor_plan.webapps_to_remove,
            vec!["allbase-webapp-whatsapp-web.desktop"]
        );

        let _ = std::fs::remove_dir_all(&dir);
        Ok(())
    }
}
