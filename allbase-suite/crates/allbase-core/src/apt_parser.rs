/// Tahapan visual pemasangan aplikasi di UI (Persiapan -> Mengunduh -> Memasang -> Merapikan).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstallStage {
    Preparing,
    Downloading,
    Installing,
    Finalizing,
}

impl InstallStage {
    #[must_use]
    pub const fn index(self) -> i32 {
        match self {
            Self::Preparing => 0,
            Self::Downloading => 1,
            Self::Installing => 2,
            Self::Finalizing => 3,
        }
    }

    #[must_use]
    pub const fn label_id(self) -> &'static str {
        match self {
            Self::Preparing => "Persiapan",
            Self::Downloading => "Mengunduh",
            Self::Installing => "Memasang",
            Self::Finalizing => "Merapikan",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AptProgressEvent {
    pub percent: u8,
    pub stage: InstallStage,
    pub friendly_message: String,
}

/// Mengubah satu baris keluaran `apt-get`/`dpkg` (`LC_ALL=C`) menjadi `(persentase 0..=100, pesan_ramah_indonesia)`.
#[must_use]
pub fn parse_apt_line(line: &str) -> Option<(u8, String)> {
    parse_apt_event(line).map(|ev| (ev.percent, ev.friendly_message))
}

/// Mengubah satu baris keluaran `apt-get`/`dpkg` menjadi `AptProgressEvent` lengkap beserta tahapnya.
#[must_use]
pub fn parse_apt_event(line: &str) -> Option<AptProgressEvent> {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return None;
    }

    // Tahap Persiapan
    if trimmed.starts_with("Hit:") || trimmed.starts_with("Ign:") {
        return Some(AptProgressEvent {
            percent: 10,
            stage: InstallStage::Preparing,
            friendly_message: "Memeriksa daftar aplikasi resmi terbaru...".into(),
        });
    }
    if trimmed.starts_with("Reading package lists") {
        return Some(AptProgressEvent {
            percent: 18,
            stage: InstallStage::Preparing,
            friendly_message: "Menyiapkan daftar aplikasi yang dipilih...".into(),
        });
    }
    if trimmed.starts_with("Building dependency tree")
        || trimmed.starts_with("Reading state information")
    {
        return Some(AptProgressEvent {
            percent: 24,
            stage: InstallStage::Preparing,
            friendly_message: "Memeriksa komponen pendukung aplikasi...".into(),
        });
    }

    // Tahap Mengunduh
    if trimmed.starts_with("Get:") {
        // Contoh: "Get:4 http://deb.debian.org/debian trixie/main amd64 libreoffice-writer amd64 4:25.2 [9.2 MB]"
        if let Some(pkg) = extract_get_package_name(trimmed) {
            let label = friendly_package_label(pkg);
            return Some(AptProgressEvent {
                percent: 42,
                stage: InstallStage::Downloading,
                friendly_message: format!("Mengunduh {label}..."),
            });
        }
        return Some(AptProgressEvent {
            percent: 32,
            stage: InstallStage::Downloading,
            friendly_message: "Mengunduh pembaruan daftar aplikasi...".into(),
        });
    }
    if trimmed.starts_with("Fetched ") {
        return Some(AptProgressEvent {
            percent: 55,
            stage: InstallStage::Downloading,
            friendly_message: "Unduhan selesai, menyiapkan pemasangan...".into(),
        });
    }

    // Tahap Memasang
    if let Some(rest) = trimmed.strip_prefix("Preparing to unpack ") {
        let pkg = extract_package_from_deb_path(rest);
        let label = friendly_package_label(pkg);
        return Some(AptProgressEvent {
            percent: 62,
            stage: InstallStage::Installing,
            friendly_message: format!("Menyiapkan pemasangan {label}..."),
        });
    }
    if let Some(rest) = trimmed.strip_prefix("Unpacking ") {
        let pkg = extract_first_package_token(rest);
        let label = friendly_package_label(pkg);
        return Some(AptProgressEvent {
            percent: 72,
            stage: InstallStage::Installing,
            friendly_message: format!("Memasang {label}..."),
        });
    }
    if let Some(rest) = trimmed.strip_prefix("Setting up ") {
        let pkg = extract_first_package_token(rest);
        let label = friendly_package_label(pkg);
        return Some(AptProgressEvent {
            percent: 86,
            stage: InstallStage::Installing,
            friendly_message: format!("Menyelesaikan pengaturan {label}..."),
        });
    }

    // Tahap Merapikan
    if trimmed.starts_with("Processing triggers for ") {
        return Some(AptProgressEvent {
            percent: 94,
            stage: InstallStage::Finalizing,
            friendly_message: "Merapikan menu dan pintasan aplikasi...".into(),
        });
    }
    if trimmed.contains("0 upgraded, 0 newly installed") {
        return Some(AptProgressEvent {
            percent: 100,
            stage: InstallStage::Finalizing,
            friendly_message: "Semua aplikasi pada profil ini sudah siap digunakan.".into(),
        });
    }

    None
}

fn extract_first_package_token(rest: &str) -> &str {
    let first = rest.split_whitespace().next().unwrap_or("");
    let no_dots = first.trim_end_matches('.');
    no_dots.split(':').next().unwrap_or(no_dots)
}

fn extract_package_from_deb_path(rest: &str) -> &str {
    let token = rest
        .trim_start_matches("...")
        .split_whitespace()
        .next()
        .unwrap_or("");
    let file_name = token.rsplit('/').next().unwrap_or(token);
    file_name.split('_').next().unwrap_or(file_name)
}

fn extract_get_package_name(line: &str) -> Option<&str> {
    let parts: Vec<&str> = line.split_whitespace().collect();
    // Format paket: Get:N <url> <suite> <arch> <package> <arch/version> ...
    if parts.len() >= 6 && (parts[3] == "amd64" || parts[3] == "all") {
        let pkg = parts[4].split(':').next().unwrap_or(parts[4]);
        return Some(pkg);
    }
    None
}

/// Menerjemahkan nama paket teknis menjadi istilah Bahasa Indonesia ramah awam.
#[must_use]
pub fn friendly_package_label(pkg: &str) -> &'static str {
    let lower = pkg.to_ascii_lowercase();
    match lower.as_str() {
        "libreoffice-writer" => "pengolah dokumen",
        "libreoffice-calc" => "pengolah angka dan tabel",
        "libreoffice-impress" => "aplikasi presentasi",
        "libreoffice-gtk3" | "libreoffice-l10n-id" => "tampilan perkantoran Bahasa Indonesia",
        "atril" => "pembaca dokumen PDF",
        "celluloid" => "pemutar video dan musik",
        "firefox-esr" => "peramban web Firefox",
        "zram-tools" | "earlyoom" | "preload" => "optimasi memori pintar",
        "cups" | "cups-bsd" | "system-config-printer" => "layanan pencetakan printer",
        "git" => "alat pengelola kode Git",
        "build-essential" => "alat kompilasi perangkat lunak",
        "docker.io" => "layanan kontainer Docker",
        "wireshark" | "nmap" => "alat pemeriksaan jaringan",
        "code" => "editor kode VS Code",
        "curl" => "komponen pengunduh data",
        _ if lower.starts_with("libreoffice-") => "komponen perkantoran",
        _ if lower.starts_with("fonts-") => "huruf dan tipografi dokumen",
        _ if lower.starts_with("printer-driver-") => "driver printer",
        _ if lower.starts_with("python3-") => "lingkungan Python",
        _ => "komponen aplikasi",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error_ux::find_forbidden_ui_jargon;

    #[test]
    fn maps_unpacking_libreoffice_writer_to_friendly_indonesian() {
        let parsed = parse_apt_line("Unpacking libreoffice-writer (4:25.2.3-1) ...");
        assert_eq!(parsed, Some((72, "Memasang pengolah dokumen...".to_string())));

        let dotted = parse_apt_line("Unpacking libreoffice-writer...");
        assert_eq!(dotted, Some((72, "Memasang pengolah dokumen...".to_string())));
    }

    #[test]
    fn covers_all_four_stages_with_monotonic_progress_and_zero_jargon() {
        let lines = [
            "Hit:1 http://deb.debian.org/debian trixie InRelease",
            "Reading package lists... Done",
            "Building dependency tree... Done",
            "Get:2 http://deb.debian.org/debian trixie/main amd64 printer-driver-escpr amd64 1.7.17 [312 kB]",
            "Fetched 12.4 MB in 4s (3,100 kB/s)",
            "Preparing to unpack .../atril_1.26.2-1_amd64.deb ...",
            "Unpacking atril (1.26.2-1) ...",
            "Setting up zram-tools (0.3.3.1-1) ...",
            "Processing triggers for desktop-file-utils (0.28-1) ...",
        ];

        let mut last_percent = 0u8;
        let mut saw_stages = Vec::new();
        for line in lines {
            let ev = parse_apt_event(line);
            assert!(ev.is_some(), "expected parsed event for: {line}");
            if let Some(ev) = ev {
                assert!(ev.percent <= 100);
                assert!(
                    ev.percent >= last_percent,
                    "percent went backwards at '{line}': {} < {}",
                    ev.percent,
                    last_percent
                );
                last_percent = ev.percent;
                saw_stages.push(ev.stage);

                let jargon = find_forbidden_ui_jargon(&ev.friendly_message);
                assert!(
                    jargon.is_empty(),
                    "forbidden jargon {jargon:?} in '{}'",
                    ev.friendly_message
                );
            }
        }

        assert!(saw_stages.contains(&InstallStage::Preparing));
        assert!(saw_stages.contains(&InstallStage::Downloading));
        assert!(saw_stages.contains(&InstallStage::Installing));
        assert!(saw_stages.contains(&InstallStage::Finalizing));
    }

    #[test]
    fn ignores_empty_and_noise_lines() {
        assert_eq!(parse_apt_line(""), None);
        assert_eq!(parse_apt_line("   "), None);
        assert_eq!(parse_apt_line("Selecting previously unselected package foo."), None);
    }
}
