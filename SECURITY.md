# Kebijakan Keamanan

## Melaporkan kerentanan

Jangan membuka issue publik untuk kerentanan. Gunakan fitur
**Report a vulnerability** pada tab Security repo ini (private vulnerability
reporting), atau hubungi pemilik repo secara privat.

## Aturan repo

- Tidak ada secret, token, API key, atau kredensial dalam bentuk apa pun di
  repo ini — termasuk di riwayat commit, contoh, dan screenshot.
- File `.env`, keystore, dan kredensial ditolak lewat `.gitignore` dan
  secret scanning GitHub.
- Perubahan ke branch `main` lewat pull request; force-push tidak diizinkan.
