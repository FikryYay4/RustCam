//! Stabilisasi perangkat lunak (EIS) berbasis giroskop.
//!
//! Modul ini bekerja murni dari data sensor, jadi tetap jalan di HP yang
//! tidak punya stabilisasi bawaan dari pabrik. Idenya sederhana: orientasi
//! kamera diintegrasikan dari kecepatan sudut giroskop, lalu versi halusnya
//! (gerakan sengaja seperti pan/tilt) dipisahkan dari getaran cepat dengan
//! filter low-pass. Selisih keduanya adalah koreksi yang harus dilawan
//! shader dengan menggeser/memutar jendela crop.
//!
//! Konvensi sumbu (pemanggil yang memetakan sumbu sensor Android ke sini):
//! - `wx`: pitch, kamera menunduk/mendongak
//! - `wy`: yaw, kamera menoleh kiri/kanan
//! - `wz`: roll, kamera miring searah jarum jam dilihat dari belakang
//!
//! Semua sudut radian, geser ternormalisasi terhadap lebar frame (0,5 =
//! setengah lebar). Logika di sini murni dan bisa diuji tanpa perangkat.

use std::collections::VecDeque;

/// Satu sampel giroskop: timestamp nanodetik dan kecepatan sudut rad/s.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GyroSample {
    pub t_ns: i64,
    pub wx: f32,
    pub wy: f32,
    pub wz: f32,
}

/// Mode stabilisasi.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StabilizerMode {
    Off,
    Standard,
    Strong,
    /// Roll dikunci ke horizon, crop menyesuaikan sudut kemiringan.
    HorizonLock,
}

/// Pengaturan stabilizer. Nilai bawaan per mode bisa ditimpa sebagian.
#[derive(Debug, Clone, Copy)]
pub struct StabilizerConfig {
    pub mode: StabilizerMode,
    /// Kekuatan koreksi 0..1. Di luar rentang dijepit.
    pub strength: f32,
    /// Konstanta waktu low-pass dalam detik. Makin besar, makin halus
    /// dan makin agresif melawan getaran, tapi pan terasa makin tertinggal.
    pub smoothing_tau_s: f32,
    /// Crop maksimum yang boleh dipakai, mis. 1,25 = zoom digital 1,25x.
    pub max_crop: f32,
    /// Selisih jam sensor terhadap jam frame kamera, nanodetik.
    /// Positif berarti timestamp giroskop lebih maju dari frame.
    pub time_offset_ns: i64,
    /// Panjang fokus ternormalisasi terhadap lebar frame, untuk mengubah
    /// sudut koreksi jadi geser. Kamera HP umumnya sekitar 0,7-0,9.
    pub focal_norm: f32,
}

impl StabilizerConfig {
    pub fn for_mode(mode: StabilizerMode) -> Self {
        let (strength, tau) = match mode {
            StabilizerMode::Off => (0.0, 0.25),
            StabilizerMode::Standard => (0.85, 0.25),
            StabilizerMode::Strong => (1.0, 0.55),
            StabilizerMode::HorizonLock => (1.0, 0.45),
        };
        Self {
            mode,
            strength,
            smoothing_tau_s: tau,
            max_crop: 1.25,
            time_offset_ns: 0,
            focal_norm: 0.8,
        }
    }

    /// Crop dasar yang selalu disisihkan sebagai margin gerak.
    fn base_crop(&self) -> f32 {
        match self.mode {
            StabilizerMode::Off => 1.0,
            StabilizerMode::Standard => 1.08,
            StabilizerMode::Strong => 1.15,
            StabilizerMode::HorizonLock => 1.12,
        }
    }
}

/// Transform koreksi untuk satu frame, siap dipakai shader preview/rekam.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Correction {
    /// Rotasi lawan yang harus diterapkan ke gambar, radian.
    pub roll_rad: f32,
    pub pitch_rad: f32,
    pub yaw_rad: f32,
    /// Geser jendela crop ternormalisasi terhadap lebar/tinggi frame.
    pub shift_x: f32,
    pub shift_y: f32,
    /// Skala crop yang dibutuhkan koreksi ini, tidak pernah di atas batas.
    pub crop_scale: f32,
    /// Benar bila gerakan melebihi margin crop sehingga koreksi dijepit
    /// dan sisa getaran akan tetap terlihat. Dilaporkan jujur, tidak
    /// disembunyikan.
    pub saturated: bool,
}

impl Correction {
    pub fn identity() -> Self {
        Self {
            roll_rad: 0.0,
            pitch_rad: 0.0,
            yaw_rad: 0.0,
            shift_x: 0.0,
            shift_y: 0.0,
            crop_scale: 1.0,
            saturated: false,
        }
    }
}

/// Koreksi tambahan untuk satu baris gambar (rolling shutter).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RowCorrection {
    pub roll_rad: f32,
    pub shift_x: f32,
    pub shift_y: f32,
}

/// Orientasi terintegrasi dan versi halusnya pada satu waktu.
#[derive(Debug, Clone, Copy)]
struct State {
    t_ns: i64,
    pitch: f32,
    yaw: f32,
    roll: f32,
    smooth_pitch: f32,
    smooth_yaw: f32,
    smooth_roll: f32,
    wx: f32,
    wy: f32,
    wz: f32,
}

/// Stabilizer giroskop. Beri makan sampel sensor lewat `push_gyro`,
/// lalu minta koreksi per frame lewat `correction_for_frame`.
pub struct Stabilizer {
    config: StabilizerConfig,
    history: VecDeque<State>,
    last_t_ns: Option<i64>,
}

/// Riwayat disimpan paling lama 3 detik, cukup untuk interpolasi frame
/// yang timestamp-nya sedikit tertinggal dari sensor.
const HISTORY_NS: i64 = 3_000_000_000;

impl Stabilizer {
    pub fn new(config: StabilizerConfig) -> Self {
        Self {
            config,
            history: VecDeque::new(),
            last_t_ns: None,
        }
    }

    pub fn config(&self) -> &StabilizerConfig {
        &self.config
    }

    pub fn set_mode(&mut self, mode: StabilizerMode) {
        let offset = self.config.time_offset_ns;
        let max_crop = self.config.max_crop;
        self.config = StabilizerConfig::for_mode(mode);
        self.config.time_offset_ns = offset;
        self.config.max_crop = max_crop;
    }

    /// Kalibrasi selisih jam sensor-kamera, mis. dari hasil pengukuran
    /// korelasi gerakan di tahap penyiapan.
    pub fn set_time_offset_ns(&mut self, offset_ns: i64) {
        self.config.time_offset_ns = offset_ns;
    }

    /// Masukkan satu sampel giroskop. Sampel harus urut waktu; yang
    /// mundur atau sama persis diabaikan.
    pub fn push_gyro(&mut self, sample: GyroSample) {
        if let Some(last) = self.last_t_ns {
            if sample.t_ns <= last {
                return;
            }
        }
        let prev = self.history.back().copied();
        let (pitch, yaw, roll, sp, sy, sr) = match prev {
            None => (0.0, 0.0, 0.0, 0.0, 0.0, 0.0),
            Some(p) => {
                let dt = (sample.t_ns - p.t_ns) as f32 / 1e9;
                // Integrasi trapesium supaya getaran sinus tidak bias.
                let pitch = p.pitch + 0.5 * (p.wx + sample.wx) * dt;
                let yaw = p.yaw + 0.5 * (p.wy + sample.wy) * dt;
                let roll = p.roll + 0.5 * (p.wz + sample.wz) * dt;
                let tau = self.config.smoothing_tau_s.max(0.01);
                let alpha = 1.0 - (-dt / tau).exp();
                (
                    pitch,
                    yaw,
                    roll,
                    p.smooth_pitch + alpha * (pitch - p.smooth_pitch),
                    p.smooth_yaw + alpha * (yaw - p.smooth_yaw),
                    p.smooth_roll + alpha * (roll - p.smooth_roll),
                )
            }
        };
        self.history.push_back(State {
            t_ns: sample.t_ns,
            pitch,
            yaw,
            roll,
            smooth_pitch: sp,
            smooth_yaw: sy,
            smooth_roll: sr,
            wx: sample.wx,
            wy: sample.wy,
            wz: sample.wz,
        });
        self.last_t_ns = Some(sample.t_ns);
        while let Some(front) = self.history.front() {
            if sample.t_ns - front.t_ns > HISTORY_NS {
                self.history.pop_front();
            } else {
                break;
            }
        }
    }

    /// Orientasi (dan versi halusnya) pada waktu tertentu, interpolasi
    /// linear antar sampel; di luar rentang diekstrapolasi dari kecepatan
    /// sudut terakhir.
    fn state_at(&self, t_ns: i64) -> Option<State> {
        let first = self.history.front()?;
        let last = self.history.back()?;
        if t_ns <= first.t_ns {
            return Some(*first);
        }
        if t_ns >= last.t_ns {
            let dt = (t_ns - last.t_ns) as f32 / 1e9;
            let mut s = *last;
            s.t_ns = t_ns;
            s.pitch += last.wx * dt;
            s.yaw += last.wy * dt;
            s.roll += last.wz * dt;
            // Versi halus ikut bergerak sebagian supaya koreksi tidak
            // meledak hanya karena frame sedikit lebih baru dari sensor.
            let tau = self.config.smoothing_tau_s.max(0.01);
            let alpha = 1.0 - (-dt / tau).exp();
            s.smooth_pitch += alpha * (s.pitch - s.smooth_pitch);
            s.smooth_yaw += alpha * (s.yaw - s.smooth_yaw);
            s.smooth_roll += alpha * (s.roll - s.smooth_roll);
            return Some(s);
        }
        // Cari pasangan sampel yang mengapit t_ns.
        let idx = self
            .history
            .iter()
            .position(|s| s.t_ns >= t_ns)
            .unwrap_or(self.history.len() - 1);
        let b = self.history[idx];
        let a = self.history[idx - 1];
        let span = (b.t_ns - a.t_ns) as f32;
        let f = if span > 0.0 {
            (t_ns - a.t_ns) as f32 / span
        } else {
            0.0
        };
        let lerp = |x: f32, y: f32| x + f * (y - x);
        Some(State {
            t_ns,
            pitch: lerp(a.pitch, b.pitch),
            yaw: lerp(a.yaw, b.yaw),
            roll: lerp(a.roll, b.roll),
            smooth_pitch: lerp(a.smooth_pitch, b.smooth_pitch),
            smooth_yaw: lerp(a.smooth_yaw, b.smooth_yaw),
            smooth_roll: lerp(a.smooth_roll, b.smooth_roll),
            wx: lerp(a.wx, b.wx),
            wy: lerp(a.wy, b.wy),
            wz: lerp(a.wz, b.wz),
        })
    }

    /// Koreksi untuk frame dengan timestamp kamera `frame_t_ns`.
    pub fn correction_for_frame(&self, frame_t_ns: i64) -> Correction {
        if self.config.mode == StabilizerMode::Off {
            return Correction::identity();
        }
        let t = frame_t_ns + self.config.time_offset_ns;
        let Some(s) = self.state_at(t) else {
            return Correction::identity();
        };
        let strength = self.config.strength.clamp(0.0, 1.0);
        // Koreksi melawan selisih orientasi asli terhadap gerakan sengaja.
        let mut pitch = (s.smooth_pitch - s.pitch) * strength;
        let mut yaw = (s.smooth_yaw - s.yaw) * strength;
        let mut roll = match self.config.mode {
            // Horizon lock: roll dilawan penuh terhadap horizon, bukan
            // hanya terhadap versi halusnya.
            StabilizerMode::HorizonLock => -s.roll * strength,
            _ => (s.smooth_roll - s.roll) * strength,
        };

        let max_crop = self.config.max_crop.max(1.0);
        // Margin geser yang tersedia dari crop maksimum.
        let max_shift = ((max_crop - 1.0) / 2.0).max(0.0);
        let focal = self.config.focal_norm.max(0.1);
        let mut shift_x = yaw * focal;
        let mut shift_y = -pitch * focal;
        let mut saturated = false;

        if shift_x.abs() > max_shift {
            shift_x = shift_x.clamp(-max_shift, max_shift);
            yaw = shift_x / focal;
            saturated = true;
        }
        if shift_y.abs() > max_shift {
            shift_y = shift_y.clamp(-max_shift, max_shift);
            pitch = -shift_y / focal;
            saturated = true;
        }
        // Roll besar butuh crop besar; jepit di sudut yang masih masuk
        // akal untuk margin crop maksimum.
        let max_roll = (max_crop - 1.0).atan().max(0.05);
        if roll.abs() > max_roll {
            roll = roll.clamp(-max_roll, max_roll);
            saturated = true;
        }

        // Crop yang dibutuhkan: margin geser terbesar + ruang putar roll.
        let shift_need = 1.0 + 2.0 * shift_x.abs().max(shift_y.abs());
        let roll_need = 1.0 + roll.abs().sin() * 0.56;
        let crop = self
            .config
            .base_crop()
            .max(shift_need)
            .max(roll_need)
            .min(max_crop);

        Correction {
            roll_rad: roll,
            pitch_rad: pitch,
            yaw_rad: yaw,
            shift_x,
            shift_y,
            crop_scale: crop,
            saturated,
        }
    }

    /// Koreksi rolling shutter untuk baris pada posisi `y_norm` (0 atas,
    /// 1 bawah) dari frame yang mulai dibaca pada `frame_t_ns` dengan
    /// waktu baca total `readout_ns`. Baris tengah jadi acuan nol.
    pub fn row_correction(
        &self,
        frame_t_ns: i64,
        y_norm: f32,
        readout_ns: i64,
    ) -> RowCorrection {
        if self.config.mode == StabilizerMode::Off {
            return RowCorrection {
                roll_rad: 0.0,
                shift_x: 0.0,
                shift_y: 0.0,
            };
        }
        let center_t = frame_t_ns + readout_ns / 2 + self.config.time_offset_ns;
        let row_t = frame_t_ns
            + (y_norm.clamp(0.0, 1.0) * readout_ns as f32) as i64
            + self.config.time_offset_ns;
        let (Some(center), Some(row)) = (self.state_at(center_t), self.state_at(row_t))
        else {
            return RowCorrection {
                roll_rad: 0.0,
                shift_x: 0.0,
                shift_y: 0.0,
            };
        };
        let strength = self.config.strength.clamp(0.0, 1.0);
        let focal = self.config.focal_norm.max(0.1);
        // Lawan perubahan orientasi antara baris ini dan baris tengah.
        let d_pitch = (row.pitch - center.pitch) * strength;
        let d_yaw = (row.yaw - center.yaw) * strength;
        let d_roll = (row.roll - center.roll) * strength;
        RowCorrection {
            roll_rad: -d_roll,
            shift_x: -d_yaw * focal,
            shift_y: d_pitch * focal,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stabilizer(mode: StabilizerMode) -> Stabilizer {
        Stabilizer::new(StabilizerConfig::for_mode(mode))
    }

    /// Beri makan kecepatan sudut tetap selama durasi tertentu, 200 Hz.
    fn feed_constant(s: &mut Stabilizer, wx: f32, wy: f32, wz: f32, seconds: f32) {
        let start = s.last_t_ns.map(|t| t + 5_000_000).unwrap_or(0);
        let steps = (seconds * 200.0) as i64;
        for i in 0..=steps {
            s.push_gyro(GyroSample {
                t_ns: start + i * 5_000_000,
                wx,
                wy,
                wz,
            });
        }
    }

    #[test]
    fn diam_koreksi_nol() {
        let mut s = stabilizer(StabilizerMode::Strong);
        feed_constant(&mut s, 0.0, 0.0, 0.0, 1.0);
        let c = s.correction_for_frame(1_000_000_000);
        assert!(c.roll_rad.abs() < 1e-6);
        assert!(c.pitch_rad.abs() < 1e-6);
        assert!(c.yaw_rad.abs() < 1e-6);
        assert!(c.shift_x.abs() < 1e-6 && c.shift_y.abs() < 1e-6);
        assert!(!c.saturated);
    }

    #[test]
    fn mode_off_selalu_identitas() {
        let mut s = stabilizer(StabilizerMode::Off);
        feed_constant(&mut s, 0.5, -0.4, 0.3, 1.0);
        assert_eq!(s.correction_for_frame(1_000_000_000), Correction::identity());
    }

    #[test]
    fn getaran_sinus_diredam() {
        // Getaran yaw sinus 8 Hz amplitudo kecepatan 0,4 rad/s.
        let mut s = stabilizer(StabilizerMode::Strong);
        let mut max_residual = 0.0f32;
        let mut max_raw = 0.0f32;
        for i in 0..400 {
            let t = i as f32 * 0.005;
            let wy = 0.4 * (2.0 * std::f32::consts::PI * 8.0 * t).cos();
            s.push_gyro(GyroSample {
                t_ns: (t * 1e9) as i64,
                wx: 0.0,
                wy,
                wz: 0.0,
            });
            if t > 0.5 {
                let state = s.state_at((t * 1e9) as i64).unwrap();
                let c = s.correction_for_frame((t * 1e9) as i64);
                // Sisa goyangan sesudah koreksi harus jauh lebih kecil
                // dari goyangan aslinya.
                max_raw = max_raw.max(state.yaw.abs());
                max_residual = max_residual.max((state.yaw + c.yaw_rad).abs());
            }
        }
        assert!(max_raw > 0.005, "getaran mentah terukur {max_raw}");
        assert!(
            max_residual < max_raw * 0.35,
            "sisa {max_residual} dari mentah {max_raw}"
        );
    }

    #[test]
    fn pan_lambat_tidak_dilawan_penuh() {
        // Pan sengaja 0,2 rad/s selama 3 detik = total 0,6 rad.
        let mut s = stabilizer(StabilizerMode::Standard);
        feed_constant(&mut s, 0.0, 0.2, 0.0, 3.0);
        let c = s.correction_for_frame(3_000_000_000);
        // Koreksi hanya sebesar ketertinggalan filter, jauh di bawah
        // total pan, jadi kamera tetap mengikuti gerakan pengguna.
        assert!(c.yaw_rad.abs() < 0.15, "koreksi pan {}", c.yaw_rad);
        assert!(c.yaw_rad < 0.0, "koreksi melawan arah pan sesaat");
    }

    #[test]
    fn horizon_lock_mengembalikan_roll_ke_nol() {
        let mut s = stabilizer(StabilizerMode::HorizonLock);
        // Miring 0,15 rad lalu tahan.
        feed_constant(&mut s, 0.0, 0.0, 0.15, 1.0);
        feed_constant(&mut s, 0.0, 0.0, 0.0, 1.0);
        let state = s.state_at(2_000_000_000).unwrap();
        let c = s.correction_for_frame(2_000_000_000);
        assert!((state.roll + c.roll_rad).abs() < 1e-4);
        assert!(c.crop_scale > 1.0, "crop adaptif untuk roll");
    }

    #[test]
    fn crop_tidak_pernah_melebihi_batas_dan_saturasi_dilaporkan() {
        let mut s = stabilizer(StabilizerMode::Strong);
        // Guncangan yaw sangat besar dalam waktu singkat.
        feed_constant(&mut s, 0.0, 3.0, 2.0, 0.2);
        let c = s.correction_for_frame(200_000_000);
        assert!(c.crop_scale <= 1.25 + 1e-6, "crop {}", c.crop_scale);
        assert!(c.saturated, "gerakan melebihi margin harus dilaporkan");
        assert!(c.shift_x.abs() <= 0.125 + 1e-6);
    }

    #[test]
    fn offset_waktu_menggeser_sinkronisasi() {
        let mut s = stabilizer(StabilizerMode::Strong);
        feed_constant(&mut s, 0.0, 0.0, 0.0, 0.5);
        // Lonjakan roll sesudah 0,5 detik.
        feed_constant(&mut s, 0.0, 0.0, 1.0, 0.1);
        let tanpa = s.correction_for_frame(500_000_000);
        s.set_time_offset_ns(100_000_000);
        let dengan = s.correction_for_frame(500_000_000);
        assert!(tanpa.roll_rad.abs() < dengan.roll_rad.abs());
    }

    #[test]
    fn rolling_shutter_baris_tengah_nol_tepi_melawan() {
        let mut s = stabilizer(StabilizerMode::Strong);
        feed_constant(&mut s, 0.0, 0.5, 0.0, 1.0);
        let readout = 30_000_000;
        let tengah = s.row_correction(970_000_000, 0.5, readout);
        assert!(tengah.shift_x.abs() < 1e-4);
        let bawah = s.row_correction(970_000_000, 1.0, readout);
        let atas = s.row_correction(970_000_000, 0.0, readout);
        // Kamera yaw positif: baris bawah terbaca lebih akhir, koreksinya
        // berlawanan tanda dengan baris atas.
        assert!(bawah.shift_x < 0.0 && atas.shift_x > 0.0);
        assert!((bawah.shift_x + atas.shift_x).abs() < 1e-4);
    }

    #[test]
    fn sampel_mundur_diabaikan() {
        let mut s = stabilizer(StabilizerMode::Standard);
        s.push_gyro(GyroSample { t_ns: 10, wx: 0.0, wy: 0.0, wz: 0.0 });
        s.push_gyro(GyroSample { t_ns: 5, wx: 9.0, wy: 9.0, wz: 9.0 });
        assert_eq!(s.history.len(), 1);
    }
}
