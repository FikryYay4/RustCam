# Riset Setelan Motovlog Sinematik — untuk RustCam (perangkat Android)

Disusun 2026-12-17 dari sumber nyata: panduan GoPro/Protune, DJI Osmo Action 4/5 Pro,
Insta360 Ace Pro 2, Blackmagic Camera (Android), dan praktik motovlog/kamera HP pro.
Klaim yang belum terverifikasi ditandai **[belum terverifikasi]**.

## Prinsip yang disepakati semua sumber

1. **Aturan shutter 180°**: shutter ≈ 2× fps (24fps→1/48, 25→1/50, 30→1/60, 60→1/120)
   memberi motion blur alami khas film. Ini inti tampilan sinematik.
2. **Aperture tetap** (action cam f/2.8, HP ±f/1.6–2.2): satu-satunya cara menahan shutter
   180° di siang terang adalah **filter ND fisik**. Tanpa ND, shutter naik ke 1/1000–1/4000
   dan gerakan jadi patah-patah (judder), terutama pan dan tepi jalan yang bergerak cepat.
3. **WB dikunci manual**, jangan auto: auto WB bergeser saat masuk-keluar bayangan dan
   warnanya sulit diperbaiki di edit. Siang 5500–5600K, mendung/naungan 6500–7000K,
   malam kota 3500–4500K.
4. **ISO dibatasi (cap)**, bukan dibiarkan auto penuh: siang cap 400, cahaya kurang cap 800,
   malam cap 1600–3200. Di atas itu noise dimakan encoder jadi blok-blok.
5. **Profil flat/log hanya kalau mau grading**: GoPro Flat/GP-Log, DJI D-Log M (10-bit HEVC),
   Insta360 I-Log **[belum terverifikasi nama persisnya di Ace Pro 2]**, HP log vendor.
   Tanpa grading, warna standar/Rec.709 lebih enak dilihat langsung. LUT .cube kita
   bekerja di atas Rec.709; untuk log perlu LUT konversi dulu.
6. **Stabilisasi butuh shutter cukup cepat**: EIS membaca gerakan antar-frame; shutter
   terlalu lambat di malam membuat frame smeared dan stabilisasi gagal. Praktik DJI:
   malam kunci shutter minimum 1/120 (4× fps di 30fps) dan biarkan ISO naik sampai cap,
   atau terima gambar lebih gelap demi stabil. Ini kebalikan aturan 180° — kompromi
   khas motovlog malam.
7. **Bitrate tinggi**: GoPro High 120 Mbps (4K/5.3K), Blackmagic pilihan Max/High.
   Untuk HP, 4K30 HEVC 60–100 Mbps dan 1080p30 30–50 Mbps adalah titik awal wajar
   **[belum terverifikasi batas encoder perangkat target — wajib diuji di perangkat]**.

## Tabel setelan per kondisi (rekomendasi preset RustCam)

| Setelan | Cinematic umum | Malam | Sore / golden hour | Siang terang | Pagi |
|---|---|---|---|---|---|
| fps | 24 (film) atau 30 (motovlog aman) | 24–30, jangan 60 | 24–30 | 30 (60 bila mau slow-mo) | 24–30 |
| Shutter / sudut | 180° (1/48 @24, 1/60 @30) | min 1/120 demi EIS; 1/60 hanya jalan mulus/lambat | 180° | 180° dengan ND | 180°, ND ringan |
| ISO | 100, cap 400 | 100–3200 (cap 1600 bila lampu jalan cukup) | 100, cap 800 | 100 terkunci | 100, cap 400–800 |
| WB | 5500K kunci | 3500–4500K kunci (4000K netral, 3500K neon/cyber) | 5500K kunci — jangan auto, auto membunuh warna emasnya | 5500–5600K kunci | 5000–5600K kunci, cahaya pagi lebih sejuk |
| EV comp | −0,3 s.d. −0,5 (jaga highlight) | 0 s.d. −0,3 (jaga lampu kota tidak meledak) | −0,3 | −0,5 | −0,3 |
| Stabilisasi | EIS standar + horizon lock bila ada | EIS standar, prioritas shutter cepat; horizon lock opsional | EIS standar + horizon lock | EIS standar/kuat + horizon lock | EIS standar |
| FOV / zoom | Linear/dewarp (hilangkan fisheye), 1× | Wide/ultrawide membantu EIS punya ruang crop | Linear, 1×; ultrawide untuk lanskap | Linear, 1× | Linear, 1× |
| Bitrate | 4K30 HEVC 80–100 Mbps | 4K30 80–100 Mbps (noise butuh bitrate) | 4K30 80–100 Mbps | 4K30/60 100–120 Mbps | 4K30 80 Mbps |
| Warna | Flat/log + LUT, atau Rec.709 + LUT 0,75 | Standar/Rec.709 + LUT ringan; log hanya bila grading | Log/flat menahan langit, atau Rec.709 + LUT hangat | Flat/log + LUT | Rec.709 + LUT lembut |
| ND filter | ND8–ND16 | tidak ada | ND4–ND8, lepas saat matahari turun | ND32–ND64 (HP f/1.8 butuh lebih gelap dari action cam) | ND8–ND16 |
| Sharpness / NR | Sharpness rendah, sharpen di edit; NR rendah | Sharpness −1, NR sedang | Sharpness rendah | Sharpness rendah | Sharpness rendah |

Catatan per kondisi:

- **Cinematic umum**: resep GoPro Protune yang paling sering dikutip — 4K24, FOV Linear,
  Flat, WB manual 5500K, ISO 100/400, sharpness Low, ND untuk 180°. Motovlog Indonesia
  (DJI) memakai varian 4K30, shutter 1/60, EV −0,3, ISO 100–800, D-Log M, tekstur/NR −2,
  ND8 mendung / ND16 siang / ND32 terik.
- **Malam**: Insta360 menjawab dengan mode PureVideo (AI denoise, 4K30 terbaik, shutter
  tidak bisa manual), DJI Action 5 Pro dengan SuperNight, DJI menyarankan shutter ≥1/200
  dan ISO sampai 12800 untuk stabilisasi — tapi praktik lapangan membatasi ISO 3200 agar
  tidak grainy. Untuk HP: turunkan fps ke 24/30 agar tiap frame dapat cahaya lebih,
  kunci WB 4000K, terima noise halus daripada NR agresif yang menghapus detail jalan.
- **Sore/golden hour**: WB dikunci 5500K justru untuk *mempertahankan* kehangatan;
  auto WB menetralkannya jadi biasa. ND dikurangi bertahap (ND16→ND8→lepas) mengikuti
  matahari turun. Log/flat membantu menahan langit yang jauh lebih terang dari jalan.
- **Siang**: kondisi paling butuh ND. HP berlensa ±f/1.8 di matahari penuh dan ISO 50–100
  shutter alaminya ±1/4000; kembali ke 1/60 butuh ±6 stop = ND64. Action cam f/2.8
  cukup ND32. Tanpa ND, pilihan jujurnya: shutter cepat (gerakan patah) atau overexpose —
  tidak ada jalan ketiga, filter ND digital di aplikasi tidak menggantikan kaca ND.
- **Pagi**: mirip sore tapi cahaya lebih sejuk dan kontras naik cepat setelah matahari
  tinggi; WB 5000–5600K, ND8–ND16, cap ISO 400–800 untuk bayangan gedung/pohon.

## ND filter: kebutuhan nyata

| Cahaya | ND (30fps, 1/60, ISO 100) |
|---|---|
| Mendung / senja | ND4–ND8 |
| Berawan sebagian / naungan terbuka | ND8–ND16 |
| Sore cerah | ND16–ND32 |
| Siang terik (action cam f/2.8) | ND32 |
| Siang terik (HP ±f/1.8) | ND64 atau variable ND 6 stop |

- Variable ND praktis untuk satu filter seharian, tapi di ujung gelapnya muncul pola
  silang (X) terutama di ultrawide.
- Untuk RustCam: aplikasi bisa *menghitung dan menyarankan* ND yang dibutuhkan dari
  metering (EV terukur vs target shutter/ISO) dan memperingatkan bila tanpa ND shutter
  180° mustahil — itu fitur yang tidak dimiliki action cam. Fisiknya tetap harus dibeli
  (klip ND untuk HP) **[harga/ketersediaan lokal belum terverifikasi]**.

## Anti getaran (khusus HP di motor)

- Getaran frekuensi tinggi mesin lewat setang dapat **merusak permanen OIS dan autofocus**
  HP (Apple memperingatkan resmi untuk motor besar; kerusakan kumulatif, sering tidak
  ditanggung garansi). Mount dengan peredam elastomer (mis. Quad Lock Vibration Dampener,
  SP Connect Anti-Vibration) mengurangi, bukan menghilangkan, risiko.
- Apakah kamera utama perangkat target punya OIS **[belum terverifikasi — cek spesifikasi/dumpsys]**;
  bila EIS saja, risiko mekanik jauh lebih kecil, tapi getaran tetap merusak hasil video
  (jello/wobble) dan konektor.
- Praktik aman: mount di helm/dada (badan meredam getaran) lebih aman untuk HP daripada
  setang kaku; bila di setang, wajib peredam. Aplikasi bisa membantu: deteksi getaran
  frekuensi tinggi dari giroskop dan memperingatkan pengguna, plus EIS giroskop sendiri
  untuk sisa gerakan frekuensi rendah.
- EIS tidak bisa menghapus motion blur di dalam frame; itu sebabnya shutter malam
  dikorbankan lebih cepat.

## Audio angin

- Di atas ±40 mph (≈64 km/jam) mic internal terbuka kalah oleh angin. Solusi lapangan:
  mic lavalier di dalam padding helm/kerah + windshield bulu (fur mengalahkan busa),
  Insta360 Ace Pro 2 punya Wind Guard fisik + Wind Reduction Mode.
- Untuk aplikasi HP: high-pass filter 80–120 Hz (energi angin kebanyakan <200 Hz),
  limiter/compressor, pilihan sumber mic eksternal (USB-C/Bluetooth interkom),
  meter audio terlihat, dan rekam ambience terpisah. Suara mesin/angin tetap perlu
  hadir sedikit agar motovlog terasa hidup — targetnya suara pengguna jelas di atasnya.

## Mana yang bisa di HP vs khusus action cam

**Bisa diterapkan di RustCam (perangkat target):** shutter angle 180° + kunci ISO/WB/EV, saran ND
dari metering, LUT .cube monitoring/dibakar, profil flat buatan sendiri (kurva tone
diratakan — bukan log sensor sejati), EIS giroskop + horizon lock perangkat lunak
(crop), bitrate tinggi HEVC, high-pass audio, preset per kondisi di tabel atas,
peringatan getaran.

**Khusus action cam / tidak bisa ditiru persis:** PureVideo/SuperNight (AI denoise chip
khusus + sensor 1/1.3"), HyperSmooth/RockSteady/FlowState (EIS dengan data giroskop
sinkron frame dan crop besar dari sensor oversampled), horizon lock 360°, FOV ultrawide
155° tanpa distorsi parah, ketahanan air/getaran, baterai dan thermal untuk rekam lama,
10-bit log sejati dari sensor. Pendekatan pengganti kita: burst stacking untuk malam
foto, NR temporal ringan untuk video malam, dan jujur soal batasnya.

**Belum terverifikasi dan wajib diuji di perangkat target:** batas bitrate/resolusi encoder HEVC,
apakah 4K60 tersedia dengan kontrol manual penuh, OIS ada/tidak, kualitas EIS HAL vivo,
dan seberapa jauh ISO bisa naik sebelum noise tidak tertolong.

## Sumber

- GoPro cinematic/Protune + ND: https://www.goproapp.com/blog/gopro-cinematic-settings
- DJI Action 4 malam (praktik lapangan): https://suspension-traveler.com/best-dji-action-4-night-settings/
- DJI resmi low-light: https://support.dji.com/help/content?customId=01700007569&spaceId=17&re=SG&lang=en&documentType&paperDocType=ARTICLE
- Insta360 Ace Pro 2 tips resmi: https://www.insta360.com/blog/tips/insta360-ace-pro-2-pro-tips-best-settings.html
- Insta360 horizon lock: https://onlinemanual.insta360.com/acepro2/en-us/operation-tutorials/shoot-preview/shooting-parameters/horizon-lock
- Blackmagic Camera Android tech specs: https://www.blackmagicdesign.com/products/blackmagiccamera/techspecs
- Kamera HP sinematik + ND per kondisi: https://www.samsungphotographyacademy.com/blog/samsung-cinematic-video-settings
- Angin + shutter HP: https://contentcam.app/blog/film-outdoors-wind-backlight-sun/
- GoPro motor: https://mountandlens.com/gopro-settings-for-motorcycle/
- Getaran vs OIS: https://czmotorpart.com/motorcycle-phone-camera-vibration/
- Motovlog DJI Indonesia: https://www.instagram.com/reel/DUTCcF_kuTY/
