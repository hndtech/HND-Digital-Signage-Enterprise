# Plan: Fitur Rotate Konten (Video, Foto & Komponen) pada Layout Designer & Android Player

## Latar Belakang
Sering ditemukan aset video/foto (misalnya hasil rekaman HP atau kamera) maupun komponen yang orientasinya miring (`90°` / `270°`) atau terbalik (`180°`) saat dimasukkan ke zona layer di Layout Designer. Fitur **Rotate** memungkinkan operator memutar konten langsung di CMS tanpa perlu re-encode file media secara manual, dan hasil rotasi langsung tersinkronisasi ke preview Web CMS maupun Android Player.

---

## Keputusan Arsitektur (Single Source of Truth)

### 1. Penempatan Field: `studio_layer_blocks.rotation` (Per-Block)
- Field `rotation` (`INTEGER NOT NULL DEFAULT 0`, nilai `0 | 90 | 180 | 270`) disimpan pada tabel **`studio_layer_blocks`**, bukan pada `studio_layers`.
- **Alasan**:
  1. Satu layer dapat berisi lebih dari satu blok di timeline (misalnya Video A terbalik `180°`, Foto B normal `0°`).
  2. Bounding box layer (`x, y, width, height`, drag & resize handles `Rnd`) tetap tegak lurus terhadap grid kanvas, sementara konten di dalamnya yang berputar.
  3. Komponen widget (`Clock`, `Ticker`, `Queue`, `Webview`, `Album`, `LiveStream`), `MediaItem` (Video/Foto), maupun `Playlist` semuanya direpresentasikan sebagai `LayerBlock`.

### 2. Geometri Rotasi 90° / 270° (Anti-Clipping)
Jika zona berukuran $W \times H$ (mis. `1280 × 720`) dan konten diputar `90°` atau `270°`, memutar elemen berukuran $W \times H$ langsung akan membuat sisi atas/bawah terpotong dan sisi kiri/kanan kosong.
- **Aturan rendering (Web & Android)**:
  - Untuk `0°` / `180°`: ukuran wrapper konten $= 100\% \times 100\%$ ($W \times H$), lalu `rotate(deg)`.
  - Untuk `90°` / `270°`: ukuran pre-rotation wrapper ditukar menjadi $H \times W$, diposisikan di tengah zona (`50%, 50%`), lalu `translate(-50%, -50%) rotate(deg)` (di Android menggunakan `FrameLayout.LayoutParams(zoneHeight, zoneWidth, Gravity.CENTER)` + `view.rotation = deg.toFloat()`).

---

## Rencana Implementasi Per Layer

### Fase 1 — Database Migration (`backend/migrations/`)
Buat pasangan migrasi baru **`0053_add_rotation_to_layer_blocks.up.sql`** & **`0053_add_rotation_to_layer_blocks.down.sql`** (mengubah tepat 1 tabel: `studio_layer_blocks`):
- `.up.sql`:
  ```sql
  ALTER TABLE studio_layer_blocks
  ADD COLUMN IF NOT EXISTS rotation INTEGER NOT NULL DEFAULT 0;
  ```
- `.down.sql`:
  ```sql
  ALTER TABLE studio_layer_blocks
  DROP COLUMN IF EXISTS rotation;
  ```
> Catatan: Jangan jalankan `migrate:fresh` otomatis; migrasi dijalankan sesuai workflow project.

### Fase 2 — Protobuf Contract (`backend/proto/`)
Edit [`backend/proto/studio/v1/layer/block/layer_block.common.proto`](file:///Users/yovangga/WORKSPACE/DKA/PRODUCT/SIGNAGE/backend/proto/studio/v1/layer/block/layer_block.common.proto):
- Tambahkan `int32 rotation = 27;` pada `message LayerPlaylist`.
- Tambahkan `optional int32 rotation = 19;` pada `message CreateLayerBlockRequest`.
- Tambahkan `optional int32 rotation = 11;` pada `message UpdateLayerBlockRequest`.
- Pastikan `CompiledManifest` (yang membungkus `Layout -> repeated Layer -> repeated LayerPlaylist blocks`) otomatis membawa field `rotation` tanpa perubahan proto manifest terpisah.

### Fase 3 — Backend Rust (`backend/src/`)
1. **Model & Repository** (`backend/src/modules/studio/layer/block/model.rs`, `repositories.rs`):
   - Tambahkan `pub rotation: i32` pada row/struct block.
   - Normalisasi nilai rotasi di backend/service: `((val % 360) + 360) % 360` (atau validasi `0 | 90 | 180 | 270`, default `0`).
   - Sertakan `rotation` di query `SELECT`, `INSERT`, dan `UPDATE` pada `studio_layer_blocks`.
2. **gRPC Mapper & Layout Snapshot/Manifest** (`backend/src/grpc/studio/layer/block/service.rs`, `backend/src/modules/studio/layout/repositories.rs`, dan compiler manifest distribusi):
   - Map `rotation` dari DB model ke protobuf `LayerPlaylist` pada `ListLayerBlocks`, `GetLayout`, dan `GetActiveManifest`.
   - Verifikasi kompilasi dengan `cargo check` dari `backend/` (0 errors, 0 warnings).

### Fase 4 — Regenerasi Stub & Frontend Web CMS (`frontend/`)
1. **Regenerasi Protobuf Client**:
   - Jalankan `bun scripts/generate_grpc.ts` di folder `frontend/`.
2. **API Route & Service**:
   - Pastikan Next.js gRPC route handlers (`CreateLayerBlock`, `UpdateLayerBlock`, `UpdateLayout`) meneruskan field `rotation` dan [`updatePlaylistBlock`](file:///Users/yovangga/WORKSPACE/DKA/PRODUCT/SIGNAGE/frontend/src/lib/services/studio/layout.service.ts#L107) menerima `rotation?: number`.
3. **Inspector UI**:
   - Di [`InspectorBlockProperties.tsx`](file:///Users/yovangga/WORKSPACE/DKA/PRODUCT/SIGNAGE/frontend/src/app/(dashboard)/studio/layouts/data/[id]/edit/components/inspector/InspectorBlockProperties.tsx):
     - Tambahkan kontrol **Rotasi Konten** dengan 4 tombol cepat (`0°`, `90°`, `180°`, `270°`) + tombol putar cepat `+90°` menggunakan Vanilla CSS & token `globals.css`.
     - Simpan perubahan ke state `layers` dan panggil `updatePlaylistBlock(selectedBlock.id, { rotation })` jika `isUuid(selectedBlock.id)` (sama seperti pola `isMuted` / `volumeLevel`).
   - Di `InspectorLayerProperties.tsx`:
     - Jika layer yang dipilih hanya memiliki 1 blok (atau memiliki `activeBlock` pada playhead), tampilkan shortcut **Rotasi Konten Aktif** yang langsung memanggil update rotasi blok tersebut agar user tidak perlu klik timeline terlebih dahulu.
4. **Canvas Preview**:
   - Di [`CanvasLayerBox.tsx`](file:///Users/yovangga/WORKSPACE/DKA/PRODUCT/SIGNAGE/frontend/src/app/(dashboard)/studio/layouts/data/[id]/edit/components/canvas/CanvasLayerBox.tsx) (wrapper konten di baris ~437 yang membungkus `ZoneWidgetRenderer` & `ZoneMediaRenderer`):
     - Terapkan transformasi CSS rotasi berdasarkan `activeBlock?.rotation || 0`, lengkap dengan pertukaran dimensi (`width: z.height * scale`, `height: z.width * scale`, centered) saat `90°` atau `270°`.
5. **Verifikasi Frontend**:
   - Jalankan `bun tsc --noEmit` dari `frontend/` (dilarang menjalankan `bun run build`).

### Fase 5 — Android Player (`android/`)
1. **Domain Model & Proto Mapping**:
   - Tambahkan `val rotation: Int = 0` pada `LayerBlock` di [`LayerZone.kt`](file:///Users/yovangga/WORKSPACE/DKA/PRODUCT/SIGNAGE/android/app/src/main/java/com/dkaapis/sigma/domain/model/LayerZone.kt) serta mapper manifest protobuf → `LayerBlock`.
2. **Render Pipeline (`SurfaceView` vs `TextureView`)**:
   - **Penting**: Android `SurfaceView` mem-bypass komposisi View window sehingga `view.rotation` diabaikan pada `SurfaceView`.
   - Di [`VideoZoneRenderer.kt`](file:///Users/yovangga/WORKSPACE/DKA/PRODUCT/SIGNAGE/android/app/src/main/java/com/dkaapis/sigma/presentation/renderers/VideoZoneRenderer.kt): sudah tersedia parameter `useTextureView: Boolean = false` pada `createPlaylistView(...)`. Kirim `useTextureView = (block.rotation % 360 != 0)` sehingga video normal (`0°`) tetap memakai `SurfaceView` zero-copy, sedangkan video yang di-rotate memakai `TextureView` agar `playerView.rotation` berjalan mulus.
   - Di [`ZoneWidgetRendererFactory.kt`](file:///Users/yovangga/WORKSPACE/DKA/PRODUCT/SIGNAGE/android/app/src/main/java/com/dkaapis/sigma/presentation/player/canvas/ZoneWidgetRendererFactory.kt): parameter `useTextureViewForLiveStream` sudah tersedia di line 38 — aktifkan `useTextureViewForLiveStream = (block.rotation % 360 != 0)` untuk `LiveStreamZoneRenderer`.
   - Untuk `ImageZoneRenderer`, `ClockZoneRenderer`, `TickerZoneRenderer`, `QueueZoneRenderer`, `WebviewZoneRenderer`, dan `AlbumZoneRenderer`: terapkan `view.rotation = rotation.toFloat()` dan tukar `LayoutParams(zoneHeight, zoneWidth, Gravity.CENTER)` saat `90°` / `270°`.
3. **Verifikasi Android**:
   - Jalankan `./gradlew :app:check` dari `android/` (dilarang menjalankan `assemble` / `assembleDebug`).

---

## Ringkasan Verifikasi Akhir
- Backend: `cd backend && cargo check`
- Frontend: `cd frontend && bun tsc --noEmit`
- Android: `cd android && ./gradlew :app:check`
