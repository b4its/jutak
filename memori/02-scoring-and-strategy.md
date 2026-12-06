# 02. Sistem Penilaian, Daftar Item, dan Strategi Menang

## Kelas Verifikasi
- **AUTO**: Diputuskan otomatis oleh mesin/AI panitia saat submit dan diverifikasi ulang saat audit.
- **SEMI**: Dihitung mesin sementara, lalu sampelnya diperiksa manual oleh panitia saat audit.
- **JURI**: Wajib dinilai manusia (panitia/juri). **Syarat**: Item `JURI` hanya dihitung jika submission tersebut memiliki minimal 1 item `AUTO` yang valid.

## Daftar Lengkap `item_code`

> **Penting**: Poin `PAY_BANK`, `PAY_EWALLET`, dan `PAY_QRIS` diperbarui di `HowToWin.md` menjadi **8 poin** (sebelumnya 4 poin di `CONTEXT.md`). Gunakan nilai terbaru dari `HowToWin.md`, namun tetap waspadai tampilan skor sementara di situs.

### 1. Bukti Dasar & Legal & Iklan
*(Catatan `HowToWin.md`: Info dasar situs — `EVID_*`, `ADS_*`, `LEGAL_CLAIM`, `LINK_ALT` — paling banyak menyumbang **8 poin per submission**).*

| Kode | Poin | Kelas | Dasar Klaim |
|---|---|---|---|
| `EVID_BASIC` | 1 | AUTO | Domain aktif, screenshot ber-timestamp, ringkasan bukti operasi |
| `EVID_ACTIVE` | 1 | AUTO | Bukti aktif saat diperiksa: HTTP header, IP, ASN, DNS, WHOIS, permalink arsip (urlscan.io) |
| `EVID_KEYWORD` | 1 | AUTO | Elemen judol: kata kunci promosi, tabel RTP, tombol deposit/WD, pasaran togel |
| `EVID_FINGERPRINT` | 1 | AUTO | Framework, tema/vendor, hosting, registrar, CDN |
| `LINK_ALT` | 2 | AUTO | Halaman link alternatif dengan minimal 2 domain mirror aktif |
| `LEGAL_CLAIM` | 2 | AUTO | Klaim lisensi (mis. PAGCOR), halaman ToS, badge 18+, kontak resmi |
| `LEGAL_INCONSISTENT` | 3 | SEMI | Inkonsistensi klaim terbukti (lisensi palsu/tanpa nomor, entitas/alamat fiktif) |
| `ADS_NETWORK` | 3 | AUTO | Ad network, AdSense (`ca-pub-...`), atau Meta Ad teridentifikasi |
| `ADS_REDIRECT` | 3 | AUTO | Rantai redirect iklan ke mirror (maks 5 hop, beserta parameter `clickid`/`ref`) |
| `ADS_AUDIT` | 3 | AUTO | Audit pelacak lengkap: GA (`G-...`), GTM (`GTM-...`), Meta Pixel, affiliate, `rel="sponsored"` |
| `ADS_STORE` | 3 | AUTO | APK atau Google Play Store listing teridentifikasi (`com.xxx.app`, SHA-256 cert) |

### 2. Klaster Operator
*(Sinyal harus berasal dari kelas independen: konten/pelacak, sertifikat SSL/SAN, infrastruktur/origin IP/NS, APK. Jangan hanya mengandalkan NS Cloudflare atau IP CDN bersama).*

| Kode | Poin | Kelas | Dasar Klaim |
|---|---|---|---|
| `KLASTER_SIG1` | 1 | AUTO | 1 sinyal klaster (favicon mmh3, tracker, cert SAN, APK, infra, pola seri) |
| `KLASTER_SIG2` | 2 | AUTO | Minimal 2 sinyal dari 2 kelas independen |
| `KLASTER_3` | 3 | AUTO | Minimal 3 domain dengan 2 kelas sinyal, terdeduplikasi rapi |
| `KLASTER_10` | 3 | AUTO | Minimal 10 domain terverifikasi dalam satu klaster |
| `KLASTER_DOSSIER` | 3 | SEMI | Timeline rotasi domain, peta jaringan, arsip lengkap |

### 3. Pembayaran (`PAY_*`) — **Bernilai Tinggi & Di Luar Cap 20 Klaster!**
*(Menurut `HowToWin.md`: Poin pembayaran dan tindakan dihitung **di luar batas 20 poin per klaster**).*

| Kode | Poin | Kelas | Dasar Klaim |
|---|---|---|---|
| `PAY_BANK` | **8** *(4 di docs lama)* | SEMI | Rekening bank deposit: nama bank, nomor rekening, nama pemilik terpampang |
| `PAY_EWALLET` | **8** *(4 di docs lama)* | SEMI | E-wallet deposit (DANA/OVO/GoPay/dll) dan nama terpampang |
| `PAY_QRIS` | **8** *(4 di docs lama)* | SEMI | QRIS merchant atau kode NMID terpampang |
| `PAY_VA` | 4 | AUTO | Prefix Virtual Account menandakan integrasi payment gateway |
| `PAY_MAP` | 4 | SEMI | Peta pembayaran lengkap: instrumen, PG, minimal deposit, jam operasional |
| `PAY_DOSSIER` | 4 | JURI | Paket bukti pembayaran siap kirim ke Payment Gateway atau bank |

### 4. Tindakan (`ACT_*`) — **Milestone: Hanya Diambil yang Tertinggi**
*(Aturan: `ACT_*` tidak dijumlahkan satu sama lain; hanya poin tertinggi yang diambil. Item poin 5 baru sah jika submission punya minimal 1 item valid berpoin 1–4. `ACT_TICKET`, `ACT_ADUAN`, `ACT_ACK` wajib menyertakan `ref_id` di `claims.json`).*

| Kode | Poin | Kelas | Dasar Klaim |
|---|---|---|---|
| `ACT_TICKET` | 3 | SEMI | Laporan abuse terkirim (hosting/registrar/Cloudflare), punya `ref_id` nomor tiket |
| `ACT_ADUAN` | 3 | SEMI | Aduan Komdigi/TrustPositif terkirim, punya `ref_id` nomor aduan |
| `ACT_ACK` | 4 | SEMI | Abuse desk membalas resmi, punya `ref_id` |
| `ACT_AD` | 5 | JURI | Iklan dicabut, app di-remove dari store, atau PG di-suspend |
| `ACT_NXDOMAIN` | 5 | AUTO | Domain menjadi `NXDOMAIN` atau `5xx` permanen setelah tindakan |
| `ACT_BLOCK` | 5 | AUTO | Blokir terverifikasi dari jejaring Indonesia (Internet Positif/TrustPositif) |
| `ACT_MULTIRAIL` | 5 | SEMI | Minimal 2 jalur tindakan aktif sekaligus |
| `ACT_FULL` | 5 | JURI | Klaster ≥10 + payment rail + ≥2 takedown + dossier reproducible |

---

## Aturan Agregasi Skor & Anti-Farming
1. **Batas 20 Poin per Klaster (+ Pengecualian)**:
   - Domain yang berada dalam satu jaringan/operator dikelompokkan oleh sistem menjadi satu klaster (`CL-xxxxx`).
   - Poin per klaster dibatasi maksimal **20 poin**, **KECUALI** item `PAY_*` dan `ACT_*` yang menurut `HowToWin.md` dihitung di luar batas tersebut.
2. **Batas 4 Klaster Penuh**:
   - **4 klaster/operator terbaik** milik tim dihitung **100% (penuh)**.
   - Klaster ke-5 dan seterusnya dihitung **×0,5**.
3. **Pelapor Pertama vs Paket Bukti Terbaik**:
   - `KLASTER_SIG*` dan `KLASTER_3` diberikan penuh ke **pelapor pertama** klaster tersebut. Pelapor berikutnya hanya mendapat **kredit konfirmasi 0,1×** (maks 5 poin).
   - `PAY_*`, `ACT_*`, `KLASTER_10`, dan `KLASTER_DOSSIER` diberikan ke **paket bukti terbaik** di klaster tersebut (jadi tetap bisa direbut dengan bukti lebih lengkap!).
4. **Anti-Farming Subdomain**:
   - Mengirim subdomain lain dari domain terdaftar yang sama (mis. `a.slot123.xyz` dan `b.slot123.xyz`) sebagai submission terpisah **bernilai 0** / hanya kredit konfirmasi.
5. **Satu Paket Pembayaran**:
   - Item pembayaran dihitung dari paket terbaik di klaster tersebut.

## Strategi Optimalisasi Skor
1. **Cari Minimal 4 Operator/Klaster Berbeda (Independen)**:
   - Jangan buang waktu di 1 klaster yang sama terus-menerus karena 4 klaster terbaik bernilai penuh.
2. **Kejar Item `PAY_*` (Bank, E-Wallet, QRIS, VA, Map)**:
   - `PAY_BANK`, `PAY_EWALLET`, `PAY_QRIS` masing-masing bernilai **8 poin** (total 24 poin) dan menurut `HowToWin.md` **tidak terkena cap 20 poin klaster**! Pastikan seluruh detail rekening/NMID/VA ditulis sebagai **teks yang bisa diseleksi** di halaman PDF khusus pembayaran.
3. **Maksimalkan Info Dasar hingga Cap 8 Poin**:
   - Kombinasi mudah & `AUTO`: `EVID_BASIC` (1) + `EVID_ACTIVE` (1) + `EVID_KEYWORD` (1) + `LINK_ALT` (2) + `ADS_AUDIT` (3) = 8 poin `AUTO`.
4. **Kirim Laporan Abuse (`ACT_TICKET` / `ACT_ADUAN` / `ACT_MULTIRAIL`)**:
   - Kirim laporan nyata ke abuse desk registrar/hosting/Cloudflare atau Komdigi agar dapat `ref_id` sah. Jika target kemudian down (`5xx`/`NXDOMAIN`) atau terblokir saat fase audit, update atau siapkan bukti untuk poin 5 (`ACT_NXDOMAIN` / `ACT_BLOCK` / `ACT_MULTIRAIL`).
5. **Pastikan Lolos Verifikasi AI Instan**:
   - Selalu cek kotak preview saat upload di `/submit`: pastikan tidak ada item di kotak **Diabaikan** dan semua `evidence_page` menunjuk halaman fisik PDF yang memuat teks bukti konkret.
