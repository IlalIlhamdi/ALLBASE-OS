# ALLBASE OS — Panduan Induk Proyek (Edisi ALLBASE Lite v1.0)

Dokumen ini adalah aturan induk yang selalu aktif (`always_on`) bagi seluruh agen yang bekerja di repositori `allbase-os/`. Setiap keputusan arsitektur, kode, skrip build ISO, serta teks antarmuka pengguna wajib mematuhi panduan ini.

## 1. Positioning & Target Hardware

- **Positioning**: "Sistem operasi ringan, modern, dan mudah digunakan untuk menghidupkan kembali perangkat lama."
- **Edisi aktif**: ALLBASE Lite v1.0.
- **Target hardware utama**: Laptop dan PC 64-bit (`amd64`) dengan kapasitas RAM **2–4 GB** serta penyimpanan **HDD atau SSD lama** (termasuk GPU terintegrasi lawas dengan dukungan OpenGL terbatas).
- **Tujuan pengalaman**: Cepat menyala, hemat memori saat idle, responsif untuk tugas harian (peramban web, dokumen kantor, pemutaran media), dan ramah bagi pengguna pindahan Windows tanpa perlu memahami teknis Linux.

## 2. Prinsip Tri-Hybrid UX

Seluruh komponen sistem wajib menyelaraskan tiga pilar berikut:

1. **Mesin Linux (Stabil & Efisien)**:
   - Basis sistem: **Debian 13.8 (Trixie, `amd64`)**.
   - Komponen arsip resmi yang diaktifkan: `main contrib non-free-firmware` (wajib menyertakan `non-free-firmware` demi kompatibilitas Wi-Fi, audio, dan kartu grafis laptop lama).
   - Manajemen memori: `zram-tools` wajib terpasang dan aktif secara default sejak boot pertama untuk menjaga kelancaran perangkat RAM 2–4 GB.
2. **Alur Kerja Windows (Zero Terminal)**:
   - Pengguna awam **tidak boleh dipaksa membuka terminal** untuk memasang aplikasi, mengatur perangkat, memperbarui sistem, atau menyelesaikan kendala harian.
   - Antarmuka pengguna **dilarang keras** menampilkan jargon teknis Linux: `root`, `sudo`, `apt`, `dpkg`, `repository`, `mount`, `permission denied`, maupun path sistem seperti `/etc`, `/usr`, `/var`.
   - Semua pesan error yang muncul di UI wajib diterjemahkan ke **Bahasa Indonesia yang ramah, tenang, dan mudah dipahami**, lengkap dengan **saran solusi konkret** yang dapat dilakukan pengguna lewat klik biasa.
3. **Estetika iOS / Modern (Adaptif RAM)**:
   - Bahasa visual bersih dengan **sudut membulat (`10–16px`)**, **ikon squircle seragam**, serta tipografi **Inter** atau **Plus Jakarta Sans**.
   - **Efek kaca/blur bersifat adaptif mengikuti kapasitas RAM**:
     - **Mode Estetik** (RAM >= 4 GB / memadai): efek kaca/blur (Picom + `backdrop-blur` Slint) dapat aktif secara terukur.
     - **Mode Performa** (default untuk perangkat RAM 2 GB atau pilihan pengguna): efek blur dinonaktifkan dan diganti dengan permukaan solid / semi-transparan ringan agar tidak membebani CPU dan GPU lama.

## 3. Tech Stack Wajib

### 3.1 Lingkungan Desktop
- **Desktop Environment**: **Xfce 4.20 minimal** (tanpa bloatware bawaan yang tidak perlu).
- **Menu Aplikasi**: **Whisker Menu** (`xfce4-whiskermenu-plugin`) yang ditata modern dan mudah dicari.
- **Kompositor**: **Picom** (dikonfigurasi adaptif antara Mode Estetik dan Mode Performa).

### 3.2 Aplikasi & Utilitas Bawaan
- **Peramban Web**: Firefox ESR + ekstensi **uBlock Origin** terpasang bawaan.
- **Perkantoran**: **LibreOffice** khusus modul **Writer, Calc, dan Impress** saja (**dilarang** memakai AbiWord atau Gnumeric).
- **Pemutar Media**: **Celluloid** (**dilarang** menyertakan atau menonjolkan raw MPV ke pengguna akhir).
- **Pembaca PDF**: **Atril**.
- **Pengelola Berkas**: **Thunar**.
- **Sistem, Cadangan, Instalasi & Keamanan**:
  - `zram-tools` (aktif default)
  - `Timeshift` (pemulihan sistem)
  - `calamares` dan `calamares-settings-debian` (pemasang OS grafis)
  - `ufw` (firewall sederhana yang dapat dikelola dari UI pengaturan)

### 3.3 Suite Sistem (`allbase-suite`)
- **Bahasa & Toolchain**: **Rust stable (`>= 1.100`)** — selalu gunakan versi stable terbaru yang terpasang via `rustup update stable`.
- **Framework UI**: **Slint `1.19.1`** (wajib **Edition `1.19`** pada seluruh file `.slint`).
  - **Dilarang keras** menggunakan Electron, Tauri, WebKitGTK, CEF, atau runtime berbasis browser lainnya demi menjaga konsumsi RAM tetap rendah pada perangkat 2–4 GB.
- **Crate & Integrasi Sistem Inti**:
  - `tokio` (runtime asinkron untuk seluruh operasi I/O, proses anak, dan jaringan)
  - `serde` & `toml` (konfigurasi aplikasi dan katalog paket terstruktur)
  - `zbus` (komunikasi D-Bus sistem secara asinkron)
  - `sysinfo` (deteksi kapasitas RAM, CPU, dan informasi perangkat untuk profil adaptif)
  - `pkexec` (Polkit) untuk elevasi izin administratif secara granular
- **Lisensi**: **Open-Core** — seluruh kode inti pada repositori ini bersifat open-source dan **kompatibel dengan GPL-3.0** (mengikuti persyaratan lisensi open-source Slint).

### 3.4 Release Profile Rust Wajib
Setiap workspace/manifest `Cargo.toml` pada `allbase-suite/` wajib menetapkan profil rilis berikut guna menekan ukuran binary dan penggunaan memori:

```toml
[profile.release]
opt-level = "z"
lto = true
codegen-units = 1
panic = "abort"
strip = true
```

## 4. Struktur Workspace

```text
allbase-os/
├── AGENTS.md                        # Aturan induk proyek (always_on)
├── .agents/
│   ├── rules/                       # Aturan modular (Zero Terminal UX, Rust/Slint, Security/Polkit)
│   └── skills/                      # Prosedur verifikasi ISO & Rust suite
├── allbase-iso/                     # Konfigurasi live-build Debian Trixie, hooks, branding, & skrip uji ISO
└── allbase-suite/                   # Workspace Cargo Rust + Slint 1.19 untuk utilitas sistem ALLBASE OS
```

## 5. Alur Kerja & Disiplin Verifikasi Agen

1. **Verifikasi Nyata Sebelum Selesai**:
   - Sebelum mengakhiri tugas implementasi atau perubahan kode/skrip, jalankan verifikasi nyata yang relevan:
     - Skrip shell/ISO: `bash -n` (dan `shellcheck` jika tersedia).
     - Workspace Rust/Slint: `cargo check --workspace`, `cargo test --workspace`, serta `cargo clippy --workspace -- -D warnings`.
   - Catat **output asli** dari perintah yang dijalankan ke dalam **Artifact Walkthrough**. **Dilarang keras mengarang atau memalsukan hasil tes** yang tidak benar-benar dieksekusi.
2. **Transparansi Keterbatasan Lingkungan**:
   - Jika suatu perintah membutuhkan privilege `root`, Linux kernel/KVM, atau Docker Linux engine yang tidak tersedia di lingkungan saat ini (misalnya berjalan di host Windows tanpa Docker Linux aktif), **laporkan secara jujur apa adanya** beserta alasan dan perintah siap pakainya.
   - Tetap jalankan seluruh validasi statis yang memungkinkan di lingkungan saat ini (pemeriksaan sintaks, konsistensi konfigurasi, validasi TOML/YAML, pemindaian string UI, dan `cargo check`/`cargo test` lokal).
3. **Standar Bahasa UI**:
   - Seluruh teks UI yang terlihat pengguna akhir wajib menggunakan **Bahasa Indonesia yang natural, ramah awam, sopan, dan bebas jargon Linux**.
   - Ikuti daftar kata terlarang dan kamus padanan pada `.agents/rules/zero-terminal-ux.md`.
4. **Kepatuhan Aturan Modular & Skills**:
   - Gunakan aturan modular di `.agents/rules/` sesuai konteks file yang dikerjakan (`zero-terminal-ux.md`, `rust-slint-standards.md`, `security-polkit.md`).
   - Ikuti runbook verifikasi pada `.agents/skills/build-iso-verify/SKILL.md` dan `.agents/skills/verify-rust-suite/SKILL.md` saat membangun atau memverifikasi artefak ISO maupun suite Rust.
