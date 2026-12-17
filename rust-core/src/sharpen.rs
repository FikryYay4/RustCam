//! Sharpening unsharp mask sederhana untuk buffer RGBA 8-bit.
//! Cara kerjanya: gambar diburamkan sedikit (box blur 3x3), selisihnya
//! dengan gambar asli ditambahkan kembali dengan pengali amount.
//! Kanal alpha tidak diubah.

/// Tajamkan buffer RGBA di tempat.
/// `amount` 0 berarti tidak berubah, 0.5 lembut, 1.0 kuat, di atas itu kasar.
/// Buffer yang ukurannya tidak cocok dengan width*height*4 dibiarkan saja.
pub fn unsharp_mask_rgba(pixels: &mut [u8], width: usize, height: usize, amount: f32) {
    if amount == 0.0 || width < 3 || height < 3 {
        return;
    }
    if pixels.len() != width * height * 4 {
        return;
    }
    let asli = pixels.to_vec();
    for y in 0..height {
        for x in 0..width {
            let idx = (y * width + x) * 4;
            for c in 0..3 {
                // rata-rata 3x3 di sekitar piksel, tepi dijepit ke piksel terdekat
                let mut jumlah = 0u32;
                for dy in -1i32..=1 {
                    for dx in -1i32..=1 {
                        let nx = (x as i32 + dx).clamp(0, width as i32 - 1) as usize;
                        let ny = (y as i32 + dy).clamp(0, height as i32 - 1) as usize;
                        jumlah += asli[(ny * width + nx) * 4 + c] as u32;
                    }
                }
                let buram = jumlah as f32 / 9.0;
                let nilai = asli[idx + c] as f32;
                let hasil = nilai + (nilai - buram) * amount;
                pixels[idx + c] = hasil.round().clamp(0.0, 255.0) as u8;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gambar_rata(w: usize, h: usize, nilai: u8) -> Vec<u8> {
        let mut v = Vec::new();
        for _ in 0..w * h {
            v.extend_from_slice(&[nilai, nilai, nilai, 255]);
        }
        v
    }

    #[test]
    fn amount_nol_tidak_mengubah() {
        let mut px = gambar_rata(4, 4, 100);
        px[0] = 200;
        let sebelum = px.clone();
        unsharp_mask_rgba(&mut px, 4, 4, 0.0);
        assert_eq!(px, sebelum);
    }

    #[test]
    fn gambar_rata_tetap_rata() {
        // tidak ada detail, jadi tidak ada yang ditajamkan
        let mut px = gambar_rata(5, 5, 128);
        unsharp_mask_rgba(&mut px, 5, 5, 1.0);
        assert!(px.iter().all(|&v| v == 128 || v == 255));
    }

    #[test]
    fn titik_terang_jadi_lebih_terang_dan_alpha_tetap() {
        let mut px = gambar_rata(5, 5, 100);
        let tengah = (2 * 5 + 2) * 4;
        px[tengah] = 160;
        px[tengah + 1] = 160;
        px[tengah + 2] = 160;
        unsharp_mask_rgba(&mut px, 5, 5, 1.0);
        assert!(px[tengah] > 160);
        assert_eq!(px[tengah + 3], 255);
    }

    #[test]
    fn ukuran_buffer_salah_dibiarkan() {
        let mut px = vec![10u8; 10];
        unsharp_mask_rgba(&mut px, 4, 4, 1.0);
        assert_eq!(px, vec![10u8; 10]);
    }
}
