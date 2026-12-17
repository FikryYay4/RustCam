// Cetak contoh angka preset motovlog pada cahaya khasnya,
// plus adaptasi terhadap satu file .cube asli bila path diberikan.
use rust_core::lut::Lut3d;
use rust_core::lut_adapt::{adapt, analyze, apply_to_settings};
use rust_core::preset::{resolve_ex, LightCondition, PresetKind, SensorLimits};

fn cetak(nama: &str, kind: PresetKind, lux: f32, moving: bool) {
    let p = resolve_ex(
        kind,
        LightCondition { lux },
        None,
        SensorLimits::default(),
        moving,
    );
    println!(
        "{nama} ({lux} lux{}): fps {} ISO {} shutter 1/{:.0} WB {:?}K LUT {:.2} {}Mbps ND {} ({:.1} stop) burst {} err {:+.2}EV",
        if moving { "" } else { ", berhenti" },
        p.fps,
        p.iso,
        1e9 / p.shutter_ns as f32,
        p.wb_kelvin,
        p.lut_intensity,
        p.bitrate_mbps,
        if p.nd_recommended { "perlu" } else { "tidak" },
        p.nd_stops,
        p.burst_frames,
        p.exposure_error_ev,
    );
}

fn main() {
    cetak(
        "CinematicMotovlog",
        PresetKind::CinematicMotovlog,
        1000.0,
        true,
    );
    cetak(
        "NightCinematicMotovlog",
        PresetKind::NightCinematicMotovlog,
        50.0,
        true,
    );
    cetak(
        "NightCinematicMotovlog",
        PresetKind::NightCinematicMotovlog,
        5.0,
        false,
    );
    cetak(
        "SoreCinematicMotovlog",
        PresetKind::SoreCinematicMotovlog,
        1000.0,
        true,
    );
    cetak("SiangMotovlog", PresetKind::SiangMotovlog, 50_000.0, true);
    cetak("PagiMotovlog", PresetKind::PagiMotovlog, 800.0, true);

    if let Some(path) = std::env::args().nth(1) {
        let teks = std::fs::read_to_string(&path).expect("file .cube tidak terbaca");
        let lut = Lut3d::parse_cube(&teks).expect("file .cube tidak valid");
        let karakter = analyze(&lut);
        println!(
            "\nLUT {path}: warmth {:+.3} contrast {:.2} saturation {:.2} black_lift {:.3}",
            karakter.warmth, karakter.contrast, karakter.saturation, karakter.black_lift
        );
        let settings = resolve_ex(
            PresetKind::SoreCinematicMotovlog,
            LightCondition { lux: 1000.0 },
            None,
            SensorLimits::default(),
            true,
        );
        let adaptasi = adapt(karakter, settings.lut_intensity);
        let hasil = apply_to_settings(settings, adaptasi);
        println!(
            "Preset sore + LUT ini: WB {}K -> {:?}K, intensitas {:.2} -> {:.2}, EV {:+.2}, saturasi {:+.2}",
            settings.wb_kelvin.unwrap(),
            hasil.wb_kelvin,
            settings.lut_intensity,
            hasil.lut_intensity,
            hasil.ev_compensation,
            hasil.saturation_boost,
        );
    }
}
