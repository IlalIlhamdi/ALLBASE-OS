---
trigger: model_decision
description: "Aturan keamanan Polkit, eksekusi command sistem, dan proteksi paket inti saat menulis backend atau skrip packaging"
---

# Aturan Keamanan Polkit, Eksekusi Perintah Sistem & Proteksi Paket Inti

Aturan ini wajib diterapkan setiap kali menulis atau mengubah kode backend (`crates/**/*.rs`), helper berhak istimewa (`/usr/libexec/allbase/*`), file kebijakan Polkit (`.policy` / `.rules`), maupun skrip packaging dan build ISO (`allbase-iso/`).

## 1. Eksekusi Perintah Sistem Aman (Anti Command Injection)

- **Wajib argumen terpisah**: selalu panggil program dengan path absolut terverifikasi dan argumen terpisah melalui `Command::new(...).arg(...)` (atau `tokio::process::Command::new(...).arg(...)`).
- **DILARANG KERAS `sh -c` dengan input dinamis**: jangan pernah memanggil `sh -c`, `bash -c`, `dash -c`, atau merangkai perintah lewat `format!(...)` yang menggabungkan nama paket, path berkas `.deb`, input pengguna, nilai TOML, atau data D-Bus.
- **Cegah argument injection**: selalu sertakan pemisah `--` sebelum meneruskan nama paket atau path berkas ke perintah yang menerima opsi flag (misalnya `apt-get install -y -- <paket>` atau `dpkg-deb --info -- <berkas.deb>`).
- **Sanitasi environment**: saat menjalankan helper administratif atau proses paket, gunakan environment minimal terkontrol (`env_clear()` lalu set hanya `PATH=/usr/sbin:/usr/bin:/sbin:/bin`, `LANG=C.UTF-8`, `DEBIAN_FRONTEND=noninteractive`).

### Contoh Pola Aman di Rust

```rust
use tokio::process::Command;

pub async fn invoke_privileged_install(package_name: &str) -> Result<(), BackendError> {
    validate_debian_package_name(package_name)?;

    let status = Command::new("/usr/bin/pkexec")
        .arg("/usr/libexec/allbase/allbase-pkg-helper")
        .arg("install")
        .arg("--")
        .arg(package_name)
        .env_clear()
        .env("PATH", "/usr/sbin:/usr/bin:/sbin:/bin")
        .env("LANG", "C.UTF-8")
        .status()
        .await
        .map_err(BackendError::SpawnFailed)?;

    if !status.success() {
        return Err(BackendError::HelperFailed(status.code()));
    }
    Ok(())
}
```

## 2. Validasi Ketat Nama Paket (TOML) & Berkas `.deb`

### 2.1 Validasi Nama Paket dari Katalog TOML / Input UI
Sebelum meneruskan nama paket apa pun ke `pkexec` atau `apt-get`:
1. Pastikan panjang antara **2 sampai 128 karakter**.
2. Wajib mematuhi aturan penamaan Debian Policy: karakter pertama `[a-z0-9]`, karakter berikutnya hanya `[a-z0-9+.-]`.
3. Tolak otomatis jika mengandung spasi, huruf kapital, tanda kutip, `;`, `&`, `|`, `$`, `` ` ``, `\n`, `\r`, `/`, `..`, atau diawali `-`.
4. Untuk katalog resmi (`catalog.toml`), verifikasi integritas schema TOML dengan `serde` (`#[serde(deny_unknown_fields)]`) dan pastikan `package_name` cocok dengan entri yang terdaftar di katalog resmi (allowlist) sebelum memasang.

### 2.2 Validasi Berkas `.deb` Lokal
Sebelum memasang berkas `.deb` yang dipilih pengguna:
1. Lakukan kanonisasi path (`std::fs::canonicalize`) dan pastikan target adalah berkas biasa (`metadata.is_file()`), bukan direktori, FIFO, socket, atau device node.
2. Pastikan ekstensi berkas adalah `.deb` (case-insensitive) dan ukuran berada dalam batas wajar (mis. `> 0` byte dan `<= 2 GB`).
3. Periksa magic bytes awal berkas adalah header arsip Debian yang sah (`b"!<arch>\n"`).
4. Inspeksi metadata paket secara **non-root** menggunakan `dpkg-deb --field -- <path> Package Version Architecture Description` untuk memastikan arsitektur kompatibel (`amd64` atau `all`), nama paket valid, dan tampilkan ringkasan ramah kepada pengguna untuk konfirmasi eksplisit sebelum elevasi Polkit.

## 3. Proteksi Paket Sistem Inti (`allbase-installer`)

`allbase-installer` dan helper backend-nya **dilarang keras** mengizinkan penghapusan paket yang dapat merusak booting, jaringan, tampilan desktop, atau pemulihan sistem.

### 3.1 Daftar Paket Inti yang Dilindungi (Wajib Diblokir dari Penghapusan)
- **Kernel, Boot & Dasar Sistem**:
  `linux-image-*`, `grub-*`, `grub2-*`, `initramfs-tools`, `systemd`, `systemd-sysv`, `udev`, `dbus`, `dbus-x11`, `base-files`, `base-passwd`, `libc6`, `apt`, `dpkg`, `polkitd`, `pkexec`, `sudo`, `login`, `passwd`
- **Jaringan, Firmware & Keamanan**:
  `network-manager`, `network-manager-gnome`, `wpasupplicant`, `ufw`, `ca-certificates`, `firmware-*`, `isc-dhcp-client`
- **Desktop Xfce 4.20 & Display**:
  `xorg`, `xserver-xorg*`, `lightdm`, `lightdm-gtk-greeter`, `xfce4-session`, `xfwm4`, `xfdesktop4`, `xfce4-panel`, `xfce4-settings`, `xfce4-whiskermenu-plugin`, `picom`, `thunar`, `policykit-1-gnome`
- **Komponen Inti & Pemulihan ALLBASE OS**:
  `zram-tools`, `timeshift`, `allbase-suite`, `allbase-core`, `allbase-installer`, `allbase-settings`, `allbase-welcome`, `allbase-desktop-config`

### 3.2 Pemeriksaan Ganda Sebelum Penghapusan
1. **Pemeriksaan langsung (statis)**: cocokkan nama paket target terhadap daftar blokir di atas (termasuk pencocokan prefix `linux-image-`, `grub-`, `firmware-`, `xserver-xorg`).
2. **Pemeriksaan dependensi terbalik (simulasi)**: jalankan `apt-get --simulate remove -- <paket>` secara non-root dan parse daftar paket yang akan ikut terhapus (`Remv ...`). Jika ada satu pun paket inti yang ikut terdampak, **batalkan penghapusan** dan tampilkan pesan Bahasa Indonesia ramah: *"Aplikasi ini terhubung dengan bagian penting sistem ALLBASE OS sehingga tidak dapat dihapus agar komputer tetap stabil."*

## 4. Kebijakan Polkit Granular (Least Privilege)

- **Dilarang kebijakan wildcard**: jangan pernah mengizinkan `pkexec` mengeksekusi `/bin/sh`, `/usr/bin/apt-get` mentah, atau binary tanpa argumen terkendali.
- **Helper terdedikasi**: semua operasi berhak istimewa wajib melalui helper khusus di `/usr/libexec/allbase/` yang dimiliki `root:root` dengan mode `0755` (tidak boleh dapat ditulis grup/user lain) dan melakukan validasi ulang seluruh argumen di sisi helper (defense in depth).
- **Action ID terpisah** di `/usr/share/polkit-1/actions/org.allbase.os.policy`:
  - `org.allbase.os.package-install` — memasang paket tervalidasi (`allow_active`: `auth_admin`).
  - `org.allbase.os.package-remove` — menghapus paket non-inti tervalidasi (`allow_active`: `auth_admin`).
  - `org.allbase.os.system-update` — menyegarkan katalog & memasang pembaruan sistem (`allow_active`: `auth_admin_keep`).
  - `org.allbase.os.firewall-toggle` — menyalakan/mematikan perlindungan jaringan `ufw` (`allow_active`: `auth_admin_keep`).
  - `org.allbase.os.performance-mode` — mengubah profil performa/ZRAM tingkat sistem (`allow_active`: `auth_admin_keep`).
- **Pengaturan default wajib ketat**:
  - `<allow_any>no</allow_any>`
  - `<allow_inactive>no</allow_inactive>`
  - `<allow_active>auth_admin</allow_active>` atau `<allow_active>auth_admin_keep</allow_active>` (jangan pernah `yes` tanpa kata sandi untuk aksi instalasi/penghapusan paket).
- **Pesan Polkit bebas jargon**: setiap elemen `<message xml:lang="id">` wajib menggunakan Bahasa Indonesia ramah awam (contoh: `"Masukkan kata sandi komputer Anda untuk memasang aplikasi ini."`) tanpa kata `root`, `sudo`, `apt`, atau `dpkg`.

## 5. Keamanan Skrip Packaging & `live-build` (`allbase-iso/`)

- Semua skrip Bash wajib memulai dengan `set -euo pipefail` dan selalu mengutip ekspansi variabel (`"$VAR"`).
- **Dilarang** pola `curl ... | sh` atau `wget ... | bash`. Setiap berkas eksternal (seperti ekstensi uBlock Origin XPI atau font) wajib diverifikasi terhadap checksum `SHA-256` yang dipin secara eksplisit sebelum dimasukkan ke chroot ISO.
- Pastikan izin berkas sensitif di dalam chroot (file Polkit, helper `/usr/libexec/allbase/*`, konfigurasi `ufw`, konfigurasi `zram-tools`) ditetapkan eksplisit saat packaging (`root:root`, `0644` untuk konfigurasi/policy, `0755` untuk helper).
