// Cek cepat: cargo run --example cek_cube -- <file.cube>
// Membaca file .cube asli lalu mencetak ukuran dan contoh hasil sampling.

use rust_core::lut::Lut3d;

fn main() {
    let path = std::env::args()
        .nth(1)
        .expect("pakai: cek_cube <file.cube>");
    let text = std::fs::read_to_string(&path).expect("file tidak bisa dibaca");
    let lut = Lut3d::parse_cube(&text).expect("parse .cube gagal");
    println!(
        "{}: ukuran {}, domain {:?}..{:?}",
        path, lut.size, lut.domain_min, lut.domain_max
    );
    println!("abu tengah 0.5 -> {:?}", lut.sample([0.5, 0.5, 0.5]));
    println!("intensitas 0.7 -> {:?}", lut.apply([0.5, 0.5, 0.5], 0.7));
}
