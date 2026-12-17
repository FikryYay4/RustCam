//! Parser LUT format .cube (Adobe Cube) dan sampling trilinear.
//! Urutan data di file .cube: merah berubah paling cepat, lalu hijau, lalu biru.

use std::fmt;

#[derive(Debug, Clone, PartialEq)]
pub enum LutError {
    UkuranTidakAda,
    UkuranTidakValid(String),
    BarisTidakValid(String),
    JumlahDataSalah { diharapkan: usize, ditemukan: usize },
    DomainTidakValid,
}

impl fmt::Display for LutError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LutError::UkuranTidakAda => write!(f, "LUT_3D_SIZE tidak ditemukan di file .cube"),
            LutError::UkuranTidakValid(s) => write!(f, "LUT_3D_SIZE tidak valid: {s}"),
            LutError::BarisTidakValid(s) => write!(f, "baris data LUT tidak valid: {s}"),
            LutError::JumlahDataSalah {
                diharapkan,
                ditemukan,
            } => {
                write!(
                    f,
                    "jumlah baris RGB salah: diharapkan {diharapkan}, ditemukan {ditemukan}"
                )
            }
            LutError::DomainTidakValid => write!(f, "DOMAIN_MIN harus lebih kecil dari DOMAIN_MAX"),
        }
    }
}

impl std::error::Error for LutError {}

#[derive(Debug, Clone)]
pub struct Lut3d {
    pub size: usize,
    pub domain_min: [f32; 3],
    pub domain_max: [f32; 3],
    // data diindeks [b][g][r] diratakan: indeks = (b * size + g) * size + r
    data: Vec<[f32; 3]>,
}

impl Lut3d {
    pub fn parse_cube(text: &str) -> Result<Self, LutError> {
        let mut size: Option<usize> = None;
        let mut domain_min = [0.0f32; 3];
        let mut domain_max = [1.0f32; 3];
        let mut data: Vec<[f32; 3]> = Vec::new();

        for raw_line in text.lines() {
            let line = raw_line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let mut parts = line.split_whitespace();
            let first = parts.next().unwrap_or("");
            match first {
                "TITLE" => continue,
                "LUT_3D_SIZE" => {
                    let v = parts
                        .next()
                        .ok_or_else(|| LutError::UkuranTidakValid(line.into()))?;
                    let n: usize = v
                        .parse()
                        .map_err(|_| LutError::UkuranTidakValid(line.into()))?;
                    if n < 2 {
                        return Err(LutError::UkuranTidakValid(line.into()));
                    }
                    size = Some(n);
                }
                "DOMAIN_MIN" => domain_min = parse_tiga_angka(&mut parts, line)?,
                "DOMAIN_MAX" => domain_max = parse_tiga_angka(&mut parts, line)?,
                // kata kunci lain yang dikenal tapi tidak dipakai di sini
                "LUT_1D_SIZE" | "LUT_1D_INPUT_RANGE" | "LUT_3D_INPUT_RANGE" => continue,
                _ => {
                    // baris data RGB
                    let mut nilai = [0.0f32; 3];
                    nilai[0] = first
                        .parse()
                        .map_err(|_| LutError::BarisTidakValid(line.into()))?;
                    for slot in nilai.iter_mut().skip(1) {
                        let v = parts
                            .next()
                            .ok_or_else(|| LutError::BarisTidakValid(line.into()))?;
                        *slot = v
                            .parse()
                            .map_err(|_| LutError::BarisTidakValid(line.into()))?;
                    }
                    data.push(nilai);
                }
            }
        }

        let size = size.ok_or(LutError::UkuranTidakAda)?;
        for i in 0..3 {
            if domain_max[i] <= domain_min[i] {
                return Err(LutError::DomainTidakValid);
            }
        }
        let diharapkan = size * size * size;
        if data.len() != diharapkan {
            return Err(LutError::JumlahDataSalah {
                diharapkan,
                ditemukan: data.len(),
            });
        }
        Ok(Self {
            size,
            domain_min,
            domain_max,
            data,
        })
    }

    fn titik(&self, r: usize, g: usize, b: usize) -> [f32; 3] {
        self.data[(b * self.size + g) * self.size + r]
    }

    /// Ambil warna hasil LUT dengan interpolasi trilinear.
    /// Input di luar domain dijepit ke tepi domain.
    pub fn sample(&self, rgb: [f32; 3]) -> [f32; 3] {
        let n = self.size;
        let mut pos = [0.0f32; 3];
        for i in 0..3 {
            let t = (rgb[i] - self.domain_min[i]) / (self.domain_max[i] - self.domain_min[i]);
            pos[i] = t.clamp(0.0, 1.0) * (n - 1) as f32;
        }
        let lo = [
            (pos[0].floor() as usize).min(n - 2),
            (pos[1].floor() as usize).min(n - 2),
            (pos[2].floor() as usize).min(n - 2),
        ];
        let frac = [
            pos[0] - lo[0] as f32,
            pos[1] - lo[1] as f32,
            pos[2] - lo[2] as f32,
        ];

        let mut hasil = [0.0f32; 3];
        // delapan sudut kubus kecil di sekitar titik, dibobot jaraknya
        for db in 0..2 {
            for dg in 0..2 {
                for dr in 0..2 {
                    let bobot = bobot_sudut(frac[0], dr)
                        * bobot_sudut(frac[1], dg)
                        * bobot_sudut(frac[2], db);
                    let titik = self.titik(lo[0] + dr, lo[1] + dg, lo[2] + db);
                    for i in 0..3 {
                        hasil[i] += titik[i] * bobot;
                    }
                }
            }
        }
        hasil
    }

    /// Terapkan LUT lalu campur dengan warna asli sesuai intensitas 0..1.
    /// Intensitas 0 berarti warna asli, 1 berarti LUT penuh.
    pub fn apply(&self, rgb: [f32; 3], intensity: f32) -> [f32; 3] {
        let t = intensity.clamp(0.0, 1.0);
        let graded = self.sample(rgb);
        [
            rgb[0] + (graded[0] - rgb[0]) * t,
            rgb[1] + (graded[1] - rgb[1]) * t,
            rgb[2] + (graded[2] - rgb[2]) * t,
        ]
    }
}

fn bobot_sudut(frac: f32, sudut_atas: usize) -> f32 {
    if sudut_atas == 1 {
        frac
    } else {
        1.0 - frac
    }
}

fn parse_tiga_angka<'a>(
    parts: &mut impl Iterator<Item = &'a str>,
    line: &str,
) -> Result<[f32; 3], LutError> {
    let mut hasil = [0.0f32; 3];
    for slot in hasil.iter_mut() {
        let v = parts
            .next()
            .ok_or_else(|| LutError::BarisTidakValid(line.into()))?;
        *slot = v
            .parse()
            .map_err(|_| LutError::BarisTidakValid(line.into()))?;
    }
    Ok(hasil)
}

#[cfg(test)]
mod tests {
    use super::*;

    // LUT identitas ukuran 2: warna keluar sama dengan warna masuk
    const CUBE_IDENTITAS: &str = "\
TITLE \"identitas\"
LUT_3D_SIZE 2
DOMAIN_MIN 0.0 0.0 0.0
DOMAIN_MAX 1.0 1.0 1.0
0 0 0
1 0 0
0 1 0
1 1 0
0 0 1
1 0 1
0 1 1
1 1 1
";

    fn dekat(a: [f32; 3], b: [f32; 3]) -> bool {
        (0..3).all(|i| (a[i] - b[i]).abs() < 1e-6)
    }

    #[test]
    fn parse_cube_identitas() {
        let lut = Lut3d::parse_cube(CUBE_IDENTITAS).unwrap();
        assert_eq!(lut.size, 2);
        assert_eq!(lut.domain_min, [0.0, 0.0, 0.0]);
        assert_eq!(lut.domain_max, [1.0, 1.0, 1.0]);
    }

    #[test]
    fn sampling_identitas_di_tengah() {
        let lut = Lut3d::parse_cube(CUBE_IDENTITAS).unwrap();
        assert!(dekat(lut.sample([0.25, 0.5, 0.75]), [0.25, 0.5, 0.75]));
        assert!(dekat(lut.sample([0.0, 0.0, 0.0]), [0.0, 0.0, 0.0]));
        assert!(dekat(lut.sample([1.0, 1.0, 1.0]), [1.0, 1.0, 1.0]));
    }

    #[test]
    fn sampling_trilinear_membalik_merah() {
        // LUT yang membalik kanal merah saja
        let text = "\
LUT_3D_SIZE 2
1 0 0
0 0 0
1 1 0
0 1 0
1 0 1
0 0 1
1 1 1
0 1 1
";
        let lut = Lut3d::parse_cube(text).unwrap();
        assert!(dekat(lut.sample([0.2, 0.3, 0.4]), [0.8, 0.3, 0.4]));
    }

    #[test]
    fn intensitas_nol_dan_setengah() {
        let lut = Lut3d::parse_cube(CUBE_IDENTITAS).unwrap();
        // identitas, jadi intensitas berapa pun hasilnya sama
        assert!(dekat(lut.apply([0.2, 0.4, 0.6], 0.0), [0.2, 0.4, 0.6]));
        assert!(dekat(lut.apply([0.2, 0.4, 0.6], 0.5), [0.2, 0.4, 0.6]));
    }

    #[test]
    fn domain_menggeser_input() {
        let text = CUBE_IDENTITAS.replace("DOMAIN_MAX 1.0 1.0 1.0", "DOMAIN_MAX 2.0 2.0 2.0");
        let lut = Lut3d::parse_cube(&text).unwrap();
        // input 1.0 adalah tengah domain 0..2
        assert!(dekat(lut.sample([1.0, 1.0, 1.0]), [0.5, 0.5, 0.5]));
        // input di luar domain dijepit
        assert!(dekat(lut.sample([9.0, -1.0, 1.0]), [1.0, 0.0, 0.5]));
    }

    #[test]
    fn parse_gagal_tanpa_ukuran() {
        assert!(matches!(
            Lut3d::parse_cube("0 0 0\n"),
            Err(LutError::UkuranTidakAda)
        ));
    }

    #[test]
    fn parse_gagal_jumlah_data_kurang() {
        let text = "LUT_3D_SIZE 2\n0 0 0\n1 1 1\n";
        match Lut3d::parse_cube(text) {
            Err(LutError::JumlahDataSalah {
                diharapkan: 8,
                ditemukan: 2,
            }) => {}
            lain => panic!("hasil tidak terduga: {lain:?}"),
        }
    }
}
