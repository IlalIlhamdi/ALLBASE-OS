use std::io;

use crate::security::SecurityError;

/// Pesan galat terstruktur 3 bagian (judul tenang, penjelasan + saran solusi, tombol aksi jelas)
/// sesuai standar Zero Terminal UX ALLBASE OS.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UiErrorMessage {
    pub title: String,
    pub description: String,
    pub suggestion: String,
    pub primary_action: &'static str,
}

/// Istilah teknis Linux yang dilarang muncul pada teks antarmuka pengguna akhir.
pub const FORBIDDEN_UI_TERMS: &[&str] = &[
    "root",
    "sudo",
    "pkexec",
    "polkit",
    "apt-get",
    "apt-cache",
    "apt",
    "dpkg",
    "repository",
    "sources.list",
    "unmount",
    "umount",
    "mount",
    "permission denied",
    "chmod",
    "chown",
    "systemd",
    "daemon",
    "stderr",
    "stdout",
    "exit code",
    "segfault",
    "stack trace",
    "dbus",
    "zbus",
    "picom",
    "xfwm4",
    "fstab",
    "terminal",
    "bash",
    "shell",
];

/// Awalan path sistem internal yang dilarang tampil pada string UI pengguna akhir.
pub const FORBIDDEN_SYSTEM_PATHS: &[&str] = &[
    "/etc/", "/usr/", "/var/", "/dev/", "/proc/", "/sys/", "/tmp/",
];

/// Memeriksa apakah suatu teks UI mengandung jargon Linux atau path sistem terlarang.
#[must_use]
pub fn find_forbidden_ui_jargon(text: &str) -> Vec<&'static str> {
    let lower = text.to_ascii_lowercase();
    let mut hits = Vec::new();

    for &term in FORBIDDEN_UI_TERMS {
        if contains_word_phrase(&lower, term) {
            hits.push(term);
        }
    }

    for &path_prefix in FORBIDDEN_SYSTEM_PATHS {
        if lower.contains(path_prefix) {
            hits.push(path_prefix);
        }
    }

    hits
}

fn contains_word_phrase(haystack: &str, needle: &str) -> bool {
    let bytes = haystack.as_bytes();
    let mut start = 0;

    while let Some(offset) = haystack[start..].find(needle) {
        let abs_start = start + offset;
        let abs_end = abs_start + needle.len();

        let left_ok = abs_start == 0 || !is_word_byte(bytes[abs_start - 1]);
        let right_ok = abs_end == bytes.len() || !is_word_byte(bytes[abs_end]);

        if left_ok && right_ok {
            return true;
        }
        start = abs_start + 1;
    }

    false
}

const fn is_word_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

/// Menerjemahkan keluaran galat pengelola paket mentah menjadi pesan Bahasa Indonesia ramah awam.
#[must_use]
pub fn map_package_error(raw_stderr: &str) -> UiErrorMessage {
    let lower = raw_stderr.to_ascii_lowercase();

    if lower.contains("permission denied")
        || lower.contains("not authorized")
        || lower.contains("authentication failed")
        || lower.contains("dismissed")
    {
        return UiErrorMessage {
            title: "Izin Diperlukan".into(),
            description: "Izin ditolak, silakan masukkan kata sandi komputer untuk melanjutkan."
                .into(),
            suggestion: "Tekan Coba Lagi lalu ketik kata sandi akun utama Anda saat diminta.".into(),
            primary_action: "Coba Lagi",
        };
    }

    if lower.contains("could not get lock")
        || lower.contains("unable to acquire")
        || lower.contains("is another process using it")
    {
        return UiErrorMessage {
            title: "Pemasangan Lain Sedang Berjalan".into(),
            description:
                "Pengelola aplikasi sedang sibuk memproses pemasangan atau pembaruan lain.".into(),
            suggestion: "Tunggu beberapa saat hingga proses sebelumnya selesai, lalu coba lagi."
                .into(),
            primary_action: "Coba Lagi",
        };
    }

    if lower.contains("temporary failure resolving")
        || lower.contains("could not resolve")
        || lower.contains("failed to fetch")
        || lower.contains("network is unreachable")
    {
        return UiErrorMessage {
            title: "Sambungan Internet Tidak Terdeteksi".into(),
            description: "Komputer belum dapat terhubung ke katalog aplikasi resmi.".into(),
            suggestion:
                "Periksa sambungan Wi-Fi atau kabel jaringan Anda, lalu tekan Coba Lagi.".into(),
            primary_action: "Coba Lagi",
        };
    }

    if lower.contains("no space left on device") || lower.contains("not enough free space") {
        return UiErrorMessage {
            title: "Ruang Penyimpanan Penuh".into(),
            description: "Ruang penyimpanan komputer tidak mencukupi untuk menyelesaikan proses ini."
                .into(),
            suggestion:
                "Hapus beberapa berkas lama di Folder Pribadi atau kosongkan Tempat Sampah, lalu coba lagi."
                    .into(),
            primary_action: "Tutup",
        };
    }

    if lower.contains("unmet dependencies")
        || lower.contains("broken packages")
        || lower.contains("was interrupted")
    {
        return UiErrorMessage {
            title: "Komponen Pendukung Belum Lengkap".into(),
            description: "Pemasangan aplikasi sebelumnya belum selesai sempurna.".into(),
            suggestion:
                "Jalankan pembaruan sistem melalui Pengaturan agar pengelola aplikasi menata ulang komponen pendukung."
                    .into(),
            primary_action: "Periksa Pembaruan",
        };
    }

    UiErrorMessage {
        title: "Proses Belum Berhasil".into(),
        description: "Terjadi kendala sementara saat menjalankan permintaan Anda.".into(),
        suggestion: "Pastikan internet tersambung dengan baik dan coba beberapa saat lagi.".into(),
        primary_action: "Coba Lagi",
    }
}

/// Menerjemahkan `std::io::Error` tanpa membocorkan path sistem atau kode galat mentah.
#[must_use]
pub fn map_io_error(err: &io::Error, activity_id: &str) -> UiErrorMessage {
    match err.kind() {
        io::ErrorKind::PermissionDenied => UiErrorMessage {
            title: "Izin Diperlukan".into(),
            description: format!(
                "Izin ditolak saat {activity_id}, silakan masukkan kata sandi komputer."
            ),
            suggestion: "Coba ulangi tindakan ini dan berikan persetujuan saat diminta.".into(),
            primary_action: "Coba Lagi",
        },
        io::ErrorKind::NotFound => UiErrorMessage {
            title: "Berkas Tidak Ditemukan".into(),
            description: format!("Berkas yang dibutuhkan untuk {activity_id} belum tersedia."),
            suggestion: "Pastikan berkas belum dipindahkan atau dihapus, lalu pilih kembali."
                .into(),
            primary_action: "Pilih Ulang",
        },
        io::ErrorKind::StorageFull => UiErrorMessage {
            title: "Ruang Penyimpanan Penuh".into(),
            description: format!("Penyimpanan tidak cukup saat {activity_id}."),
            suggestion: "Kosongkan sebagian ruang penyimpanan Anda, lalu coba lagi.".into(),
            primary_action: "Tutup",
        },
        _ => UiErrorMessage {
            title: "Kendala Membaca Data".into(),
            description: format!("Terjadi kendala sementara saat {activity_id}."),
            suggestion: "Tutup jendela ini dan coba kembali beberapa saat lagi.".into(),
            primary_action: "Coba Lagi",
        },
    }
}

/// Menerjemahkan galat validasi keamanan menjadi pesan Bahasa Indonesia ramah pengguna.
#[must_use]
pub fn map_security_error(err: &SecurityError) -> UiErrorMessage {
    match err {
        SecurityError::InvalidPackageName => UiErrorMessage {
            title: "Nama Aplikasi Tidak Valid".into(),
            description: "Data aplikasi yang dipilih tidak sesuai dengan standar katalog resmi."
                .into(),
            suggestion: "Pilih aplikasi langsung dari daftar katalog resmi ALLBASE OS.".into(),
            primary_action: "Tutup",
        },
        SecurityError::ProtectedCorePackage { .. } => UiErrorMessage {
            title: "Aplikasi Inti Sistem Dilindungi".into(),
            description:
                "Aplikasi ini terhubung dengan bagian penting sistem ALLBASE OS sehingga tidak dapat dihapus agar komputer tetap stabil."
                    .into(),
            suggestion: "Biarkan aplikasi ini tetap terpasang demi keamanan dan kelancaran perangkat Anda."
                .into(),
            primary_action: "Mengerti",
        },
        SecurityError::InvalidDebPath
        | SecurityError::InvalidDebExtension
        | SecurityError::InvalidDebSize
        | SecurityError::InvalidDebMagic => UiErrorMessage {
            title: "Berkas Pemasang Tidak Valid".into(),
            description:
                "Berkas yang Anda pilih bukan berkas pemasang aplikasi ALLBASE OS yang sah atau kondisinya rusak."
                    .into(),
            suggestion: "Unduh ulang berkas pemasang dari situs resmi penyedia aplikasi, lalu coba lagi."
                .into(),
            primary_action: "Pilih Berkas Lain",
        },
        SecurityError::UnsupportedArchitecture => UiErrorMessage {
            title: "Perangkat Tidak Cocok".into(),
            description: "Berkas pemasang ini dibuat untuk jenis prosesor yang berbeda dari komputer Anda."
                .into(),
            suggestion: "Pilih versi aplikasi 64-bit yang sesuai untuk komputer ini.".into(),
            primary_action: "Tutup",
        },
        SecurityError::InvalidActionArgument => UiErrorMessage {
            title: "Pilihan Pengaturan Tidak Dikenali".into(),
            description: "Pengaturan yang diminta tidak sesuai dengan pilihan yang tersedia.".into(),
            suggestion: "Muat ulang jendela ini dan pilih opsi yang tersedia.".into(),
            primary_action: "Tutup",
        },
        SecurityError::IoError(kind) => {
            let io_err = io::Error::from(*kind);
            map_io_error(&io_err, "memeriksa berkas aplikasi")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_ui_message_clean(msg: &UiErrorMessage) {
        assert!(
            find_forbidden_ui_jargon(&msg.title).is_empty(),
            "jargon found in title: {}",
            msg.title
        );
        assert!(
            find_forbidden_ui_jargon(&msg.description).is_empty(),
            "jargon found in description: {}",
            msg.description
        );
        assert!(
            find_forbidden_ui_jargon(&msg.suggestion).is_empty(),
            "jargon found in suggestion: {}",
            msg.suggestion
        );
        assert!(
            find_forbidden_ui_jargon(msg.primary_action).is_empty(),
            "jargon found in action: {}",
            msg.primary_action
        );
    }

    #[test]
    fn jargon_detector_catches_forbidden_words_and_paths() {
        let hits = find_forbidden_ui_jargon(
            "Jalankan sudo apt-get install dan periksa /etc/apt/sources.list lalu mount ulang",
        );
        assert!(hits.contains(&"sudo"));
        assert!(hits.contains(&"apt-get"));
        assert!(hits.contains(&"/etc/"));
        assert!(hits.contains(&"mount"));
    }

    #[test]
    fn jargon_detector_does_not_flag_normal_indonesian_words() {
        let clean = "Pengelola aplikasi menyambungkan perangkat penyimpanan dan menyiapkan katalog aplikasi resmi Anda.";
        assert!(find_forbidden_ui_jargon(clean).is_empty());
    }

    #[test]
    fn all_mapped_package_errors_are_jargon_free() {
        let samples = [
            "E: Could not open lock file /var/lib/dpkg/lock-frontend - open (13: Permission denied)",
            "E: Could not get lock /var/lib/apt/lists/lock. It is held by process 1234",
            "Err:1 http://deb.debian.org/debian trixie InRelease Temporary failure resolving 'deb.debian.org'",
            "dpkg: error processing archive: No space left on device",
            "E: Unmet dependencies. Try 'apt --fix-broken install'",
            "Unknown raw stderr exit code 100",
        ];

        for sample in samples {
            let msg = map_package_error(sample);
            assert_ui_message_clean(&msg);
        }
    }

    #[test]
    fn all_mapped_security_errors_are_jargon_free() {
        let samples = [
            SecurityError::InvalidPackageName,
            SecurityError::ProtectedCorePackage {
                package: "xfwm4".into(),
                affected_core: "xfwm4".into(),
            },
            SecurityError::InvalidDebPath,
            SecurityError::InvalidDebExtension,
            SecurityError::InvalidDebSize,
            SecurityError::InvalidDebMagic,
            SecurityError::UnsupportedArchitecture,
            SecurityError::InvalidActionArgument,
            SecurityError::IoError(io::ErrorKind::PermissionDenied),
        ];

        for sample in &samples {
            assert_ui_message_clean(&map_security_error(sample));
        }
    }
}
