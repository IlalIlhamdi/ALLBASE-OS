use std::process::Stdio;

use thiserror::Error;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;
use tokio::sync::mpsc;

use crate::apt_parser::{AptProgressEvent, parse_apt_event};
use crate::error_translator::{FriendlyError, translate_error};
use crate::polkit::{PKEXEC_PATH, SANDBOXED_PATH_ENV};
use crate::security::{check_removal_safety, validate_debian_package_name};

pub const APT_GET_PATH: &str = "/usr/bin/apt-get";

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum AptRunnerError {
    #[error("daftar paket tidak boleh kosong")]
    EmptyPackageList,
    #[error("nama paket tidak valid: '{0}'")]
    InvalidPackageName(String),
    #[error("paket sistem inti dilindungi dan tidak dapat dihapus: '{0}'")]
    ProtectedCorePackage(String),
}

/// Event non-blocking yang dialirkan dari `apt_runner` ke UI melalui `mpsc` channel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AptStreamEvent {
    Progress(AptProgressEvent),
    TechnicalLine(String),
    Finished,
    Failed(FriendlyError),
}

/// Menyusun argumen terpisah aman untuk `pkexec /usr/bin/apt-get update` (tanpa `sh -c`).
#[must_use]
pub fn build_apt_update_args() -> (&'static str, Vec<String>) {
    (
        PKEXEC_PATH,
        vec![APT_GET_PATH.to_string(), "update".to_string()],
    )
}

/// Menyusun argumen terpisah aman untuk `pkexec /usr/bin/apt-get install -y --no-install-recommends -- <pkgs...>`.
pub fn build_apt_install_args(
    packages: &[String],
) -> Result<(&'static str, Vec<String>), AptRunnerError> {
    if packages.is_empty() {
        return Err(AptRunnerError::EmptyPackageList);
    }

    let mut args = vec![
        APT_GET_PATH.to_string(),
        "install".to_string(),
        "-y".to_string(),
        "--no-install-recommends".to_string(),
        "--".to_string(),
    ];

    for pkg in packages {
        validate_debian_package_name(pkg)
            .map_err(|_| AptRunnerError::InvalidPackageName(pkg.clone()))?;
        args.push(pkg.clone());
    }

    Ok((PKEXEC_PATH, args))
}

/// Menyusun argumen terpisah aman untuk penghapusan paket rollback (`remove -y -- <pkgs...>`)
/// dengan proteksi ganda terhadap paket sistem inti.
pub fn build_apt_remove_args(
    packages: &[String],
) -> Result<(&'static str, Vec<String>), AptRunnerError> {
    if packages.is_empty() {
        return Err(AptRunnerError::EmptyPackageList);
    }

    let mut args = vec![
        APT_GET_PATH.to_string(),
        "remove".to_string(),
        "-y".to_string(),
        "--".to_string(),
    ];

    for pkg in packages {
        check_removal_safety(pkg, &[]).map_err(|err| match err {
            crate::security::SecurityError::ProtectedCorePackage { .. } => {
                AptRunnerError::ProtectedCorePackage(pkg.clone())
            }
            _ => AptRunnerError::InvalidPackageName(pkg.clone()),
        })?;
        args.push(pkg.clone());
    }

    Ok((PKEXEC_PATH, args))
}

/// Menjalankan `pkexec /usr/bin/apt-get` dengan argumen terpisah, `LC_ALL=C`, dan streaming
/// stdout/stderr secara non-blocking melalui kanal `mpsc`.
async fn run_pkexec_streaming(
    program: &str,
    args: &[String],
    tx: &mpsc::Sender<AptStreamEvent>,
) -> Result<(), FriendlyError> {
    let mut child = Command::new(program)
        .args(args)
        .env_clear()
        .env("PATH", SANDBOXED_PATH_ENV)
        .env("LC_ALL", "C")
        .env("LANG", "C.UTF-8")
        .env("DEBIAN_FRONTEND", "noninteractive")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| translate_error(None, &e.to_string()))?;

    let stdout = child.stdout.take();
    let stderr = child.stderr.take();

    let tx_out = tx.clone();
    let stdout_task = tokio::spawn(async move {
        let mut collected = String::new();
        if let Some(out) = stdout {
            let mut lines = BufReader::new(out).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                if collected.len() < 16_384 {
                    collected.push_str(&line);
                    collected.push('\n');
                }
                if let Some(ev) = parse_apt_event(&line) {
                    let _ = tx_out.send(AptStreamEvent::Progress(ev)).await;
                }
                let _ = tx_out.send(AptStreamEvent::TechnicalLine(line)).await;
            }
        }
        collected
    });

    let tx_err = tx.clone();
    let stderr_task = tokio::spawn(async move {
        let mut collected = String::new();
        if let Some(err) = stderr {
            let mut lines = BufReader::new(err).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                if collected.len() < 16_384 {
                    collected.push_str(&line);
                    collected.push('\n');
                }
                let _ = tx_err.send(AptStreamEvent::TechnicalLine(line)).await;
            }
        }
        collected
    });

    let status = child
        .wait()
        .await
        .map_err(|e| translate_error(None, &e.to_string()))?;

    let out_log = stdout_task.await.unwrap_or_default();
    let err_log = stderr_task.await.unwrap_or_default();

    if status.success() {
        Ok(())
    } else {
        let combined = format!("{err_log}\n{out_log}");
        Err(translate_error(status.code(), &combined))
    }
}

/// Menjalankan `pkexec apt-get update` dilanjutkan `pkexec apt-get install -y --no-install-recommends`
/// secara non-blocking dan mengalirkan progres melalui kanal `mpsc`.
pub async fn run_apt_update_and_install(
    packages: &[String],
    tx: mpsc::Sender<AptStreamEvent>,
) -> Result<(), FriendlyError> {
    let (install_program, install_args) =
        build_apt_install_args(packages).map_err(|_| FriendlyError {
            judul: "Daftar Aplikasi Tidak Valid".into(),
            penjelasan: "Sebagian nama paket aplikasi tidak sesuai standar keamanan katalog resmi."
                .into(),
            solusi: "Pilih profil bawaan yang tersedia dan ulangi pemasangan.".into(),
            dapat_diulang: false,
        })?;

    let (update_program, update_args) = build_apt_update_args();
    if let Err(err) = run_pkexec_streaming(update_program, &update_args, &tx).await {
        let _ = tx.send(AptStreamEvent::Failed(err.clone())).await;
        return Err(err);
    }

    if let Err(err) = run_pkexec_streaming(install_program, &install_args, &tx).await {
        let _ = tx.send(AptStreamEvent::Failed(err.clone())).await;
        return Err(err);
    }

    let _ = tx.send(AptStreamEvent::Finished).await;
    Ok(())
}

/// Menjalankan penghapusan paket rollback secara aman dan non-blocking.
pub async fn run_apt_remove_streaming(
    packages: &[String],
    tx: mpsc::Sender<AptStreamEvent>,
) -> Result<(), FriendlyError> {
    let (remove_program, remove_args) =
        build_apt_remove_args(packages).map_err(|_| FriendlyError {
            judul: "Pembatalan Profil Dibatasi Demi Keamanan".into(),
            penjelasan: "Beberapa komponen termasuk bagian inti sistem ALLBASE OS sehingga tidak dapat dihapus."
                .into(),
            solusi: "Sistem tetap aman digunakan tanpa perlu menghapus komponen inti.".into(),
            dapat_diulang: false,
        })?;

    if let Err(err) = run_pkexec_streaming(remove_program, &remove_args, &tx).await {
        let _ = tx.send(AptStreamEvent::Failed(err.clone())).await;
        return Err(err);
    }

    let _ = tx.send(AptStreamEvent::Finished).await;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_safe_update_and_install_args_without_shell() -> Result<(), AptRunnerError> {
        let (upd_prog, upd_args) = build_apt_update_args();
        assert_eq!(upd_prog, "/usr/bin/pkexec");
        assert_eq!(upd_args, vec!["/usr/bin/apt-get", "update"]);

        let pkgs = vec!["libreoffice-writer".to_string(), "atril".to_string()];
        let (inst_prog, inst_args) = build_apt_install_args(&pkgs)?;
        assert_eq!(inst_prog, "/usr/bin/pkexec");
        assert_eq!(
            inst_args,
            vec![
                "/usr/bin/apt-get",
                "install",
                "-y",
                "--no-install-recommends",
                "--",
                "libreoffice-writer",
                "atril",
            ]
        );
        Ok(())
    }

    #[test]
    fn rejects_empty_or_injected_packages_and_protects_core_packages_on_remove() {
        assert_eq!(
            build_apt_install_args(&[]),
            Err(AptRunnerError::EmptyPackageList)
        );
        assert_eq!(
            build_apt_install_args(&["git; sh".to_string()]),
            Err(AptRunnerError::InvalidPackageName("git; sh".to_string()))
        );
        assert_eq!(
            build_apt_remove_args(&["mate-polkit".to_string()]),
            Err(AptRunnerError::ProtectedCorePackage(
                "mate-polkit".to_string()
            ))
        );
        assert_eq!(
            build_apt_remove_args(&["zram-tools".to_string()]),
            Err(AptRunnerError::ProtectedCorePackage(
                "zram-tools".to_string()
            ))
        );
    }
}
