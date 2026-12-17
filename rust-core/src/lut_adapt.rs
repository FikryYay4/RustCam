//! Adaptasi preset terhadap karakter LUT yang dipakai.
//! LUT dianalisis dulu (hangat/dingin, kontras, saturasi, lift hitam),
//! lalu preset digeser mengimbanginya supaya hasil tidak dobel hangat,
//! dobel kontras, atau dobel jenuh.

use crate::lut::Lut3d;
use crate::preset::ProSettings;

/// Karakter terukur sebuah LUT. Nilai netral: warmth 0, contrast 1,
/// saturation 1, black_lift 0.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LutCharacter {
    /// Geser R dikurangi B pada abu netral. Positif = LUT menghangatkan.
    pub warmth: f32,
    /// Kemiringan kurva luma di tengah. Di atas 1 = kontras naik.
    pub contrast: f32,
    /// Rasio kejenuhan warna keluar dibanding masuk.
    pub saturation: f32,
    /// Luma keluaran untuk hitam murni. Di atas 0 = hitam terangkat (faded).
    pub black_lift: f32,
}

fn luma(rgb: [f32; 3]) -> f32 {
    0.2126 * rgb[0] + 0.7152 * rgb[1] + 0.0722 * rgb[2]
}

fn chroma(rgb: [f32; 3]) -> f32 {
    let maks = rgb[0].max(rgb[1]).max(rgb[2]);
    let min = rgb[0].min(rgb[1]).min(rgb[2]);
    maks - min
}

/// Ukur karakter LUT dari titik-titik sampel.
pub fn analyze(lut: &Lut3d) -> LutCharacter {
    // Kehangatan dari abu di beberapa tingkat terang.
    let mut warmth = 0.0;
    let tingkat = [0.2f32, 0.35, 0.5, 0.65, 0.8];
    for g in tingkat {
        let out = lut.sample([g, g, g]);
        warmth += out[0] - out[2];
    }
    warmth /= tingkat.len() as f32;

    // Kontras dari kemiringan luma antara bayangan dan highlight.
    let gelap = luma(lut.sample([0.15, 0.15, 0.15]));
    let terang = luma(lut.sample([0.85, 0.85, 0.85]));
    let contrast = (terang - gelap) / 0.7;

    // Saturasi dari warna-warna jenuh sedang.
    let warna = [
        [0.8, 0.2, 0.2],
        [0.2, 0.8, 0.2],
        [0.2, 0.2, 0.8],
        [0.8, 0.8, 0.2],
        [0.2, 0.8, 0.8],
        [0.8, 0.2, 0.8],
    ];
    let mut rasio = 0.0;
    for w in warna {
        rasio += chroma(lut.sample(w)) / chroma(w);
    }
    let saturation = rasio / warna.len() as f32;

    let black_lift = luma(lut.sample([0.0, 0.0, 0.0]));

    LutCharacter {
        warmth,
        contrast,
        saturation,
        black_lift,
    }
}

/// Penyesuaian preset hasil analisis LUT.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LutAdaptation {
    /// Geser WB Kelvin preset. LUT hangat -> WB diturunkan (mendinginkan).
    pub wb_kelvin_shift: i32,
    /// Kompensasi EV. LUT kontras tinggi -> EV turun jaga highlight.
    pub ev_correction: f32,
    /// Intensitas LUT yang disarankan menggantikan bawaan preset.
    pub lut_intensity: f32,
    /// Saturasi tambahan -1..1. LUT sudah jenuh -> negatif (dikurangi).
    pub saturation_boost: f32,
}

/// Hitung penyesuaian dari karakter LUT dan intensitas bawaan preset.
pub fn adapt(character: LutCharacter, base_intensity: f32) -> LutAdaptation {
    // Setiap 0.1 geser R-B kira-kira setara 400K di mata.
    let wb_kelvin_shift = (-character.warmth * 4000.0).round().clamp(-800.0, 800.0) as i32;

    // Kontras di atas 1 mengancam highlight, di bawah 1 terasa datar.
    let ev_correction = (-(character.contrast - 1.0) * 0.8).clamp(-0.7, 0.7);

    // LUT yang sudah keras (kontras/saturasi tinggi) dipakai lebih tipis.
    let keras = (character.contrast.max(0.5) + character.saturation.max(0.5)) / 2.0;
    let lut_intensity = (base_intensity / keras).clamp(0.3, 0.9);

    // Imbangi kejenuhan LUT, tapi jangan berlebihan.
    let saturation_boost = ((1.0 - character.saturation) * 0.6).clamp(-0.5, 0.5);

    LutAdaptation {
        wb_kelvin_shift,
        ev_correction,
        lut_intensity,
        saturation_boost,
    }
}

/// Terapkan penyesuaian ke setelan preset yang sudah dihitung.
pub fn apply_to_settings(settings: ProSettings, adaptation: LutAdaptation) -> ProSettings {
    let mut hasil = settings;
    if let Some(kelvin) = hasil.wb_kelvin {
        hasil.wb_kelvin =
            Some((kelvin as i32 + adaptation.wb_kelvin_shift).clamp(2500, 9000) as u32);
    }
    hasil.lut_intensity = adaptation.lut_intensity;
    hasil.ev_compensation = adaptation.ev_correction;
    hasil.saturation_boost = adaptation.saturation_boost;
    hasil
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::preset::{resolve, LightCondition, PresetKind, SensorLimits};

    // Bikin teks .cube ukuran 9 dari fungsi warna, buat LUT sintetis.
    fn cube_dari(f: impl Fn([f32; 3]) -> [f32; 3]) -> Lut3d {
        let n = 9;
        let mut teks = format!("LUT_3D_SIZE {n}\n");
        for b in 0..n {
            for g in 0..n {
                for r in 0..n {
                    let masuk = [
                        r as f32 / (n - 1) as f32,
                        g as f32 / (n - 1) as f32,
                        b as f32 / (n - 1) as f32,
                    ];
                    let keluar = f(masuk);
                    teks.push_str(&format!(
                        "{:.5} {:.5} {:.5}\n",
                        keluar[0].clamp(0.0, 1.0),
                        keluar[1].clamp(0.0, 1.0),
                        keluar[2].clamp(0.0, 1.0)
                    ));
                }
            }
        }
        Lut3d::parse_cube(&teks).unwrap()
    }

    #[test]
    fn lut_identitas_netral() {
        let lut = cube_dari(|rgb| rgb);
        let c = analyze(&lut);
        assert!(c.warmth.abs() < 0.01, "warmth {}", c.warmth);
        assert!((c.contrast - 1.0).abs() < 0.02, "contrast {}", c.contrast);
        assert!(
            (c.saturation - 1.0).abs() < 0.02,
            "saturation {}",
            c.saturation
        );
        assert!(c.black_lift.abs() < 0.01);
        let a = adapt(c, 0.75);
        assert_eq!(a.wb_kelvin_shift, 0);
        assert!(a.ev_correction.abs() < 0.05);
        assert!((a.lut_intensity - 0.75).abs() < 0.05);
        assert!(a.saturation_boost.abs() < 0.05);
    }

    #[test]
    fn lut_hangat_wb_didinginkan() {
        // LUT menghangatkan: merah naik, biru turun.
        let lut = cube_dari(|rgb| [rgb[0] * 1.12, rgb[1], rgb[2] * 0.82]);
        let c = analyze(&lut);
        assert!(c.warmth > 0.05, "warmth {}", c.warmth);
        let a = adapt(c, 0.75);
        assert!(a.wb_kelvin_shift < -100, "shift {}", a.wb_kelvin_shift);
    }

    #[test]
    fn lut_dingin_wb_dihangatkan() {
        let lut = cube_dari(|rgb| [rgb[0] * 0.85, rgb[1], rgb[2] * 1.12]);
        let c = analyze(&lut);
        assert!(c.warmth < -0.05);
        assert!(adapt(c, 0.75).wb_kelvin_shift > 100);
    }

    #[test]
    fn lut_kontras_tinggi_intensitas_turun_ev_jaga_highlight() {
        let lut = cube_dari(|rgb| {
            [
                (rgb[0] - 0.5) * 1.45 + 0.5,
                (rgb[1] - 0.5) * 1.45 + 0.5,
                (rgb[2] - 0.5) * 1.45 + 0.5,
            ]
        });
        let c = analyze(&lut);
        assert!(c.contrast > 1.2, "contrast {}", c.contrast);
        let a = adapt(c, 0.75);
        assert!(a.lut_intensity < 0.65, "intensity {}", a.lut_intensity);
        assert!(a.ev_correction < -0.1, "ev {}", a.ev_correction);
    }

    #[test]
    fn lut_jenuh_saturasi_dikurangi_dan_sebaliknya() {
        let jenuh = cube_dari(|rgb| {
            let l = luma(rgb);
            [
                l + (rgb[0] - l) * 1.6,
                l + (rgb[1] - l) * 1.6,
                l + (rgb[2] - l) * 1.6,
            ]
        });
        let c = analyze(&jenuh);
        assert!(c.saturation > 1.2, "saturation {}", c.saturation);
        assert!(adapt(c, 0.75).saturation_boost < -0.1);

        let pudar = cube_dari(|rgb| {
            let l = luma(rgb);
            [
                l + (rgb[0] - l) * 0.5,
                l + (rgb[1] - l) * 0.5,
                l + (rgb[2] - l) * 0.5,
            ]
        });
        let c2 = analyze(&pudar);
        assert!(c2.saturation < 0.8);
        assert!(adapt(c2, 0.75).saturation_boost > 0.1);
    }

    #[test]
    fn lut_faded_black_lift_terdeteksi() {
        let lut = cube_dari(|rgb| {
            [
                rgb[0] * 0.85 + 0.12,
                rgb[1] * 0.85 + 0.12,
                rgb[2] * 0.85 + 0.12,
            ]
        });
        let c = analyze(&lut);
        assert!(c.black_lift > 0.08, "lift {}", c.black_lift);
        assert!(c.contrast < 1.0);
    }

    #[test]
    fn adaptasi_diterapkan_ke_preset_sore() {
        // LUT hangat dipakai di preset sore yang WB-nya sudah 6000:
        // kompensasi menurunkan WB supaya tidak dobel hangat.
        let lut = cube_dari(|rgb| [rgb[0] * 1.12, rgb[1], rgb[2] * 0.82]);
        let settings = resolve(
            PresetKind::SoreCinematicMotovlog,
            LightCondition { lux: 1000.0 },
            None,
            SensorLimits::default(),
        );
        let hasil = apply_to_settings(settings, adapt(analyze(&lut), settings.lut_intensity));
        assert!(hasil.wb_kelvin.unwrap() < 6000);
        assert!(hasil.lut_intensity <= settings.lut_intensity);
    }
}
