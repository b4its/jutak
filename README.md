## JUTAK - Judol Attack

JUTAK Data Studio untuk preprocessing dataset CSV/JSON dan menyerang target yang sudah diunggah.

### Attack Console (`/attack`)

- Mengekstrak URL/domain dari file CSV/JSON milik pengguna yang sedang aktif.
- Menjalankan serangan HTTP `GET` langsung dari Rust backend (bebas CORS) secara bertahap.
- Menampilkan progress bar per link, progress keseluruhan, status HTTP, latency, redirect, dan error.
- Mendukung antrian, jeda, stop, retry, timeout, serta penyimpanan hasil per IP di browser.
- Setiap IP terisolasi: target, hasil, dan antrian hanya memakai file dari `media/<ip>/`.
- Request aktif per IP diserialisasi di backend, sehingga tab/klien lain dengan IP yang sama tetap antri.
