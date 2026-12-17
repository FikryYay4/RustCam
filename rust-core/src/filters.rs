//! Filter warna dan finishing untuk buffer RGBA 8-bit, konsisten dengan
//! modul sharpen. Semua parameter netral di angka 0, jadi filter yang
//! tidak dipakai tidak mengubah gambar sama sekali.
//!
//! Urutan pipeline yang disarankan dari sensor sampai hasil akhir:
//! 1. Lens correction + koreksi chromatic aberration, karena ini soal
//!    geometri sampling, harus sebelum warna diutak-atik.
//! 2. Exposure, temperatur, tint, highlights, shadows, dehaze. Ini
//!    perbaikan dasar supaya gambar masuk LUT dalam keadaan sehat.
//! 3. LUT .cube dengan intensitasnya.
//! 4. Kontras, saturasi, vibrance, split tone. Sentuhan warna setelah
//!    LUT, secukupnya saja supaya look LUT tidak rusak.
//! 5. Clarity, lalu sharpen. Clarity dulu karena radiusnya lebih besar,
//!    sharpen terakhir untuk detail halus.
//! 6. Halation, fade, vignette, grain. Efek film paling akhir, supaya
//!    grain tidak ikut ditajamkan dan vignette tidak diangkat exposure.
//!
//! Fungsi `terapkan_penyesuaian` menjalankan langkah 2 dan 4 sekaligus
//! untuk kemudahan; kalau mau persis urutan di atas dengan LUT di
//! tengah, panggil dua kali dengan parameter yang dipisah.

/// Penyesuaian warna dasar. Semua 0 berarti netral.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Penyesuaian {
    /// Exposure dalam EV, misalnya 1.0 berarti dua kali lebih terang.
    pub exposure_ev: f32,
    /// Kontras -1..1. Negatif memudarkan, positif mengeraskan.
    pub kontras: f32,
    /// Saturasi -1..2. -1 jadi hitam putih, 0 netral.
    pub saturasi: f32,
    /// Vibrance -1..1, seperti saturasi tapi warna yang sudah jenuh
    /// tidak didorong lagi, jadi kulit tidak gampang oranye.
    pub vibrance: f32,
    /// Temperatur -1..1. Positif lebih hangat, negatif lebih dingin.
    pub temperatur: f32,
    /// Tint -1..1. Positif ke magenta, negatif ke hijau.
    pub tint: f32,
    /// Highlights -1..1. Negatif menarik turun area terang.
    pub highlights: f32,
    /// Shadows -1..1. Positif mengangkat area gelap.
    pub shadows: f32,
    /// Dehaze 0..1, mengurangi kabut tipis dengan menggeser titik hitam
    /// dan menambah saturasi. Ini pendekatan sederhana, bukan dark
    /// channel prior yang berat.
    pub dehaze: f32,
    /// Clarity -1..1, kontras lokal radius sedang, terasa di tekstur.
    pub clarity: f32,
    /// Warna split tone untuk bayangan, RGB 0..1.
    pub bayangan_warna: [f32; 3],
    /// Warna split tone untuk area terang, RGB 0..1.
    pub terang_warna: [f32; 3],
    /// Kekuatan split tone 0..1, 0 berarti mati.
    pub split_kekuatan: f32,
}

impl Default for Penyesuaian {
    fn default() -> Self {
        Self {
            exposure_ev: 0.0,
            kontras: 0.0,
            saturasi: 0.0,
            vibrance: 0.0,
            temperatur: 0.0,
            tint: 0.0,
            highlights: 0.0,
            shadows: 0.0,
            dehaze: 0.0,
            clarity: 0.0,
            bayangan_warna: [0.0, 0.0, 0.0],
            terang_warna: [1.0, 1.0, 1.0],
            split_kekuatan: 0.0,
        }
    }
}

/// Efek film yang diterapkan di akhir pipeline.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EfekFilm {
    /// Grain 0..1, bintik acak monokrom khas film.
    pub grain: f32,
    /// Seed grain, seed sama menghasilkan pola yang sama persis.
    /// Untuk video, ganti seed tiap frame supaya grainnya hidup.
    pub grain_seed: u32,
    /// Vignette 0..1, menggelapkan sudut gambar.
    pub vignette: f32,
    /// Halation 0..1, pendaran merah-oranye di sekitar area terang.
    pub halation: f32,
    /// Fade 0..1, mengangkat titik hitam jadi abu lembut khas film lama.
    pub fade: f32,
}

impl Default for EfekFilm {
    fn default() -> Self {
        Self {
            grain: 0.0,
            grain_seed: 1,
            vignette: 0.0,
            halation: 0.0,
            fade: 0.0,
        }
    }
}

fn jepit(v: f32) -> f32 {
    v.clamp(0.0, 1.0)
}

fn luma(r: f32, g: f32, b: f32) -> f32 {
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

/// Terapkan penyesuaian warna ke seluruh buffer RGBA di tempat.
/// Kanal alpha tidak diubah. Buffer yang ukurannya tidak cocok
/// dengan width*height*4 dibiarkan saja.
pub fn terapkan_penyesuaian(pixels: &mut [u8], width: usize, height: usize, p: &Penyesuaian) {
    if pixels.len() != width * height * 4 {
        return;
    }
    if *p == Penyesuaian::default() {
        return;
    }
    for px in pixels.chunks_exact_mut(4) {
        let mut r = px[0] as f32 / 255.0;
        let mut g = px[1] as f32 / 255.0;
        let mut b = px[2] as f32 / 255.0;

        // exposure
        if p.exposure_ev != 0.0 {
            let k = 2f32.powf(p.exposure_ev);
            r *= k;
            g *= k;
            b *= k;
        }

        // temperatur dan tint, geser keseimbangan kanal pelan-pelan
        if p.temperatur != 0.0 {
            r *= 1.0 + 0.20 * p.temperatur;
            b *= 1.0 - 0.20 * p.temperatur;
        }
        if p.tint != 0.0 {
            r *= 1.0 + 0.10 * p.tint;
            g *= 1.0 - 0.10 * p.tint;
            b *= 1.0 + 0.10 * p.tint;
        }

        // highlights dan shadows, bobotnya mengikuti terang gambar
        if p.highlights != 0.0 || p.shadows != 0.0 {
            let l = jepit(luma(r, g, b));
            let geser = p.shadows * 0.5 * (1.0 - l) * (1.0 - l) + p.highlights * 0.5 * l * l;
            r += geser;
            g += geser;
            b += geser;
        }

        // dehaze sederhana, titik hitam digeser dan warna ditegaskan
        if p.dehaze != 0.0 {
            let kabut = 0.25 * p.dehaze.clamp(0.0, 1.0);
            r = (r - kabut) / (1.0 - kabut);
            g = (g - kabut) / (1.0 - kabut);
            b = (b - kabut) / (1.0 - kabut);
        }

        // kontras di sekitar abu tengah
        if p.kontras != 0.0 {
            let k = 1.0 + p.kontras.clamp(-1.0, 1.0);
            r = (r - 0.5) * k + 0.5;
            g = (g - 0.5) * k + 0.5;
            b = (b - 0.5) * k + 0.5;
        }

        // saturasi dan vibrance
        if p.saturasi != 0.0 || p.vibrance != 0.0 || p.dehaze != 0.0 {
            let l = luma(r, g, b);
            let jenuh = r.max(g).max(b) - r.min(g).min(b);
            let mut k = 1.0 + p.saturasi;
            k += p.vibrance * (1.0 - jepit(jenuh));
            // dehaze memperkuat saturasi yang ada, bukan menghidupkan
            // warna lagi kalau saturasi memang dimatikan
            k *= 1.0 + 0.3 * p.dehaze.clamp(0.0, 1.0);
            r = l + (r - l) * k;
            g = l + (g - l) * k;
            b = l + (b - l) * k;
        }

        // split tone, bayangan dan area terang diberi warna sendiri
        if p.split_kekuatan != 0.0 {
            let l = jepit(luma(r, g, b));
            let s = p.split_kekuatan.clamp(0.0, 1.0);
            for (i, v) in [&mut r, &mut g, &mut b].into_iter().enumerate() {
                let target = p.bayangan_warna[i] * (1.0 - l) + p.terang_warna[i] * l;
                *v += (target - *v) * s * 0.35;
            }
        }

        px[0] = (jepit(r) * 255.0).round() as u8;
        px[1] = (jepit(g) * 255.0).round() as u8;
        px[2] = (jepit(b) * 255.0).round() as u8;
    }

    if p.clarity != 0.0 {
        terapkan_clarity(pixels, width, height, p.clarity);
    }
}

/// Clarity itu unsharp mask radius lebih besar yang hanya bekerja
/// kuat di nada tengah, jadi tekstur terasa tanpa halo di tepi keras.
fn terapkan_clarity(pixels: &mut [u8], width: usize, height: usize, amount: f32) {
    if width < 5 || height < 5 {
        return;
    }
    let asli = pixels.to_vec();
    let radius = 2i32;
    for y in 0..height {
        for x in 0..width {
            let idx = (y * width + x) * 4;
            let l = luma(
                asli[idx] as f32 / 255.0,
                asli[idx + 1] as f32 / 255.0,
                asli[idx + 2] as f32 / 255.0,
            );
            // bobot nada tengah, nol di hitam dan putih pekat
            let bobot = 1.0 - (2.0 * l - 1.0).abs();
            for c in 0..3 {
                let mut jumlah = 0u32;
                let mut n = 0u32;
                for dy in -radius..=radius {
                    for dx in -radius..=radius {
                        let nx = (x as i32 + dx).clamp(0, width as i32 - 1) as usize;
                        let ny = (y as i32 + dy).clamp(0, height as i32 - 1) as usize;
                        jumlah += asli[(ny * width + nx) * 4 + c] as u32;
                        n += 1;
                    }
                }
                let buram = jumlah as f32 / n as f32;
                let nilai = asli[idx + c] as f32;
                let hasil = nilai + (nilai - buram) * amount.clamp(-1.0, 1.0) * bobot;
                pixels[idx + c] = hasil.round().clamp(0.0, 255.0) as u8;
            }
        }
    }
}

/// Terapkan efek film ke seluruh buffer RGBA di tempat.
/// Urutannya halation, fade, vignette, grain paling akhir.
pub fn terapkan_efek_film(pixels: &mut [u8], width: usize, height: usize, e: &EfekFilm) {
    if pixels.len() != width * height * 4 || width == 0 || height == 0 {
        return;
    }
    if e.halation != 0.0 {
        terapkan_halation(pixels, width, height, e.halation);
    }
    if e.fade != 0.0 {
        let angkat = 0.18 * e.fade.clamp(0.0, 1.0);
        for px in pixels.chunks_exact_mut(4) {
            for c in 0..3 {
                let v = px[c] as f32 / 255.0;
                px[c] = (jepit(v * (1.0 - angkat) + angkat) * 255.0).round() as u8;
            }
        }
    }
    if e.vignette != 0.0 {
        let kuat = e.vignette.clamp(0.0, 1.0);
        for y in 0..height {
            for x in 0..width {
                // jarak dari tengah, 0 di tengah dan sekitar 1 di sudut
                let dx = (x as f32 / width as f32 - 0.5) * 2.0;
                let dy = (y as f32 / height as f32 - 0.5) * 2.0;
                let jarak = ((dx * dx + dy * dy) / 2.0).sqrt();
                let t = ((jarak - 0.45) / 0.55).clamp(0.0, 1.0);
                let gelap = 1.0 - kuat * 0.75 * t * t;
                let idx = (y * width + x) * 4;
                for c in 0..3 {
                    pixels[idx + c] = (pixels[idx + c] as f32 * gelap).round() as u8;
                }
            }
        }
    }
    if e.grain != 0.0 {
        let kuat = e.grain.clamp(0.0, 1.0);
        for (i, px) in pixels.chunks_exact_mut(4).enumerate() {
            // acak deterministik dari posisi piksel dan seed
            let mut s = e.grain_seed ^ (i as u32).wrapping_mul(0x9E37_79B9);
            s ^= s << 13;
            s ^= s >> 17;
            s ^= s << 5;
            let acak = (s >> 8) as f32 / 16_777_215.0 - 0.5;
            let l = luma(
                px[0] as f32 / 255.0,
                px[1] as f32 / 255.0,
                px[2] as f32 / 255.0,
            );
            // grain paling terasa di nada tengah, seperti film asli
            let bobot = 1.0 - (2.0 * l - 1.0).abs() * 0.6;
            let geser = acak * kuat * 0.35 * bobot * 255.0;
            for c in 0..3 {
                px[c] = (px[c] as f32 + geser).round().clamp(0.0, 255.0) as u8;
            }
        }
    }
}

/// Halation sederhana: area sangat terang diburamkan, diberi warna
/// merah-oranye, lalu ditambahkan kembali sebagai pendaran.
fn terapkan_halation(pixels: &mut [u8], width: usize, height: usize, amount: f32) {
    if width < 5 || height < 5 {
        return;
    }
    // ambil hanya bagian di atas ambang terang
    let mut terang = vec![0f32; width * height];
    for i in 0..width * height {
        let l = luma(
            pixels[i * 4] as f32 / 255.0,
            pixels[i * 4 + 1] as f32 / 255.0,
            pixels[i * 4 + 2] as f32 / 255.0,
        );
        terang[i] = ((l - 0.7) / 0.3).clamp(0.0, 1.0);
    }
    // blur kotak dua kali supaya pendarannya lembut
    for _ in 0..2 {
        let sumber = terang.clone();
        for y in 0..height {
            for x in 0..width {
                let mut jumlah = 0f32;
                let mut n = 0f32;
                for dy in -2i32..=2 {
                    for dx in -2i32..=2 {
                        let nx = (x as i32 + dx).clamp(0, width as i32 - 1) as usize;
                        let ny = (y as i32 + dy).clamp(0, height as i32 - 1) as usize;
                        jumlah += sumber[ny * width + nx];
                        n += 1.0;
                    }
                }
                terang[y * width + x] = jumlah / n;
            }
        }
    }
    let kuat = amount.clamp(0.0, 1.0);
    // warna pendaran merah-oranye khas halation film
    let warna = [1.0f32, 0.35, 0.12];
    for i in 0..width * height {
        for c in 0..3 {
            let v = pixels[i * 4 + c] as f32 / 255.0;
            let hasil = v + terang[i] * warna[c] * kuat * 0.6;
            pixels[i * 4 + c] = (jepit(hasil) * 255.0).round() as u8;
        }
    }
}

/// Preset filter siap pakai, isinya parameter bukan LUT, jadi bisa
/// ditumpuk di atas LUT apa pun atau dipakai sendiri.
pub struct PresetFilter {
    pub nama: &'static str,
    pub penyesuaian: Penyesuaian,
    pub efek: EfekFilm,
}

pub fn preset_film_hangat() -> PresetFilter {
    PresetFilter {
        nama: "Film Hangat",
        penyesuaian: Penyesuaian {
            temperatur: 0.45,
            kontras: 0.08,
            saturasi: 0.10,
            vibrance: 0.15,
            highlights: -0.25,
            shadows: 0.20,
            ..Default::default()
        },
        efek: EfekFilm {
            grain: 0.35,
            vignette: 0.30,
            halation: 0.40,
            fade: 0.25,
            ..Default::default()
        },
    }
}

pub fn preset_teal_orange() -> PresetFilter {
    PresetFilter {
        nama: "Teal Orange",
        penyesuaian: Penyesuaian {
            kontras: 0.22,
            saturasi: 0.18,
            vibrance: 0.20,
            highlights: -0.15,
            shadows: 0.10,
            clarity: 0.20,
            // bayangan ke teal, area terang ke oranye
            bayangan_warna: [0.05, 0.35, 0.40],
            terang_warna: [1.0, 0.65, 0.35],
            split_kekuatan: 0.55,
            ..Default::default()
        },
        efek: EfekFilm {
            vignette: 0.35,
            ..Default::default()
        },
    }
}

pub fn preset_moody_hijau() -> PresetFilter {
    PresetFilter {
        nama: "Moody Hijau",
        penyesuaian: Penyesuaian {
            exposure_ev: -0.25,
            kontras: 0.18,
            saturasi: -0.15,
            tint: -0.35,
            highlights: -0.35,
            shadows: -0.10,
            clarity: 0.15,
            bayangan_warna: [0.05, 0.22, 0.12],
            terang_warna: [0.75, 0.85, 0.65],
            split_kekuatan: 0.45,
            ..Default::default()
        },
        efek: EfekFilm {
            grain: 0.25,
            vignette: 0.50,
            fade: 0.15,
            ..Default::default()
        },
    }
}

pub fn preset_hitam_putih_kontras() -> PresetFilter {
    PresetFilter {
        nama: "Hitam Putih Kontras",
        penyesuaian: Penyesuaian {
            kontras: 0.35,
            saturasi: -1.0,
            highlights: -0.20,
            shadows: -0.15,
            clarity: 0.35,
            dehaze: 0.20,
            ..Default::default()
        },
        efek: EfekFilm {
            grain: 0.40,
            vignette: 0.45,
            ..Default::default()
        },
    }
}

pub fn preset_pastel_lembut() -> PresetFilter {
    PresetFilter {
        nama: "Pastel Lembut",
        penyesuaian: Penyesuaian {
            exposure_ev: 0.20,
            kontras: -0.18,
            saturasi: -0.20,
            vibrance: 0.10,
            temperatur: 0.15,
            highlights: -0.30,
            shadows: 0.35,
            ..Default::default()
        },
        efek: EfekFilm {
            fade: 0.45,
            vignette: 0.15,
            ..Default::default()
        },
    }
}

/// Semua preset filter yang tersedia, untuk ditampilkan di UI.
pub fn semua_preset_filter() -> Vec<PresetFilter> {
    vec![
        preset_film_hangat(),
        preset_teal_orange(),
        preset_moody_hijau(),
        preset_hitam_putih_kontras(),
        preset_pastel_lembut(),
    ]
}

/// Jalan pintas menerapkan satu preset filter penuh ke buffer.
pub fn terapkan_preset_filter(
    pixels: &mut [u8],
    width: usize,
    height: usize,
    preset: &PresetFilter,
) {
    terapkan_penyesuaian(pixels, width, height, &preset.penyesuaian);
    terapkan_efek_film(pixels, width, height, &preset.efek);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gambar(w: usize, h: usize, rgb: [u8; 3]) -> Vec<u8> {
        let mut v = Vec::new();
        for _ in 0..w * h {
            v.extend_from_slice(&[rgb[0], rgb[1], rgb[2], 255]);
        }
        v
    }

    #[test]
    fn netral_tidak_mengubah() {
        let mut px = gambar(4, 4, [90, 140, 200]);
        let sebelum = px.clone();
        terapkan_penyesuaian(&mut px, 4, 4, &Penyesuaian::default());
        terapkan_efek_film(&mut px, 4, 4, &EfekFilm::default());
        assert_eq!(px, sebelum);
    }

    #[test]
    fn exposure_naik_lebih_terang_turun_lebih_gelap() {
        let mut naik = gambar(2, 2, [100, 100, 100]);
        terapkan_penyesuaian(
            &mut naik,
            2,
            2,
            &Penyesuaian {
                exposure_ev: 1.0,
                ..Default::default()
            },
        );
        assert!(naik[0] > 180);
        let mut turun = gambar(2, 2, [100, 100, 100]);
        terapkan_penyesuaian(
            &mut turun,
            2,
            2,
            &Penyesuaian {
                exposure_ev: -1.0,
                ..Default::default()
            },
        );
        assert!(turun[0] < 60);
    }

    #[test]
    fn kontras_menjauhkan_dari_tengah() {
        let mut px = gambar(2, 1, [180, 180, 180]);
        px[4] = 70;
        px[5] = 70;
        px[6] = 70;
        terapkan_penyesuaian(
            &mut px,
            2,
            1,
            &Penyesuaian {
                kontras: 0.5,
                ..Default::default()
            },
        );
        assert!(px[0] > 180);
        assert!(px[4] < 70);
    }

    #[test]
    fn saturasi_minus_satu_jadi_hitam_putih() {
        let mut px = gambar(2, 2, [200, 60, 40]);
        terapkan_penyesuaian(
            &mut px,
            2,
            2,
            &Penyesuaian {
                saturasi: -1.0,
                ..Default::default()
            },
        );
        assert_eq!(px[0], px[1]);
        assert_eq!(px[1], px[2]);
    }

    #[test]
    fn vibrance_menaikkan_warna_pucat() {
        let mut px = gambar(2, 2, [150, 120, 110]);
        terapkan_penyesuaian(
            &mut px,
            2,
            2,
            &Penyesuaian {
                vibrance: 1.0,
                ..Default::default()
            },
        );
        assert!(px[0] - px[2] > 40);
    }

    #[test]
    fn temperatur_hangat_menaikkan_merah_menurunkan_biru() {
        let mut px = gambar(2, 2, [120, 120, 120]);
        terapkan_penyesuaian(
            &mut px,
            2,
            2,
            &Penyesuaian {
                temperatur: 1.0,
                ..Default::default()
            },
        );
        assert!(px[0] > 120);
        assert!(px[2] < 120);
    }

    #[test]
    fn tint_magenta_menurunkan_hijau() {
        let mut px = gambar(2, 2, [120, 120, 120]);
        terapkan_penyesuaian(
            &mut px,
            2,
            2,
            &Penyesuaian {
                tint: 1.0,
                ..Default::default()
            },
        );
        assert!(px[1] < 120);
        assert!(px[0] > 120);
    }

    #[test]
    fn shadows_mengangkat_gelap_highlights_menarik_terang() {
        let mut gelap = gambar(2, 2, [30, 30, 30]);
        terapkan_penyesuaian(
            &mut gelap,
            2,
            2,
            &Penyesuaian {
                shadows: 1.0,
                ..Default::default()
            },
        );
        assert!(gelap[0] > 30);
        let mut terang = gambar(2, 2, [230, 230, 230]);
        terapkan_penyesuaian(
            &mut terang,
            2,
            2,
            &Penyesuaian {
                highlights: -1.0,
                ..Default::default()
            },
        );
        assert!(terang[0] < 230);
    }

    #[test]
    fn dehaze_menggelapkan_titik_hitam_berkabut() {
        // gambar berkabut, hitamnya tidak pernah benar-benar hitam
        let mut px = gambar(2, 2, [90, 100, 110]);
        terapkan_penyesuaian(
            &mut px,
            2,
            2,
            &Penyesuaian {
                dehaze: 1.0,
                ..Default::default()
            },
        );
        assert!(px[0] < 90);
    }

    #[test]
    fn clarity_menegaskan_tekstur_nada_tengah() {
        let mut px = gambar(7, 7, [128, 128, 128]);
        let tengah = (3 * 7 + 3) * 4;
        px[tengah] = 160;
        px[tengah + 1] = 160;
        px[tengah + 2] = 160;
        terapkan_penyesuaian(
            &mut px,
            7,
            7,
            &Penyesuaian {
                clarity: 1.0,
                ..Default::default()
            },
        );
        assert!(px[tengah] > 160);
    }

    #[test]
    fn split_tone_memberi_warna_bayangan() {
        let mut px = gambar(2, 2, [40, 40, 40]);
        terapkan_penyesuaian(
            &mut px,
            2,
            2,
            &Penyesuaian {
                bayangan_warna: [0.0, 0.4, 0.45],
                terang_warna: [1.0, 0.6, 0.3],
                split_kekuatan: 1.0,
                ..Default::default()
            },
        );
        // bayangan gelap harus condong teal, biru dan hijau di atas merah
        assert!(px[2] > px[0]);
        assert!(px[1] > px[0]);
    }

    #[test]
    fn grain_deterministik_dengan_seed_sama() {
        let mut a = gambar(8, 8, [128, 128, 128]);
        let mut b = a.clone();
        let e = EfekFilm {
            grain: 0.8,
            grain_seed: 42,
            ..Default::default()
        };
        terapkan_efek_film(&mut a, 8, 8, &e);
        terapkan_efek_film(&mut b, 8, 8, &e);
        assert_eq!(a, b);
        // dan memang berubah dari aslinya
        assert!(a
            .iter()
            .zip(gambar(8, 8, [128, 128, 128]))
            .any(|(x, y)| *x != y));
        // alpha tetap
        assert!(a.chunks_exact(4).all(|px| px[3] == 255));
    }

    #[test]
    fn grain_seed_beda_pola_beda() {
        let mut a = gambar(8, 8, [128, 128, 128]);
        let mut b = a.clone();
        terapkan_efek_film(
            &mut a,
            8,
            8,
            &EfekFilm {
                grain: 0.8,
                grain_seed: 1,
                ..Default::default()
            },
        );
        terapkan_efek_film(
            &mut b,
            8,
            8,
            &EfekFilm {
                grain: 0.8,
                grain_seed: 2,
                ..Default::default()
            },
        );
        assert_ne!(a, b);
    }

    #[test]
    fn vignette_menggelapkan_sudut_bukan_tengah() {
        let mut px = gambar(21, 21, [180, 180, 180]);
        terapkan_efek_film(
            &mut px,
            21,
            21,
            &EfekFilm {
                vignette: 1.0,
                ..Default::default()
            },
        );
        let sudut = px[0];
        let tengah = px[(10 * 21 + 10) * 4];
        assert!(sudut < 120);
        assert_eq!(tengah, 180);
    }

    #[test]
    fn halation_memberi_pendaran_merah_di_sekitar_terang() {
        let mut px = gambar(15, 15, [60, 60, 60]);
        let tengah = (7 * 15 + 7) * 4;
        px[tengah] = 255;
        px[tengah + 1] = 255;
        px[tengah + 2] = 255;
        terapkan_efek_film(
            &mut px,
            15,
            15,
            &EfekFilm {
                halation: 1.0,
                ..Default::default()
            },
        );
        // piksel tetangga titik terang harus kemerahan
        let tetangga = (7 * 15 + 9) * 4;
        assert!(px[tetangga] > px[tetangga + 2]);
        assert!(px[tetangga] > 60);
    }

    #[test]
    fn fade_mengangkat_titik_hitam() {
        let mut px = gambar(2, 2, [0, 0, 0]);
        terapkan_efek_film(
            &mut px,
            2,
            2,
            &EfekFilm {
                fade: 1.0,
                ..Default::default()
            },
        );
        assert!(px[0] > 20);
    }

    #[test]
    fn preset_semua_berjalan_dan_hitam_putih_benar() {
        for preset in semua_preset_filter() {
            let mut px = gambar(9, 9, [170, 110, 70]);
            terapkan_preset_filter(&mut px, 9, 9, &preset);
            assert!(px.chunks_exact(4).all(|p| p[3] == 255), "{}", preset.nama);
        }
        let mut px = gambar(9, 9, [200, 80, 40]);
        terapkan_preset_filter(&mut px, 9, 9, &preset_hitam_putih_kontras());
        // sesudah grain pun tetap abu, karena grainnya monokrom
        assert!(px.chunks_exact(4).all(|p| p[0] == p[1] && p[1] == p[2]));
    }

    #[test]
    fn ukuran_buffer_salah_dibiarkan() {
        let mut px = vec![10u8; 10];
        terapkan_penyesuaian(
            &mut px,
            4,
            4,
            &Penyesuaian {
                exposure_ev: 1.0,
                ..Default::default()
            },
        );
        terapkan_efek_film(
            &mut px,
            4,
            4,
            &EfekFilm {
                grain: 1.0,
                ..Default::default()
            },
        );
        assert_eq!(px, vec![10u8; 10]);
    }
}
