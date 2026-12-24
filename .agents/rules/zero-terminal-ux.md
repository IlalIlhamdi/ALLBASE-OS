---
trigger: glob
globs: "*.slint, **/*.slint, crates/**/*.rs"
description: "Aturan copywriting Bahasa Indonesia ramah awam tanpa jargon Linux di UI"
---

# Aturan Zero Terminal UX & Copywriting Bahasa Indonesia Ramah Awam

Semua teks antarmuka pengguna (`.slint`) dan fungsi pembuat pesan UI di Rust (`crates/**/*.rs`) wajib mematuhi prinsip **Zero Terminal** ALLBASE OS. Pengguna pindahan Windows maupun pengguna komputer pemula harus dapat memahami setiap layar, tombol, notifikasi, dan pesan galat tanpa pernah menemui jargon Linux atau dipaksa membuka terminal.

## 1. Daftar Istilah Terlarang di String UI

Jangan pernah menuliskan istilah atau pola berikut di dalam string yang terlihat oleh pengguna akhir (label, judul jendela, dialog konfirmasi, tooltip, notifikasi toast, status progres, maupun pesan error):

- **Hak akses & sistem internal**: `root`, `sudo`, `su`, `pkexec`, `polkit`, `daemon`, `systemd`, `service unit`, `kernel`, `chmod`, `chown`, `permission denied`, `EACCES`, `EPERM`, `UID`, `GID`
- **Manajemen paket Debian**: `apt`, `apt-get`, `apt-cache`, `dpkg`, `deb` (sebagai jargon perintah), `repository`, `repo`, `sources.list`, `PPA`, `dependency`, `unmet dependencies`, `broken packages`, `dpkg lock`, `cache lock`
- **Berkas, partisi & perangkat**: `mount`, `unmount`, `umount`, `fstab`, `ext4`, `swap`, `block device`, `dev/sda`, `/etc`, `/usr`, `/var`, `/dev`, `/proc`, `/sys`, `/tmp`
- **Terminal & galat mentah**: `terminal`, `bash`, `shell`, `CLI`, `stdout`, `stderr`, `exit code`, `return code`, `segfault`, `panic`, `stack trace`, `dbus`, `zbus`, `X11`, `Wayland`, `picom`, `xfwm4`

> Catatan pengecualian: istilah teknis tetap boleh muncul pada komentar kode internal, nama identifier/simbol program, log diagnostik internal (`tracing::error!`), atau perintah backend — selama **tidak pernah bocor** ke string UI yang tampil kepada pengguna.

## 2. Kamus Padanan Ramah Bahasa Indonesia

Gunakan padanan berikut secara konsisten di seluruh aplikasi `allbase-suite`:

| Istilah Teknis / Jargon | Padanan Ramah ALLBASE OS |
| :--- | :--- |
| `apt` / `apt-get` | pengelola aplikasi |
| `dpkg` / memasang paket `.deb` | pemasang aplikasi |
| `repository` / `sources.list` | katalog aplikasi resmi |
| `mount` | sambungkan perangkat |
| `unmount` / `umount` | lepaskan perangkat dengan aman |
| `permission denied` | izin ditolak, silakan masukkan kata sandi komputer |
| `root` / `sudo` / `pkexec` | izin administrator / kata sandi komputer Anda |
| `dependency` / `unmet dependencies` | komponen pendukung aplikasi |
| `broken packages` | pemasangan sebelumnya belum selesai sempurna |
| `could not get lock` / `dpkg lock` | ada pemasangan aplikasi lain yang sedang berlangsung |
| `no space left on device` | ruang penyimpanan komputer penuh |
| `temporary failure resolving` / gagal koneksi | sambungan internet tidak terdeteksi |
| `daemon` / `systemd service` | layanan latar belakang |
| `zram` / `zram-tools` | optimasi memori pintar |
| `ufw` | dinding api (perlindungan jaringan) |
| `picom` / `compositor` | efek visual jendela |
| `/etc`, `/usr`, `/var` | berkas sistem |
| `/home/<user>` | Folder Pribadi Anda |
| `reboot` | mulai ulang komputer |
| `log out` | keluar dari sesi |

## 3. Struktur Wajib Pesan Error UI

Setiap pesan galat yang ditampilkan di UI wajib menggunakan struktur **3 bagian** berikut:

1. **Judul singkat & tenang** — jelaskan situasi tanpa menyalahkan pengguna (hindari tanda seru berlebihan atau kata "FATAL" / "CRITICAL").
2. **Penjelasan & saran solusi konkret** — jelaskan apa yang terjadi dalam 1–2 kalimat polos serta langkah langsung yang bisa diklik pengguna tanpa terminal.
3. **Tombol aksi yang spesifik** — gunakan kata kerja jelas seperti `"Coba Lagi"`, `"Periksa Jaringan"`, `"Bersihkan Ruang"`, atau `"Tutup"`, bukan label ambigu seperti `"OK"` atau `"Abort"`.

### Contoh Penerapan Pemetaan Error di Rust

```rust
pub struct UiErrorMessage {
    pub title: String,
    pub description: String,
    pub suggestion: String,
    pub primary_action: &'static str,
}

pub fn map_package_error(raw_stderr: &str) -> UiErrorMessage {
    let lower = raw_stderr.to_ascii_lowercase();

    if lower.contains("permission denied") || lower.contains("not authorized") {
        return UiErrorMessage {
            title: "Izin Diperlukan".into(),
            description: "Izin ditolak, silakan masukkan kata sandi komputer untuk melanjutkan.".into(),
            suggestion: "Klik Coba Lagi lalu ketik kata sandi akun utama Anda saat diminta.".into(),
            primary_action: "Coba Lagi",
        };
    }

    if lower.contains("could not get lock") || lower.contains("unable to acquire") {
        return UiErrorMessage {
            title: "Pemasangan Lain Sedang Berjalan".into(),
            description: "Pengelola aplikasi sedang sibuk memproses pemasangan atau pembaruan lain.".into(),
            suggestion: "Tunggu beberapa saat hingga proses sebelumnya selesai, lalu coba lagi.".into(),
            primary_action: "Coba Lagi",
        };
    }

    if lower.contains("temporary failure resolving") || lower.contains("could not resolve") {
        return UiErrorMessage {
            title: "Tidak Ada Sambungan Internet".into(),
            description: "Komputer belum dapat terhubung ke katalog aplikasi resmi.".into(),
            suggestion: "Pastikan Wi-Fi atau kabel jaringan tersambung, lalu tekan Coba Lagi.".into(),
            primary_action: "Coba Lagi",
        };
    }

    if lower.contains("no space left on device") {
        return UiErrorMessage {
            title: "Penyimpanan Hampir Penuh".into(),
            description: "Ruang penyimpanan tidak mencukupi untuk memasang aplikasi ini.".into(),
            suggestion: "Hapus berkas lama di Folder Pribadi atau kosongkan Tempat Sampah, lalu coba lagi.".into(),
            primary_action: "Tutup",
        };
    }

    UiErrorMessage {
        title: "Pemasangan Belum Berhasil".into(),
        description: "Terjadi kendala sementara saat menyiapkan aplikasi ini.".into(),
        suggestion: "Periksa sambungan internet Anda dan coba beberapa saat lagi.".into(),
        primary_action: "Coba Lagi",
    }
}
```

## 4. Pedoman Nada & Tata Bahasa UI

- **Sapaan konsisten**: selalu gunakan **"Anda"** (hindari mencampur dengan "kamu" atau "user").
- **Label tombol berbasis tindakan**: gunakan frasa aktif seperti `"Pasang Aplikasi"`, `"Hapus Aplikasi"`, `"Simpan Perubahan"`, `"Aktifkan Mode Hemat"`, `"Mulai Ulang Sekarang"`.
- **Hindari campuran istilah Inggris yang tidak perlu**: gunakan `"Pengaturan"`, `"Pencarian"`, `"Pembaruan"`, `"Penyimpanan"`, `"Batal"`, `"Tutup"`. Istilah universal seperti `"Wi-Fi"`, `"Bluetooth"`, `"PDF"`, dan `"USB"` tetap boleh digunakan apa adanya.
- **Jangan pernah tampilkan `stderr` mentah di dialog utama**: bila diperlukan untuk dukungan teknis lanjutan, simpan detail teknis di log internal dan sediakan hanya tombol sekunder kecil `"Salin Info Bantuan"` yang tidak membingungkan pengguna biasa.
