# 01. Aturan Kompetisi Hackathon 303

## Informasi Umum
- **Nama Acara**: Hackathon 303: Berantas Web Ilegal di Indo
- **Penyelenggara**: IMPHNEN, didukung oleh **AMD** dan **Netra Runtime**.
- **Tujuan**: Menemukan, memverifikasi, dan mendokumentasikan web ilegal di Indonesia (judi daring / `judol`, `penipuan`, `ilegal_lain`) dengan bukti publik yang cukup kuat dan *reproducible* untuk ditindaklanjuti pihak berwenang/infrastruktur.
- **Prinsip Utama**: Yang dinilai adalah **kualitas dan keterulangan (reproducibility) bukti**, bukan sekadar kuantitas URL.
- **Situs Resmi**: `imphnen.dev/hackaton-anti-judol` (halaman `/daftar`, `/tim`, `/submit`, `/papan`).
- **Total Hadiah**: Rp 55 juta (terlihat di screenshot halaman utama pada Playbook PDF).

## Jadwal (WIB)
> **Catatan Perbedaan Dokumen**: `CONTEXT.md` (dari Handbook v1.0, 3 Des) menyebut tutup 6 Des 00.00 WIB, sedangkan `HowToWin.md` (diambil 6 Des 12:45) dan `playbook-peserta-hackathon-303-langkah.pdf` menyebut perpanjangan/jadwal live hingga **Senin, 7 Desember 2026 pukul 00.00 WIB** (atau 6 Des 23.59 WIB).

| Waktu | Tahap | Keterangan |
|---|---|---|
| 25 Nov – 4 Des 18.00 WIB | Pendaftaran & pembentukan tim | 1–4 orang per tim (boleh solo) |
| 5 Des – 7 Des 00.00 WIB | Fase submit | Skor sementara tampil di `/papan`; tidak ada perpanjangan setelah tutup |
| 6 – 14 Des 2026 | Audit panitia | Audit atas **50 submission/tim teratas** + slot wildcard |
| 14 Des 00.00 WIB | Pengumuman final | Skor final dipakai untuk penentuan juara & hadiah |
| +3×24 jam pasca pengumuman | Kewajiban Top 20 & Juara 1–3 | Wajib serahkan daftar tools (termasuk model AI & versi), write-up 500–1500 kata, dan feedback |

## Aturan Tim & Etika
- **Ukuran Tim**: 1–4 orang. WNI atau berdomisili di Indonesia, usia minimal 17 tahun saat hari-H. Satu orang hanya boleh di satu tim.
- **Kontak**: Email ketua tim menjadi identitas akun, penerima API key, dan kanal resmi panitia. Saat audit, panitia dapat menghubungi tim dan wajib dibalas dalam **2×24 jam**.
- **Sumber Bukti Publik Saja**:
  - Dilarang login ke panel admin, membuka file yang tidak dipublikasikan (`.env`, `.git`, log server), atau mengubah situs target.
  - Item `DEEP_*` dari handbook lama **ditolak** oleh sistem `imphnen.dev`.
- **Publikasi & Privasi (Redaksi PII)**:
  - Dossier dianggap **dokumen publik**.
  - Nama pemilik rekening, nomor rekening bank, nomor e-wallet bisnis, dan NMID QRIS yang terpampang terbuka di halaman publik situs (mis. `/deposit`) **boleh ditampilkan**.
  - Data pribadi korban atau pengguna (NIK, nomor HP pribadi, alamat, email pribadi) dan kredensial **wajib diredaksi**.
- **Penalti & Diskualifikasi**:
  - Setiap temuan palsu atau manipulasi yang dikonfirmasi panitia: **-2 poin**.
  - Penalti berulang berujung **diskualifikasi** (keluar dari papan skor).

## Akses AI Wajib (Netra Runtime)
- **Endpoint (OpenAI-compatible)**: `https://api.netraruntime.com/v1` (chat completions: `/v1/chat/completions`).
- **Model**: `deepseek/deepseek-v4.1-flash:uncensored`
- **Rate Limit**: 30 request/menit per API key (kelebihan dibalas HTTP `429`).
- **Masa Berlaku**: Sejak pembukaan hingga batas submit (6 Des 23.59 WIB / dicabut otomatis saat submit ditutup).
- **Keamanan**: Jangan kirim data pribadi (PII) atau kredensial ke model. Jangan bocorkan API key ke PDF, screenshot, repo publik, atau chat grup.
- **Kewajiban Bukti Pemakaian AI**:
  - Tercatat di log pemakaian key panitia, **DAN/ATAU**
  - Field `ai_used` di `claims.json` **wajib menyebut `deepseek`** (contoh: `"deepseek/deepseek-v4.1-flash:uncensored via Netra (api.netraruntime.com)"`), disertai ringkasan singkat di bagian Metode pada dossier PDF.
  - **Jika `ai_used` tidak menyebut `deepseek`, seluruh submission otomatis bernilai 0.**

## Kuota, Jeda, dan Update Submission
- **Jeda antar submit**: **5 menit (300 detik)** per tim — berlaku baik untuk submission baru maupun update (ditegakkan di server, buka tab baru tidak membantu).
- **Update per seed**: Maksimal **5 kali** update untuk `seed_domain` yang sama. Update menimpa `claims.json` dan PDF lama, tidak terkena jeda... *(koreksi dari Playbook hal. 10 & 13: Playbook hal. 10 menyatakan "Setelah submit apa pun, baru atau update, tim harus menunggu 5 menit", sedangkan HowToWin.md menyebut update tidak kena jeda. Antisipasi selalu adanya jeda 5 menit di server).*
- **Batas jumlah submission**: Tidak dibatasi secara keras, tetapi **submission ke-1 s.d. 60 bernilai penuh (1x)**, sedangkan **submission ke-61 dan seterusnya bernilai 0,5x**.
- **Tie-breaker**: Jika skor akhir sama, tim yang mencapai poin terakhirnya **lebih dulu** (berdasarkan jam submit, bukan jam dinilai) berada di peringkat lebih atas.
