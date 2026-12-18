<p align="center">
  <img src="assets/logo.png" alt="Logo kepiting RustCam" width="200">
</p>

# RustCam

[![Latest release](https://img.shields.io/github/v/release/FikryYay4/RustCam?label=Latest&color=orange)](https://github.com/FikryYay4/RustCam/releases/latest)
[![Beta](https://img.shields.io/badge/status-beta-yellow)](https://github.com/FikryYay4/RustCam/releases/latest)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)
[![Android](https://img.shields.io/badge/Android-8.0%2B-green)](https://github.com/FikryYay4/RustCam/releases/latest)
[![Rust](https://img.shields.io/badge/Rust-core-orange)](rust-core/)
[![Kotlin](https://img.shields.io/badge/Kotlin-Android-purple)](#struktur)

> **Versi beta v0.5.6** — masih dalam pengembangan aktif. Unduh installer di
> [Releases](https://github.com/FikryYay4/RustCam/releases/latest).

Aplikasi kamera pro Android dengan inti pemrosesan gambar Rust: LUT .cube
terbakar ke foto dan video, lens correction koefisien pabrik, penghilang
chromatic aberration, preset pro satu sentuh (termasuk preset motovlog
pagi/siang/sore/malam), adaptasi preset terhadap karakter LUT, autofocus
tracking, filter warna/film, Night Stack, dan AI Enhance tertanam tanpa
unduh tambahan.

Terinspirasi alur kerja kamera sinematik dan motovlog: shutter angle 180°,
ISO/WB terkunci, monitoring zebra/peaking/histogram, dan hasil tajam tanpa
noise reduction berlebihan.

## Struktur

- `rust-core/` — inti Rust murni (tanpa dependensi eksternal), bisa diuji
  dengan `cargo test`. Modul: `lut`, `distortion`, `chromatic`, `sharpen`,
  `preset`, `lut_adapt`, `tracking`, `filters`.
- `docs/` — spesifikasi fitur, arsitektur Android (Camera2 + shader GPU),
  dan riset setelan motovlog.

## Menjalankan test

```bash
cd rust-core
cargo test
```

## Atribusi model

- NAFNet — MIT.
- MediaPipe Selfie Segmenter — Apache-2.0.

## Lisensi

MIT — lihat [LICENSE](LICENSE).
