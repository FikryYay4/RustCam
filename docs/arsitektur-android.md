# Arsitektur Android — RustCam

Aplikasi kamera pro untuk perangkat Android (Android 14): gabungan kendali manual dan
alat bantu sinematik ala Blackmagic Camera, gerakan halus ala SmoothCam, dan
fotografi komputasional ala GCam (burst stacking untuk malam/HDR), dengan inti
pemrosesan gambar Rust dan LUT `.cube` milik pengguna (folder `folder LUT pengguna`).

Dokumen ini adalah rancangan yang bisa dieksekusi, bukan janji fitur. Setiap
keputusan disertai alasan dan jalur cadangannya bila HAL vivo menolak.

## 1. Fakta perangkat yang menjadi fondasi

Terukur langsung dari `dumpsys media.camera` di perangkat target pada 2026-12-17:

- Kamera belakang dan depan melaporkan kemampuan `RAW`,
  `MANUAL_SENSOR`, `MANUAL_POST_PROCESSING`, `BURST_CAPTURE`,
  `YUV_REPROCESSING`, `PRIVATE_REPROCESSING`, `READ_SENSOR_SETTINGS`,
  `BACKWARD_COMPATIBLE`; kamera belakang utama juga
  `CONSTRAINED_HIGH_SPEED_VIDEO`.
- `android.lens.distortion` (float[5]) dan `android.lens.intrinsicCalibration`
  (float[5]) tersedia. Ini syarat lens correction yang akurat.
- Ada lebih dari satu kamera belakang (logical multi-camera); ID fisik dan
  batas stream tiap lensa wajib dipetakan saat runtime, tidak diasumsikan.

Yang belum terukur dan wajib diverifikasi pada tahap 0 (lihat §11): nilai
distorsi bukan nol, ukuran RAW maksimum, rentang ISO/shutter/fokus, dukungan
`CONTROL_ZOOM_RATIO`, mode stabilisasi yang benar-benar diterima HAL, profil
HEVC MediaCodec, dan kombinasi stream yang lolos `StreamConfigurationMap`.

## 2. Keputusan utama: Camera2 langsung, bukan CameraX

**Keputusan: Camera2 API langsung.** CameraX tidak dipakai di jalur utama.

Alasan, diurut dari yang paling menentukan:

1. **Kontrol manual penuh.** ISO (`SENSOR_SENSITIVITY`), shutter
   (`SENSOR_EXPOSURE_TIME`), fokus (`LENS_FOCUS_DISTANCE`), gain white balance
   (`COLOR_CORRECTION_GAINS`), kurva tone map manual, dan mematikan noise
   reduction/edge enhancement adalah `CaptureRequest.Key` Camera2.
   CameraX menyembunyikan sebagian besar ini di balik
   `Camera2Interop`, yang pada praktiknya berarti tetap menulis Camera2
   dengan lapisan tambahan yang bisa berubah antar versi.
2. **RAW + JPEG + YUV bersamaan.** Mode foto pro butuh tiga stream sekaligus:
   preview, `RAW_SENSOR` untuk DNG, dan `YUV_420_888` untuk diproses Rust
   (LUT terbakar, stacking). CameraX tidak mengekspos RAW secara resmi.
3. **Burst terkendali.** Stacking ala GCam butuh `captureBurst` dengan
   eksposur per frame yang diatur sendiri (bracketing halus), timestamp
   sensor, dan metadata per frame. Ini wilayah Camera2 murni.
4. **Preview masuk shader sendiri.** Preview harus mendarat di
   `SurfaceTexture` milik kita agar bisa melewati pipeline GL (lens
   correction, CA, LUT, peaking, zebra). CameraX `Preview` mengasumsikan
   surface-nya sendiri; memaksanya lewat `SurfaceProvider` kustom
   menghilangkan keuntungan CameraX.
5. **Reprocessing.** `YUV_REPROCESSING`/`PRIVATE_REPROCESSING` memungkinkan
   mengambil frame opaque lalu memproses ulang dengan parameter berbeda —
   berguna untuk zero-shutter-lag. Tidak ada padanannya di CameraX.

Biaya keputusan ini: kita menulis sendiri manajemen sesi, pemilihan ukuran
stream, rotasi, dan penanganan error HAL. Itu diterima, karena justru di
situlah nilai aplikasi ini. CameraX hanya dipertimbangkan untuk layar
cadangan "kamera sederhana" bila suatu saat dibutuhkan — bukan sekarang.

Lapisan bahasa: Kotlin tipis untuk Camera2, UI, dan GL; Rust untuk semua
pemrosesan piksel yang berat dan dapat diuji di luar perangkat (parsing LUT,
stacking, koreksi, sharpening). Jembatan JNI dirinci di §8.

## 3. Peta modul proyek

Modular per segmen, tidak ada file raksasa. Gradle multi-modul dengan
version catalog (`gradle/libs.versions.toml`), Kotlin, minSdk 31
(Android 12, memberi `CONTROL_ZOOM_RATIO` dan API reprocessing modern),
targetSdk 34. Perangkat sasaran Android 14; minSdk lebih rendah hanya untuk
jaga-jaga, bukan janji dukungan.

```text
rustcam/
  settings.gradle.kts
  gradle/libs.versions.toml
  app/                    # entry point, DI, navigasi, tema
  core/
    camera/               # Camera2: enumerasi, sesi, stream, request builder
    gl/                   # EGL, renderer, shader, tekstur LUT 3D
    rustbridge/           # deklarasi JNI + pemuatan .so, tanpa logika gambar
    media/                # MediaCodec, MediaMuxer, MediaStore, EXIF
    settings/             # preferensi, profil LUT, preset manual
  feature/
    preview/              # viewfinder + overlay (peaking, zebra, histogram)
    photo/                # capture JPEG/RAW, burst, stacking trigger
    video/                # rekam, zoom halus, stabilisasi
    lut/                  # pemilih LUT dari folder LUT pengguna, intensitas
    manual/               # panel ISO/shutter/fokus/WB/EV ala Blackmagic
  rust/
    rustcam-core/         # crate inti: lut, koreksi, stacking, sharpen
    rustcam-jni/          # crate cdylib: ekspor JNI saja, tipis
  docs/
```

Aturan ketergantungan: `feature/*` boleh bergantung pada `core/*`;
`core/*` tidak bergantung pada `feature/*`; `app` merakit semuanya.
`core/rustbridge` adalah satu-satunya modul Kotlin yang tahu nama fungsi
native. Crate Rust inti tidak tahu Android sama sekali (murni fungsi atas
buffer), sehingga bisa diuji dengan `cargo test` di mesin mana pun.

## 4. Lapisan kamera (core/camera)

### 4.1 Enumerasi dan pemetaan kemampuan

Saat pertama jalan, baca `CameraManager.cameraIdList` dan untuk tiap ID:

- `LENS_FACING`, `INFO_SUPPORTED_HARDWARE_LEVEL`,
  `REQUEST_AVAILABLE_CAPABILITIES`.
- `SCALER_STREAM_CONFIGURATION_MAP`: ukuran output per format
  (`SurfaceTexture`, `YUV_420_888`, `JPEG`, `RAW_SENSOR`, `PRIVATE`).
- Rentang manual: `SENSOR_INFO_SENSITIVITY_RANGE`,
  `SENSOR_INFO_EXPOSURE_TIME_RANGE`, `LENS_INFO_MINIMUM_FOCUS_DISTANCE`,
  `CONTROL_AE_COMPENSATION_RANGE`, `SENSOR_INFO_ACTIVE_ARRAY_SIZE`.
- `LENS_DISTORTION`, `LENS_INTRINSIC_CALIBRATION`, `LENS_POSE_*`.
- `CONTROL_AVAILABLE_VIDEO_STABILIZATION_MODES`,
  `LENS_INFO_AVAILABLE_OPTICAL_STABILIZATION`,
  `CONTROL_ZOOM_RATIO_RANGE` (bila ada).
- Untuk logical camera: `LOGICAL_MULTI_CAMERA_PHYSICAL_IDS` dan kemampuan
  tiap kamera fisik lewat `getPhysicalCameraCharacteristics`.

Hasilnya disimpan sebagai `CameraProfile` per lensa (utama, ultrawide,
makro/depth bila terekspos, depan). UI hanya menawarkan lensa dan mode yang
profilnya terbukti ada. Semua nilai ini juga ditulis ke log diagnostik yang
bisa diekspor pengguna — penting saat HAL vivo berperilaku aneh.

### 4.2 Konfigurasi stream per mode

Satu `CameraCaptureSession` per mode; ganti mode = tutup sesi, buka sesi baru
dengan kombinasi stream mode itu. Jangan memaksakan satu sesi untuk semua.

| Mode | Stream | Catatan |
|---|---|---|
| Preview foto | `SurfaceTexture` (GL) + `YUV_420_888` kecil (analisis) | YUV kecil untuk histogram/AF assist bila perlu |
| Foto pro | preview GL + `JPEG` maks + `RAW_SENSOR` maks | JPEG+RAW bersamaan; YUV menggantikan JPEG bila LUT dibakar |
| Foto stacking | preview GL + `YUV_420_888` maks (burst) + opsional `RAW_SENSOR` 1 frame | frame burst masuk Rust |
| Video | preview GL + `PRIVATE`/`Surface` encoder MediaCodec | permukaan encoder digambar GL, bukan langsung dari kamera |
| Video + foto | preview GL + encoder + `JPEG` | hanya bila kombinasi lolos peta stream |

Prinsipnya: permukaan yang dilihat pengguna dan permukaan yang direkam
selalu digambar oleh renderer GL kita dari satu `SurfaceTexture` kamera.
Kamera tidak pernah menulis langsung ke encoder atau layar; dengan begitu
LUT, koreksi, dan overlay konsisten di preview dan hasil.

Ukuran preview: pilih ukuran `SurfaceTexture` terbesar yang rasionya sama
dengan rasio sensor aktif (biasanya 4:3) dan tidak melebihi 1920×1440 untuk
preview, demi beban GPU. Crop ke 16:9/9:16 dilakukan di shader, bukan
dengan mengganti stream, agar FOV dan kalibrasi distorsi tetap konsisten.

### 4.3 Request dan kontrol manual

`CaptureRequest.Builder` dibangun dari satu objek keadaan `ManualState`
(ISO, shutter, fokus, WB, EV, mode AE/AF/AWB, stabilisasi, zoom). Setiap
perubahan UI mengubah `ManualState`, lalu request preview diperbarui dengan
`setRepeatingRequest`. Pemetaan ke kunci Camera2 dirinci di §7.

Metadata hasil (`TotalCaptureResult`) dibaca terus untuk menampilkan nilai
aktual (ISO/shutter/fokus yang benar-benar dipakai HAL), bukan hanya nilai
yang diminta — perilaku ala Blackmagic yang membuat pengguna percaya alatnya.


## 5. Pipeline preview GPU (core/gl)

### 5.1 Alur frame

```text
Kamera ──► SurfaceTexture (OES) ──► pass koreksi+LUT ──► FBO bersih
                                                      ├─► layar (dengan overlay)
                                                      └─► encoder video (opsional)
```

- EGL context dibuat sekali di thread render khusus (`HandlerThread`),
  berbagi konteks dengan permukaan encoder bila video aktif.
- `SurfaceTexture.OnFrameAvailableListener` memicu gambar; transformasi
  matriks dari `getTransformMatrix` diterapkan agar orientasi benar.
- Shader ditulis GLSL ES 3.00. Tekstur kamera dibaca sebagai
  `samplerExternalOES` (`GL_OES_EGL_image_external_essl3`).
- Dua pass: pass pertama menghasilkan gambar bersih terkoreksi + LUT ke FBO;
  pass kedua menggambar ke layar sambil menambah overlay bantu (peaking,
  zebra, false color, grid). Encoder mengambil FBO bersih tanpa overlay.
  Dengan begitu alat bantu tidak pernah terbakar ke video.

### 5.2 Lens correction di shader

Koefisien dari `LENS_DISTORTION` κ = (κ1..κ5) dan intrinsik
(fx, fy, cx, cy, skew) dinormalisasi terhadap ukuran sensor aktif, lalu
dikirim sebagai uniform. Model Android (Brown–Conrady):

```text
r² = x² + y²
x_d = x·(1 + κ1r² + κ2r⁴ + κ3r⁶) + κ4(r² + 2x²) + 2κ5xy
y_d = y·(1 + κ1r² + κ2r⁴ + κ3r⁶) + κ5(r² + 2y²) + 2κ4xy
```

Shader membutuhkan arah sebaliknya (dari piksel keluaran yang lurus ke
piksel masukan yang terdistorsi), jadi inversi dilakukan iteratif 3–4 kali
di fragment shader — cukup akurat dan murah pada resolusi preview.
Koreksi menyisakan tepi kosong; skala crop otomatis dihitung Rust dari
koefisien (fungsi `lens_crop_scale`) agar tidak ada tepi hitam, dan
pengguna bisa memilih "koreksi penuh + crop" atau "koreksi tanpa crop".

Bila koefisien HAL ternyata nol atau tidak masuk akal, fitur dimatikan
dengan pesan jujur di UI, bukan diam-diam tidak bekerja. Kalibrasi manual
dengan papan catur adalah jalur cadangan tahap lanjut, bukan MVP.

### 5.3 Chromatic aberration removal

Dua lapis, sesuai jenis aberasinya:

1. **Lateral CA** (pinggiran warna membesar ke tepi): kanal R dan B
   disampel pada radius yang digeser sedikit terhadap kanal G:
   `r_c = r · (1 + a_c·r² + b_c·r⁴)` untuk c ∈ {R, B}. Koefisien awal
   diturunkan dari κ1 distorsi, lalu pengguna punya slider halus
   "CA merah" dan "CA biru" untuk kalibrasi per lensa. Ini koreksi
   geometris yang sesungguhnya dan nyaris tanpa biaya di shader yang sama.
2. **Longitudinal CA / fringing ungu**: tidak bisa dikoreksi geometris.
   Ditangani defringe selektif: piksel dengan hue ungu/magenta jenuh di
   sekitar tepi kontras tinggi didesaturasi sebagian. Di preview cukup
   versi ringan; versi penuh berjalan di Rust pada foto akhir.

### 5.4 LUT 3D

- Parser `.cube` di Rust: baca `LUT_3D_SIZE`, `DOMAIN_MIN/MAX`, dan data
  RGB float. Ukuran umum 17/25/33/64 didukung; data divalidasi jumlahnya.
- Data diunggah sebagai tekstur 3D (`glTexImage3D`, `RGB16F` atau `RGBA8`
  bila presisi cukup) dan disampel dengan `sampler3D` + interpolasi
  trilinear perangkat keras. Tetrahedral interpolation adalah peningkatan
  tahap lanjut; trilinear pada ukuran 33 sudah setara pemutar video umum.
- Intensitas LUT adalah uniform 0..1: `mix(warna_asli, warna_lut, intensitas)`.
  Default 0,75 mengikuti kebiasaan pemakaian LUT pengguna.
- LUT dipilih dari folder `folder LUT pengguna` (subfolder 01/02/03/05) lewat
  Storage Access Framework atau akses media; daftar di-cache, thumbnail
  dibuat dengan menerapkan LUT ke gambar contoh kecil di Rust.
- Satu LUT aktif untuk preview; mengganti LUT hanya mengunggah tekstur baru,
  tidak membuka ulang sesi kamera.

### 5.5 Alat bantu ala Blackmagic

Semua dihitung di pass overlay dari FBO bersih, bisa dinyalakan bersamaan:

- **Focus peaking**: Sobel pada luma; piksel di atas ambang gradien diberi
  warna peaking (merah/kuning/biru, dapat dipilih) dengan kekuatan mengikuti
  gradien. Ambang dapat diatur.
- **Zebra**: piksel dengan luma di atas ambang (mis. 95% untuk highlight,
  atau 70% untuk kulit) digambar garis diagonal bergerak.
- **False color**: peta palet IRE (ungu = gelap, biru, hijau ≈ 40–50%,
  merah muda ≈ kulit, kuning, merah = clip) sebagai tekstur 1D lookup.
- **Histogram + waveform mini**: histogram dihitung dari downsample
  128×72 di CPU (Rust) tiap beberapa frame; waveform opsional tahap lanjut.
- **Grid, safe area, level horizon**: dari sensor rotasi perangkat;
  horizon digambar sebagai garis yang berubah hijau saat rata.
- **Tampilan nilai aktual**: ISO, shutter (1/x), fokus (m), WB (K
  perkiraan), EV, fps preview, sisa ruang, dan indikator rekam — gaya
  status bar Blackmagic.

### 5.6 Urutan operasi shader (satu pass koreksi)

```text
koordinat keluaran
  → crop/zoom digital (matriks)
  → inversi distorsi lensa          (lens correction)
  → geser radial kanal R/B          (lateral CA)
  → sampel tekstur kamera (OES)
  → defringe ringan (opsional)
  → LUT 3D + intensitas
  → sharpening ringan preview (opsional, unsharp mask 1 tap)
  → FBO bersih
```

Urutan ini penting: geometri dulu (satu kali sampling per kanal), warna
kemudian. LUT selalu terakhir agar look yang dipilih pengguna tidak diubah
proses lain.

## 6. Pipeline foto (feature/photo)

### 6.1 Foto tunggal pro

- Capture bersamaan `JPEG` kualitas 98 dan `RAW_SENSOR`; DNG ditulis dengan
  `DngCreator` dari metadata hasil capture, JPEG disimpan apa adanya dari
  HAL. Ini jalur "tajam dan jujur": RAW untuk diolah, JPEG untuk langsung pakai.
- Bila LUT dipilih untuk dibakar: stream `YUV_420_888` resolusi penuh
  menggantikan JPEG HAL; frame diproses Rust (koreksi lensa + CA penuh +
  defringe + LUT + sharpening terkontrol) lalu di-encode JPEG kualitas 98
  dengan EXIF lengkap. RAW tetap disimpan bila diaktifkan, tanpa LUT,
  karena RAW yang sudah diwarnai bukan RAW lagi.
- Noise reduction dan edge enhancement HAL dapat dimatikan
  (`NOISE_REDUCTION_MODE_OFF`, `EDGE_MODE_OFF`) untuk JPEG yang tidak
  "seperti lukisan"; pilihan ini diekspos sebagai preset "Natural".
- Penyimpanan lewat MediaStore (`Pictures/RustCam`), nama berkas
  `IMG_yyyyMMdd_HHmmss` dengan pasangan DNG/JPEG berbagi nama dasar.

### 6.2 Burst stacking ala GCam (malam / HDR)

Mode "Malam" dan "HDR" memakai prinsip HDR+ yang disederhanakan:

1. **Ambil burst** 9–15 frame `YUV_420_888` (atau RAW bila ukuran dan
   kecepatan HAL memungkinkan) dengan `captureBurst`. Eksposur dasar
   dipilih pendek agar tidak blur (mis. shutter ≤ 1/30, ISO naik), frame
   di-bracket halus ±1 EV untuk rentang dinamis. Metadata tiap frame
   (ISO, shutter, timestamp) disimpan.
2. **Sejajarkan** di Rust: estimasi geseran global per frame terhadap frame
   acuan (phase correlation / pencarian blok pada luma downsample),
   dibantu data giroskop bila tersedia. Frame yang terlalu blur/goyang
   dibuang berdasarkan skor ketajaman.
3. **Gabung** dalam ruang linear: YUV dikonversi ke RGB linear memakai
   matriks warna dan kurva dari metadata; penggabungan rata-rata berbobot
   dengan penolakan outlier per ubin (tile) untuk menghilangkan ghosting
   benda bergerak — inti pendekatan HDR+.
4. **Tone map** hasil gabungan (kurva filmik sederhana + kompresi highlight),
   lalu terapkan koreksi lensa, CA, defringe, LUT, dan sharpening akhir.
5. Simpan JPEG; opsional simpan juga DNG dari frame acuan.

Batasan jujur: ini bukan HDR+ Google. Tanpa ISP khusus dan model ML mereka,
hasil malam akan lebih bersih dari satu frame (noise turun kira-kira
sebanding akar jumlah frame) tetapi tidak menyamai GCam di adegan sangat
gelap. UI harus menyebutnya "Stacking Malam", bukan menjanjikan Night Sight.

### 6.3 Zero shutter lag (tahap lanjut)

Dengan `PRIVATE_REPROCESSING`, simpan ring buffer frame opaque terakhir;
saat tombol ditekan, frame terbaik di sekitar momen itu diproses ulang.
Hanya dikerjakan bila HAL vivo terbukti stabil untuk reprocessing —
diuji di tahap 0, bukan diasumsikan.


## 7. Kontrol manual (feature/manual)

Panel bawah gaya Blackmagic: deretan nilai yang bisa diketuk untuk membuka
slider/roda, plus tombol kunci AE/AF/AWB. Semua perubahan masuk ke
`ManualState` dan diterjemahkan `core/camera` menjadi kunci request:

| Kontrol | Kunci Camera2 | Catatan |
|---|---|---|
| ISO | `SENSOR_SENSITIVITY` + `CONTROL_AE_MODE_OFF` | rentang dari profil lensa; langkah 1/3 stop |
| Shutter | `SENSOR_EXPOSURE_TIME` (ns) | tampil sebagai 1/x dan sudut shutter untuk video (180° = 1/(2·fps)) |
| Fokus | `LENS_FOCUS_DISTANCE` (dioptri) + `CONTROL_AF_MODE_OFF` | tampil meter; tombol AF sekali tekan untuk kembali ke auto sesaat |
| White balance | `CONTROL_AWB_MODE_OFF` + `COLOR_CORRECTION_MODE_TRANSFORM_MATRIX` + `COLOR_CORRECTION_GAINS` | slider Kelvin 2500–8000 dikonversi Rust ke gain RGB perkiraan; preset Daylight/Tungsten/dll |
| EV kompensasi | `CONTROL_AE_EXPOSURE_COMPENSATION` | hanya saat AE auto; langkah dari `CONTROL_AE_COMPENSATION_STEP` |
| Tone curve | `TONEMAP_MODE_CONTRAST_CURVE` + `TONEMAP_CURVE` | preset kontras; hanya bila `MANUAL_POST_PROCESSING` |
| NR / sharpening HAL | `NOISE_REDUCTION_MODE`, `EDGE_MODE` | preset Natural mematikan keduanya |
| Zoom | `CONTROL_ZOOM_RATIO` atau `SCALER_CROP_REGION` | lihat zoom halus §8.3 |
| Stabilisasi | `CONTROL_VIDEO_STABILIZATION_MODE`, `LENS_OPTICAL_STABILIZATION_MODE` | lihat §8.4 |
| Flash/torch | `FLASH_MODE`, `CONTROL_AE_MODE_ON_ALWAYS_FLASH` | torch untuk video |

Aturan keselamatan: nilai selalu di-clamp ke rentang profil lensa sebelum
dikirim; request yang ditolak HAL dicatat dan UI kembali ke nilai aktual
dari `TotalCaptureResult`, tidak membiarkan tampilan berbohong.

## 8. Pipeline video (feature/video)

### 8.1 Encoder

- `MediaCodec` permukaan masukan (input surface) untuk HEVC (utama) dan
  AVC (kompatibilitas), digambar renderer GL dari FBO bersih.
- `MediaMuxer` menulis MP4; audio AAC dari `AudioRecord` (48 kHz stereo),
  dengan meter level dan pilihan mikrofon; sinkronisasi memakai timestamp
  presentasi GL (`eglPresentationTimeANDROID`).
- Profil awal yang realistis di perangkat target (diverifikasi tahap 0):

| Resolusi | fps | Codec | Bitrate |
|---|---|---|---|
| 3840×2160 | 30 | HEVC | 80–120 Mbps |
| 1920×1080 | 30/60 | HEVC | 40–60 Mbps |
| 1920×1080 | 30 | AVC | 50 Mbps |
| 1280×720 | 120 | HEVC/AVC | 60 Mbps (bila `CONSTRAINED_HIGH_SPEED_VIDEO` lolos) |

- Bitrate mode CBR untuk hasil sinematik yang dapat diprediksi; keyframe
  tiap 1 detik agar mudah diedit. Warna 8-bit Rec.709; 10-bit/HLG hanya
  bila profil encoder dan stream kamera terbukti mendukung — tidak
  dijanjikan di MVP.
- Profil "Log" semu: kurva tone datar + LUT monitoring, untuk yang ingin
  grading sendiri. Disebut jujur "Flat", bukan Log asli sensor.

### 8.2 LUT terbakar vs monitoring

Dua mode eksplisit, dipilih sebelum rekam:

1. **LUT terbakar (baked)**: FBO bersih sudah ber-LUT masuk encoder.
   Selesai rekam langsung jadi, sesuai gaya SmoothCam/Blackmagic untuk
   konten cepat.
2. **Monitoring saja**: encoder menerima gambar tanpa LUT (tetap terkoreksi
   lensa + CA), layar menampilkan LUT. Untuk grading di VN/CapCut desktop
   dengan `.cube` yang sama. Nama LUT dan intensitas ditulis ke metadata
   MP4 dan berkas pendamping `.json` agar grading bisa mengulang persis.

Implementasi: renderer menggambar FBO dua kali dengan uniform intensitas
berbeda (layar vs encoder) — biaya satu pass tambahan, diterima.

### 8.3 Smooth zoom ala SmoothCam

- Zoom adalah nilai kontinu yang dianimasikan di sisi aplikasi dengan
  kurva easing (ease-in-out) dan batas kecepatan, bukan lompatan antar
  lensa. Pinch dan slider sama-sama menggerakkan target zoom; nilai aktual
  mengejar target tiap frame.
- Di bawah 2×, zoom digital dilakukan crop di shader dari stream resolusi
  penuh agar gerakan benar-benar mulus; perpindahan lensa fisik (bila
  ultrawide/tele terekspos) dilakukan pada titik silang dengan penyesuaian
  eksposur/WB agar tidak ada kedipan warna.
- `CONTROL_ZOOM_RATIO` dipakai bila tersedia; cadangan `SCALER_CROP_REGION`.
  Keduanya tidak dicampur dalam satu sesi.
- Opsi "zoom sinematik": satu ketuk menjalankan zoom perlahan 1×→2× selama
  durasi pilihan (5/10/20 detik) dengan easing penuh.

### 8.4 Stabilisasi

Berlapis, dari yang paling murah:

1. **OIS** lensa (`LENS_OPTICAL_STABILIZATION_MODE_ON`) bila ada.
2. **EIS HAL** (`CONTROL_VIDEO_STABILIZATION_MODE_ON`) — diuji apakah
   mengorbankan FOV atau menabrak LUT/koreksi; sebagian HAL memotong dan
   menggeser gambar sehingga kalibrasi distorsi bergeser.
3. **EIS giroskop sendiri** (tahap lanjut): simpan timestamp frame +
   sampel giroskop, hitung rotasi antar frame di Rust, geser crop di
   shader dengan margin 5–8%. Ini yang membuat gerakan sehalus SmoothCam
   tanpa bergantung belas kasihan HAL, dengan biaya FOV menyempit sedikit.

MVP memakai lapis 1+2 dengan saklar terpisah; lapis 3 masuk setelah
pipeline video stabil. Mode "tripod" mematikan semua stabilisasi.

## 9. Jembatan JNI ke inti Rust (core/rustbridge + rust/)

### 9.1 Bentuk jembatan

- Crate `rustcam-jni` bertipe `cdylib`, dibangun `cargo-ndk` untuk
  `arm64-v8a` (utama) dan `armeabi-v7a` (cadangan), dimuat
  `System.loadLibrary("rustcam_jni")`.
- Crate `rustcam-core` murni Rust tanpa Android; `rustcam-jni` hanya
  menerjemahkan tipe JNI ↔ tipe inti. Semua fungsi native dibungkus
  `catch_unwind`; panic Rust tidak boleh menyeberang ke JVM.
- Buffer gambar dilewatkan sebagai `ByteBuffer` langsung (direct) agar
  tanpa salin; kepemilikan dan masa hidup buffer didokumentasikan per
  fungsi. Frame besar tidak pernah disalin lewat array Java.
- Panggilan berat (stacking, proses foto penuh) berjalan di thread latar
  Kotlin; JNI tidak membuat thread sendiri kecuali pool rayon internal
  Rust yang dibatasi jumlah core.

### 9.2 Fungsi yang diekspos

```kotlin
object RustCore {
    // LUT
    external fun parseCube(path: String): LutHandle?        // validasi + metadata
    external fun lutData(handle: Long): ByteBuffer          // float RGB siap glTexImage3D
    external fun lutThumbnail(handle: Long, w: Int, h: Int): ByteArray

    // Geometri & koreksi
    external fun lensCropScale(kappa: FloatArray, intr: FloatArray,
                               w: Int, h: Int): Float
    external fun caCoefficients(kappa: FloatArray): FloatArray  // aR,bR,aB,bB awal

    // Foto
    external fun processPhotoYuv(yuv: ByteBuffer, w: Int, h: Int,
                                 strides: IntArray, params: PhotoParams,
                                 outJpeg: ByteBuffer): Int  // koreksi+CA+defringe+LUT+sharpen
    external fun stackBurst(frames: Array<ByteBuffer>, metas: Array<FrameMeta>,
                            params: StackParams, outJpeg: ByteBuffer): Int
    external fun defringeRgba(rgba: ByteBuffer, w: Int, h: Int, strength: Float)

    // Analisis preview
    external fun histogram(rgbaSmall: ByteBuffer, w: Int, h: Int): IntArray
    external fun kelvinToGains(kelvin: Int): FloatArray     // gain WB perkiraan

    // Stabilisasi (tahap lanjut)
    external fun gyroStabilize(samples: FloatArray, frameTs: LongArray): FloatArray
}
```

`PhotoParams`/`StackParams` adalah data class Kotlin yang diserialkan
menjadi struct datar (bukan JSON) agar batas JNI tetap sederhana dan cepat.
Kode hasil `Int` memakai enum kesalahan bersama; pesan rinci diambil lewat
`lastError(): String` untuk log, bukan untuk ditampilkan mentah ke pengguna.

### 9.3 Yang tetap di Kotlin/GL, bukan Rust

Preview per frame tidak melewati JNI: koreksi, CA, LUT, peaking, zebra
adalah shader. Rust masuk hanya untuk parsing LUT, perhitungan koefisien,
foto akhir, stacking, dan analisis kecil. Batas ini menjaga preview 60 fps
tanpa risiko GC atau salin buffer.

## 10. Risiko khusus vivo / HAL dan mitigasinya

| Risiko | Gejala | Mitigasi |
|---|---|---|
| Kombinasi stream ditolak | `onConfigureFailed` untuk JPEG+RAW+preview | tangga cadangan: RAW+preview, lalu JPEG+preview; catat kombinasi yang lolos per lensa |
| Nilai distorsi nol/asal | lens correction tidak berubah atau melengkung aneh | validasi κ saat runtime; matikan fitur + beri tahu pengguna; kalibrasi manual tahap lanjut |
| Lensa fisik tidak terekspos | ultrawide tidak muncul di daftar | pakai logical camera + zoom ratio; jangan menjanjikan lensa yang tidak terlihat API |
| RAW hanya resolusi kecil / lambat | DNG kecil atau capture >2 detik | tampilkan ukuran RAW aktual di UI; mode RAW opsional, bukan default |
| Manual ditolak diam-diam | nilai aktual ≠ nilai diminta | selalu tampilkan nilai dari `TotalCaptureResult`; clamp ke rentang profil |
| EIS HAL menggeser kalibrasi | koreksi lensa meleset saat video | uji EIS on/off di tahap 0; bila meleset, EIS sendiri (giroskop) atau matikan EIS HAL saat koreksi aktif |
| Thermal throttling | fps turun, encoder drop frame saat 4K lama | pantau suhu/`PowerManager` thermal status; turunkan bitrate/resolusi dengan pemberitahuan |
| Encoder HEVC profil terbatas | `MediaCodec` gagal konfigurasi 4K60 | tangga profil: HEVC 4K30 → AVC 4K30 → 1080p60; verifikasi tahap 0 |
| Vendor tag / mode malam bawaan | hasil JPEG berbeda dari preview | matikan NR/edge pada preset Natural; andalkan jalur YUV+Rust untuk konsistensi |
| Izin & penyimpanan | LUT di `folder LUT pengguna` tidak terbaca | Storage Access Framework untuk folder LUT; MediaStore untuk hasil; tanpa izin akses semua berkas |

## 11. Tahapan eksekusi dan gerbang verifikasi

Setiap tahap selesai hanya bila gerbangnya terbukti di perangkat target, bukan di
emulator.

0. **Probe perangkat**: aplikasi kecil membaca dan mengekspor semua
   kemampuan §4.1, mencoba kombinasi stream, nilai κ, profil encoder.
   Gerbang: laporan probe tersimpan dan dibaca sebelum kode fitur ditulis.
1. **Preview + LUT**: Camera2 → SurfaceTexture → shader koreksi/CA/LUT,
   pemilih LUT dari `folder LUT pengguna`, intensitas. Gerbang: preview mulus,
   LUT berganti tanpa membuka ulang sesi, koreksi terlihat pada garis lurus.
2. **Manual + alat bantu**: ISO/shutter/fokus/WB/EV, peaking, zebra,
   false color, histogram, nilai aktual. Gerbang: nilai aktual mengikuti
   permintaan dalam rentang profil.
3. **Foto pro**: JPEG+RAW, jalur YUV+Rust dengan LUT terbakar, EXIF.
   Gerbang: pasangan DNG/JPEG terbuka di penampil umum, warna JPEG sesuai preview.
4. **Video**: MediaCodec HEVC/AVC, LUT baked vs monitoring, smooth zoom,
   OIS/EIS HAL, audio + meter. Gerbang: rekam 4K30 5 menit tanpa drop
   berarti, zoom tanpa lompatan.
5. **Stacking malam/HDR**: burst, penjajaran, penggabungan, tone map.
   Gerbang: perbandingan berdampingan satu frame vs stacking pada adegan
   gelap yang sama, noise turun terlihat, ghosting terkendali.
6. **Penyempurnaan**: EIS giroskop, zero shutter lag, tetrahedral LUT,
   kalibrasi CA/lensa manual. Hanya setelah tahap 1–5 stabil.

## 12. Ringkasan keputusan

- Camera2 langsung; CameraX tidak di jalur utama.
- Kotlin tipis (kamera, UI, GL, encoder), Rust untuk pemrosesan piksel.
- Preview satu shader: geometri (lensa + CA) lalu warna (LUT), overlay
  terpisah agar tidak terbakar.
- Foto: JPEG+RAW jujur, atau YUV diproses Rust bila LUT dibakar.
- Malam/HDR: burst stacking sederhana ala HDR+, disebut apa adanya.
- Video: HEVC bitrate tinggi, LUT baked atau monitoring, smooth zoom
  easing, stabilisasi berlapis.
- Semua kemampuan perangkat diverifikasi di perangkat target pada tahap 0 sebelum
  fitur dijanjikan.
