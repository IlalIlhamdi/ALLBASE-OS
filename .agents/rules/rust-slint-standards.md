---
trigger: glob
globs: "Cargo.toml, crates/**/*.toml, crates/**/*.rs, **/*.slint"
description: "Standar performa Rust dan Slint 1.19 untuk perangkat RAM 2–4 GB"
---

# Standar Performa Rust & Slint 1.19 (Target RAM 2–4 GB)

Seluruh kode di dalam `allbase-suite/` dirancang untuk berjalan mulus pada laptop/PC 64-bit (`amd64`) ber-RAM **2–4 GB** dengan HDD atau SSD lama. Setiap keputusan dependensi, tata letak UI, dan konkurensi wajib memprioritaskan efisiensi memori dan responsivitas antarmuka.

## 1. Versi Toolchain, Slint Edition 1.19 & Manajemen Dependensi

- **Rust Toolchain**: wajib menggunakan **Rust stable `>= 1.100`** (jaga tetap mutakhir melalui `rustup update stable`).
- **Slint**: wajib menggunakan **`slint = "1.19.1"`** dan **`slint-build = "1.19.1"`**.
  - **Dilarang keras** mengganti atau mencampur UI dengan Electron, Tauri, WebKitGTK, CEF, atau webview berbasis browser.
- **Slint Edition `1.19`**:
  - Seluruh berkas `.slint` wajib mengikuti sintaks dan konvensi **Slint Edition `1.19`** (gunakan tipe properti eksplisit `in`, `out`, `in-out`, `private`, sintaks `changed` callback bila diperlukan, hindari fitur deprecated dari Slint versi lama, dan aktifkan kompatibilitas edition 1.19 di `build.rs` bila tersedia pada konfigurasi `slint_build::CompilerConfiguration`).
- **Gunakan `cargo add` untuk Dependensi**:
  - Setiap penambahan atau pembaruan crate **wajib** dilakukan via `cargo add <crate>` (atau `cargo add --build <crate>` untuk build-dependencies) agar Cargo langsung memverifikasi kecocokan versi, MSRV, dan resolusi `Cargo.lock`.
  - Aktifkan hanya feature flags yang benar-benar digunakan (`default-features = false` jika memungkinkan). Contoh untuk `tokio`: pilih `features = ["rt-multi-thread", "process", "sync", "time", "fs"]` atau `rt` ringan — **jangan** gunakan `features = ["full"]` tanpa alasan kuat.
- **Lisensi**: seluruh crate inti pada `allbase-suite` wajib mempertahankan lisensi open-source yang kompatibel dengan **GPL-3.0** (mengikuti lisensi Slint open-source) dalam model Open-Core ALLBASE OS.

## 2. Konfigurasi Release Profile Wajib

Manifest root `allbase-suite/Cargo.toml` wajib menyertakan konfigurasi berikut:

```toml
[profile.release]
opt-level = "z"
lto = true
codegen-units = 1
panic = "abort"
strip = true
```

## 3. Estetika Adaptif & Aturan `backdrop-blur`

ALLBASE OS menerapkan estetika iOS/modern (sudut membulat `10px–16px`, ikon squircle seragam, font `Inter` atau `Plus Jakarta Sans`) secara adaptif terhadap kapasitas RAM perangkat:

- **Deteksi otomatis saat startup**: baca total RAM menggunakan `sysinfo` (hanya `RefreshKind::nothing().with_memory(...)` agar hemat memori), lalu tentukan mode default:
  - **Mode Estetik (`aesthetic-mode: true`)**: aktif jika RAM total >= 3.5 GB (perangkat 4 GB+) dan pengguna tidak memilih Mode Performa secara manual.
  - **Mode Performa (`aesthetic-mode: false`)**: aktif otomatis pada perangkat RAM 2–3 GB atau saat pengguna mengaktifkan penghematan daya/performa.
- **Aturan ketat `backdrop-blur`**:
  - `backdrop-blur` **hanya boleh aktif saat `aesthetic-mode == true`**.
  - Saat `aesthetic-mode == false` (**Mode Performa**), efek blur wajib bernilai nonaktif (`0px` / dilewati) dan digantikan dengan **fallback warna permukaan solid atau semi-transparan beropasitas tinggi** (misalnya `#f8fafcf2` pada tema terang atau `#181c24f5` pada tema gelap) dengan border halus `1px` agar keterbacaan tetap tinggi tanpa beban GPU.

### Pola Komponen Kaca Adaptif di `.slint`

```slint
export global Theme {
    in-out property <bool> aesthetic-mode: false;
    out property <length> card-radius: 14px;
    out property <color> surface-color: aesthetic-mode ? #ffffffc8 : #fffffff2;
    out property <color> surface-border: #d8dee9;
    out property <length> glass-blur: aesthetic-mode ? 12px : 0px;
}

export component AdaptiveCard inherits Rectangle {
    border-radius: Theme.card-radius;
    background: Theme.surface-color;
    border-width: 1px;
    border-color: Theme.surface-border;
    clip: true;

    // Gunakan efek blur hanya saat Mode Estetik aktif (fallback solid di Mode Performa)
    // Pastikan setiap blok efek kaca terikat langsung pada Theme.aesthetic-mode.
    @children
}
```

- Pastikan kompatibilitas renderer pada GPU lama (Intel GMA / HD Graphics lawas): dukung fallback renderer ringan (`software` / `femtovg` / `skia` sesuai dukungan driver) dan jangan membuat animasi berat berulang saat jendela tidak fokus.

## 4. Konkurensi: Larangan Blocking I/O di UI Thread Slint

- **DILARANG KERAS** menjalankan operasi berikut di dalam callback UI Slint (main thread):
  - Eksekusi perintah sistem (`apt`, `dpkg`, `pkexec`, `ufw`, `zramctl`, `timeshift`)
  - Operasi jaringan atau HTTP
  - Pembacaan/penulisan file disk besar atau parsing katalog TOML berukuran besar
  - Panggilan `zbus::blocking` atau `std::thread::sleep`
- **Pola wajib**:
  1. Jalankan seluruh operasi I/O, `tokio::process::Command`, `zbus`, dan polling `sysinfo` di runtime **`tokio`** (gunakan `tokio::task::spawn_blocking` jika ada fungsi sinkron yang menyentuh disk/CPU).
  2. Simpan hanya `slint::Weak<MainWindow>` (`ui.as_weak()`) di dalam task background agar jendela dapat dibebaskan dengan bersih saat ditutup.
  3. Kirim setiap pembaruan properti atau model UI kembali ke thread utama melalui **`slint::invoke_from_event_loop`**.
  4. Gunakan kanal bounded (`tokio::sync::mpsc::channel(32)`) untuk membatasi tekanan memori dan hindari antrean tak terbatas (`unbounded_channel`).

### Contoh Pola Asinkron Rust + Slint

```rust
let ui_handle = ui.as_weak();
let rt = tokio_handle.clone();

ui.on_install_app(move |app_id| {
    let ui_weak = ui_handle.clone();
    let app_id = app_id.to_string();

    rt.spawn(async move {
        let result = run_package_install(&app_id).await;

        let _ = slint::invoke_from_event_loop(move || {
            if let Some(ui) = ui_weak.upgrade() {
                match result {
                    Ok(()) => ui.set_status_text("Aplikasi berhasil dipasang.".into()),
                    Err(err_ui) => ui.set_status_text(err_ui.description.into()),
                }
            }
        });
    });
});
```

## 5. Batas Target RAM & Ukuran Binary

Setiap binary dalam `allbase-suite` harus memenuhi anggaran berikut pada perangkat target RAM 2–4 GB:

| Kategori Binary | Target RAM Idle (RSS) | Batas Keras RAM Aktif (RSS) | Target Ukuran Binary Release |
| :--- | :---: | :---: | :---: |
| Aplikasi GUI utama (`allbase-installer`, `allbase-settings`, `allbase-welcome`) | <= 35 MB | <= 60 MB | <= 12 MB (audit jika > 15 MB) |
| Utilitas kecil / dialog satu-tujuan | <= 20 MB | <= 35 MB | <= 6 MB |
| Helper backend CLI / Polkit (`/usr/libexec/allbase/*`) | <= 10 MB | <= 20 MB | <= 4 MB |

### Praktik Penghematan Memori Wajib
- Gunakan `sysinfo` secara selektif (mis. hanya `refresh_memory()` dan `refresh_cpu_usage()`, jangan `refresh_all()`), dengan interval minimal 1–2 detik saat layar pemantauan terlihat, dan hentikan timer ketika pengguna berpindah tab.
- Hindari memuat gambar bitmap beresolusi besar sekaligus; gunakan ikon SVG sederhana atau aset PNG kecil terukur (`48x48` / `64x64`) serta model terstruktur (`slint::VecModel` / `slint::ModelRc`) dengan pagination atau penyaringan ringan.
- Jangan memakai `.unwrap()` atau `.expect()` pada jalur runtime yang membaca input pengguna, file TOML, D-Bus, atau keluaran proses sistem — tangani seluruh error melalui `Result` dan konversikan ke pesan ramah Bahasa Indonesia.
