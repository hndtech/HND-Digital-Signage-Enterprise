# Plan Terpadu: Content Rotate, Embedded VNC, Silent OTA & Anti-Offline Reconnect

Dokumen ini menyatukan 3 inisiatif peningkatan Layout Designer & Android Player:
1. **Bagian 1 — Content Rotate (`0° / 90° / 180° / 270°`)** untuk Video, Foto, dan Komponen di Layout Designer & Android Player.
2. **Bagian 2 — Embedded VNC Remote Control** untuk melihat layar TV secara live dan mengendalikan sentuhan/remote D-Pad langsung dari CMS.
3. **Bagian 3 — Fully-Automated Silent OTA, Auto-Reopen & Anti-Offline Reconnect** agar update APK berjalan otomatis, membuka ulang player otomatis, dan tidak membuat CMS kehilangan akses (terdeteksi offline) saat/setelah update.

---

## Bagian 1 — Content Rotate (Video, Foto & Komponen)

### 1.1 Desain Data & Geometri
- **Simpan di `studio_layer_blocks.rotation`** (`INTEGER NOT NULL DEFAULT 0`, nilai `0 | 90 | 180 | 270`), bukan di `studio_layers`.
  - Satu layer bisa memiliki beberapa blok dengan orientasi berbeda (mis. Video A `180°`, Foto B `0°`).
  - Bounding box layer (`x, y, width, height`, drag/resize `Rnd`) tetap tegak lurus pada grid kanvas; hanya konten di dalam layer yang diputar.
- **Geometri Anti-Clipping untuk `90°` / `270°`**:
  - Untuk `0°` / `180°`: wrapper konten berukuran `100% × 100%` ($W \times H$), lalu `rotate(deg)`.
  - Untuk `90°` / `270°`: ukuran pre-rotation wrapper ditukar menjadi $H \times W$ dan diposisikan di tengah (`translate(-50%, -50%) rotate(deg)` di Web; `FrameLayout.LayoutParams(zoneHeight, zoneWidth, Gravity.CENTER)` + `view.rotation = deg.toFloat()` di Android) agar video/foto/widget penuh tanpa terpotong.

### 1.2 Perubahan Per Layer
1. **Database Migration (`backend/migrations/`)**:
   - Buat `0053_add_rotation_to_layer_blocks.up.sql` & `.down.sql` untuk menambah kolom `rotation INTEGER NOT NULL DEFAULT 0` pada `studio_layer_blocks`.
2. **Protobuf (`backend/proto/studio/v1/layer/block/layer_block.common.proto`)**:
   - Tambah `int32 rotation = 27;` pada `LayerPlaylist`, `optional int32 rotation = 19;` pada `CreateLayerBlockRequest`, dan `optional int32 rotation = 11;` pada `UpdateLayerBlockRequest`.
3. **Backend (`backend/src/`)**:
   - Tambah `rotation: i32` pada model, repository (`SELECT`, `INSERT`, `UPDATE`), gRPC mapper `LayerBlockService`, `GetLayout`, dan `GetActiveManifest`.
4. **Frontend (`frontend/`)**:
   - Regenerasi stub (`bun scripts/generate_grpc.ts`), perbarui `updatePlaylistBlock` di [`layout.service.ts`](file:///Users/yovangga/WORKSPACE/DKA/PRODUCT/SIGNAGE/frontend/src/lib/services/studio/layout.service.ts#L107).
   - Tambah kontrol rotasi (`0°`, `90°`, `180°`, `270°`, `+90°`) di [`InspectorBlockProperties.tsx`](file:///Users/yovangga/WORKSPACE/DKA/PRODUCT/SIGNAGE/frontend/src/app/(dashboard)/studio/layouts/data/[id]/edit/components/inspector/InspectorBlockProperties.tsx) + shortcut di `InspectorLayerProperties.tsx` untuk blok aktif.
   - Terapkan rotasi + swap dimensi `90°/270°` pada wrapper konten di [`CanvasLayerBox.tsx`](file:///Users/yovangga/WORKSPACE/DKA/PRODUCT/SIGNAGE/frontend/src/app/(dashboard)/studio/layouts/data/[id]/edit/components/canvas/CanvasLayerBox.tsx).
5. **Android (`android/`)**:
   - Tambah `val rotation: Int = 0` di [`LayerZone.kt`](file:///Users/yovangga/WORKSPACE/DKA/PRODUCT/SIGNAGE/android/app/src/main/java/com/dkaapis/sigma/domain/model/LayerZone.kt) + mapper manifest.
   - Pada [`VideoZoneRenderer.kt`](file:///Users/yovangga/WORKSPACE/DKA/PRODUCT/SIGNAGE/android/app/src/main/java/com/dkaapis/sigma/presentation/renderers/VideoZoneRenderer.kt) (`createPlaylistView`) dan [`ZoneWidgetRendererFactory.kt`](file:///Users/yovangga/WORKSPACE/DKA/PRODUCT/SIGNAGE/android/app/src/main/java/com/dkaapis/sigma/presentation/player/canvas/ZoneWidgetRendererFactory.kt), aktifkan `useTextureView = (block.rotation % 360 != 0)` karena `SurfaceView` mengabaikan `view.rotation`, sedangkan `0°` tetap `SurfaceView` zero-copy.
   - Terapkan `view.rotation` + swap `LayoutParams` untuk `ImageZoneRenderer` dan widget renderer lainnya.

---

## Bagian 2 — Embedded VNC Remote Control (Layar Live + Input)

### 2.1 Transport Tanpa Port 5900
- Menggunakan **VNC-over-DisplayStream (gRPC + SSE/WebSocket via Gateway)** agar berfungsi di semua cabang tanpa port forwarding TCP `5900`.

### 2.2 Capture Layar & Optimasi TV Box
- **Android 11+ (API 30+)**: `AccessibilityService.takeScreenshot()` pada [`KioskAccessibilityService.kt`](file:///Users/yovangga/WORKSPACE/DKA/PRODUCT/SIGNAGE/android/app/src/main/java/com/dkaapis/sigma/service/KioskAccessibilityService.kt) — tanpa dialog `MediaProjection` berulang.
- **Android 5–10 (API 21–29)**: `MediaProjection` + `VirtualDisplay` + `ImageReader` (grant 1x atau `adb shell appops set com.dkaapis.sigma PROJECT_MEDIA allow`).
- **Adaptif**: Encode JPEG `60–70%` dengan skala lebar maks `960px`; `8–10 FPS` saat aktif, `1 FPS` saat statis, auto-stop setelah 5 menit idle.

### 2.3 Input Injection & UI CMS
- Aktifkan `android:canPerformGestures="true"` di `kiosk_accessibility_service_config.xml`.
- Klik/drag dari Web CMS → `dispatchGesture(GestureDescription)` pada koordinat ternormalisasi `(0..1)`.
- Tombol remote TV (`UP/DOWN/LEFT/RIGHT/OK/BACK/HOME/RECENTS`) → `performGlobalAction` / `KeyEvent`.
- **CMS**: Tambah tab **Remote VNC** di `DisplayDetailNavigation.tsx` (izin `can_manage_distribution`) dengan canvas interaktif + virtual TV remote.

---

## Bagian 3 — Silent OTA Update, Auto-Reopen & Anti-Offline Reconnect

### 3.1 Akar Masalah Saat Ini
1. **Manual klik Update**: Belum ada auto-check periodik / push trigger OTA otomatis dari CMS.
2. **Dialog Konfirmasi Android**: Di [`AppUpdateInstaller.kt`](file:///Users/yovangga/WORKSPACE/DKA/PRODUCT/SIGNAGE/android/app/src/main/java/com/dkaapis/sigma/service/AppUpdateInstaller.kt#L24-L26), `USER_ACTION_NOT_REQUIRED` hanya aktif jika `isDeviceOwner() == true`, sedangkan `DeviceAdminReceiver` belum ada di [`AndroidManifest.xml`](file:///Users/yovangga/WORKSPACE/DKA/PRODUCT/SIGNAGE/android/app/src/main/AndroidManifest.xml).
3. **Player Tidak Otomatis Terbuka & CMS Kehilangan Akses (Device Offline)**:
   - Saat APK menimpa dirinya sendiri, OS menghentikan proses aplikasi sehingga `DisplayStream` terputus dan backend langsung menandai `is_online = FALSE` di [`stream/service.rs`](file:///Users/yovangga/WORKSPACE/DKA/PRODUCT/SIGNAGE/backend/src/grpc/distribution/stream/service.rs#L244-L247).
   - `MY_PACKAGE_REPLACED` hanya terdaftar di [`BootReceiver.kt`](file:///Users/yovangga/WORKSPACE/DKA/PRODUCT/SIGNAGE/android/app/src/main/java/com/dkaapis/sigma/service/BootReceiver.kt) yang **disabled by default (`android:enabled="false"`)** dan dilewati jika Mode Kiosk nonaktif, serta `startActivity()` diblokir **Background Activity Launch (BAL)** di Android 10+. Akibatnya player tetap mati dan status di CMS terus **Offline**.
   - Ketika backend/CMS di-restart saat update server, perlu dipastikan `PlayerForegroundService` & `WatchdogService` langsung melakukan reconnect `DisplayStream` dengan backoff cepat agar tidak nyangkut di status Offline.

### 3.2 Solusi Lengkap
1. **Auto-Trigger OTA**:
   - Push OTA command dari CMS via `DisplayStream` ke [`PlayerDeviceCommandHandler.kt`](file:///Users/yovangga/WORKSPACE/DKA/PRODUCT/SIGNAGE/android/app/src/main/java/com/dkaapis/sigma/presentation/player/telemetry/PlayerDeviceCommandHandler.kt) + auto-check berkala di `WatchdogService` / `WorkManager` setiap 30 menit (download + verifikasi `sha256` + langsung install).
2. **Silent Install (Device Owner)**:
   - Tambah `SigmaDeviceAdminReceiver` (`DeviceAdminReceiver`) + `res/xml/device_admin.xml`.
   - Provision 1x via ADB: `adb shell dpm set-device-owner com.dkaapis.sigma/.receiver.SigmaDeviceAdminReceiver`.
   - Laporkan `is_device_owner` di `LiveDiagnostics` agar admin CMS tahu perangkat mana yang siap 100% silent OTA vs yang butuh klik via Embedded VNC.
3. **Auto-Reopen & Anti-Offline Setelah Update (`PackageReplacedReceiver`)**:
   - Buat `PackageReplacedReceiver` terpisah (`android:enabled="true"`, `exported="true"`) khusus `ACTION_MY_PACKAGE_REPLACED` agar selalu berjalan meskipun Mode Kiosk dimatikan.
   - Saat update selesai:
     1. Langsung jalankan `PlayerForegroundService` untuk menyambungkan kembali `DisplayStream` dalam hitungan detik (sehingga CMS tidak lama kehilangan akses / device segera kembali `Online`).
     2. Buka `PlayerActivity` dengan strategi 3-lapis anti-BAL: (a) direct `startActivity`, (b) `AlarmManager` trampoline (+1.5s) ke `RestartActivity`, (c) `KioskAccessibilityService` / high-priority `setFullScreenIntent`.
4. **Anti-Offline Grace Period & Fast Reconnect saat Update**:
   - Di Backend ([`stream/service.rs`](file:///Users/yovangga/WORKSPACE/DKA/PRODUCT/SIGNAGE/backend/src/grpc/distribution/stream/service.rs)): saat perangkat sedang dalam fase `UPDATING_APK` (dilaporkan sebelum `session.commit()`), tampilkan status **`Memasang Update (Reconnecting...)`** di CMS selama grace period (mis. 60 detik) alih-alih langsung menvonis `Offline`.
   - Di Android (`PlayerForegroundService` & `WatchdogService`): pasang `ConnectivityManager.NetworkCallback` + retry reconnect `DisplayStream` eksponensial cepat (`1s -> 2s -> 5s -> max 15s`) agar saat CMS/server selesai update, semua TV langsung online kembali tanpa intervensi manual.

---

## Urutan Eksekusi & Verifikasi
- **Fase 1**: Content Rotate (`0053` migration → proto → backend `cargo check` → frontend `bun tsc --noEmit` → Android `./gradlew :app:check`).
- **Fase 2**: Silent OTA + Auto-Reopen + Anti-Offline (`SigmaDeviceAdminReceiver`, `PackageReplacedReceiver`, grace period status `UPDATING_APK`, fast reconnect).
- **Fase 3**: Embedded VNC (`TakeScreenshot` / `MediaProjection` + `dispatchGesture` + `DisplayStream` relay + tab Remote VNC di CMS).
