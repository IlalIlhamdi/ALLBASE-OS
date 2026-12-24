# Daftar Periksa Uji Manual Non-IT — ALLBASE Lite v1.0 (Open Beta)

Panduan ini disusun untuk menguji **ALLBASE OS Edisi ALLBASE Lite v1.0** pada **laptop atau PC fisik ber-RAM 2–4 GB** (HDD atau SSD lama) oleh penguji umum (**non-IT / pengguna pindahan Windows**).

Tujuan utama pengujian ini adalah memastikan seluruh aktivitas harian dapat diselesaikan **100% lewat klik dan pintasan keyboard yang akrab — tanpa pernah membuka terminal** dan tanpa kebingungan akibat istilah teknis Linux.

---

## 1. Aturan Emas Selama Pengujian

1. **Dilarang membuka Terminal** selama menjalankan ke-5 skenario di bawah. Jika sebuah langkah hanya bisa selesai dengan mengetik perintah teks, skenario tersebut otomatis berstatus **GAGAL**.
2. **Perhatikan bahasa pada setiap layar**: catat jika muncul istilah teknis asing seperti `sudo`, `root`, `apt`, `dpkg`, `repository`, `mount`, `permission denied`, `stderr`, `exit code`, atau alamat sistem (`/etc/`, `/usr/`, `/var/`).
3. **Amati kenyamanan & kelancaran pada perangkat lama**: pastikan jendela tetap responsif, tidak berkedip keras saat RAM naik-turun, dan tidak hang pada RAM 2–4 GB.

---

## 2. Profil Perangkat Fisik & Data Penguji

Isi tabel ini sebelum memulai pengujian pada setiap unit laptop/PC uji:

| Kolom Informasi | Isian Pengujian |
| :--- | :--- |
| **Tanggal & Nama Penguji** | |
| **Versi ISO & Checksum (6 digit awal SHA-256)** | |
| **Merk & Model Laptop / PC** | |
| **Prosesor (CPU)** | |
| **Kapasitas RAM Fisik** | `[ ] 2 GB` / `[ ] 3 GB` / `[ ] 4 GB` |
| **Jenis Penyimpanan** | `[ ] HDD Lama` / `[ ] SSD SATA` / `[ ] eMMC / NVMe` |
| **Mode Booting** | `[ ] Legacy BIOS` / `[ ] UEFI` |
| **Mode Visual Otomatis Saat Boot Pertama** | `[ ] Mode Performa (2–3 GB)` / `[ ] Mode Estetik (4 GB)` |
| **Waktu Nyala (Tombol Power → Layar Login)** | `______ detik` |
| **Pemakaian Memori Saat Diam (di Pemantau Sistem)** | `______ MB` (`____%`) |

---

## 3. Lima Skenario Uji Wajib

### Skenario 1 — Sambung Wi-Fi, Atur Kecerahan Layar, & Pindah Output Suara ke Headset / Bluetooth

**Tujuan:** Memastikan kontrol perangkat keras harian bekerja lancar dari Pusat Kontrol (`Win + A`) maupun Pengaturan (`Win + I`).

**Langkah Pengujian:**
1. Tekan tombol **`Win + A`** (atau klik ikon **Pusat Kontrol** di panel bawah) untuk membuka jendela pop-up cepat.
2. Pastikan sakelar **Wi-Fi** aktif, lalu buka **Pengaturan → Jaringan** (`Win + I`) atau daftar jaringan di Pusat Kontrol dan sambungkan ke Wi-Fi lokal (masukkan kata sandi Wi-Fi Anda).
3. Buka Firefox dan muat 1 halaman web (mis. berita atau video) untuk memastikan internet aktif.
4. Kembali tekan **`Win + A`**, lalu geser bilah **Kecerahan Layar** ke kiri (redup) dan ke kanan (terang). *(Jika memakai PC monitor eksternal, periksa keterangan `"Layar Eksternal"` tampil rapi tanpa pesan error).*
5. Putar musik/video singkat di **Celluloid** atau Firefox.
6. Colokkan **headset kabel** ke lubang audio (atau nyalakan **Bluetooth**, pasangkan *earbuds/headset* Bluetooth di **Pengaturan → Bluetooth**).
7. Tekan **`Win + A`**, lalu klik tombol pemilih output suara dari **Speaker** ke **Headset** atau **Bluetooth**, kemudian uji geser bilah volume dan tombol **Bisu (Mute)**.

**Kriteria Penilaian:**
- **LULUS jika:** Wi-Fi tersambung mulus tanpa error teknis; kecerahan layar berubah halus dan tidak pernah membuat layar gelap total (batas aman 5%) atau menampilkan status *"Layar Eksternal"* dengan rapi; suara langsung berpindah dari Speaker ke Headset/Bluetooth dalam sekali klik; tombol volume & mute bekerja akurat.
- **GAGAL jika:** Perlu membuka terminal/restart untuk menyambungkan Wi-Fi/Bluetooth; bilah kecerahan membuat layar hitam total; suara tidak berpindah ke Headset/Bluetooth; atau muncul pesan error mentah berbahasa Inggris/teknis.

**Hasil Skenario 1:** `[ ] LULUS`  `[ ] GAGAL`  
**Catatan Penguji (Kendala / Waktu Respons / Bahasa UI):**
> _.........................................................................................................._

---

### Skenario 2 — Colok Flashdisk USB, Salin & Edit `.docx`, lalu Keluarkan dengan Aman

**Tujuan:** Memastikan penggunaan flashdisk dan penyuntingan dokumen Word (`.docx`) semudah Windows tanpa perlu perintah `mount`/`umount`.

**Langkah Pengujian:**
1. Siapkan flashdisk USB yang berisi minimal 1 berkas dokumen **`.docx`** (atau salin berkas `.docx` contoh).
2. Colokkan flashdisk ke port USB laptop.
3. Tekan **`Win + E`** (atau klik ikon **File Saya**) dan lihat panel samping kiri. Pastikan flashdisk muncul otomatis dan bisa langsung dibuka dengan 1 klik.
4. Salin berkas `.docx` dari flashdisk ke folder **Dokumen** (bisa dengan *Seret & Lepas* atau klik kanan → **Salin** → buka **Dokumen** → klik kanan → **Tempel**).
   - *Uji tambahan template:* Klik kanan di area kosong folder **Dokumen** → pilih **Buat Dokumen** → **`Dokumen Baru.docx`**.
5. Klik ganda berkas `.docx` di folder **Dokumen** hingga terbuka di **LibreOffice Writer**.
6. Tambahkan 1 paragraf teks baru dan beri cetak tebal, lalu tekan **`Ctrl + S`** (Simpan) dan tutup LibreOffice Writer.
7. Salin kembali berkas `.docx` yang sudah diedit ke dalam flashdisk.
8. Di panel samping kiri **File Saya**, klik ikon panah **Keluarkan (Eject)** di sebelah nama flashdisk. Tunggu hingga nama flashdisk hilang / muncul pemberitahuan aman dilepas, lalu cabut flashdisk secara fisik.
9. Colokkan kembali flashdisk sekali lagi (atau periksa di perangkat lain) untuk memastikan berkas `.docx` terbaru tersimpan utuh dan tidak rusak.

**Kriteria Penilaian:**
- **LULUS jika:** Flashdisk terdeteksi otomatis tanpa kata sandi; berkas `.docx` terbuka rapi di LibreOffice Writer dengan huruf jelas; hasil edit tersimpan utuh setelah keluar aman; dan tidak pernah muncul kata `mount`, `unmount`, atau `/media/` yang membingungkan.
- **GAGAL jika:** Flashdisk tidak terbaca otomatis; berkas `.docx` gagal dibuka/rusak; tombol Keluarkan gagal atau hang; atau muncul pesan *permission denied* saat menyalin ke flashdisk.

**Hasil Skenario 2:** `[ ] LULUS`  `[ ] GAGAL`  
**Catatan Penguji (Kendala / Waktu Respons / Bahasa UI):**
> _.........................................................................................................._

---

### Skenario 3 — Tekan `Win + Shift + S` lalu Tempel (`Ctrl + V`) ke WhatsApp Web

**Tujuan:** Memastikan alur tangkapan layar area ala Windows Snipping Tool langsung masuk clipboard dan siap kirim ke obrolan web.

**Langkah Pengujian:**
1. Buka **Firefox** dan masuk ke **WhatsApp Web** (atau buka pintasan *WhatsApp Web* dari menu jika profil Kantor sudah dipasang), lalu buka satu ruang obrolan uji (mis. pesan ke nomor sendiri).
2. Tekan kombinasi tombol **`Win + Shift + S`** di keyboard.
3. Amati kursor berubah menjadi tanda pilih area (`+`). Klik dan seret kotak pada sebagian area layar (mis. jendela Pengaturan atau dokumen), lalu lepaskan klik mouse.
4. Klik kembali ke kotak ketik pesan di **WhatsApp Web**.
5. Tekan **`Ctrl + V`** (Tempel).
6. Pastikan gambar tangkapan layar langsung muncul di pratinjau unggahan WhatsApp Web, lalu klik **Kirim** untuk memastikan gambar terkirim tajam.
7. *(Opsional verifikasi riwayat clipboard)* Tekan **`Win + V`** dan pastikan riwayat salinan terbaru tampil rapi.

**Kriteria Penilaian:**
- **LULUS jika:** `Win + Shift + S` langsung memicu pemilihan area layar tanpa dialog tambahan yang merepotkan; gambar otomatis tersalin ke clipboard; `Ctrl + V` langsung menempelkan gambar di WhatsApp Web dan dapat dikirim tanpa perlu menyimpan file manual ke folder dulu.
- **GAGAL jika:** Pintasan `Win + Shift + S` tidak merespons; gambar tidak masuk clipboard sehingga `Ctrl + V` kosong; atau layar membeku/berkedip hitam saat mengambil tangkapan layar.

**Hasil Skenario 3:** `[ ] LULUS`  `[ ] GAGAL`  
**Catatan Penguji (Kendala / Waktu Respons / Bahasa UI):**
> _.........................................................................................................._

---

### Skenario 4 — Unduh 1 Berkas `.deb`, Klik Ganda Pasang, lalu Hapus lewat Tab "Aplikasi Terpasang"

**Tujuan:** Memastikan pemasangan aplikasi dari berkas `.deb` semudah `.exe` di Windows, penghapusan bekerja 1 klik, serta komponen inti sistem tetap aman dilindungi.

**Langkah Pengujian:**
1. Buka **Firefox**, unduh 1 berkas pemasang aplikasi Linux 64-bit berakhiran **`.deb`** (aplikasi non-inti yang ringan, misalnya utilitas catatan, kalkulator, atau pemutar ringan versi `amd64`).
2. Tekan **`Win + E`**, buka folder **Unduhan**, lalu **klik ganda** berkas `.deb` tersebut.
3. Pastikan jendela **Pemasang Aplikasi ALLBASE OS** terbuka otomatis menampilkan:
   - Nama aplikasi, versi, ukuran berkas, dan deskripsi ringkas;
   - Pemberitahuan keamanan berbahasa Indonesia ramah (bila berasal dari unduhan internet).
4. Klik tombol **Pasang Aplikasi**, lalu masukkan kata sandi komputer Anda pada jendela izin Bahasa Indonesia yang muncul.
5. Amati bilah progres bergerak halus dengan status Bahasa Indonesia (tanpa jendela hitam terminal terbuka). Setelah selesai, klik **Buka Aplikasi** dan pastikan aplikasi berjalan normal, lalu tutup aplikasi tersebut.
6. Buka kembali **Pemasang Aplikasi ALLBASE OS** dari menu aplikasi → klik tab **Aplikasi Terpasang**.
7. Ketik nama aplikasi yang baru dipasang pada kotak **Pencarian**, lalu klik tombol **Hapus** dan masukkan kata sandi komputer saat diminta.
8. Pastikan aplikasi terhapus, hilang dari daftar **Aplikasi Terpasang** dan **Menu Aplikasi**.
9. *Verifikasi Proteksi Sistem:* Di tab **Aplikasi Terpasang**, cari komponen penting bawaan sistem (mis. pengelola berkas atau sistem inti) dan pastikan terdapat tanda **Dilindungi** (tidak bisa dihapus sembarangan).

**Kriteria Penilaian:**
- **LULUS jika:** Klik ganda `.deb` langsung membuka Pemasang Aplikasi; progres & jendela kata sandi 100% Bahasa Indonesia bebas jargon (`apt`/`dpkg`/`root`/`sudo`); aplikasi berhasil dibuka setelah dipasang; penghapusan lewat tab **Aplikasi Terpasang** berjalan mulus; dan komponen inti tidak dapat dihapus.
- **GAGAL jika:** Klik ganda `.deb` malah membuka pengelola arsip ZIP/File Roller atau tidak merespons; pemasangan gagal/macet tanpa pesan solusi yang jelas; aplikasi tidak bisa dihapus; atau pengguna bisa menghapus komponen inti desktop.

**Hasil Skenario 4:** `[ ] LULUS`  `[ ] GAGAL`  
**Catatan Penguji (Kendala / Waktu Respons / Bahasa UI):**
> _.........................................................................................................._

---

### Skenario 5 — Tutup Paksa Aplikasi yang Hang lewat `Ctrl + Shift + Esc`

**Tujuan:** Memastikan pengguna dapat menghentikan aplikasi yang tidak merespons menggunakan pintasan ala Windows Task Manager dengan aman dan cepat.

**Langkah Pengujian:**
1. Buka satu aplikasi harian (mis. Firefox dengan beberapa tab atau LibreOffice Writer). *(Untuk uji kondisi macet nyata, penguji pendamping boleh memicu tab berat atau aplikasi uji yang tidak merespons).*
2. Tekan **`Ctrl + Shift + Esc`** di keyboard.
3. Pastikan jendela **Pemantau Sistem ALLBASE OS** terbuka cepat (< 2 detik) pada tab **Aplikasi Berjalan**, menampilkan nama ramah aplikasi (mis. *Firefox*, *LibreOffice Writer*), jumlah proses, persentase **CPU**, dan pemakaian **Memori**.
4. Klik tombol kolom **Memori** atau **CPU** untuk memastikan sortir daftar bekerja lancar.
5. Klik tombol **Tutup Paksa** pada aplikasi target:
   - Jika aplikasi masih merespons tutup halus, pastikan aplikasi langsung menutup dalam ±1–2 detik dengan pemberitahuan *"Aplikasi berhasil ditutup"*.
   - Jika aplikasi benar-benar macet setelah ±2,5 detik, pastikan muncul **dialog konfirmasi ramah** menanyakan persetujuan penghentian paksa, lalu klik **Hentikan Paksa** dan pastikan aplikasi langsung hilang dari layar.
6. Pindah ke tab **Performa** dan amati grafik 60 detik (CPU, Memori, Optimasi Memori/ZRAM, Penyimpanan) selama 15 detik. Pastikan layar tetap mulus dan tidak membuat kipas/CPU melonjak tinggi pada perangkat RAM 2–4 GB.

**Kriteria Penilaian:**
- **LULUS jika:** `Ctrl + Shift + Esc` langsung membuka Pemantau Sistem; nama aplikasi mudah dikenali (bukan nama kode teknis); tombol **Tutup Paksa** berhasil menutup aplikasi (tutup halus maupun konfirmasi hentikan paksa bila macet) tanpa mengganggu desktop; dan grafik Performa berjalan halus.
- **GAGAL jika:** Pintasan tidak membuka Pemantau Sistem; aplikasi yang hang tetap tidak tertutup setelah konfirmasi hentikan paksa; seluruh desktop ikut membeku; atau pemakaian memori Pemantau Sistem melonjak drastis (> 60 MB).

**Hasil Skenario 5:** `[ ] LULUS`  `[ ] GAGAL`  
**Catatan Penguji (Kendala / Waktu Respons / Bahasa UI):**
> _.........................................................................................................._

---

## 4. Tabel Ringkasan Pengujian Laptop Fisik (RAM 2–4 GB)

Rekap hasil dari beberapa perangkat uji fisik yang berbeda:

| No | Model Perangkat | RAM / Disk | Boot (BIOS/UEFI) | Skenario 1 (Wi-Fi/Audio) | Skenario 2 (USB/.docx) | Skenario 3 (Snip/WA) | Skenario 4 (.deb/Hapus) | Skenario 5 (Tutup Paksa) | RAM Idle | Status Akhir |
| :-: | :--- | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: |
| 1 | _Contoh: ThinkPad X240_ | _4 GB / HDD_ | _UEFI_ | `[ ] L / [ ] G` | `[ ] L / [ ] G` | `[ ] L / [ ] G` | `[ ] L / [ ] G` | `[ ] L / [ ] G` | _... MB_ | `[ ] SIAP` |
| 2 | _Contoh: Acer Aspire ES1_ | _2 GB / HDD_ | _BIOS_ | `[ ] L / [ ] G` | `[ ] L / [ ] G` | `[ ] L / [ ] G` | `[ ] L / [ ] G` | `[ ] L / [ ] G` | _... MB_ | `[ ] SIAP` |
| 3 | | | | `[ ] L / [ ] G` | `[ ] L / [ ] G` | `[ ] L / [ ] G` | `[ ] L / [ ] G` | `[ ] L / [ ] G` | | |
| 4 | | | | `[ ] L / [ ] G` | `[ ] L / [ ] G` | `[ ] L / [ ] G` | `[ ] L / [ ] G` | `[ ] L / [ ] G` | | |

---

## 5. Catatan Temuan Bahasa & Pengalaman Pengguna (Zero-Terminal)

Catat setiap pesan membingungkan atau jargon teknis yang tidak sengaja terlihat selama pengujian:

| Skenario | Layar / Aplikasi | Teks yang Muncul | Tingkat Gangguan (`Tinggi` / `Sedang` / `Rendah`) | Saran Perbaikan Bahasa |
| :---: | :--- | :--- | :---: | :--- |
| | | | | |
| | | | | |

---

## 6. Kriteria Kelayakan Rilis Open Beta (Go / No-Go)

Rilis **ALLBASE Lite v1.0 Open Beta** dinyatakan **SIAP RILIS (GO)** apabila memenuhi seluruh syarat berikut pada minimal **1 laptop RAM 2 GB** dan **1 laptop RAM 4 GB**:

- [ ] **5 dari 5 skenario wajib berstatus LULUS** tanpa satu kali pun membuka terminal.
- [ ] **0 temuan kebocoran jargon Linux terlarang** (`sudo`, `root`, `apt`, `dpkg`, `mount`, `permission denied`, `stderr`, `exit code`) di dialog utama.
- [ ] **Mode Adaptif bekerja benar**: perangkat RAM 2 GB otomatis memakai *Mode Performa* (tanpa blur/lag), perangkat RAM 4 GB lancar di *Mode Estetik* dan otomatis turun ke *Mode Performa* saat memori menipis.
- [ ] **Proteksi paket inti terverifikasi**: pengguna tidak bisa menghapus komponen penting sistem lewat *Pemasang Aplikasi*.
- [ ] **Checksum ISO `SHA256SUMS` cocok** dan booting berhasil pada **Legacy BIOS** maupun **UEFI**.
