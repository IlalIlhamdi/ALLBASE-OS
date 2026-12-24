use std::path::PathBuf;

use allbase_core::apt_runner::{AptStreamEvent, run_apt_remove_streaming};
use allbase_core::catalog::{AppCatalog, parse_catalog_toml};
use allbase_core::security::{
    check_removal_safety, is_protected_core_package, parse_apt_simulate_removals,
};
use tokio::sync::mpsc;

use crate::appimage::{list_installed_appimages_async, remove_appimage_async};

const EMBEDDED_CATALOG: &str = include_str!("../../../data/catalog.toml");

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InstalledSource {
    DebPackage(String),
    AppImage {
        binary_path: PathBuf,
        desktop_path: PathBuf,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstalledAppItem {
    pub id: String,
    pub name: String,
    pub subtitle: String,
    pub kind_badge: String,
    pub protected_core: bool,
    pub source: InstalledSource,
}

/// Memuat daftar aplikasi terpasang (katalog + paket sistem terpantau + AppImage di `~/Applications`).
pub async fn load_installed_apps_async() -> Vec<InstalledAppItem> {
    let mut items = Vec::new();

    if let Ok(catalog) = parse_catalog_toml(EMBEDDED_CATALOG) {
        append_catalog_items(&catalog, &mut items);
    }

    for appimg in list_installed_appimages_async().await {
        items.push(InstalledAppItem {
            id: format!("appimage:{}", appimg.slug),
            name: appimg.name,
            subtitle: "Aplikasi portabel di folder Aplikasi Anda".into(),
            kind_badge: "Portabel".into(),
            protected_core: false,
            source: InstalledSource::AppImage {
                binary_path: appimg.binary_path,
                desktop_path: appimg.desktop_path,
            },
        });
    }

    items
}

fn append_catalog_items(catalog: &AppCatalog, items: &mut Vec<InstalledAppItem>) {
    for app in &catalog.apps {
        let protected = !app.removable || is_protected_core_package(&app.package_name);
        items.push(InstalledAppItem {
            id: format!("deb:{}", app.package_name),
            name: app.name.clone(),
            subtitle: app.summary.clone(),
            kind_badge: app.category.clone(),
            protected_core: protected,
            source: InstalledSource::DebPackage(app.package_name.clone()),
        });
    }
}

/// Menghapus 1 aplikasi secara aman dengan proteksi keras paket inti.
pub async fn remove_installed_app_async(item: &InstalledAppItem) -> Result<String, String> {
    if item.protected_core {
        return Err(
            "Aplikasi ini adalah bagian penting dari sistem ALLBASE OS sehingga dilindungi agar komputer tetap stabil."
                .into(),
        );
    }

    match &item.source {
        InstalledSource::DebPackage(pkg) => {
            let simulated_removals = simulate_deb_removal_removals(pkg).await?;
            check_removal_safety(pkg, &simulated_removals)
                .map_err(|e| allbase_core::map_security_error(&e).description)?;

            let (tx, mut rx) = mpsc::channel::<AptStreamEvent>(32);
            let pkg_owned = vec![pkg.clone()];
            let handle =
                tokio::spawn(async move { run_apt_remove_streaming(&pkg_owned, tx).await });
            while rx.recv().await.is_some() {}

            match handle.await {
                Ok(Ok(())) => Ok(format!("Aplikasi '{}' berhasil dihapus.", item.name)),
                Ok(Err(err)) => Err(format!("{}: {}", err.judul, err.penjelasan)),
                Err(_) => Err("Proses penghapusan aplikasi terhenti sementara.".into()),
            }
        }
        InstalledSource::AppImage {
            binary_path,
            desktop_path,
        } => {
            remove_appimage_async(binary_path, desktop_path).await?;
            Ok(format!("Aplikasi portabel '{}' berhasil dihapus.", item.name))
        }
    }
}

/// Pemeriksaan dependensi terbalik non-root (`apt-get --simulate remove -- <pkg>`)
/// untuk mencegah penghapusan paket yang menarik turun komponen inti sistem.
#[cfg(target_os = "linux")]
async fn simulate_deb_removal_removals(pkg: &str) -> Result<Vec<String>, String> {
    use allbase_core::polkit::SANDBOXED_PATH_ENV;
    use tokio::process::Command;

    if !std::path::Path::new("/usr/bin/apt-get").is_file() {
        return Ok(Vec::new());
    }

    let out = Command::new("/usr/bin/apt-get")
        .args(["--simulate", "remove", "--", pkg])
        .env_clear()
        .env("PATH", SANDBOXED_PATH_ENV)
        .env("LC_ALL", "C")
        .output()
        .await
        .map_err(|_| "Pemeriksaan keamanan sebelum penghapusan gagal dijalankan.".to_string())?;

    if !out.status.success() {
        return Err(
            "Pemeriksaan keamanan penghapusan belum dapat diselesaikan. Coba lagi beberapa saat."
                .into(),
        );
    }

    Ok(parse_apt_simulate_removals(&String::from_utf8_lossy(
        &out.stdout,
    )))
}

#[cfg(not(target_os = "linux"))]
async fn simulate_deb_removal_removals(_pkg: &str) -> Result<Vec<String>, String> {
    let _ = parse_apt_simulate_removals("");
    Ok(Vec::new())
}
