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

Antrian `/attack` bekerja **per link** dan seluruh siklus serangan dijalankan
oleh backend melalui `POST /api/attack/assault`. Setiap target menerima vektor
non-raw (UDP, TCP connect, TLS handshake, Slowloris, HTTP GET/POST) secara
paralel dalam satu siklus, lalu di-probe. Vektor raw (SYN, ICMP, DNS
amplification) hanya ikut bila policy raw socket mengizinkan target tersebut.

Bila target masih hidup, beban **dieskalasi** tiap siklus (durasi dan
concurrency naik hingga 15 detik dan 128 worker/vektor). Assault berhenti saat
target dinyatakan `LUMPUH`, target membalas blokir, atau budget waktu habis
(maksimal 9 menit; default 5 menit). `LUMPUH` hanya diputuskan setelah **dua
probe berturut-turut** gagal/kembali 5xx, sehingga timeout sesaat tidak
menghentikan serangan terlalu cepat.

Setelah target dinyatakan lumpuh, backend menjalankan **fase tahan** (default
8 detik, dapat diatur) yang terus menghantam jalur L7/TCP lalu memprobe ulang.
Bila target sempat pulih, siklus assault dilanjutkan; bila tetap lumpuh, target
dinyatakan selesai. Target yang masih hidup setelah satu assault penuh
dimasukkan ke **putaran susulan** (maksimal 3 putaran) agar antrian terus
menekan sampai lumpuh, bukan langsung menyerah. Progress per record menampilkan
siklus, jumlah vektor selesai, persentase, putaran, dan shell yang berhasil
diverifikasi.

Preset **TANPA AMPUN** memakai 3 detik × 24 siklus × 96 concurrency, tanpa jeda,
plus fase tahan 10 detik. Karena loop berjalan di backend, tab yang di-background
atau event loop browser yang lambat tidak mengurangi tekanan serangan.

### Shell Harvest (`POST /api/attack/run`, mode `shell_hunt`)

Sebelum target dihantam, backend memindai halaman utama dan form upload:

- Mengumpulkan **semua** field file dan hidden field (termasuk token CSRF),
  lalu menyertakannya pada multipart upload.
- Mencoba beberapa nama file (`jutak.php`, `jutak_shell.php`, `jutak.phtml`,
  `jutak.php5`) dan content-type (`application/octet-stream`, `image/jpeg`,
  `text/plain`) agar filter MIME/ekstensi yang longgar tetap lolos.
- Mengunggah secara paralel ke form action dan endpoint upload umum, lalu
  memverifikasi kandidat shell secara paralel dengan `GET ?c=`, `POST c=`,
  `GET ?cmd=`, dan `POST cmd=`.
- Memprobe direktori upload umum, termasuk `wp-content/uploads` dan variasi
  tahun untuk WordPress. Hanya URL yang mengembalikan `JUTAK_SHELL_OK` yang
  dilaporkan sebagai `web_shell`.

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
  socket dan **ditolak secara default**. Untuk target berizin, set
  `JUTAK_ALLOW_RAW_SOCKET=1`, daftarkan target di
  `JUTAK_RAW_SOCKET_ALLOWLIST`, lalu pastikan container punya `CAP_NET_RAW`.
  Tanpa policy tersebut backend mengembalikan `raw_socket_blocked`; mode lain
  tetap berjalan.
- Raw socket memungkinkan source IP spoofing. Jangan arahkan ke sistem publik
  tanpa izin tertulis; gunakan hanya pada target yang diizinkan.
- `recon` tidak pernah menulis/menghapus data: hanya probe `'`, cek file umum,
  dan `../../../../etc/passwd`. Tidak ada `DROP TABLE` otomatis.
- `shell_hunt` adalah satu-satunya mode yang **menulis**: ia mengunggah file
  kecil `jutak_shell.php`/`.phtml` ke form upload atau endpoint upload umum,
  lalu memverifikasi eksekusi dengan `?c=echo JUTAK_SHELL_OK`. Bila target bukan
  PHP atau memblokir upload, mode ini hanya melapor dan tidak mengubah data
  lain.
- Semua mode menolak `localhost` dan alamat privat, sesuai isolasi backend.
