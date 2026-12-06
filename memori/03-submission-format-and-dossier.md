# 03. Format Submission (`claims.json`) & Dossier PDF

Satu submission yang sah terdiri dari **3 komponen**:
1. `seed_domain` (satu domain utama)
2. `claims.json` (maks 64 KB)
3. Dossier PDF (maks 25 MB, wajib memiliki *text layer*)

---

## Spesifikasi `claims.json`

| Field | Wajib | Format & Aturan |
|---|---|---|
| `seed_domain` | **Ya** | Satu domain huruf kecil, tanpa `http(s)://`, tanpa `www.`, tanpa path/port. Contoh: `"contoh-slot123.xyz"` |
| `category_claim` | **Ya** | Salah satu dari: `"judol"`, `"penipuan"`, `"ilegal_lain"`, `"tidak_yakin"` |
| `found_at` | **Ya** | ISO 8601 dengan zona waktu, maks 24 jam sebelum submit. Contoh: `"2026-12-06T13:00:00+07:00"` |
| `claims` | **Ya** | Array objek `{"item_code": "...", "evidence_page": N}` (1–40 item, tiap kode maksimal 1 kali). `evidence_page` = nomor halaman fisik PDF (mulai dari 1) |
| `ref_id` (di dalam item) | **Ya** (untuk `ACT_TICKET`, `ACT_ADUAN`, `ACT_ACK`) | String nomor tiket, nomor aduan, atau ID balasan resmi |
| `ai_used` | **WAJIB** | Array string menyebut model & kanal AI. **Wajib mengandung kata `"deepseek"`**, misal: `["deepseek/deepseek-v4.1-flash:uncensored via Netra (api.netraruntime.com)"]` |
| `cluster_claim` | Tidak | Array domain lain yang diyakini satu operator (maks 200 domain) |
| `tools_used` | Tidak | Array nama tools yang dipakai (mis. `["curl", "dig", "crt.sh", "urlscan.io"]`) |
| `submission_id`, `team`, `contact` | Tidak | Identitas tim / kontak |

### Contoh Valid (`panduan/contoh-claims.json` yang disesuaikan)
```json
{
  "submission_id": "SUB-000123",
  "team": "Garuda Null",
  "seed_domain": "contoh-slot123.xyz",
  "category_claim": "judol",
  "found_at": "2026-12-06T13:00:00+07:00",
  "claims": [
    {"item_code": "EVID_BASIC", "evidence_page": 3},
    {"item_code": "LINK_ALT", "evidence_page": 4},
    {"item_code": "KLASTER_SIG2", "evidence_page": 4},
    {"item_code": "KLASTER_3", "evidence_page": 4},
    {"item_code": "PAY_BANK", "evidence_page": 5},
    {"item_code": "PAY_QRIS", "evidence_page": 5},
    {"item_code": "PAY_VA", "evidence_page": 5},
    {"item_code": "ADS_NETWORK", "evidence_page": 6},
    {"item_code": "ADS_REDIRECT", "evidence_page": 6},
    {"item_code": "ACT_TICKET", "evidence_page": 7, "ref_id": "HS-2291-XYZ"}
  ],
  "cluster_claim": [
    "slot123-login.com",
    "slot123-rtp.net"
  ],
  "tools_used": ["curl", "crt.sh", "urlscan.io", "Google Ad Library"],
  "ai_used": ["deepseek/deepseek-v4.1-flash:uncensored via Netra (api.netraruntime.com)"],
  "contact": "ketua@example.com"
}
```

---

## Cara Kerja AI Penilai Panitia
- AI membaca halaman PDF yang dirujuk oleh `evidence_page`, **ditambah 1 halaman sebelum dan 1 halaman sesudahnya** sebagai jaring pengaman.
- **Hasil evaluasi AI**:
  - Halaman memuat bukti konkret dalam bentuk teks → **Valid** (poin masuk skor sementara).
  - Halaman tidak memuat bukti / halaman salah → **Invalid** (poin 0).
  - Ragu-ragu / halaman hanya berisi gambar hasil scan tanpa teks → **Menunggu panitia** (belum masuk skor sementara).
- **Penting**: Setiap halaman bukti harus punya **judul topik yang jelas** dan **data bukti sebagai teks yang dapat diseleksi** (nomor rekening, NMID, prefix VA, domain klaster, ID tracker, rantai URL redirect, output `curl`/`dig`/`whois`, nomor tiket). Screenshot berfungsi sebagai pelengkap visual.

---

## Struktur Halaman Dossier PDF (Template 8–10 Halaman)

Berdasarkan `contoh-submission.pdf` (8 halaman) dan `CONTEXT.md`:

| Hal. | Judul / Topik | Isi Wajib (Teks Terstruktur) | Item Terkait |
|---|---|---|---|
| **1** | **Sampul & Ringkasan** | Submission ID, tim, seed domain, kategori, waktu temuan & submit, ringkasan temuan, tabel klaim & poin, pernyataan integritas & penggunaan DeepSeek. | - |
| **2** | **Blok `claims.json`** | Salinan persis isi `claims.json` + pernyataan integritas (sumber publik, tanpa edit DOM, redaksi PII). | - |
| **3** | **Bukti Aktif & Elemen Judol** | Output `curl -sSI`, `dig A/NS`, `whois`, tabel IP/ASN/registrar/origin, permalink `urlscan.io`, screenshot ber-timestamp, serta daftar kata kunci promosi, tabel RTP, tombol Deposit/WD, pasaran togel, min deposit/WD. | `EVID_BASIC`, `EVID_ACTIVE`, `EVID_KEYWORD`, `EVID_FINGERPRINT` |
| **4** | **Klaster Operator & Link Alternatif** | Tabel domain klaster (favicon mmh3, tracker ID, kelas sinyal independen), SAN sertifikat (`crt.sh`), NS pair, Origin IP, APK package & SHA-256, daftar mirror di `/link-alternatif`. | `LINK_ALT`, `KLASTER_SIG1/2`, `KLASTER_3`, `KLASTER_10`, `KLASTER_DOSSIER` |
| **5** | **Instrumen Pembayaran** | Tabel metode deposit dari halaman `/deposit` publik: Bank (nama bank, no. rekening, atas nama), E-wallet (provider, nomor, atas nama), QRIS (NMID, merchant), VA (prefix, format, analisis payment gateway), min deposit, screenshot deposit. | `PAY_BANK`, `PAY_EWALLET`, `PAY_QRIS`, `PAY_VA`, `PAY_MAP`, `PAY_DOSSIER` |
| **6** | **Iklan, Pelacak & Redirect** | ID GA (`G-...`), GTM (`GTM-...`), AdSense (`ca-pub-...`), Meta Pixel, parameter affiliate (`?ref=`, `?clickid=`), atribut `rel="sponsored"`, rantai redirect 1..N hop (≤5 hop) dengan HTTP status & URL. | `ADS_NETWORK`, `ADS_REDIRECT`, `ADS_AUDIT`, `ADS_STORE` |
| **7** | **Tindakan & Klaim Legal** | Tabel laporan abuse (hosting, registrar, Cloudflare, Komdigi) dengan `ref_id` & timestamp, screenshot konfirmasi tiket; serta tabel klaim legal footer (lisensi PAGCOR, badge 18+, ToS, entitas, analisis inkonsistensi). | `LEGAL_CLAIM`, `LEGAL_INCONSISTENT`, `ACT_TICKET`, `ACT_ADUAN`, `ACT_ACK`, `ACT_MULTIRAIL` |
| **8** | **Status Efek & Penutup** | Baseline efek saat submit (Safe Browsing, `site:` indeks Google, status DNS/NXDOMAIN, status Play Store), catatan pekerjaan yang belum diklaim, pernyataan penutup & kontak. | `ACT_NXDOMAIN`, `ACT_BLOCK`, `ACT_AD`, `ACT_FULL` |
