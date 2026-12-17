# Spesifikasi Fitur — Aplikasi Kamera Rust (RustCam)

Tanggal: 2026-12-17
Target perangkat: perangkat Android (Android 14)
Arsitektur: inti pemrosesan gambar Rust + lapisan Kotlin tipis (Camera2, UI, perekaman)
Referensi rasa/fitur: SmoothCam, Blackmagic Camera, Google Camera (GCam)

## Kemampuan perangkat yang sudah terverifikasi (dumpsys media.camera, 2026-12-17)

- Kamera belakang dan depan mendukung: RAW, MANUAL_SENSOR, MANUAL_POST_PROCESSING,
  BURST_CAPTURE, YUV_REPROCESSING, READ_SENSOR_SETTINGS.
- Kamera belakang utama juga mendukung CONSTRAINED_HIGH_SPEED_VIDEO.
- Semua kamera menyediakan `android.lens.distortion` (5 koefisien) dan
  `android.lens.intrinsicCalibration` dari pabrik → lens correction akurat.
- Koleksi LUT pengguna: `folder LUT pengguna` berisi 116 file .cube dalam subfolder
  (01-LUT-Gratis-80, 02-Presetpro, 03-Cube-Lepas, 05-LUT-Android-10-Pilihan).

---

## 1. Fitur khas tiap aplikasi referensi

### 1.1 SmoothCam — gerakan mulus dan sinematik
Sumber: halaman resmi camsmooth.com dan daftar fitur versi 5–6 yang beredar.
Sebagian klaim (mis. Horizon Lock 360°, HDR+ 5×, Night Stack 4×, bokeh AI)
**belum terverifikasi langsung** oleh pengembang di perangkat; anggap sebagai klaim
pemasaran sampai diuji.

- Zoom sangat mulus: roda zoom busur (Arc Zoom Wheel), zoom A↔B "Smooth Glide"
  dengan kurva Bezier yang bisa diedit, readout ekuivalen 35mm.
- Stabilisasi berlapis: EIS/OIS bawaan + Soft EIS berbasis giroskop real-time,
  Horizon Lock (menjaga horizon tetap datar saat HP miring/berputar).
- Mode Cinematic: bokeh kedalaman AI real-time (aperture virtual f/1.4–f/16),
  rack focus sentuh, face tracking.
- Delapan mode: Time-Lapse, Cinematic, Video, Slo-Mo, Photo, Portrait, Pro, Filters.
- Video 720p–4K, pause/resume dalam satu file, ganti lensa ultrawide 0.6x.
- Kontrol manual ISO dan shutter dengan slider; grid, level line, aspect guide,
  safe zone media sosial.
- Klaim tambahan versi 6.0 (belum terverifikasi): QuickTake (tahan shutter jadi
  video), HDR+ burst 5×, Night Stack 4×, HUD histogram/waveform/VU meter,
  audit hardware Camera2.

### 1.2 Blackmagic Camera — kontrol film profesional
Sumber: spesifikasi teknis resmi Blackmagic Design untuk Android.

- Kontrol manual penuh: shutter angle/speed, ISO, white balance Kelvin
  (2500–10000K) + tint (-50..50), fokus manual dalam dioptri, exposure ±4 stop.
- Rack focus otomatis: 3 preset titik fokus dengan waktu transisi variabel.
- Monitoring profesional: zebra (75–100%), focus peaking berwarna, false color,
  histogram RGB dengan indikator clipping, frame guide, safe area, grid,
  audio meter VU/PPM, timecode.
- LUT 3D: impor .cube, pratinjau real-time (display LUT), pilihan membakar LUT
  ke klip atau hanya monitoring, color space tag Rec.709/Rec.2020/P3.
- Pilihan lensa, frame rate, codec H.264/H.265 dengan bitrate profesional,
  stabilisasi Off/Standard/Optical.
- HUD status lengkap: lensa, FPS, shutter, ISO, WB, tint, sisa ruang, baterai.
- Catatan: dukungan perangkat resmi terbatas pada flagship tertentu; perangkat target
  kemungkinan tidak didukung resmi — justru alasan membuat aplikasi sendiri.

### 1.3 Google Camera (GCam) — fotografi komputasional
Sumber: dokumentasi fitur Pixel Camera / ulasan Android Authority.

- HDR+: burst 3–15 frame pendek, dipilih yang tajam, disejajarkan (alignment)
  dan digabung (merge) untuk dynamic range lebar dan noise rendah, tanpa
  highlight meledak; ada varian HDR+ Enhanced dan Live HDR+ di viewfinder.
- Night Sight: prinsip sama dengan exposure lebih panjang (total 1–6 detik),
  motion metering, AWB berbasis pembelajaran untuk cahaya minim.
- Astrophotography: stacking belasan frame belasan detik di tripod.
- Zero Shutter Lag (ZSL): frame sebelum shutter ditekan ikut dipakai.
- Top Shot / Best Take: memilih frame terbaik dari burst di sekitar momen.
- Super Res Zoom: super-resolusi multi-frame untuk zoom digital lebih detail.
- Portrait mode bokeh dari segmentasi/depth, Real Tone, Action Pan,
  Long Exposure, Photo Sphere/Panorama, slow motion, timelapse terstabilisasi.
- Inti kekuatannya: pipeline multi-frame + ML milik Google, terikat Pixel.

---

## 2. Kelayakan ditiru di RustCam

### 2.1 Realistis di MVP
Dari Blackmagic (paling cocok dengan arsitektur kita):
- Kontrol manual ISO, shutter, WB Kelvin + tint, fokus manual dioptri,
  kompensasi exposure.
- LUT .cube dari folder LUT pengguna: pratinjau real-time via shader GPU, slider
  intensitas, pilihan bakar ke hasil atau hanya pratinjau.
- Monitoring: histogram RGB, zebra, focus peaking, grid/level, frame guide
  rasio (16:9, 9:16, 1:1, 2.39:1).
- Video H.264/H.265 bitrate tinggi, pilihan FPS, audio meter sederhana.

Dari SmoothCam:
- Zoom mulus dengan kurva easing (interpolasi zoom ratio per frame, bukan lompat),
  preset titik zoom A↔B, readout ekuivalen mm.
- Level line/horizon indicator, grid komposisi, aspect guide + safe zone.
- Pause/resume video dalam satu file (segmented recording).
- EIS bawaan Camera2 (CONTROL_VIDEO_STABILIZATION) + OIS bila tersedia.

Khas RustCam (permintaan awal pengguna):
- Lens correction memakai koefisien distorsi pabrik (shader koreksi radial).
- Penghilang chromatic aberration lateral: geser kanal R/B secara radial di
  shader yang sama; defringe ringan untuk fringing ungu.
- Foto RAW DNG + JPEG hasil olahan (LUT + koreksi) kualitas tinggi,
  sharpening terkontrol, tanpa NR berlebihan.

### 2.2 Tahap lanjut (setelah MVP stabil)
- Rack focus preset 3 titik ala Blackmagic (interpolasi fokus dioptri).
- False color, waveform, zebra ambang variabel, focus peaking multi-warna.
- Soft EIS giroskop sendiri (crop + warp per frame dari data gyro) dan
  Horizon Lock terbatas (±45° dulu; 360° butuh crop besar dan uji serius).
- Burst RAW stacking: mode "HDR Stack" dan "Night Stack" (lihat 2.3).
- Top Shot sederhana: simpan beberapa frame di sekitar shutter, pilih yang
  paling tajam (skor ketajaman Laplacian di Rust).
- Timelapse, slow motion (CONSTRAINED_HIGH_SPEED_VIDEO tersedia di kamera utama),
  mode Pro lengkap, preset/look tersimpan, watermark opsional.
- Bokeh potret dari segmentasi ML on-device (model kecil) — kualitas di bawah
  GCam/SmoothCam, jadikan eksperimen, bukan janji.

### 2.3 Tidak bisa ditiru persis + pendekatan pengganti
- HDR+ / Night Sight / Astrophotography persis GCam: tidak bisa. Algoritma,
  model ML, dan kalibrasi per-sensor Google tidak terbuka, dan perangkat target bukan Pixel.
  Pengganti: **burst RAW stacking sendiri** — ambil 5–15 frame RAW pendek
  (BURST_CAPTURE + MANUAL_SENSOR tersedia), alignment tile-based di Rust,
  merge berbobot (tolak frame goyang/bergerak), lalu tone mapping lokal dan
  denoise. Hasilnya mendekati rasa HDR+/Night Sight (highlight aman, bayangan
  terangkat, noise turun) walau tidak sehalus Google. Astrophotography versi
  sederhana: stacking frame panjang di tripod dengan alignment bintang kasar.
- Super Res Zoom: tidak persis. Pengganti: stacking multi-frame dengan
  pergeseran sub-piksel alami tangan + sharpening; gain detail terbatas.
- Portrait bokeh dan Real Tone GCam: tidak persis (model segmentasi dan
  tuning warna Google). Pengganti: segmentasi ML umum + kurva warna sendiri/LUT.
- Blackmagic RAW/ProRes dan sinkronisasi Blackmagic Cloud/DaVinci: tidak ditiru.
  Pengganti: DNG untuk foto, H.265 bitrate tinggi untuk video, metadata rapi.
- Klaim SmoothCam yang belum terverifikasi (Horizon Lock 360°, bokeh AI,
  HDR+ 5×): tidak dijanjikan; versi terbatasnya masuk tahap lanjut setelah diuji.

---

## 3. Daftar fitur MVP final (prioritas)

### P0 — wajib ada agar aplikasi berguna
1. Preview kamera belakang/depan, ganti lensa fisik yang tersedia, tap-to-focus,
   kunci AE/AF.
2. Kontrol manual: ISO, shutter speed, WB Kelvin + tint, fokus manual dioptri,
   kompensasi exposure; mode Auto untuk masing-masing.
3. Pipeline shader GPU satu lintasan: lens correction (koefisien pabrik) →
   chromatic aberration removal → LUT 3D .cube + slider intensitas.
4. Pemilih LUT membaca folder folder LUT pengguna (116 file, subfolder dipertahankan),
   pratinjau langsung, opsi LUT hanya pratinjau atau dibakar ke hasil.
5. Foto: JPEG kualitas tinggi hasil olahan + RAW DNG opsional bersamaan.
6. Video: 1080p/4K sesuai kemampuan stream, 24/25/30/60 fps yang didukung,
   H.265/H.264 bitrate tinggi, LUT real-time terbakar, audio meter.
7. Zoom mulus easing + preset A↔B, readout mm ekuivalen.
8. Monitoring dasar: histogram RGB, zebra, focus peaking, grid 3×3, level line,
   frame guide rasio.
9. Galeri sederhana di dalam aplikasi + simpan ke DCIM/RustCam.

### P1 — menyusul segera setelah P0 stabil
10. Rack focus 3 preset, false color, waveform.
11. Pause/resume video satu file, timelapse, slow motion.
12. HDR Stack dan Night Stack berbasis burst RAW (alignment + merge + tone map).
13. Top Shot sederhana (pilih frame tertajam dari burst pendek).
14. Soft EIS giroskop + Horizon Lock terbatas.
15. Preset look (LUT + intensitas + koreksi) tersimpan, tombol fungsi cepat.

### P2 — eksperimen
16. Bokeh potret segmentasi ML, astrophotography stacking, super-res zoom
    multi-frame, defringe lanjutan.

## Prinsip yang dijaga
- Yang dilihat di preview = yang tersimpan (satu pipeline shader).
- Tidak ada pemrosesan tersembunyi: semua koreksi bisa dimatikan satu-satu.
- RAW selalu tersedia sebagai jalan keluar kualitas maksimum.
- Modular per segmen (inti Rust: lut, koreksi lensa/CA, stacking, sharpening;
  Kotlin: kamera, UI, perekaman), terdokumentasi, bisa diaudit.
