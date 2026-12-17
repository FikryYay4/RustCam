//! Preset pro satu sentuh: pencet "Cinematic", semua setelan langsung jadi.
//! Logika murni: preset + kondisi cahaya + batas sensor -> setelan konkret.
//! Sisi Android tinggal menerapkan hasilnya ke Camera2.

/// Jenis preset yang bisa dipilih pengguna.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PresetKind {
    Cinematic,
    Night,
    Sport,
    Portrait,
    Vlog,
    // Preset motovlog: kamera di motor, getaran dan jalan jadi pertimbangan.
    CinematicMotovlog,
    NightCinematicMotovlog,
    SoreCinematicMotovlog,
    SiangMotovlog,
    PagiMotovlog,
}

/// Mode fokus yang diminta preset.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FocusMode {
    /// Manual, siap rack focus antar preset titik.
    ManualRack,
    /// AF wajah biasa.
    AutoFace,
    /// AF mata (prioritas tertinggi di tracking).
    AutoEye,
    /// Tracking agresif untuk subjek bergerak cepat.
    TrackingAggressive,
    /// AF wajah dengan kunci subjek untuk vlog.
    FaceLock,
    /// AF jalan/subjek di depan untuk motovlog, tracking tetap jalan.
    AutoRoad,
}

/// Tingkat stabilisasi yang diminta preset.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stabilization {
    Off,
    Standard,
    /// Halus ala gimbal untuk gerakan sinematik.
    Smooth,
    /// Paling kuat untuk jalan sambil ngomong.
    Strong,
}

/// Batas aman sensor dari Camera2 (SENSOR_INFO_SENSITIVITY_RANGE dll).
#[derive(Debug, Clone, Copy)]
pub struct SensorLimits {
    pub iso_min: u32,
    pub iso_max: u32,
    pub shutter_min_ns: u64,
    pub shutter_max_ns: u64,
    /// Aperture tetap lensa HP, misal 1.8.
    pub aperture_f: f32,
}

impl Default for SensorLimits {
    fn default() -> Self {
        Self {
            iso_min: 50,
            iso_max: 6400,
            shutter_min_ns: 100_000,       // 1/10000
            shutter_max_ns: 2_000_000_000, // 2 detik
            aperture_f: 1.8,
        }
    }
}

/// Kondisi cahaya perkiraan dari metering/AE, dalam lux.
#[derive(Debug, Clone, Copy)]
pub struct LightCondition {
    pub lux: f32,
}

impl LightCondition {
    /// EV pada ISO 100 dari lux: EV = log2(lux / 2.5).
    pub fn ev100(&self) -> f32 {
        (self.lux.max(0.01) / 2.5).log2()
    }
}

/// Setelan konkret hasil preset, siap diterapkan.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ProSettings {
    pub preset: PresetKind,
    pub fps: u32,
    pub iso: u32,
    pub shutter_ns: u64,
    /// Sudut shutter kalau preset menguncinya (180 untuk sinematik).
    pub shutter_angle_deg: Option<f32>,
    /// None berarti WB auto lalu dikunci saat rekam mulai.
    pub wb_kelvin: Option<u32>,
    pub focus_mode: FocusMode,
    pub lut_intensity: f32,
    pub bitrate_mbps: u32,
    pub stabilization: Stabilization,
    /// Jumlah frame burst untuk stacking, 1 berarti foto tunggal.
    pub burst_frames: u32,
    pub lens_correction: bool,
    pub ca_removal: bool,
    /// Selisih EV dari target kalau batas sensor/preset mentok.
    /// Positif berarti hasil akan lebih gelap dari target.
    pub exposure_error_ev: f32,
    /// True kalau terlalu terang untuk shutter preset (mis. sudut 180
    /// di siang hari) sehingga filter ND disarankan.
    pub nd_recommended: bool,
    /// Kekuatan ND yang disarankan dalam stop, 0 kalau tidak perlu.
    pub nd_stops: f32,
    /// Kunci horizon tetap level walau motor miring.
    pub horizon_lock: bool,
    /// Kompensasi EV tambahan, mis. dari adaptasi LUT. 0 = tidak ada.
    pub ev_compensation: f32,
    /// Penyesuaian saturasi tambahan -1..1, mis. dari adaptasi LUT.
    pub saturation_boost: f32,
}

// Parameter dalam tiap preset, dipisah biar gampang diubah.
struct PresetSpec {
    fps_default: u32,
    shutter_angle_deg: Option<f32>,
    // Rentang shutter yang boleh digeser saat ISO mentok (detik).
    shutter_fastest_s: f32,
    shutter_slowest_s: f32,
    iso_cap: u32,
    wb_kelvin: Option<u32>,
    focus_mode: FocusMode,
    lut_intensity: f32,
    bitrate_mbps: u32,
    stabilization: Stabilization,
    burst_frames: u32,
    // Shutter terkunci persis di sudutnya mengikuti fps (tidak boleh digeser).
    lock_angle: bool,
    horizon_lock: bool,
}

fn spec(kind: PresetKind) -> PresetSpec {
    match kind {
        PresetKind::Cinematic => PresetSpec {
            fps_default: 24,
            shutter_angle_deg: Some(180.0),
            shutter_fastest_s: 1.0 / 48.0,
            shutter_slowest_s: 1.0 / 48.0, // terkunci sudut 180
            iso_cap: 800,
            wb_kelvin: Some(5600),
            focus_mode: FocusMode::ManualRack,
            lut_intensity: 0.75,
            bitrate_mbps: 100,
            stabilization: Stabilization::Smooth,
            burst_frames: 1,
            lock_angle: true,
            horizon_lock: false,
        },
        PresetKind::Night => PresetSpec {
            fps_default: 30,
            shutter_angle_deg: None,
            shutter_fastest_s: 1.0 / 30.0,
            shutter_slowest_s: 1.0 / 4.0,
            iso_cap: 3200,
            wb_kelvin: Some(4000),
            focus_mode: FocusMode::AutoFace,
            lut_intensity: 0.5,
            bitrate_mbps: 80,
            stabilization: Stabilization::Standard,
            burst_frames: 8, // stacking ala Night Sight
            lock_angle: false,
            horizon_lock: false,
        },
        PresetKind::Sport => PresetSpec {
            fps_default: 60,
            shutter_angle_deg: None,
            shutter_fastest_s: 1.0 / 4000.0,
            shutter_slowest_s: 1.0 / 1000.0, // tidak boleh lebih lambat
            iso_cap: 1600,
            wb_kelvin: Some(5600),
            focus_mode: FocusMode::TrackingAggressive,
            lut_intensity: 0.4,
            bitrate_mbps: 100,
            stabilization: Stabilization::Standard,
            burst_frames: 1,
            lock_angle: false,
            horizon_lock: false,
        },
        PresetKind::Portrait => PresetSpec {
            fps_default: 30,
            shutter_angle_deg: None,
            shutter_fastest_s: 1.0 / 2000.0,
            shutter_slowest_s: 1.0 / 125.0,
            iso_cap: 800,
            wb_kelvin: Some(5200),
            focus_mode: FocusMode::AutoEye,
            lut_intensity: 0.45,
            bitrate_mbps: 60,
            stabilization: Stabilization::Standard,
            burst_frames: 1,
            lock_angle: false,
            horizon_lock: false,
        },
        PresetKind::Vlog => PresetSpec {
            fps_default: 30,
            shutter_angle_deg: Some(180.0),
            shutter_fastest_s: 1.0 / 120.0,
            shutter_slowest_s: 1.0 / 30.0,
            iso_cap: 1600,
            wb_kelvin: None, // auto lalu dikunci
            focus_mode: FocusMode::FaceLock,
            lut_intensity: 0.6,
            bitrate_mbps: 80,
            stabilization: Stabilization::Strong,
            burst_frames: 1,
            lock_angle: false,
            horizon_lock: false,
        },
        // Motovlog umum: sudut 180 terkunci, stabilisasi kuat + horizon.
        PresetKind::CinematicMotovlog => PresetSpec {
            fps_default: 30,
            shutter_angle_deg: Some(180.0),
            shutter_fastest_s: 1.0 / 60.0,
            shutter_slowest_s: 1.0 / 60.0,
            iso_cap: 800,
            wb_kelvin: Some(5600),
            focus_mode: FocusMode::AutoRoad,
            lut_intensity: 0.75,
            bitrate_mbps: 120,
            stabilization: Stabilization::Strong,
            burst_frames: 1,
            lock_angle: true,
            horizon_lock: true,
        },
        // Malam di motor: shutter tidak lebih lambat dari 1/120 saat
        // bergerak supaya getaran tidak jadi blur. Stacking hanya saat
        // berhenti, diatur di resolve_ex lewat flag moving.
        PresetKind::NightCinematicMotovlog => PresetSpec {
            fps_default: 30,
            shutter_angle_deg: Some(90.0), // 1/120 di 30fps
            shutter_fastest_s: 1.0 / 240.0,
            shutter_slowest_s: 1.0 / 120.0,
            iso_cap: 3200,
            wb_kelvin: Some(4000),
            focus_mode: FocusMode::AutoRoad,
            lut_intensity: 0.6,
            bitrate_mbps: 100,
            stabilization: Stabilization::Strong,
            burst_frames: 1,
            lock_angle: false,
            horizon_lock: true,
        },
        // Sore golden hour: WB diset lebih tinggi dari cahaya sore
        // (~3500K) supaya hangatnya tidak dinetralkan kamera.
        PresetKind::SoreCinematicMotovlog => PresetSpec {
            fps_default: 30,
            shutter_angle_deg: Some(180.0),
            shutter_fastest_s: 1.0 / 60.0,
            shutter_slowest_s: 1.0 / 60.0,
            iso_cap: 400,
            wb_kelvin: Some(6000),
            focus_mode: FocusMode::AutoRoad,
            lut_intensity: 0.7,
            bitrate_mbps: 120,
            stabilization: Stabilization::Strong,
            burst_frames: 1,
            lock_angle: true,
            horizon_lock: true,
        },
        // Siang terik: ISO cap rendah, hampir pasti butuh ND untuk
        // sudut 180, itu dilaporkan jujur lewat nd_recommended.
        PresetKind::SiangMotovlog => PresetSpec {
            fps_default: 30,
            shutter_angle_deg: Some(180.0),
            shutter_fastest_s: 1.0 / 60.0,
            shutter_slowest_s: 1.0 / 60.0,
            iso_cap: 200,
            wb_kelvin: Some(5600),
            focus_mode: FocusMode::AutoRoad,
            lut_intensity: 0.65,
            bitrate_mbps: 120,
            stabilization: Stabilization::Strong,
            burst_frames: 1,
            lock_angle: true,
            horizon_lock: true,
        },
        // Pagi: WB diset lebih rendah supaya sejuknya pagi terasa,
        // tidak dihangatkan kamera.
        PresetKind::PagiMotovlog => PresetSpec {
            fps_default: 30,
            shutter_angle_deg: Some(180.0),
            shutter_fastest_s: 1.0 / 60.0,
            shutter_slowest_s: 1.0 / 60.0,
            iso_cap: 800,
            wb_kelvin: Some(5000),
            focus_mode: FocusMode::AutoRoad,
            lut_intensity: 0.7,
            bitrate_mbps: 120,
            stabilization: Stabilization::Strong,
            burst_frames: 1,
            lock_angle: true,
            horizon_lock: true,
        },
    }
}

/// Hitung setelan konkret dari preset, cahaya, dan fps target.
/// fps_target None berarti pakai fps bawaan preset.
pub fn resolve(
    kind: PresetKind,
    light: LightCondition,
    fps_target: Option<u32>,
    limits: SensorLimits,
) -> ProSettings {
    resolve_ex(kind, light, fps_target, limits, true)
}

/// Sama seperti resolve, plus konteks bergerak atau berhenti.
/// Berpengaruh ke preset malam motovlog: saat berhenti shutter boleh
/// melambat dan burst stacking dinyalakan, saat bergerak tidak.
pub fn resolve_ex(
    kind: PresetKind,
    light: LightCondition,
    fps_target: Option<u32>,
    limits: SensorLimits,
    moving: bool,
) -> ProSettings {
    let mut s = spec(kind);
    if kind == PresetKind::NightCinematicMotovlog && !moving {
        s.shutter_slowest_s = 1.0 / 30.0;
        s.burst_frames = 8;
    }
    let fps = fps_target.unwrap_or(s.fps_default).max(1);
    let ev100 = light.ev100();
    let n2 = limits.aperture_f * limits.aperture_f;

    // Shutter awal: dari sudut shutter kalau ada, selain itu batas
    // terlambat yang masih diizinkan preset (ISO serendah mungkin).
    // Batas geser shutter; preset sudut terkunci (Cinematic) batasnya
    // mengikuti fps, jadi 24fps = 1/48 dan 30fps = 1/60.
    let (mut fastest_s, mut slowest_s) = (s.shutter_fastest_s, s.shutter_slowest_s);
    let mut shutter_s = match s.shutter_angle_deg {
        Some(angle) => {
            let t = angle / 360.0 / fps as f32;
            if s.lock_angle {
                fastest_s = t;
                slowest_s = t;
            }
            t
        }
        None => s.shutter_slowest_s,
    };
    shutter_s = shutter_s.clamp(fastest_s, slowest_s.max(fastest_s));

    // ISO yang dibutuhkan untuk shutter itu: EV_set = log2(N^2/t),
    // ISO = 100 * 2^(EV_set - EV100).
    let iso_needed = |t: f32| 100.0 * ((n2 / t).log2() - ev100).exp2();
    let iso_cap = s.iso_cap.min(limits.iso_max);
    let mut iso = iso_needed(shutter_s);

    if iso > iso_cap as f32 {
        // Terlalu gelap: perlambat shutter sebatas preset sebelum
        // menyerah di ISO cap.
        let t_for_cap = n2 / (ev100 + (iso_cap as f32 / 100.0).log2()).exp2();
        shutter_s = t_for_cap.clamp(shutter_s, slowest_s.max(shutter_s));
        iso = iso_needed(shutter_s);
    } else if iso < limits.iso_min as f32 {
        // Terlalu terang: percepat shutter sebatas preset.
        let t_for_min = n2 / (ev100 + (limits.iso_min as f32 / 100.0).log2()).exp2();
        shutter_s = t_for_min.clamp(fastest_s, shutter_s);
        iso = iso_needed(shutter_s);
    }

    let iso_clamped = iso.round().clamp(limits.iso_min as f32, iso_cap as f32);
    // Sisa kesalahan paparan setelah semua batas diterapkan.
    let exposure_error_ev = (iso / iso_clamped).log2();

    let shutter_ns = ((shutter_s * 1e9) as u64).clamp(limits.shutter_min_ns, limits.shutter_max_ns);

    ProSettings {
        preset: kind,
        fps,
        iso: iso_clamped as u32,
        shutter_ns,
        shutter_angle_deg: s.shutter_angle_deg,
        wb_kelvin: s.wb_kelvin,
        focus_mode: s.focus_mode,
        lut_intensity: s.lut_intensity,
        bitrate_mbps: s.bitrate_mbps,
        stabilization: s.stabilization,
        burst_frames: s.burst_frames,
        lens_correction: true,
        ca_removal: true,
        exposure_error_ev,
        // Terlalu terang lebih dari sepertiga stop dan shutter tidak
        // bisa dipercepat lagi: ND adalah jalan keluarnya.
        nd_recommended: exposure_error_ev < -0.33,
        nd_stops: if exposure_error_ev < -0.33 {
            (-exposure_error_ev * 2.0).round() / 2.0
        } else {
            0.0
        },
        horizon_lock: s.horizon_lock,
        ev_compensation: 0.0,
        saturation_boost: 0.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn limits() -> SensorLimits {
        SensorLimits::default()
    }
    // Cahaya ruangan terang kira-kira 500 lux, siang luar 10000 lux.
    fn indoor() -> LightCondition {
        LightCondition { lux: 500.0 }
    }
    fn daylight() -> LightCondition {
        LightCondition { lux: 10_000.0 }
    }
    fn dark() -> LightCondition {
        LightCondition { lux: 5.0 }
    }

    #[test]
    fn cinematic_kunci_sudut_180() {
        let p = resolve(PresetKind::Cinematic, daylight(), Some(24), limits());
        assert_eq!(p.shutter_angle_deg, Some(180.0));
        // 24fps sudut 180 = 1/48 detik.
        assert!((p.shutter_ns as f32 - 1e9 / 48.0).abs() < 1000.0);
        assert_eq!(p.wb_kelvin, Some(5600));
        assert_eq!(p.focus_mode, FocusMode::ManualRack);
        assert!((p.lut_intensity - 0.75).abs() < 0.001);
        assert!(p.lens_correction && p.ca_removal);
    }

    #[test]
    fn cinematic_30fps_shutter_1_60() {
        let p = resolve(PresetKind::Cinematic, daylight(), Some(30), limits());
        assert!((p.shutter_ns as f32 - 1e9 / 60.0).abs() < 1000.0);
    }

    #[test]
    fn cinematic_gelap_iso_mentok_cap_dan_error_dilaporkan() {
        let p = resolve(PresetKind::Cinematic, dark(), Some(24), limits());
        assert_eq!(p.iso, 800); // cap preset, bukan iso_max sensor
        assert!(p.exposure_error_ev > 0.5); // akan lebih gelap, jujur dilaporkan
    }

    #[test]
    fn night_burst_dan_iso_lebih_tinggi() {
        let night = resolve(PresetKind::Night, dark(), None, limits());
        let cine = resolve(PresetKind::Cinematic, dark(), None, limits());
        assert_eq!(night.burst_frames, 8);
        // Night menang lewat shutter lambat + stacking, jadi ISO-nya
        // justru lebih rendah dan paparannya tercapai.
        assert!(night.shutter_ns > cine.shutter_ns);
        assert!(night.exposure_error_ev.abs() < cine.exposure_error_ev.abs());
    }

    #[test]
    fn sport_shutter_tidak_lebih_lambat_dari_1_1000() {
        for lux in [50.0, 500.0, 10_000.0] {
            let p = resolve(PresetKind::Sport, LightCondition { lux }, None, limits());
            assert!(
                p.shutter_ns <= 1_000_000,
                "lux {lux} shutter {}",
                p.shutter_ns
            );
        }
        let p = resolve(PresetKind::Sport, daylight(), None, limits());
        assert_eq!(p.focus_mode, FocusMode::TrackingAggressive);
        assert_eq!(p.fps, 60);
    }

    #[test]
    fn portrait_fokus_mata_lut_lembut() {
        let p = resolve(PresetKind::Portrait, indoor(), None, limits());
        assert_eq!(p.focus_mode, FocusMode::AutoEye);
        assert!(p.lut_intensity < 0.5);
        assert!(p.shutter_ns <= 8_000_000); // <= 1/125
    }

    #[test]
    fn vlog_wb_auto_kunci_stabilisasi_kuat() {
        let p = resolve(PresetKind::Vlog, indoor(), None, limits());
        assert_eq!(p.wb_kelvin, None);
        assert_eq!(p.stabilization, Stabilization::Strong);
        assert_eq!(p.focus_mode, FocusMode::FaceLock);
    }

    #[test]
    fn iso_tidak_melewati_batas_sensor() {
        let sempit = SensorLimits {
            iso_max: 400,
            ..limits()
        };
        let p = resolve(PresetKind::Night, dark(), None, sempit);
        assert!(p.iso <= 400);
        let terang = resolve(
            PresetKind::Sport,
            LightCondition { lux: 100_000.0 },
            None,
            limits(),
        );
        assert!(terang.iso >= limits().iso_min);
    }

    #[test]
    fn motovlog_umum_sudut_180_horizon_kuat() {
        // 1000 lux: cukup untuk 1/60 f/1.8 di ISO rendah.
        let p = resolve(
            PresetKind::CinematicMotovlog,
            LightCondition { lux: 1000.0 },
            None,
            limits(),
        );
        assert!((p.shutter_ns as f32 - 1e9 / 60.0).abs() < 1000.0);
        assert_eq!(p.focus_mode, FocusMode::AutoRoad);
        assert_eq!(p.stabilization, Stabilization::Strong);
        assert!(p.horizon_lock);
        assert_eq!(p.bitrate_mbps, 120);
        assert!(!p.nd_recommended);
    }

    #[test]
    fn siang_motovlog_butuh_nd() {
        let p = resolve(
            PresetKind::SiangMotovlog,
            LightCondition { lux: 50_000.0 },
            None,
            limits(),
        );
        // Sudut 180 tetap dipertahankan, kelebihannya dilaporkan ND.
        assert!((p.shutter_ns as f32 - 1e9 / 60.0).abs() < 1000.0);
        assert!(p.nd_recommended);
        assert!(p.nd_stops >= 4.0, "nd_stops {}", p.nd_stops);
        assert!(p.exposure_error_ev < -0.33);
    }

    #[test]
    fn malam_motovlog_bergerak_shutter_tidak_lebih_lambat_1_120() {
        for lux in [5.0, 20.0, 50.0, 200.0] {
            let p = resolve_ex(
                PresetKind::NightCinematicMotovlog,
                LightCondition { lux },
                None,
                limits(),
                true,
            );
            assert!(
                p.shutter_ns <= 8_333_334,
                "lux {lux} shutter {}",
                p.shutter_ns
            );
            assert_eq!(p.burst_frames, 1);
        }
        // Jalanan malam 50 lux tercapai tanpa error besar.
        let p = resolve_ex(
            PresetKind::NightCinematicMotovlog,
            LightCondition { lux: 50.0 },
            None,
            limits(),
            true,
        );
        assert!(p.iso <= 3200 && p.exposure_error_ev.abs() < 0.5);
    }

    #[test]
    fn malam_motovlog_berhenti_boleh_stacking() {
        let p = resolve_ex(
            PresetKind::NightCinematicMotovlog,
            LightCondition { lux: 5.0 },
            None,
            limits(),
            false,
        );
        assert_eq!(p.burst_frames, 8);
        assert!(p.shutter_ns > 8_333_334); // melambat melewati 1/120
    }

    #[test]
    fn sore_hangat_pagi_sejuk_wb_beda() {
        let sore = resolve(
            PresetKind::SoreCinematicMotovlog,
            LightCondition { lux: 1000.0 },
            None,
            limits(),
        );
        let pagi = resolve(
            PresetKind::PagiMotovlog,
            LightCondition { lux: 800.0 },
            None,
            limits(),
        );
        // Sore WB tinggi agar hangat tidak dinetralkan, pagi WB rendah
        // agar sejuknya terasa.
        assert_eq!(sore.wb_kelvin, Some(6000));
        assert_eq!(pagi.wb_kelvin, Some(5000));
        assert!(sore.horizon_lock && pagi.horizon_lock);
    }

    #[test]
    fn cahaya_cukup_error_nol() {
        let p = resolve(PresetKind::Portrait, daylight(), None, limits());
        assert!(p.exposure_error_ev.abs() < 0.1);
    }
}
