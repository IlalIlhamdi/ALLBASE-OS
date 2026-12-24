/// Pesan galat terstruktur ramah Bahasa Indonesia untuk seluruh aplikasi `allbase-suite`.
/// Seluruh field dijamin bebas jargon Linux dan dilengkapi saran solusi konkret.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FriendlyError {
    pub judul: String,
    pub penjelasan: String,
    pub solusi: String,
    pub dapat_diulang: bool,
}

/// Memetakan kode keluar proses (termasuk 126/127 Polkit) dan keluaran teknis menjadi `FriendlyError`.
#[must_use]
pub fn translate_error(exit_code: Option<i32>, raw_output: &str) -> FriendlyError {
    let lower = raw_output.to_ascii_lowercase();

    // 1. Kata sandi dibatalkan atau gagal autentikasi Polkit (exit code 126 / 127)
    if matches!(exit_code, Some(126 | 127))
        || lower.contains("dismissed")
        || lower.contains("not authorized")
        || lower.contains("authentication failed")
        || lower.contains("authentication agent")
    {
        return FriendlyError {
            judul: "Persetujuan Kata Sandi Dibatalkan".into(),
            penjelasan:
                "Pemasangan membutuhkan persetujuan kata sandi komputer Anda sebelum dapat dimulai."
                    .into(),
            solusi: "Tekan Coba Lagi lalu masukkan kata sandi akun utama Anda saat jendela izin muncul."
                .into(),
            dapat_diulang: true,
        };
    }

    // 2. Pengelola paket sedang dipakai proses lain (dpkg / cache terkunci)
    if lower.contains("could not get lock")
        || lower.contains("unable to acquire")
        || lower.contains("lock-frontend")
        || lower.contains("is another process using it")
        || lower.contains("waiting for cache lock")
    {
        return FriendlyError {
            judul: "Pemasangan Lain Sedang Berlangsung".into(),
            penjelasan:
                "Pengelola aplikasi sedang sibuk memproses pemasangan atau pembaruan lain di komputer Anda."
                    .into(),
            solusi: "Tunggu sekitar 1 menit hingga proses tersebut selesai, lalu tekan Coba Lagi."
                .into(),
            dapat_diulang: true,
        };
    }

    // 3. Ruang penyimpanan penuh
    if lower.contains("no space left on device")
        || lower.contains("not enough free space")
        || lower.contains("insufficient space")
    {
        return FriendlyError {
            judul: "Ruang Penyimpanan Penuh".into(),
            penjelasan:
                "Sisa ruang penyimpanan komputer Anda tidak cukup untuk memasang profil yang dipilih."
                    .into(),
            solusi:
                "Hapus beberapa berkas lama di Folder Pribadi atau kosongkan Tempat Sampah, lalu coba lagi."
                    .into(),
            dapat_diulang: false,
        };
    }

    // 4. Tidak ada sambungan internet / kegagalan jaringan
    if lower.contains("temporary failure resolving")
        || lower.contains("could not resolve")
        || lower.contains("failed to fetch")
        || lower.contains("network is unreachable")
        || lower.contains("connection timed out")
        || lower.contains("no route to host")
    {
        return FriendlyError {
            judul: "Sambungan Internet Tidak Terdeteksi".into(),
            penjelasan: "Komputer belum dapat terhubung ke katalog aplikasi resmi ALLBASE OS."
                .into(),
            solusi: "Periksa sambungan Wi-Fi atau kabel jaringan Anda, lalu tekan Coba Lagi.".into(),
            dapat_diulang: true,
        };
    }

    // 5. Paket tidak ditemukan pada katalog resmi
    if lower.contains("unable to locate package")
        || lower.contains("has no installation candidate")
        || lower.contains("404  not found")
        || lower.contains("404 not found")
    {
        return FriendlyError {
            judul: "Aplikasi Belum Tersedia di Katalog".into(),
            penjelasan:
                "Salah satu komponen aplikasi pada profil ini sedang tidak ditemukan di katalog resmi."
                    .into(),
            solusi:
                "Periksa pembaruan katalog nanti atau pilih profil lain untuk melanjutkan sekarang."
                    .into(),
            dapat_diulang: false,
        };
    }

    // 6. Izin ditolak
    if lower.contains("permission denied")
        || lower.contains("are you root")
        || lower.contains("operation not permitted")
        || lower.contains("eacces")
        || lower.contains("eperm")
    {
        return FriendlyError {
            judul: "Izin Ditolak".into(),
            penjelasan: "Izin ditolak, silakan masukkan kata sandi komputer untuk melanjutkan.".into(),
            solusi: "Tekan Coba Lagi dan berikan persetujuan dengan akun utama Anda.".into(),
            dapat_diulang: true,
        };
    }

    // 7. Fallback tenang & ramah
    FriendlyError {
        judul: "Pemasangan Belum Berhasil".into(),
        penjelasan: "Terjadi kendala sementara saat menyiapkan profil aplikasi pilihan Anda.".into(),
        solusi: "Pastikan sambungan internet stabil lalu tekan Coba Lagi, atau lewati tahap ini dulu."
            .into(),
        dapat_diulang: true,
    }
}

/// Pesan galat ramah apabila pemeriksaan preflight mendeteksi ruang disk tidak cukup.
#[must_use]
pub fn translate_preflight_disk_error(available_mb: u64, required_mb: u64) -> FriendlyError {
    FriendlyError {
        judul: "Ruang Penyimpanan Belum Mencukupi".into(),
        penjelasan: format!(
            "Tersedia sekitar {} MB ruang bebas, sedangkan profil yang dipilih membutuhkan minimal {} MB agar berjalan aman.",
            available_mb, required_mb
        ),
        solusi: "Kurangi jumlah profil yang dipilih atau kosongkan sebagian berkas lama Anda terlebih dahulu."
            .into(),
        dapat_diulang: false,
    }
}

/// Pesan galat ramah apabila pemeriksaan preflight mendeteksi perangkat sedang offline.
#[must_use]
pub fn translate_preflight_offline_error() -> FriendlyError {
    FriendlyError {
        judul: "Komputer Belum Tersambung ke Internet".into(),
        penjelasan: "Pemasangan profil aplikasi memerlukan sambungan internet untuk mengunduh aplikasi resmi."
            .into(),
        solusi: "Hubungkan Wi-Fi dari ikon jaringan di pojok kanan bawah, lalu tekan Coba Lagi."
            .into(),
        dapat_diulang: true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error_ux::find_forbidden_ui_jargon;

    fn assert_friendly_clean(err: &FriendlyError) {
        for field in [&err.judul, &err.penjelasan, &err.solusi] {
            let jargon = find_forbidden_ui_jargon(field);
            assert!(
                jargon.is_empty(),
                "forbidden jargon {jargon:?} found in '{field}'"
            );
        }
    }

    #[test]
    fn translates_all_required_failure_conditions_accurately() {
        let canceled = translate_error(Some(126), "Error executing command as another user");
        assert!(canceled.dapat_diulang);
        assert!(canceled.judul.contains("Kata Sandi"));
        assert_friendly_clean(&canceled);

        let polkit_127 = translate_error(Some(127), "");
        assert!(polkit_127.dapat_diulang);
        assert_friendly_clean(&polkit_127);

        let offline = translate_error(
            Some(100),
            "Err:1 http://deb.debian.org/debian trixie InRelease Temporary failure resolving 'deb.debian.org'",
        );
        assert!(offline.dapat_diulang);
        assert!(offline.judul.contains("Internet"));
        assert_friendly_clean(&offline);

        let locked = translate_error(
            Some(100),
            "E: Could not get lock /var/lib/dpkg/lock-frontend. It is held by process 4321",
        );
        assert!(locked.dapat_diulang);
        assert!(locked.judul.contains("Berlangsung"));
        assert_friendly_clean(&locked);

        let full = translate_error(
            Some(100),
            "dpkg: error processing archive: No space left on device",
        );
        assert!(!full.dapat_diulang);
        assert!(full.judul.contains("Penuh"));
        assert_friendly_clean(&full);

        let missing = translate_error(Some(100), "E: Unable to locate package paket-tidak-ada");
        assert!(!missing.dapat_diulang);
        assert!(missing.judul.contains("Katalog"));
        assert_friendly_clean(&missing);

        let denied = translate_error(
            Some(13),
            "E: Could not open lock file /var/lib/apt/lists/lock - open (13: Permission denied)",
        );
        assert!(denied.dapat_diulang);
        assert!(denied.judul.contains("Izin"));
        assert_friendly_clean(&denied);

        assert_friendly_clean(&translate_preflight_disk_error(200, 640));
        assert_friendly_clean(&translate_preflight_offline_error());
    }
}
