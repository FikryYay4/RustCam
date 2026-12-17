//! Model distorsi lensa Brown-Conrady sesuai format android.lens.distortion.
//! Urutan koefisien dari Android: [k1, k2, k3, p1, p2]
//! (tiga radial kappa1..3, lalu dua tangensial kappa4, kappa5).
//!
//! Persamaan pemetaannya mengikuti dokumentasi Android:
//!   x_c = x_i * (1 + k1 r^2 + k2 r^4 + k3 r^6) + p1 (2 x_i y_i) + p2 (r^2 + 2 x_i^2)
//!   y_c = y_i * (1 + k1 r^2 + k2 r^4 + k3 r^6) + p2 (2 x_i y_i) + p1 (r^2 + 2 y_i^2)
//! dengan r^2 = x_i^2 + y_i^2, titik (0,0) di pusat optik lensa.
//! Gambar terkoreksi di titik (x_i, y_i) diambil dari gambar asli di (x_c, y_c).

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct LensDistortion {
    pub k1: f32,
    pub k2: f32,
    pub k3: f32,
    pub p1: f32,
    pub p2: f32,
}

impl LensDistortion {
    /// Buat dari array float[5] apa adanya dari android.lens.distortion.
    pub fn from_android(coeffs: [f32; 5]) -> Self {
        Self {
            k1: coeffs[0],
            k2: coeffs[1],
            k3: coeffs[2],
            p1: coeffs[3],
            p2: coeffs[4],
        }
    }

    pub fn to_android(&self) -> [f32; 5] {
        [self.k1, self.k2, self.k3, self.p1, self.p2]
    }

    /// Petakan koordinat ternormalisasi gambar terkoreksi (x_i, y_i)
    /// ke koordinat sumber di gambar asli (x_c, y_c) yang harus disampling.
    /// Koordinat ternormalisasi: (0,0) di pusat optik, satuan mengikuti
    /// kalibrasi intrinsik Android (focal length ternormalisasi).
    pub fn map_corrected_to_source(&self, x: f32, y: f32) -> (f32, f32) {
        let r2 = x * x + y * y;
        let radial = 1.0 + self.k1 * r2 + self.k2 * r2 * r2 + self.k3 * r2 * r2 * r2;
        let x_c = x * radial + self.p1 * (2.0 * x * y) + self.p2 * (r2 + 2.0 * x * x);
        let y_c = y * radial + self.p2 * (2.0 * x * y) + self.p1 * (r2 + 2.0 * y * y);
        (x_c, y_c)
    }

    /// Versi dengan kekuatan koreksi 0..1, untuk slider di UI.
    /// Kekuatan 0 berarti tidak ada koreksi, 1 berarti koreksi penuh.
    pub fn map_with_strength(&self, x: f32, y: f32, strength: f32) -> (f32, f32) {
        let t = strength.clamp(0.0, 1.0);
        let (x_c, y_c) = self.map_corrected_to_source(x, y);
        (x + (x_c - x) * t, y + (y_c - y) * t)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn koefisien_nol_adalah_identitas() {
        let d = LensDistortion::default();
        for (x, y) in [(0.0, 0.0), (0.5, -0.3), (-0.8, 0.8), (1.0, 1.0)] {
            assert_eq!(d.map_corrected_to_source(x, y), (x, y));
        }
    }

    #[test]
    fn pusat_optik_tidak_bergerak() {
        let d = LensDistortion::from_android([-0.2, 0.05, -0.01, 0.001, -0.002]);
        assert_eq!(d.map_corrected_to_source(0.0, 0.0), (0.0, 0.0));
    }

    #[test]
    fn distorsi_barel_menarik_ke_dalam() {
        // k1 negatif khas lensa wide: titik tepi disampling lebih ke dalam
        let d = LensDistortion {
            k1: -0.2,
            ..Default::default()
        };
        let (x_c, y_c) = d.map_corrected_to_source(0.8, 0.0);
        assert!(x_c < 0.8 && x_c > 0.0);
        assert_eq!(y_c, 0.0);
        // hitungan manual: r2 = 0.64, radial = 1 - 0.2*0.64 = 0.872, x_c = 0.6976
        assert!((x_c - 0.6976).abs() < 1e-6);
    }

    #[test]
    fn urutan_android_bolak_balik() {
        let coeffs = [-0.15, 0.03, -0.005, 0.0008, -0.0012];
        let d = LensDistortion::from_android(coeffs);
        assert_eq!(d.k1, -0.15);
        assert_eq!(d.k3, -0.005);
        assert_eq!(d.p1, 0.0008);
        assert_eq!(d.to_android(), coeffs);
    }

    #[test]
    fn kekuatan_nol_identitas_dan_setengah_di_tengah() {
        let d = LensDistortion {
            k1: -0.2,
            ..Default::default()
        };
        assert_eq!(d.map_with_strength(0.8, 0.0, 0.0), (0.8, 0.0));
        let (x_setengah, _) = d.map_with_strength(0.8, 0.0, 0.5);
        let (x_penuh, _) = d.map_corrected_to_source(0.8, 0.0);
        assert!((x_setengah - (0.8 + x_penuh) / 2.0).abs() < 1e-6);
    }
}
