use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};

/// Ukuran maksimum berkas `.deb` lokal yang diizinkan untuk diverifikasi (2 GiB).
pub const MAX_DEB_SIZE_BYTES: u64 = 2 * 1024 * 1024 * 1024;

/// Header magic arsip Debian (`.deb` adalah arsip `ar` standar).
pub const DEB_ARCHIVE_MAGIC: &[u8; 8] = b"!<arch>\n";

/// Daftar paket inti sistem yang dilarang dihapus oleh `allbase-installer` dan helper Polkit.
pub const PROTECTED_CORE_PACKAGES: &[&str] = &[
    // Kernel, Boot & Dasar Sistem
    "debianutils",
    "initramfs-tools",
    "systemd",
    "systemd-sysv",
    "udev",
    "dbus",
    "dbus-x11",
    "base-files",
    "base-passwd",
    "libc6",
    "apt",
    "dpkg",
    "polkitd",
    "pkexec",
    "sudo",
    "login",
    "passwd",
    "calamares",
    "calamares-settings-debian",
    // Jaringan, Firmware & Keamanan
    "network-manager",
    "network-manager-gnome",
    "wpasupplicant",
    "ufw",
    "ca-certificates",
    "isc-dhcp-client",
    // Desktop Xfce 4.20 & Display
    "xorg",
    "lightdm",
    "lightdm-gtk-greeter",
    "slick-greeter",
    "xfce4-session",
    "xfwm4",
    "xfdesktop4",
    "xfce4-panel",
    "xfce4-settings",
    "xfce4-whiskermenu-plugin",
    "picom",
    "thunar",
    "policykit-1-gnome",
    "mate-polkit",
    "lxpolkit",
    // Komponen Inti & Pemulihan ALLBASE OS
    "zram-tools",
    "timeshift",
    "allbase-suite",
    "allbase-core",
    "allbase-installer",
    "allbase-settings",
    "allbase-welcome",
    "allbase-desktop-config",
];

/// Awalan nama paket inti sistem yang dilarang dihapus.
pub const PROTECTED_CORE_PREFIXES: &[&str] = &[
    "linux-image-",
    "grub-",
    "grub2-",
    "firmware-",
    "xserver-xorg",
    "allbase-",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SecurityError {
    InvalidPackageName,
    ProtectedCorePackage {
        package: String,
        affected_core: String,
    },
    InvalidDebPath,
    InvalidDebExtension,
    InvalidDebSize,
    InvalidDebMagic,
    UnsupportedArchitecture,
    InvalidActionArgument,
    IoError(io::ErrorKind),
}

/// Memvalidasi nama paket sesuai Debian Policy (panjang 2–128, diawali `[a-z0-9]`,
/// hanya memuat `[a-z0-9+.-]`, tanpa spasi, slash, `..`, atau karakter shell).
pub fn validate_debian_package_name(name: &str) -> Result<(), SecurityError> {
    let bytes = name.as_bytes();
    if bytes.len() < 2 || bytes.len() > 128 {
        return Err(SecurityError::InvalidPackageName);
    }

    if !(bytes[0].is_ascii_lowercase() || bytes[0].is_ascii_digit()) {
        return Err(SecurityError::InvalidPackageName);
    }

    if name.contains("..") {
        return Err(SecurityError::InvalidPackageName);
    }

    for &b in &bytes[1..] {
        let allowed =
            b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'+' | b'.' | b'-');
        if !allowed {
            return Err(SecurityError::InvalidPackageName);
        }
    }

    Ok(())
}

/// Memeriksa apakah suatu nama paket termasuk paket sistem inti ALLBASE OS yang dilindungi.
/// Menangani huruf kapital, qualifier multi-arch (`:amd64`, `:all`, `:i386`), serta menolak
/// karakter wildcard/glob (`*`, `?`, `[`, `]`) secara fail-closed agar proteksi tidak dapat di-bypass.
#[must_use]
pub fn is_protected_core_package(name: &str) -> bool {
    let normalized = name.trim().to_ascii_lowercase();
    if normalized.is_empty()
        || normalized
            .chars()
            .any(|c| matches!(c, '*' | '?' | '[' | ']') || c.is_whitespace() || c.is_control())
    {
        return true;
    }

    let base_pkg = normalized.split(':').next().unwrap_or(&normalized);
    if base_pkg.is_empty() || PROTECTED_CORE_PACKAGES.contains(&base_pkg) {
        return true;
    }

    PROTECTED_CORE_PREFIXES
        .iter()
        .any(|prefix| base_pkg.starts_with(prefix))
}

/// Mem-parse baris `Remv <paket> ...` dari output `apt-get --simulate remove`
/// (menormalisasi qualifier multi-arch seperti `libc6:amd64` -> `libc6`).
#[must_use]
pub fn parse_apt_simulate_removals(simulate_stdout: &str) -> Vec<String> {
    simulate_stdout
        .lines()
        .filter_map(|line| {
            let trimmed = line.trim_start();
            let rest = trimmed.strip_prefix("Remv ")?;
            let raw_pkg = rest.split_whitespace().next()?;
            let base_pkg = raw_pkg.split(':').next().unwrap_or(raw_pkg);
            (!base_pkg.is_empty()).then(|| base_pkg.to_string())
        })
        .collect()
}

/// Pemeriksaan ganda keamanan penghapusan paket:
/// 1) validasi nama paket dan daftar blokir langsung,
/// 2) pengecekan seluruh paket terdampak hasil simulasi penghapusan.
pub fn check_removal_safety(
    target_package: &str,
    simulated_removals: &[String],
) -> Result<(), SecurityError> {
    validate_debian_package_name(target_package)?;

    if is_protected_core_package(target_package) {
        return Err(SecurityError::ProtectedCorePackage {
            package: target_package.to_string(),
            affected_core: target_package.to_string(),
        });
    }

    for removed in simulated_removals {
        if is_protected_core_package(removed) {
            return Err(SecurityError::ProtectedCorePackage {
                package: target_package.to_string(),
                affected_core: removed.clone(),
            });
        }
    }

    Ok(())
}

/// Memvalidasi berkas `.deb` lokal sebelum inspeksi `dpkg-deb` non-root dan konfirmasi pengguna.
pub fn validate_local_deb_file(path: &Path) -> Result<PathBuf, SecurityError> {
    let canonical = fs::canonicalize(path).map_err(|e| SecurityError::IoError(e.kind()))?;
    let metadata = fs::metadata(&canonical).map_err(|e| SecurityError::IoError(e.kind()))?;

    if !metadata.is_file() {
        return Err(SecurityError::InvalidDebPath);
    }

    let is_deb_ext = canonical
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("deb"));
    if !is_deb_ext {
        return Err(SecurityError::InvalidDebExtension);
    }

    let size = metadata.len();
    if size == 0 || size > MAX_DEB_SIZE_BYTES {
        return Err(SecurityError::InvalidDebSize);
    }

    let mut file = File::open(&canonical).map_err(|e| SecurityError::IoError(e.kind()))?;
    let mut magic = [0u8; 8];
    file.read_exact(&mut magic)
        .map_err(|_| SecurityError::InvalidDebMagic)?;

    if &magic != DEB_ARCHIVE_MAGIC {
        return Err(SecurityError::InvalidDebMagic);
    }

    Ok(canonical)
}

/// Memastikan arsitektur `.deb` kompatibel dengan ALLBASE Lite v1.0 (`amd64` atau `all`).
pub fn validate_deb_architecture(arch: &str) -> Result<(), SecurityError> {
    match arch.trim() {
        "amd64" | "all" => Ok(()),
        _ => Err(SecurityError::UnsupportedArchitecture),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn accepts_valid_debian_package_names() {
        for pkg in [
            "firefox-esr",
            "libreoffice-writer",
            "celluloid",
            "g++",
            "libssl3t64",
            "python3.13",
            "zram-tools",
        ] {
            assert!(validate_debian_package_name(pkg).is_ok(), "failed on {pkg}");
        }
    }

    #[test]
    fn rejects_injection_and_malformed_package_names() {
        for bad in [
            "",
            "a",
            "-o",
            "--force-yes",
            "Firefox",
            "vim; rm -rf /",
            "vim && id",
            "pkg$(whoami)",
            "../etc/passwd",
            "pkg..name",
            "pkg\nnewline",
            "pkg with space",
        ] {
            assert_eq!(
                validate_debian_package_name(bad),
                Err(SecurityError::InvalidPackageName),
                "should reject: {bad}"
            );
        }
    }

    #[test]
    fn blocks_direct_and_cascading_core_package_removal() {
        assert!(is_protected_core_package("zram-tools"));
        assert!(is_protected_core_package("linux-image-6.12.20-amd64"));
        assert!(is_protected_core_package("firmware-iwlwifi"));
        assert!(is_protected_core_package("xserver-xorg-core"));
        assert!(is_protected_core_package("xfce4-whiskermenu-plugin"));
        assert!(!is_protected_core_package("gimp"));

        let direct = check_removal_safety("xfwm4", &[]);
        assert!(matches!(direct, Err(SecurityError::ProtectedCorePackage { .. })));

        let simulated = parse_apt_simulate_removals(
            "NOTE: This is only a simulation!\n\
             Remv some-meta-pkg [1.0]\n\
             Remv network-manager [1.48]\n",
        );
        let cascade = check_removal_safety("some-meta-pkg", &simulated);
        assert_eq!(
            cascade,
            Err(SecurityError::ProtectedCorePackage {
                package: "some-meta-pkg".into(),
                affected_core: "network-manager".into(),
            })
        );

        assert!(check_removal_safety("gimp", &["gimp".into()]).is_ok());
    }

    #[test]
    fn blocks_bypass_attempts_via_uppercase_multiarch_and_wildcards() {
        for bypass in [
            "APT",
            "Slick-Greeter",
            "apt:amd64",
            "libc6:amd64",
            "xfce4-session:all",
            "allbase-settings:amd64",
            "linux-image-6.12.20-amd64:amd64",
            "allbase-*",
            "apt?",
            "*",
            "lib[a-z]",
            "",
        ] {
            assert!(
                is_protected_core_package(bypass),
                "bypass attempt '{bypass}' MUST be blocked"
            );
        }

        let multiarch_sim = parse_apt_simulate_removals(
            "NOTE: This is only a simulation!\n\
             Remv custom-meta:amd64 [1.0]\n\
             Remv xfce4-session:amd64 [4.20.0-1]\n",
        );
        assert_eq!(multiarch_sim, vec!["custom-meta", "xfce4-session"]);
        assert_eq!(
            check_removal_safety("custom-meta", &multiarch_sim),
            Err(SecurityError::ProtectedCorePackage {
                package: "custom-meta".into(),
                affected_core: "xfce4-session".into(),
            })
        );
    }

    #[test]
    fn validates_local_deb_magic_header_and_rejects_spoofed_files() -> Result<(), Box<dyn std::error::Error>> {
        let stamp = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
        let temp_dir = std::env::temp_dir().join(format!("allbase_sec_test_{stamp}"));
        fs::create_dir_all(&temp_dir)?;

        let valid_deb = temp_dir.join("sample.deb");
        let mut f = File::create(&valid_deb)?;
        f.write_all(b"!<arch>\ndebian-binary   0           0     0     644     4         `\n2.0\n")?;
        drop(f);
        assert!(validate_local_deb_file(&valid_deb).is_ok());

        let fake_deb = temp_dir.join("spoofed.deb");
        fs::write(&fake_deb, b"#!/bin/sh\necho bad\n")?;
        assert_eq!(
            validate_local_deb_file(&fake_deb),
            Err(SecurityError::InvalidDebMagic)
        );

        let wrong_ext = temp_dir.join("sample.sh");
        fs::write(&wrong_ext, b"!<arch>\n")?;
        assert_eq!(
            validate_local_deb_file(&wrong_ext),
            Err(SecurityError::InvalidDebExtension)
        );

        fs::remove_dir_all(&temp_dir)?;
        Ok(())
    }

    #[test]
    fn validates_supported_architectures() {
        assert!(validate_deb_architecture("amd64").is_ok());
        assert!(validate_deb_architecture("all").is_ok());
        assert_eq!(
            validate_deb_architecture("arm64"),
            Err(SecurityError::UnsupportedArchitecture)
        );
    }
}
