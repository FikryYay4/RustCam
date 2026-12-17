//! Koreksi chromatic aberration lateral.
//! Kanal merah dan biru digeser radial relatif ke kanal hijau, karena
//! perbesaran tiap warna sedikit berbeda dan selisihnya membesar ke tepi.
//! Di pusat gambar tidak ada geseran, di tepi geserannya paling besar.

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ChromaticAberration {
    /// Kekuatan koreksi kanal merah, contoh 0.001..0.01.
    /// Positif berarti kanal merah disampling lebih ke luar dari pusat.
    pub red_strength: f32,
    /// Kekuatan koreksi kanal biru, biasanya berlawanan tanda dengan merah.
    pub blue_strength: f32,
}

impl Default for ChromaticAberration {
    fn default() -> Self {
        Self {
            red_strength: 0.0,
            blue_strength: 0.0,
        }
    }
}

impl ChromaticAberration {
    /// Buat dari satu nilai kekuatan: merah dan biru berlawanan arah
    /// dengan besar yang sama. Cocok untuk satu slider di UI.
    pub fn from_strength(strength: f32) -> Self {
        Self {
            red_strength: strength,
            blue_strength: -strength,
        }
    }

    /// Koordinat sampling per kanal untuk satu titik ternormalisasi (x, y),
    /// (0,0) di pusat optik. Hasilnya [merah, hijau, biru].
    /// Hijau selalu tetap karena jadi acuan.
    pub fn channel_coords(&self, x: f32, y: f32) -> [(f32, f32); 3] {
        let r2 = x * x + y * y;
        let skala_r = 1.0 + self.red_strength * r2;
        let skala_b = 1.0 + self.blue_strength * r2;
        [
            (x * skala_r, y * skala_r),
            (x, y),
            (x * skala_b, y * skala_b),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kekuatan_nol_adalah_identitas() {
        let ca = ChromaticAberration::from_strength(0.0);
        for (x, y) in [(0.0, 0.0), (0.7, -0.4), (-1.0, 1.0)] {
            assert_eq!(ca.channel_coords(x, y), [(x, y), (x, y), (x, y)]);
        }
    }

    #[test]
    fn pusat_tidak_bergeser() {
        let ca = ChromaticAberration::from_strength(0.01);
        assert_eq!(ca.channel_coords(0.0, 0.0), [(0.0, 0.0); 3]);
    }

    #[test]
    fn merah_dan_biru_berlawanan_arah_di_tepi() {
        let ca = ChromaticAberration::from_strength(0.01);
        let [r, g, b] = ca.channel_coords(1.0, 0.0);
        assert_eq!(g, (1.0, 0.0));
        // r2 = 1, jadi merah diskala 1.01 dan biru 0.99
        assert!((r.0 - 1.01).abs() < 1e-6);
        assert!((b.0 - 0.99).abs() < 1e-6);
    }

    #[test]
    fn geseran_membesar_ke_tepi() {
        let ca = ChromaticAberration::from_strength(0.01);
        let dekat = ca.channel_coords(0.2, 0.0)[0].0 - 0.2;
        let jauh = ca.channel_coords(0.9, 0.0)[0].0 - 0.9;
        assert!(jauh > dekat * 10.0);
    }
}
