use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};

use allbase_core::security::{
    validate_deb_architecture, validate_debian_package_name, validate_local_deb_file,
};
use tokio::process::Command;

const ELF_MAGIC: &[u8; 4] = b"\x7fELF";
const MAX_APPIMAGE_BYTES: u64 = 4 * 1024 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PackageKind {
    Deb,
    AppImage,
}

impl PackageKind {
    #[must_use]
    pub const fn label_id(self) -> &'static str {
        match self {
            Self::Deb => "Paket Aplikasi Standar",
            Self::AppImage => "Aplikasi Portabel",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackageMetadata {
    pub kind: PackageKind,
    pub name: String,
    pub package_id: String,
    pub version: String,
    pub size_label: String,
    pub description: String,
    pub source_trusted: bool,
    pub file_path: PathBuf,
    pub launch_hint: String,
}

#[must_use]
pub fn format_file_size(bytes: u64) -> String {
    if bytes >= 1024 * 1024 {
        format!("{:.1} MB", (bytes as f64) / (1024.0 * 1024.0))
    } else if bytes >= 1024 {
        format!("{:.0} KB", (bytes as f64) / 1024.0)
    } else {
        format!("{bytes} B")
    }
}

#[must_use]
pub fn is_trusted_source(path: &Path) -> bool {
    let text = path.to_string_lossy();
    text.starts_with("/usr/share/allbase") || text.starts_with("/var/cache/apt/archives")
}

/// Mem-parse keluaran `dpkg-deb -I` secara aman (Package, Version, Architecture, Description).
pub fn parse_dpkg_deb_info(stdout: &str) -> Result<(String, String, String, String), String> {
    let mut package = String::new();
    let mut version = String::new();
    let mut arch = String::new();
    let mut description = String::new();

    for line in stdout.lines() {
        let trimmed = line.trim();
        if let Some(v) = trimmed.strip_prefix("Package:") {
            package = v.trim().to_string();
        } else if let Some(v) = trimmed.strip_prefix("Version:") {
            version = v.trim().to_string();
        } else if let Some(v) = trimmed.strip_prefix("Architecture:") {
            arch = v.trim().to_string();
        } else if let Some(v) = trimmed.strip_prefix("Description:") {
            description = v.trim().to_string();
        }
    }

    if package.is_empty() || validate_debian_package_name(&package).is_err() {
        return Err("Nama aplikasi pada berkas pemasang tidak valid.".into());
    }
    if !arch.is_empty() && validate_deb_architecture(&arch).is_err() {
        return Err("Berkas pemasang ini tidak cocok untuk komputer 64-bit Anda.".into());
    }
    if version.is_empty() {
        version = "1.0".into();
    }
    if description.is_empty() {
        description = "Aplikasi tambahan siap dipasang di ALLBASE OS.".into();
    }

    Ok((package, version, arch, description))
}

/// Memvalidasi berkas `.AppImage` lokal (regular file, ekstensi `.AppImage`, ukuran wajar, magic ELF).
pub fn validate_local_appimage_file(path: &Path) -> Result<(PathBuf, u64), String> {
    let canonical = fs::canonicalize(path)
        .map_err(|_| "Berkas aplikasi tidak ditemukan atau tidak dapat dibaca.".to_string())?;
    let meta = fs::metadata(&canonical)
        .map_err(|_| "Informasi berkas aplikasi tidak dapat dibaca.".to_string())?;
    if !meta.is_file() {
        return Err("Target yang dipilih bukan berkas aplikasi yang sah.".into());
    }

    let is_appimage = canonical
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("appimage"));
    if !is_appimage {
        return Err("Berkas yang dipilih bukan format aplikasi portabel yang didukung.".into());
    }

    let size = meta.len();
    if size == 0 || size > MAX_APPIMAGE_BYTES {
        return Err("Ukuran berkas aplikasi tidak valid.".into());
    }

    let mut file = File::open(&canonical)
        .map_err(|_| "Berkas aplikasi tidak dapat dibuka untuk pemeriksaan.".to_string())?;
    let mut header = [0u8; 12];
    file.read_exact(&mut header)
        .map_err(|_| "Berkas aplikasi terlalu kecil atau rusak.".to_string())?;

    if &header[0..4] != ELF_MAGIC {
        return Err("Berkas ini bukan aplikasi portabel yang sah atau kondisinya rusak.".into());
    }

    Ok((canonical, size))
}

/// Mengekstrak nama ramah dan versi dari nama berkas `.AppImage` (mis. `Obsidian-1.7.7.AppImage`).
#[must_use]
pub fn parse_appimage_filename(file_name: &str) -> (String, String) {
    let stem = file_name
        .strip_suffix(".AppImage")
        .or_else(|| file_name.strip_suffix(".appimage"))
        .unwrap_or(file_name);

    let tokens: Vec<&str> = stem.split(['-', '_']).filter(|t| !t.is_empty()).collect();
    if tokens.is_empty() {
        return ("Aplikasi Portabel".into(), "Portabel".into());
    }

    let mut name_parts = Vec::new();
    let mut version = String::new();
    for tok in tokens {
        if version.is_empty()
            && tok
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_digit() || (c == 'v' && tok.len() > 1))
        {
            version = tok.trim_start_matches('v').to_string();
        } else if !tok.eq_ignore_ascii_case("x86")
            && !tok.eq_ignore_ascii_case("64")
            && !tok.eq_ignore_ascii_case("amd64")
            && !tok.eq_ignore_ascii_case("linux")
            && version.is_empty()
        {
            name_parts.push(tok);
        }
    }

    let friendly_name = if name_parts.is_empty() {
        stem.to_string()
    } else {
        name_parts.join(" ")
    };
    if version.is_empty() {
        version = "Portabel".into();
    }

    (friendly_name, version)
}

/// Memeriksa metadata berkas `.deb` atau `.AppImage` secara non-root & non-blocking.
pub async fn inspect_package_file_async(path: &Path) -> Result<PackageMetadata, String> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();

    if ext == "deb" {
        let canonical = validate_local_deb_file(path)
            .map_err(|e| allbase_core::map_security_error(&e).description)?;
        let size = fs::metadata(&canonical).map(|m| m.len()).unwrap_or(0);

        let out = Command::new("dpkg-deb")
            .arg("-I")
            .arg("--")
            .arg(&canonical)
            .output()
            .await
            .map_err(|_| "Pemeriksa paket aplikasi belum tersedia di sistem ini.".to_string())?;
        if !out.status.success() {
            return Err("Berkas pemasang tidak dapat dibaca atau kondisinya rusak.".into());
        }

        let (pkg, version, _arch, desc) =
            parse_dpkg_deb_info(&String::from_utf8_lossy(&out.stdout))?;

        Ok(PackageMetadata {
            kind: PackageKind::Deb,
            name: pkg.clone(),
            package_id: pkg.clone(),
            version,
            size_label: format_file_size(size),
            description: desc,
            source_trusted: is_trusted_source(&canonical),
            file_path: canonical,
            launch_hint: pkg,
        })
    } else if ext == "appimage" {
        let (canonical, size) = validate_local_appimage_file(path)?;
        let fname = canonical
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("Aplikasi.AppImage");
        let (name, version) = parse_appimage_filename(fname);
        let slug: String = name
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() {
                    c.to_ascii_lowercase()
                } else {
                    '-'
                }
            })
            .collect();

        Ok(PackageMetadata {
            kind: PackageKind::AppImage,
            name,
            package_id: slug.trim_matches('-').to_string(),
            version,
            size_label: format_file_size(size),
            description: "Aplikasi portabel yang akan disimpan rapi di folder Aplikasi Anda dan ditambahkan ke menu utama.".into(),
            source_trusted: is_trusted_source(&canonical),
            file_path: canonical,
            launch_hint: String::new(),
        })
    } else {
        Err("Format berkas belum didukung. Pilih berkas pemasang aplikasi resmi atau aplikasi portabel.".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use allbase_core::security::is_protected_core_package;
    use std::io::Write;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn parses_dpkg_deb_info_and_rejects_wrong_arch_or_bad_pkg() -> Result<(), String> {
        let sample = "\
 new Debian package, version 2.0.
 size 1542032 bytes: control archive=1024 bytes.
 Package: obsidian-notes
 Version: 1.7.7
 Architecture: amd64
 Description: Aplikasi catatan pribadi modern
  Mendukung dokumen Markdown lengkap.
";
        let (pkg, ver, arch, desc) = parse_dpkg_deb_info(sample)?;
        assert_eq!(pkg, "obsidian-notes");
        assert_eq!(ver, "1.7.7");
        assert_eq!(arch, "amd64");
        assert!(desc.contains("catatan pribadi"));

        let wrong_arch = "Package: demo-app\nVersion: 1.0\nArchitecture: arm64\n";
        assert!(parse_dpkg_deb_info(wrong_arch).is_err());

        let bad_pkg = "Package: bad;sh\nVersion: 1.0\nArchitecture: amd64\n";
        assert!(parse_dpkg_deb_info(bad_pkg).is_err());
        Ok(())
    }

    #[test]
    fn validates_appimage_elf_header_and_filename_metadata()
    -> Result<(), Box<dyn std::error::Error>> {
        let (name, ver) = parse_appimage_filename("Obsidian-1.7.7-x86_64.AppImage");
        assert_eq!(name, "Obsidian");
        assert_eq!(ver, "1.7.7");

        let stamp = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
        let dir = std::env::temp_dir().join(format!("allbase_appimg_test_{stamp}"));
        fs::create_dir_all(&dir)?;

        let valid = dir.join("DemoApp-2.1.AppImage");
        let mut f = File::create(&valid)?;
        f.write_all(b"\x7fELF\x02\x01\x01\x00AI\x02\x00\x00\x00\x00\x00")?;
        drop(f);
        assert!(validate_local_appimage_file(&valid).is_ok());

        let spoofed = dir.join("Fake.AppImage");
        fs::write(&spoofed, b"#!/bin/sh\necho bad\n")?;
        assert!(validate_local_appimage_file(&spoofed).is_err());

        fs::remove_dir_all(&dir)?;
        Ok(())
    }

    #[test]
    fn core_package_protection_guard_blocks_all_critical_system_packages() {
        for critical in [
            "debianutils",
            "apt",
            "dpkg",
            "systemd",
            "xfce4-session",
            "lightdm",
            "network-manager",
            "calamares",
            "mate-polkit",
            "allbase-settings",
            "allbase-installer",
            "allbase-control",
            "linux-image-6.12.20-amd64",
        ] {
            assert!(
                is_protected_core_package(critical),
                "core package '{critical}' MUST be protected from removal"
            );
        }
        assert!(!is_protected_core_package("gimp"));
        assert!(!is_protected_core_package("inkscape"));
    }
}
