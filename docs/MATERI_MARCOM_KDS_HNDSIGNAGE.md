# Materi & Flowchart Referensi Marketing: Sistem Antrean & Display Pintar (KDS) — HNDSignage

Dokumen ini disusun sebagai **referensi utama tim Creative Marcom** (dan siap dijadikan *context* untuk **Nano Banana Pro** maupun **Gemini**) dalam pembuatan infografis, brosur, *pitch deck*, serta konten video/sosial media terkait **Queue & Display System (KDS) HNDSignage**.

---

## 1. Ringkasan Produk (1-Paragraph Pitch)

**HNDSignage Queue & Display System (KDS)** adalah solusi layar informasi dan sistem antrean terpadu berbasis *cloud* dan *offline-first* yang menggabungkan **promosi visual (Digital Signage)** dengan **manajemen antrean real-time** dalam satu layar TV. Staf kasir/loket cukup menekan tombol fisik nirkabel (IoT) atau kontrol web, maka nomor antrean langsung tampil di TV dengan animasi modern, dipanggil oleh suara **Text-to-Speech (TTS) Bahasa Indonesia yang santun**, sementara volume video iklan otomatis mengecil halus (*auto audio ducking*) tanpa saling bertabrakan.

---

## 2. Flowchart Alur Kerja End-to-End (Untuk Infografis & Visual)

### A. Alur Utama: Dari Setup CMS hingga Panggilan Antrean di Toko

```mermaid
flowchart TD
    subgraph CMS["1. Pengaturan di Web CMS (Kantor Pusat / Admin)"]
        A1["Unggah Media Promo<br/>(Video, Gambar, Album)"] --> A2["Desain Tata Letak Multi-Zona<br/>(Video + Antrean + Jam + Running Text)"]
        A2 --> A3["Atur Jadwal Tayang &<br/>Template Suara TTS Indonesia"]
        A3 --> A4["Approval & Pairing<br/>Tombol IoT / Layar TV Cabang"]
    end

    subgraph SYNC["2. Distribusi Cerdas ke Perangkat (Offline-First)"]
        A4 --> B1["Sinkronisasi Real-Time via gRPC"]
        B1 --> B2["TV Player Unduh Media ke Memori Lokal<br/>+ Verifikasi SHA-256"]
        B2 --> B3["Layar Tetap Jalan 24/7<br/>Walau Internet Toko Putus"]
    end

    subgraph OPS["3. Operasional Harian di Cabang (Real-Time)"]
        C1["Pelanggan Ambil / Dapat Nomor Antrean"] --> C2{"Petugas Panggil Antrean"}
        C2 -->|"Tombol Fisik IoT (ESP32 Wi-Fi / Nano USB)"| C3["Filter Anti-Dobel (Debounce 200ms)"]
        C2 -->|"Tombol Kontrol Web CMS / Tablet"| C3
        C3 --> D1["Server Naikkan Nomor &<br/>Broadcast Real-Time ke TV Player"]
        D1 --> D2["TV Player: Video Promo Mengecil Halus<br/>(Smooth Audio Ducking)"]
        D2 --> D3["Suara Chime + TTS Bahasa Indonesia<br/>Memanggil Nomor & Loket"]
        D3 --> D4["Kartu Antrean Berpendar<br/>(Radiant Neon Glass Pulse)"]
    end

    B3 --> C1
```

### B. Alur Interaksi Pintar di Meja Kasir / Loket (Multi-Trigger & Anti-Tabrakan)

```mermaid
flowchart LR
    T1["Tombol Fisik IoT ESP32<br/>(Nirkabel Wi-Fi + Cloud MQTT)"] --> Q["Antrean Suara Cerdas<br/>(Smart Audio FIFO Queue)"]
    T2["Tombol Kabel USB<br/>(Arduino Nano Direct TV Box)"] --> Q
    T3["Dashboard Web Kasir<br/>(Next / Recall / Break / Reset)"] --> Q

    Q -->|"Panggilan Berurutan<br/>(Tidak Saling Tindih)"| V["Layar TV Signage"]
    V --> V1["Zona Antrean<br/>Update Nomor & Animasi"]
    V --> V2["Zona Promo<br/>Audio Ducking Otomatis"]
    V --> V3["Zona Pendukung<br/>Jam, Cuaca, Running Text, Live Stream"]
```

---

## 3. Poin Keunggulan & Value Proposition (Untuk Copywriting & Brosur)

### 1. Satu Layar, Dua Fungsi: Promosi + Antrean
* **Masalah yang diselesaikan:** Layar TV di toko biasanya hanya dipakai untuk antrean yang membosankan, atau hanya memutar iklan tanpa informasi layanan.
* **Solusi HNDSignage:** Kanvas **Multi-Zona** menggabungkan video promo, galeri produk, teks berjalan (*running text*), jam & cuaca, hingga *live streaming* bersama widget nomor antrean secara bersamaan.

### 2. Suara Panggilan Jernih & Profesional (Anti-Tumpang Tindih)
* **TTS Bahasa Indonesia Natural:** Mendukung template panggilan dinamis (contoh: *"Nomor Antrian A, nol satu, silakan menuju Loket 2"*), panggilan ulang (*recall*), serta status loket istirahat (*break*).
* **Smooth Audio Ducking:** Saat nomor dipanggil, suara video promo otomatis meredup halus dan kembali normal setelah panggilan selesai—tidak ada suara yang saling bertabrakan.
* **Smart Audio FIFO & Anti-Spam Debounce:** Jika beberapa kasir menekan tombol bersamaan, panggilan diantrekan otomatis secara bergantian. Penekanan tombol ganda yang tidak disengaja juga tersaring otomatis (*debounce* 200ms).

### 3. Tombol Fisik IoT Plug-and-Play (Tanpa Ribet Setting Jaringan)
* **Opsi Nirkabel (ESP32 Cloud MQTT):** Cukup sambungkan ke Wi-Fi toko lewat *Captive Portal* dari HP, langsung terhubung ke cloud tanpa perlu *port forwarding* router. Admin tinggal klik *Approve & Bind* di dashboard.
* **Opsi Kabel Langsung (Arduino Nano USB-Serial):** Cocok untuk area tanpa Wi-Fi stabil; colok langsung ke Android TV Box.
* **Kontrol Web:** Tetap bisa dikendalikan dari browser laptop/tablet kasir (Panggil Berikutnya, Panggil Ulang, Sebelumnya, Istirahat, Reset).

### 4. 100% Offline-First (Anti Layar Hitam)
* Semua aset video dan gambar diunduh penuh ke memori internal perangkat TV dan diverifikasi integritasnya (**SHA-256**) sebelum ditayangkan.
* Jika internet toko mati mendadak, tayangan promosi di TV tetap berputar mulus tanpa *buffering* atau layar hitam.

### 5. Ringan di Hardware Terjangkau (RAM 1 GB Ready)
* Dioptimalkan khusus agar berjalan mulus di **Android TV / STB spesifikasi ringan (RAM 1 GB)** hingga perangkat kelas atas—menghemat biaya investasi perangkat keras di banyak cabang.

### 6. Kendali Terpusat Skala Enterprise
* **Monitoring & Live Screenshot:** Pantau status *online/offline* seluruh layar cabang dan intip tampilan layar secara langsung dari kantor pusat.
* **Siaran Darurat (*Emergency Broadcast*):** Kirim pengumuman mendadak ke seluruh layar cabang dalam hitungan detik.
* **Remote Control & OTA Update:** Matikan/nyalakan layar (*sleep/wake*), muat ulang tampilan, hingga pembaruan aplikasi otomatis (*Over-The-Air*) tanpa teknisi harus datang ke lokasi.

---

## 4. Skenario Penggunaan / User Journey (Untuk Konten Video & Sosmed)

### Skenario 1: F&B / Kafe / Restoran Cepat Saji
* **Hook:** *"Pesanan sudah jadi, tapi teriak panggil pelanggan bikin suasana kafe berisik?"*
* **Alur:**
  1. Pelanggan memesan di kasir dan menerima nomor antrean/order.
  2. Saat pesanan siap di *counter* pengambilan, staf menekan **tombol IoT** di meja.
  3. Layar TV di area tunggu menampilkan nomor order dengan efek pendaran visual modern, memanggil lembut dengan TTS Bahasa Indonesia, sementara video menu promo di sebelahnya tetap memikat mata pelanggan.
* **Hasil:** Suasana lebih rapi, pelanggan langsung sadar saat order siap, dan *upselling* menu promo tetap berjalan.

### Skenario 2: Klinik / Apotek / Layanan Kesehatan
* **Hook:** *"Ruang tunggu penuh pasien, sering terjadi salah dengar nomor antrean?"*
* **Alur:**
  1. Pasien menunggu sambil melihat edukasi kesehatan (video/gambar) dan info jam/cuaca di layar TV ruang tunggu.
  2. Perawat/admin poli klik panggil di web atau tekan tombol meja.
  3. Suara panggilan TTS terdengar jelas karena audio video edukasi otomatis meredup halus. Jika dokter/loket sedang jeda, status **Istirahat** otomatis tampil dan diumumkan.
* **Hasil:** Ruang tunggu terasa lebih tenang, tertib, dan informatif.

### Skenario 3: Retail / Counter Servis / Bank & Pelayanan Publik
* **Hook:** *"Punya puluhan cabang, tapi ganti promo dan sistem antrean masih manual per toko?"*
* **Alur:**
  1. Tim pusat mendesain tata letak dan jadwal promo pagi–malam dari **Web CMS**.
  2. Seluruh layar cabang mengunduh konten otomatis dan aman berjalan meski koneksi cabang fluktuatif.
  3. Manajemen memantau kondisi semua layar dan tampilan nyatanya langsung dari dashboard pusat.
* **Hasil:** Standar visual dan kualitas layanan antrean seragam di seluruh Indonesia tanpa biaya operasional teknisi keliling.

---

## 5. Panduan Singkat untuk Tim Creative (Nano Banana Pro & Gemini)

* **Saat membuat Infografis / Diagram di Nano Banana Pro:**
  * Gunakan **Bagian 2 (Flowchart)** di atas sebagai struktur visual: bagi menjadi 3 kolom/zona jelas (**1. Setup di Pusat → 2. Sinkronisasi Aman ke TV → 3. Panggilan Real-Time di Toko**).
  * Gunakan ikon konkret: *Laptop Dashboard*, *Tombol IoT Mungil*, *Gelombang Suara TTS*, *Layar TV Multi-Zona (Video + Nomor Antrean)*.
* **Saat membuat Copywriting / Script Video di Gemini:**
  * Ambil angle masalah dari **Bagian 4 (Skenario)** dan padukan dengan klaim fitur dari **Bagian 3 (Value Proposition)**.
  * Hindari istilah teknis berat (*gRPC*, *MQTT*, *SHA-256*) di materi konsumen akhir—ganti dengan bahasa manfaat seperti *"Koneksi Real-Time Seketika"*, *"Tanpa Setting Jaringan Rumit"*, dan *"Anti Layar Hitam Walau Internet Mati"*.
