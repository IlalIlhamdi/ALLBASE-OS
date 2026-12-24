---
name: verify-rust-suite
description: >-
  Use this skill to verify the ALLBASE OS Rust + Slint 1.19 system suite inside
  allbase-suite/: run cargo check, cargo test, cargo clippy with -D warnings,
  inspect release binary sizes against RAM/size budgets, and scan .slint and UI
  copy files for forbidden Linux jargon.
---

# Verifikasi Rust + Slint Suite (`allbase-suite/`)

Skill ini adalah prosedur verifikasi wajib sebelum menyelesaikan perubahan apa pun pada workspace Rust + Slint 1.19 di `allbase-suite/`. Seluruh hasil asli perintah wajib dicatat apa adanya di **Artifact Walkthrough**.

## 0. Prasyarat Toolchain & Manifest

1. Pastikan toolchain Rust stable terbaru (`>= 1.100`) aktif:
   ```bash
   rustc --version
   cargo --version
   ```
   Jika versi lebih lama dari `1.100`, perbarui dengan `rustup update stable`.
2. Pastikan `allbase-suite/Cargo.toml` ada dan menetapkan:
   - Slint `1.19.1` (tanpa Electron, Tauri, atau WebKitGTK).
   - `[profile.release]` lengkap: `opt-level = "z"`, `lto = true`, `codegen-units = 1`, `panic = "abort"`, `strip = true`.

## 1. Kompilasi, Pengujian & Linting Ketat

Jalankan tiga perintah berikut dari dalam direktori `allbase-suite/` dan pastikan semuanya keluar dengan exit code `0`:

```bash
cd allbase-suite

# 1. Pengecekan kompilasi seluruh workspace (termasuk tests & binaries)
cargo check --workspace --all-targets

# 2. Jalankan seluruh unit test & integration test workspace
cargo test --workspace

# 3. Linting ketat — seluruh warning dianggap error
cargo clippy --workspace --all-targets -- -D warnings
```

Jika salah satu gagal, perbaiki seluruh error/warning terlebih dahulu sebelum melanjutkan ke tahap build release.

## 2. Build Release & Audit Ukuran Binary

Bangun seluruh binary rilis dan periksa ukurannya terhadap target anggaran perangkat RAM 2–4 GB (target ideal GUI `<= 12 MB`, peringatan audit jika `> 15 MB`; helper CLI `<= 4 MB`):

### Linux / macOS
```bash
cd allbase-suite
cargo build --workspace --release
find target/release -maxdepth 1 -type f -executable ! -name "*.so" ! -name "*.d" -exec ls -lh {} +
```

### Windows (PowerShell 5.1)
```powershell
Set-Location allbase-suite
cargo build --workspace --release
if ($LASTEXITCODE -eq 0) {
  Get-ChildItem target\release\*.exe |
    Select-Object Name, @{Name='SizeMB';Expression={[math]::Round($_.Length / 1MB, 2)}}, Length |
    Format-Table -AutoSize
}
```

Jika ada binary GUI yang melebihi `15 MB`:
- Periksa apakah `[profile.release]` sudah memakai `opt-level = "z"`, `lto = true`, `codegen-units = 1`, `panic = "abort"`, `strip = true`.
- Audit feature flags crate (mis. pastikan `tokio` tidak mengaktifkan `full` secara boros, dan tidak ada aset gambar bitmap besar yang di-embed mentah).

## 3. Scan String Terlarang (Zero Terminal UX Audit) & Audit `backdrop-blur`

Lakukan pemindaian pada seluruh file `.slint` (serta file mapper pesan UI di `crates/**/*.rs`) untuk memastikan tidak ada jargon Linux yang bocor ke pengguna akhir.

### 3.1 Daftar Pola Terlarang
Kata dan path yang tidak boleh muncul di string literal UI:
- Istilah: `root`, `sudo`, `apt`, `apt-get`, `dpkg`, `repository`, `mount`, `unmount`, `permission denied`, `chmod`, `chown`, `systemd`, `daemon`, `stderr`, `stdout`, `pkexec`, `polkit`
- Path sistem: `/etc/`, `/usr/`, `/var/`, `/dev/`, `/proc/`, `/sys/`

### 3.2 Perintah Scan di Linux / macOS
```bash
# Scan file .slint untuk jargon Linux dan path sistem
grep -rnEi '\b(root|sudo|apt|apt-get|dpkg|repository|mount|unmount|permission denied|chmod|chown|systemd|daemon|stderr|stdout|pkexec|polkit)\b|/(etc|usr|var|dev|proc|sys)/' \
  --include="*.slint" allbase-suite/ || echo "OK: Tidak ditemukan jargon terlarang pada berkas .slint"

# Audit penggunaan backdrop-blur agar selalu kondisional terhadap Mode Estetik
grep -rn "backdrop-blur" --include="*.slint" allbase-suite/ || echo "INFO: Tidak ada penggunaan backdrop-blur"
```

### 3.3 Perintah Scan di Windows (PowerShell 5.1)
```powershell
$pattern = '\b(root|sudo|apt|apt-get|dpkg|repository|mount|unmount|permission denied|chmod|chown|systemd|daemon|stderr|stdout|pkexec|polkit)\b|/(etc|usr|var|dev|proc|sys)/'
$slintFiles = Get-ChildItem -Path allbase-suite -Recurse -Filter *.slint -ErrorAction SilentlyContinue

if ($slintFiles) {
  $hits = $slintFiles | Select-String -Pattern $pattern -CaseSensitive:$false
  if ($hits) {
    $hits | Format-Table Path, LineNumber, Line -AutoSize
    Write-Error "Ditemukan potensi jargon Linux di berkas .slint — periksa apakah termasuk string UI."
  } else {
    Write-Output "OK: Tidak ditemukan jargon terlarang pada berkas .slint."
  }

  $blurHits = $slintFiles | Select-String -Pattern 'backdrop-blur'
  if ($blurHits) {
    $blurHits | Format-Table Path, LineNumber, Line -AutoSize
  }
} else {
  Write-Output "INFO: Belum ada berkas .slint di allbase-suite/."
}
```

> Catatan peninjauan: apabila pemindaian menemukan kata seperti `root` yang merupakan identifier internal Slint (`root.width`, `root.clicked()`) dan bukan string teks yang tampil di layar, verifikasi secara manual bahwa tidak ada string literal `"...root..."` yang terlihat pengguna. Setiap kemunculan `backdrop-blur` wajib terikat pada kondisi Mode Estetik (`aesthetic-mode`) dengan fallback `0px` pada Mode Performa.

## 4. Pencatatan di Artifact Walkthrough

Sebelum menandai tugas selesai, dokumentasikan hasil nyata berikut di **Artifact Walkthrough**:
1. Output verbatim `cargo check --workspace --all-targets`, `cargo test --workspace`, dan `cargo clippy --workspace --all-targets -- -D warnings`.
2. Tabel ukuran binary hasil `cargo build --workspace --release`.
3. Hasil pemindaian string terlarang `.slint` dan audit `backdrop-blur`.
4. Status jujur apabila sebagian tes runtime Linux (mis. `zbus` / Polkit live test) belum bisa dijalankan di host saat ini.
