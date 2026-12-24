# ALLBASE OS Lite Alpha 0 — Build ISO (`allbase-iso/`)

Fondasi konfigurasi `live-build` untuk menghasilkan ISO **ALLBASE Lite Alpha 0** berbasis **Debian 13.8 (Trixie, `amd64`)** dengan prinsip **Tri-Hybrid UX** (Mesin Linux Debian stabil + Alur Kerja Windows Zero Terminal + Estetika iOS adaptif RAM 2–4 GB).

## 1. Prasyarat Host Build

- **Linux native** (Debian/Ubuntu/Fedora/Arch) dengan Docker Engine terpasang, **atau**
- **Windows 10/11 dengan WSL2 + Docker Desktop** (aktifkan integrasi WSL2 di Docker Desktop).
- Ruang disk kosong minimal **12 GB** untuk cache `debootstrap`, chroot, dan pembuatan `squashfs`.
- Untuk uji boot virtual: `qemu-system-x86_64` (dan paket `ovmf` untuk uji mode UEFI).

> **Penting untuk pengguna WSL2:** Salin atau clone repository ke filesystem Linux native WSL2 (mis. `~/allbase-os/allbase-iso`), **bukan** `/mnt/c/...`. Menjalankan `live-build` di atas `/mnt/c/` sangat lambat dan sering menimbulkan masalah izin berkas/symlink saat tahap `debootstrap` & `mksquashfs`.

## 2. Cara Validasi & Build ISO dengan Docker

Masuk ke direktori `allbase-iso/`:

```bash
cd allbase-iso
```

### Langkah 1 — Validasi Statis Sebelum Build

Memeriksa seluruh skrip & hook dengan `bash -n` (plus `shellcheck` bila terpasang), validasi JSON (`policies.json`), XML/SVG (konfigurasi Xfce, Thunar, wallpaper), line ending LF, dan kepatuhan daftar paket Trixie:

```bash
make check
```

### Langkah 2 — Bangun Image Docker Builder (`debian:trixie`)

```bash
make docker-build
```

### Langkah 3 — Bangun ISO (`--privileged`)

```bash
make build
```

Perintah di atas menjalankan `./scripts/build.sh` yang akan menjalankan container Docker dengan `--privileged` serta me-mount direktori kerja secara aman ke `/build`. Hasil akhir disimpan pada:

- `output/allbase-lite-alpha0-amd64.iso`
- `output/allbase-lite-alpha0-amd64.iso.sha256`
- `output/build.log`

### Pembersihan Artefak Build

```bash
make clean
```

## 3. Cara Uji Boot di QEMU (RAM 2048 MB, 2 vCPU)

Target hardware utama ALLBASE Lite adalah perangkat lama ber-RAM 2–4 GB, sehingga pengujian wajib dilakukan minimal pada **RAM 2048 MB dan 2 vCPU** untuk mode **Legacy BIOS** dan **UEFI (OVMF)**.

### 3.1 Uji Mode Legacy BIOS

```bash
make qemu-test
```

Atau langsung menggunakan `qemu-system-x86_64`:

```bash
qemu-img create -f qcow2 /tmp/allbase-lite-alpha0-bios.qcow2 20G

qemu-system-x86_64 \
  -name "ALLBASE-Lite-Alpha0-BIOS" \
  -m 2048 \
  -smp 2 \
  -enable-kvm -cpu host \
  -cdrom output/allbase-lite-alpha0-amd64.iso \
  -drive file=/tmp/allbase-lite-alpha0-bios.qcow2,format=qcow2,if=virtio \
  -boot order=dc,menu=on \
  -vga virtio \
  -display default,show-cursor=on \
  -nic user,model=virtio-net-pci
```

*(Jika `/dev/kvm` tidak tersedia, ganti `-enable-kvm -cpu host` dengan `-cpu qemu64`.)*

### 3.2 Uji Mode UEFI (OVMF)

```bash
make qemu-test-uefi
# atau: BOOT_MODE=uefi make qemu-test
```

Atau langsung menggunakan `qemu-system-x86_64`:

```bash
cp /usr/share/OVMF/OVMF_VARS_4M.fd /tmp/allbase-lite-alpha0-ovmf-vars.fd
qemu-img create -f qcow2 /tmp/allbase-lite-alpha0-uefi.qcow2 20G

qemu-system-x86_64 \
  -name "ALLBASE-Lite-Alpha0-UEFI" \
  -machine q35 \
  -m 2048 \
  -smp 2 \
  -enable-kvm -cpu host \
  -drive if=pflash,format=raw,readonly=on,file=/usr/share/OVMF/OVMF_CODE_4M.fd \
  -drive if=pflash,format=raw,file=/tmp/allbase-lite-alpha0-ovmf-vars.fd \
  -cdrom output/allbase-lite-alpha0-amd64.iso \
  -drive file=/tmp/allbase-lite-alpha0-uefi.qcow2,format=qcow2,if=virtio \
  -boot order=dc,menu=on \
  -vga virtio \
  -display default,show-cursor=on \
  -nic user,model=virtio-net-pci
```

## 4. Catatan Paket Debian 13.8 (Trixie)

- **`policykit-1-gnome` -> `mate-polkit`**: Paket `policykit-1-gnome` telah dihapus dari arsip Debian 13 (Trixie). ALLBASE Lite Alpha 0 menggunakan **`mate-polkit`** (penyedia resmi `polkit-1-auth-agent` berbasis GTK3) agar dialog autentikasi Polkit berjalan lancar di Xfce 4.20.
- **`fonts-inter`**: Tersedia langsung di arsip `main` Debian Trixie (seri 4.1).
- **`xfce4-screensaver` & `xfce4-taskmanager`**: Disertakan secara eksplisit agar fallback pintasan `Super+L` dan `Ctrl+Shift+Escape` selalu berfungsi di Alpha 0 sebelum seluruh binary `allbase-suite` dipaketkan.
- **Paket opsional**: Lihat bagian bawah `config/package-lists/allbase.list.chroot` untuk opsi tambahan seperti `firefox-esr-l10n-id`, `libreoffice-l10n-id`, `fonts-inter-variable`, dan `firmware-misc-nonfree`.

## 5. Daftar Periksa Verifikasi Manual Alpha 0

Centang seluruh poin berikut saat menguji ISO pada QEMU RAM 2048 MB:

- [ ] **Boot Hybrid**: Menu bootloader tampil normal dan dapat masuk ke sesi live pada mode **Legacy BIOS** maupun **UEFI (OVMF)**.
- [ ] **Login & Greeter**: Layar masuk `slick-greeter` tampil bersih dengan wallpaper `allbase-light.svg`, jam, pilihan sesi, dan tombol daya rapi.
- [ ] **Memori & ZRAM**: Periksa `zramctl` dan `swapon --show` — perangkat swap ZRAM (`zstd`, 50% RAM, prioritas 100) aktif otomatis sejak boot pertama.
- [ ] **Jaringan & Keamanan**: `NetworkManager` aktif mengelola jaringan (`managed=true`) dan `ufw status verbose` menunjukkan `active` (`deny (incoming)`, `allow (outgoing)`).
- [ ] **Desktop & Panel Floating**: Panel bawah Xfce 4.20 tampil mengambang rapi (Whisker Menu kiri, jendela aktif tengah, tray kanan, tinggi 42px) tanpa glitch visual.
- [ ] **Picom Adaptif**: Pada QEMU RAM 2048 MB, `allbase-picom-toggle status` otomatis berada pada `mode=performance`; uji alih manual `allbase-picom-toggle aesthetic` lalu kembali ke `performance`.
- [ ] **Pintasan Windows**:
  - [ ] `Super` membuka Whisker Menu
  - [ ] `Super+E` membuka Thunar (`File Saya`)
  - [ ] `Super+I` membuka Pengaturan
  - [ ] `Super+D` menampilkan desktop
  - [ ] `Super+L` mengunci layar
  - [ ] `Super+P` membuka pengaturan layar/proyektor
  - [ ] `Super+V` membuka riwayat clipboard
  - [ ] `Super+Shift+S` menangkap layar area langsung ke clipboard
  - [ ] `Super+Left` / `Super+Right` / `Super+Up` melakukan Aero Snap & Maximize
  - [ ] `Ctrl+Shift+Escape` membuka Pemantau Sistem
  - [ ] `F2` mengganti nama berkas di Thunar & `Alt+F4` menutup jendela
- [ ] **Thunar & Templates**: Sidebar menampilkan `File Saya`, `Dokumen`, `Unduhan`, `Musik`, `Gambar` tanpa folder sistem mentah; klik kanan -> *Buat Dokumen* menampilkan `Dokumen Baru.docx`, `Tabel Baru.xlsx`, dan `Catatan Baru.txt`.
- [ ] **Aplikasi Bawaan**: Firefox ESR membuka halaman dan memasang uBlock Origin saat tersambung internet; LibreOffice Writer/Calc/Impress (tanpa Base/Math/Draw), Celluloid, Atril, dan Timeshift terbuka normal.
- [ ] **Calamares Installer**: Pemasang grafis terbuka dengan tema branding `ALLBASE OS Lite Alpha 0`, default locale `id_ID.UTF-8`, zona waktu `Asia/Jakarta`, dan menyelesaikan instalasi ke disk virtual 20 GB tanpa galat.
