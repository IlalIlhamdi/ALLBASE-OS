use std::path::{Path, PathBuf};

use allbase_core::system_paths::applications_dir;

use crate::package_meta::PackageMetadata;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstalledAppImage {
    pub name: String,
    pub slug: String,
    pub binary_path: PathBuf,
    pub desktop_path: PathBuf,
}

/// Direktori standar penyimpanan AppImage pengguna (`~/Applications/`).
#[must_use]
pub fn user_appimages_dir() -> PathBuf {
    if let Some(home) = std::env::var_os("HOME")
        && !home.is_empty()
    {
        return PathBuf::from(home).join("Applications");
    }
    if let Some(profile) = std::env::var_os("USERPROFILE")
        && !profile.is_empty()
    {
        return PathBuf::from(profile).join("Applications");
    }
    std::env::temp_dir().join("allbase-applications")
}

#[must_use]
pub fn sanitize_slug(input: &str) -> String {
    let mut out = String::new();
    for ch in input.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }
    let trimmed = out.trim_matches('-');
    if trimmed.is_empty() {
        "aplikasi".into()
    } else {
        trimmed.to_string()
    }
}

fn sanitize_desktop_single_line(input: &str, fallback: &str) -> String {
    let cleaned: String = input
        .chars()
        .filter(|c| !c.is_control())
        .collect::<String>()
        .trim()
        .to_string();
    if cleaned.is_empty() {
        fallback.to_string()
    } else {
        cleaned
    }
}

fn escape_desktop_exec_quoted(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        if ch.is_control() {
            continue;
        }
        match ch {
            '"' | '`' | '$' | '\\' => {
                out.push('\\');
                out.push(ch);
            }
            '%' => out.push_str("%%"),
            other => out.push(other),
        }
    }
    out
}

/// Menyusun isi berkas `.desktop` FreeDesktop yang sah untuk Whisker Menu
/// dengan sanitasi anti-injeksi baris baru dan kutipan sesuai Desktop Entry Specification.
#[must_use]
pub fn build_appimage_desktop_entry(
    app_name: &str,
    exec_path: &Path,
    icon_value: &str,
) -> String {
    let safe_name = sanitize_desktop_single_line(app_name, "Aplikasi Portabel");
    let safe_icon = sanitize_desktop_single_line(icon_value, "application-x-executable");
    let safe_exec = escape_desktop_exec_quoted(&exec_path.to_string_lossy());
    format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Name={safe_name}\n\
         Comment=Aplikasi portabel dipasang melalui ALLBASE OS\n\
         Exec=\"{safe_exec}\"\n\
         Icon={safe_icon}\n\
         Terminal=false\n\
         Categories=Utility;Application;\n\
         X-ALLBASE-AppImage=true\n"
    )
}

/// Memasang `.AppImage`: salin ke `~/Applications/`, set izin `0o755`, dan buat launcher `.desktop`.
pub async fn install_appimage_to_dir_async(
    meta: &PackageMetadata,
    target_apps_bin_dir: &Path,
    target_desktop_dir: &Path,
) -> Result<InstalledAppImage, String> {
    tokio::fs::create_dir_all(target_apps_bin_dir)
        .await
        .map_err(|_| "Gagal menyiapkan folder Aplikasi Anda.".to_string())?;
    tokio::fs::create_dir_all(target_desktop_dir)
        .await
        .map_err(|_| "Gagal menyiapkan folder menu aplikasi.".to_string())?;

    let slug = sanitize_slug(&meta.name);
    let dest_bin = target_apps_bin_dir.join(format!("{slug}.AppImage"));
    tokio::fs::copy(&meta.file_path, &dest_bin)
        .await
        .map_err(|_| "Gagal menyalin berkas aplikasi ke folder Aplikasi Anda.".to_string())?;

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let perms = std::fs::Permissions::from_mode(0o755);
        tokio::fs::set_permissions(&dest_bin, perms)
            .await
            .map_err(|_| "Gagal menyiapkan izin jalankan untuk aplikasi portabel.".to_string())?;
    }

    let icon_value = try_extract_appimage_icon(&dest_bin, &slug)
        .await
        .unwrap_or_else(|| "application-x-executable".into());

    let desktop_path = target_desktop_dir.join(format!("allbase-appimage-{slug}.desktop"));
    let desktop_body = build_appimage_desktop_entry(&meta.name, &dest_bin, &icon_value);
    tokio::fs::write(&desktop_path, desktop_body)
        .await
        .map_err(|_| "Gagal menambahkan pintasan aplikasi ke menu utama.".to_string())?;

    Ok(InstalledAppImage {
        name: meta.name.clone(),
        slug,
        binary_path: dest_bin,
        desktop_path,
    })
}

pub async fn install_appimage_async(meta: &PackageMetadata) -> Result<InstalledAppImage, String> {
    install_appimage_to_dir_async(meta, &user_appimages_dir(), &applications_dir()).await
}

#[cfg(target_os = "linux")]
async fn try_extract_appimage_icon(appimage_bin: &Path, slug: &str) -> Option<String> {
    use tokio::process::Command;

    let work = std::env::temp_dir().join(format!("allbase-icon-{slug}-{}", std::process::id()));
    tokio::fs::create_dir_all(&work).await.ok()?;

    let status = Command::new(appimage_bin)
        .arg("--appimage-extract")
        .arg(".DirIcon")
        .current_dir(&work)
        .status()
        .await
        .ok()?;

    let extracted = work.join("squashfs-root").join(".DirIcon");
    let result = if status.success() && extracted.is_file() {
        let icons_dir = allbase_core::system_paths::data_dir().join("icons");
        let _ = tokio::fs::create_dir_all(&icons_dir).await;
        let dest_icon = icons_dir.join(format!("{slug}.png"));
        if tokio::fs::copy(&extracted, &dest_icon).await.is_ok() {
            Some(dest_icon.to_string_lossy().to_string())
        } else {
            None
        }
    } else {
        None
    };

    let _ = tokio::fs::remove_dir_all(&work).await;
    result
}

#[cfg(not(target_os = "linux"))]
async fn try_extract_appimage_icon(_appimage_bin: &Path, _slug: &str) -> Option<String> {
    None
}

/// Menghapus berkas `.AppImage` beserta launcher `.desktop`-nya secara bersih.
pub async fn remove_appimage_async(binary_path: &Path, desktop_path: &Path) -> Result<(), String> {
    if binary_path.exists() {
        tokio::fs::remove_file(binary_path)
            .await
            .map_err(|_| "Gagal menghapus berkas aplikasi portabel.".to_string())?;
    }
    if desktop_path.exists() {
        let _ = tokio::fs::remove_file(desktop_path).await;
    }
    Ok(())
}

/// Mendaftar aplikasi portabel yang terpasang di `~/Applications/`.
pub async fn list_installed_appimages_async() -> Vec<InstalledAppImage> {
    let bin_dir = user_appimages_dir();
    let desk_dir = applications_dir();
    let Ok(mut entries) = tokio::fs::read_dir(&bin_dir).await else {
        return Vec::new();
    };

    let mut list = Vec::new();
    while let Ok(Some(entry)) = entries.next_entry().await {
        let path = entry.path();
        if path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("appimage"))
        {
            let stem = path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("aplikasi");
            let slug = sanitize_slug(stem);
            list.push(InstalledAppImage {
                name: stem.replace('-', " "),
                desktop_path: desk_dir.join(format!("allbase-appimage-{slug}.desktop")),
                slug,
                binary_path: path,
            });
        }
    }
    list
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::package_meta::PackageKind;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[tokio::test]
    async fn installs_and_removes_appimage_and_desktop_entry_cleanly()
    -> Result<(), Box<dyn std::error::Error>> {
        let stamp = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
        let root = std::env::temp_dir().join(format!("allbase_appimg_inst_{stamp}"));
        let src_dir = root.join("src");
        let bin_dir = root.join("Applications");
        let desk_dir = root.join("applications");
        std::fs::create_dir_all(&src_dir)?;

        let src_file = src_dir.join("CatatanKu-1.0.AppImage");
        std::fs::write(&src_file, b"\x7fELF\x02\x01\x01\x00AI\x02\x00")?;

        let meta = PackageMetadata {
            kind: PackageKind::AppImage,
            name: "Catatan Ku".into(),
            package_id: "catatan-ku".into(),
            version: "1.0".into(),
            size_label: "12 B".into(),
            description: "Uji aplikasi".into(),
            source_trusted: false,
            file_path: src_file,
            launch_hint: String::new(),
        };

        let installed = install_appimage_to_dir_async(&meta, &bin_dir, &desk_dir).await?;

        assert!(installed.binary_path.is_file());
        assert!(installed.desktop_path.is_file());
        let desk_txt = std::fs::read_to_string(&installed.desktop_path)?;
        assert!(desk_txt.contains("Name=Catatan Ku"));
        assert!(desk_txt.contains("X-ALLBASE-AppImage=true"));

        remove_appimage_async(&installed.binary_path, &installed.desktop_path).await?;
        assert!(!installed.binary_path.exists());
        assert!(!installed.desktop_path.exists());

        std::fs::remove_dir_all(&root)?;
        Ok(())
    }

    #[test]
    fn neutralizes_newline_and_quote_injection_in_desktop_entry() {
        let malicious_name = "Catatan\nExec=/bin/sh -c evil";
        let malicious_path = Path::new("/home/user/Applications/app\"$(id)%u.AppImage");
        let entry = build_appimage_desktop_entry(
            malicious_name,
            malicious_path,
            "icon\nHidden=true",
        );

        let exec_lines: Vec<&str> = entry.lines().filter(|l| l.starts_with("Exec=")).collect();
        assert_eq!(exec_lines.len(), 1, "must never inject a second Exec= key");
        assert!(!entry.contains("\nHidden=true"));
        assert!(exec_lines[0].contains("\\\""));
        assert!(exec_lines[0].contains("\\$"));
        assert!(exec_lines[0].contains("%%u"));
    }
}
