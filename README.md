# RustCam

Aplikasi kamera pro Android dengan inti pemrosesan gambar Rust: LUT .cube,
lens correction koefisien pabrik, penghilang chromatic aberration, preset pro
satu sentuh (termasuk preset motovlog pagi/siang/sore/malam), adaptasi preset
terhadap karakter LUT, autofocus tracking, dan filter warna/film.

Terinspirasi alur kerja kamera sinematik dan motovlog: shutter angle 180°,
ISO/WB terkunci, monitoring pro, dan hasil tajam tanpa noise reduction
berlebihan.

## Struktur

- `rust-core/` — inti Rust murni (tanpa dependensi eksternal), bisa diuji
  dengan `cargo test`. Modul: `lut`, `distortion`, `chromatic`, `sharpen`,
  `preset`, `lut_adapt`, `tracking`, `filters`.
- `docs/` — spesifikasi fitur, arsitektur Android (Camera2 + shader GPU +
  JNI), dan riset setelan motovlog.

Lapisan Android (Kotlin tipis untuk Camera2/UI) sedang dibangun; inti Rust
adalah sumber logika pemrosesan gambarnya.

## Menjalankan test

```bash
cd rust-core
cargo test
```

## Lisensi

MIT — lihat [LICENSE](LICENSE).
