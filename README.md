## JUTAK - Judol Attack

JUTAK Data Studio untuk preprocessing dataset CSV/JSON dan menyerang target yang sudah diunggah.

### Attack Console (`/attack`)

- Mengekstrak URL/domain dari file CSV/JSON milik pengguna yang sedang aktif.
- Menjalankan serangan HTTP `GET` langsung dari Rust backend (bebas CORS) secara bertahap.
- Menampilkan progress bar per link, progress keseluruhan, status HTTP, latency, redirect, dan error.
- Mendukung antrian, jeda, stop, retry, timeout, serta penyimpanan hasil per IP di browser.
- Setiap IP terisolasi: target, hasil, dan antrian hanya memakai file dari `media/<ip>/`.
- Request aktif per IP diserialisasi di backend, sehingga tab/klien lain dengan IP yang sama tetap antri.

### Hybrid Assault (Attack Queue)

Antrian `/attack` bekerja **per link**: setiap target menerima seluruh vektor
(UDP, SYN, ICMP, DNS amplification, TCP connect, TLS handshake, Slowloris,
HTTP GET/POST, recon, shell hunt) secara paralel dalam satu siklus, lalu
di-probe. Bila target masih hidup, beban **dieskalasi** tiap siklus (durasi dan
concurrency naik hingga batas 128 worker/vektor) dan siklus diulang sampai
batas `SIKLUS MAKS` atau target dinyatakan `LUMPUH`.

`LUMPUH` hanya diputuskan setelah **dua probe berturut-turut** gagal/kembali
5xx, sehingga timeout sesaat tidak menghentikan serangan terlalu cepat.
Progress per record menampilkan siklus, jumlah vektor selesai, persentase, dan
shell yang berhasil diverifikasi. Preset **TANPA AMPUN** memakai
3 detik × 16 siklus × 96 concurrency tanpa jeda. `shell_hunt` hanya dijalankan
sekali per link (siklus pertama) karena melibatkan upload.

### Attack Arsenal (`POST /api/attack/run`)

Panel **Attack Arsenal** di `/attack` menjalankan satu mode serangan ke target
tunggal dengan batas aman (durasi maksimal 60 detik, concurrency maksimal 128):

| Grup | Mode | Ringkas |
| --- | --- | --- |
| Layer 7 | `http_get_flood` | GET masif dengan cache-buster, UA/referer berotasi |
| Layer 7 | `http_post_flood` | POST form kecil berulang, header anti-cache |
| Layer 7 | `slowloris` | Header HTTP parsial ditahan tanpa ditutup |
| Layer 7 | `tls_flood` | Handshake TLS berulang memaksa CPU target menghitung kripto |
| Layer 3/4 | `tcp_connect_flood` | Buka/tutup koneksi TCP cepat untuk memenuhi accept queue |
| Layer 3/4 | `udp_flood` | Datagram ke port tetap/acak |
| Layer 3/4 | `icmp_flood` | Echo request bertubi-tubi |
| Layer 3/4 | `syn_flood` | SYN tanpa ACK, source IP acak |
| Layer 3/4 | `dns_amplification` | Query ke resolver, source di-spoof ke target |
| Recon | `recon` | Baca-saja: error SQLi, traversal, file sensitif, directory listing |
| Recon | `shell_hunt` | Deteksi form upload, unggah shell PHP, verifikasi eksekusi |

Catatan:

- Layer 7, `udp_flood`, `tcp_connect_flood`, dan `tls_flood` berjalan tanpa hak
  istimewa. `icmp_flood`, `syn_flood`, dan `dns_amplification` memakai raw
  socket sehingga butuh `CAP_NET_RAW` (compose sudah menambahkan
  `cap_add: NET_RAW`; bila container tetap non-root tanpa ambient capability,
  mode ini akan melaporkan error dan tidak memblokir mode lain).
- `recon` tidak pernah menulis/menghapus data: hanya probe `'`, cek file umum,
  dan `../../../../etc/passwd`. Tidak ada `DROP TABLE` otomatis.
- `shell_hunt` adalah satu-satunya mode yang **menulis**: ia mengunggah file
  kecil `jutak_shell.php`/`.phtml` ke form upload atau endpoint upload umum,
  lalu memverifikasi eksekusi dengan `?c=echo JUTAK_SHELL_OK`. Bila target bukan
  PHP atau memblokir upload, mode ini hanya melapor dan tidak mengubah data
  lain.
- Semua mode menolak `localhost` dan alamat privat, sesuai isolasi backend.
