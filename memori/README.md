# Memori Konteks: Hackathon 303 (IMPHNEN) & Proyek JUTAK

Direktori ini berisi pemahaman lengkap dan mendalam mengenai kompetisi **Hackathon 303: Berantas Web Ilegal di Indo** (IMPHNEN, didukung AMD & Netra Runtime, 5–6 Desember 2026) serta konteks teknis repositori **JUTAK (Judol Attack)**.

## Daftar Isi

1. **[01-competition-rules.md](./01-competition-rules.md)** — Aturan resmi lomba, jadwal, syarat tim, akses AI Netra (`deepseek/deepseek-v4.1-flash:uncensored`), mekanisme submit/update/cooldown, penalti, audit panitia, serta catatan perbedaan antar dokumen panduan.
2. **[02-scoring-and-strategy.md](./02-scoring-and-strategy.md)** — Daftar lengkap `item_code`, poin, kelas verifikasi (`AUTO`/`SEMI`/`JURI`), aturan cap (20 poin/klaster, pengecualian `PAY_*` & `ACT_*`, cap 8 poin info dasar), aturan 4 klaster penuh & 60 submission, serta strategi optimasi skor maksimal.
3. **[03-submission-format-and-dossier.md](./03-submission-format-and-dossier.md)** — Spesifikasi `claims.json`, syarat Dossier PDF (text layer, maks 25 MB, redaksi PII), cara kerja AI penilai panitia, dan struktur halaman dossier berdasarkan `contoh-submission.pdf`.
4. **[04-project-jutak-context.md](./04-project-jutak-context.md)** — Arsitektur proyek `jutak` (Rust backend, SvelteKit frontend, Docker/Makefile), dataset yang tersedia di `media/`, dan temuan ketidaksesuaian kode item pada `hackathonPlaybook.ts`.

## Ringkasan Kritis (Cheat Sheet)

- **Batas Waktu Submit**: **Senin, 7 Desember 2026, 00.00 WIB** (mengikuti `HowToWin.md` dari situs live; catatan: API key Netra disebut berlaku paling lambat 6 Des 23.59 WIB / dicabut saat batas submit).
- **1 Submission**: `seed_domain` (lowercase, tanpa `www`/path/port) + `claims.json` (maks 64 KB, 1–40 item) + `dossier.pdf` (maks 25 MB, **wajib ada text layer**).
- **Jeda & Kuota**: Jeda **5 menit** antar submit (baru maupun update). Maks **5 kali update** per seed domain. Submission ke-1 s.d. 60 bernilai **1x**, ke-61+ bernilai **0,5x**.
- **Aturan Pembuat Skor 0**:
  1. `ai_used` di `claims.json` **wajib menyebut `deepseek`** (jika tidak, seluruh submission = 0).
  2. Bukti di PDF hanya berupa gambar/scan tanpa teks yang bisa diseleksi (AI tidak bisa memvalidasi otomatis).
  3. `evidence_page` menunjuk halaman fisik PDF yang salah atau melebihi jumlah halaman PDF.
  4. Mengklaim item `DEEP_*` (akses `.git`, `.env`, log, panel admin) — **ditolak** di `imphnen.dev`.
- **Sumber Kebenaran Aturan**: `panduan/HowToWin.md` (aturan live terbaru) > `panduan/CONTEXT.md` (disesuaikan situs) > `panduan/playbook-peserta-hackathon-303-langkah.pdf`.
