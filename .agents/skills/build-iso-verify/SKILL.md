---
name: build-iso-verify
description: >-
  Use this skill to statically verify shell scripts in allbase-iso/ (bash -n and
  shellcheck), build the ALLBASE Lite v1.0 Debian 13.8 (Trixie, amd64) ISO via
  Docker live-build, generate and verify SHA256SUMS, and boot-test the ISO in
  QEMU with 2 GB RAM for both Legacy BIOS and UEFI modes.
---

# Build & Verifikasi ISO ALLBASE Lite v1.0

Skill ini adalah runbook standar untuk memvalidasi skrip build ISO, membangun image ISO Debian 13.8 (Trixie, `amd64`) menggunakan Docker `live-build`, menghasilkan checksum `SHA256SUMS`, serta menguji boot pada QEMU RAM 2 GB (BIOS & UEFI).

## 0. Cek Prasyarat Lingkungan

Sebelum menjalankan build penuh, periksa alat yang tersedia di host:

```bash
command -v bash shellcheck docker sha256sum qemu-system-x86_64 xorriso
```

Jika berjalan di host Windows (PowerShell) atau lingkungan tanpa Docker Linux engine / privilege `--privileged` / KVM:
- **Jangan pernah memalsukan hasil build atau boot test.**
- Jalankan seluruh tahap validasi statis yang tersedia (mis. `bash -n` melalui Git Bash/WSL jika ada, pengecekan daftar paket, validasi konfigurasi Calamares/Picom/Xfce).
- Laporkan secara jujur di **Artifact Walkthrough** tahap mana yang dieksekusi dan tahap mana yang membutuhkan host Linux + Docker/QEMU.

## 1. Validasi Statis Skrip & Konfigurasi ISO (`bash -n` & `shellcheck`)

Periksa semua skrip shell dan hook `live-build` di `allbase-iso/`:

```bash
# 1. Validasi sintaks seluruh skrip .sh dan hook chroot/binary
find allbase-iso -type f \( -name "*.sh" -o -name "*.hook.chroot" -o -name "*.hook.binary" \) -print0 \
  | xargs -0 -r -n1 bash -n

# 2. Analisis statis dengan shellcheck (jika terpasang)
if command -v shellcheck >/dev/null 2>&1; then
  find allbase-iso -type f \( -name "*.sh" -o -name "*.hook.chroot" -o -name "*.hook.binary" \) -print0 \
    | xargs -0 -r shellcheck -S warning
fi
```

Verifikasi kepatuhan daftar paket ALLBASE Lite v1.0 di `allbase-iso/config/package-lists/`:
- Pastikan arsip Debian mencakup `main contrib non-free-firmware`.
- Pastikan paket wajib hadir: `xfce4-whiskermenu-plugin`, `picom`, `firefox-esr`, `libreoffice-writer`, `libreoffice-calc`, `libreoffice-impress`, `celluloid`, `atril`, `thunar`, `zram-tools`, `timeshift`, `calamares`, `calamares-settings-debian`, `ufw`.
- Pastikan **tidak ada** paket terlarang: `abiword`, `gnumeric`, atau paket raw `mpv` standalone yang diekspos ke pengguna (periksa dengan `grep -rnE '\b(abiword|gnumeric)\b' allbase-iso/config/package-lists/`).

## 2. Build ISO melalui Docker `live-build`

Pastikan Dockerfile builder (`allbase-iso/docker/Dockerfile` atau image Debian Trixie dengan `live-build`, `debootstrap`, `squashfs-tools`, `xorriso`, `isolinux`, `syslinux-efi`, `grub-pc-bin`, `grub-efi-amd64-bin`, `mtools`, `dosfstools`, `ca-certificates`) telah siap.

```bash
# 1. Bangun image Docker live-build berbasis Debian Trixie
docker build -t allbase-iso-builder:trixie -f allbase-iso/docker/Dockerfile allbase-iso

# 2. Pastikan direktori output tersedia
mkdir -p allbase-iso/output

# 3. Jalankan build ISO di container terisolasi (membutuhkan --privileged untuk loop/chroot)
docker run --rm --privileged \
  -v "$(pwd)/allbase-iso:/build" \
  -w /build \
  allbase-iso-builder:trixie \
  bash -c 'set -euo pipefail; ./scripts/build-iso.sh 2>&1 | tee /build/output/build.log'
```

> Catatan: bila skrip build utama berada di jalur lain di dalam `allbase-iso/`, sesuaikan argumen pemanggilan skrip dengan lokasi aktualnya, dan pastikan `lb clean --purge`, `lb config --distribution trixie --architectures amd64 --archive-areas "main contrib non-free-firmware"`, serta `lb build` dijalankan bersih.

## 3. Pembuatan & Verifikasi Checksum `SHA256SUMS`

Setelah ISO selesai dibuat (misalnya `allbase-iso/output/allbase-lite-1.0-amd64.iso`), hasilkan dan verifikasi checksum serta struktur boot hybrid BIOS+UEFI:

```bash
cd allbase-iso/output

# Buat dan verifikasi SHA256SUMS
sha256sum allbase-lite-1.0-amd64.iso > SHA256SUMS
sha256sum -c SHA256SUMS

# Periksa ukuran berkas ISO
ls -lh allbase-lite-1.0-amd64.iso SHA256SUMS

# Validasi boot catalog El Torito (Legacy BIOS + UEFI) jika xorriso tersedia
if command -v xorriso >/dev/null 2>&1; then
  xorriso -indev allbase-lite-1.0-amd64.iso -report_el_torito plain
fi
```

## 4. Uji Boot QEMU dengan RAM 2 GB (Legacy BIOS & UEFI)

Buat disk virtual uji 20 GB untuk menguji sesi live dan installer Calamares:

```bash
qemu-img create -f qcow2 /tmp/allbase-test-bios.qcow2 20G
qemu-img create -f qcow2 /tmp/allbase-test-uefi.qcow2 20G
```

### 4.1 Uji Boot Legacy BIOS (RAM 2 GB, 2 vCPU)

```bash
qemu-system-x86_64 \
  -name "ALLBASE-Lite-v1.0-BIOS-2GB" \
  -m 2048 \
  -smp 2 \
  -enable-kvm -cpu host \
  -cdrom allbase-iso/output/allbase-lite-1.0-amd64.iso \
  -drive file=/tmp/allbase-test-bios.qcow2,format=qcow2,if=virtio \
  -boot order=dc,menu=on \
  -vga virtio \
  -display gtk \
  -nic user,model=virtio-net-pci
```

*(Jika `/dev/kvm` tidak tersedia pada lingkungan CI/host, ganti `-enable-kvm -cpu host` dengan `-cpu qemu64`. Pada Windows dengan QEMU terpasang, gunakan `-accel whpx,kernel-irqchip=off` atau tanpa akselerasi KVM.)*

### 4.2 Uji Boot UEFI (RAM 2 GB, 2 vCPU, OVMF)

Salin template `OVMF_VARS` ke file sementara agar firmware UEFI dapat menyimpan variabel boot tanpa mengubah file sistem:

```bash
OVMF_CODE="/usr/share/OVMF/OVMF_CODE_4M.fd"
OVMF_VARS_SRC="/usr/share/OVMF/OVMF_VARS_4M.fd"

# Fallback lokasi OVMF Debian standar bila varian 4M tidak ada
[ -f "$OVMF_CODE" ] || OVMF_CODE="/usr/share/OVMF/OVMF_CODE.fd"
[ -f "$OVMF_VARS_SRC" ] || OVMF_VARS_SRC="/usr/share/OVMF/OVMF_VARS.fd"

cp "$OVMF_VARS_SRC" /tmp/allbase-ovmf-vars.fd

qemu-system-x86_64 \
  -name "ALLBASE-Lite-v1.0-UEFI-2GB" \
  -machine q35 \
  -m 2048 \
  -smp 2 \
  -enable-kvm -cpu host \
  -drive if=pflash,format=raw,readonly=on,file="$OVMF_CODE" \
  -drive if=pflash,format=raw,file=/tmp/allbase-ovmf-vars.fd \
  -cdrom allbase-iso/output/allbase-lite-1.0-amd64.iso \
  -drive file=/tmp/allbase-test-uefi.qcow2,format=qcow2,if=virtio \
  -boot order=dc,menu=on \
  -vga virtio \
  -display gtk \
  -nic user,model=virtio-net-pci
```

## 5. Checklist Verifikasi & Pencatatan Walkthrough

Saat sesi live pada QEMU RAM 2 GB berhasil masuk ke desktop, verifikasi poin berikut dan catat output/hasil nyatanya pada **Artifact Walkthrough**:

1. Bootloader tampil bersih pada mode **Legacy BIOS** maupun **UEFI**.
2. Desktop **Xfce 4.20 minimal** + **Whisker Menu** + **Picom** menyala tanpa error visual.
3. Pada RAM 2 GB, **Mode Performa** aktif otomatis (tanpa blur berat) dan memori bebas tetap lega.
4. `zram-tools` aktif secara default (verifikasi sisi QA via `zramctl` / `swapon --show`).
5. Aplikasi bawaan terbuka normal: Firefox ESR (dengan uBlock Origin), LibreOffice Writer/Calc/Impress, Celluloid, Atril, Thunar, Timeshift, dan Calamares.
6. Seluruh teks UI `allbase-suite` dan dialog sistem tampil dalam Bahasa Indonesia ramah awam tanpa jargon Linux.
