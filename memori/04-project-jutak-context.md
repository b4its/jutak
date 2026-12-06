# 04. Konteks Teknis Proyek JUTAK (`jutak`)

Repositori `/home/kuroxi/programming/imphnen/jutak` adalah aplikasi **JUTAK Data Studio (Judol Attack)** yang dibangun tim untuk memproses dataset domain/URL judol dan melakukan pengujian/penyerangan terhadap target.

## Arsitektur & Tech Stack

- **Backend (`backend/`)**: Rust (`edition = "2024"`), Axum `0.8.9`, Tokio, Reqwest (`rustls-tls`, `http2`), Socket2.
  - File sumber utama: `main.rs`, `attack.rs`, `flood.rs`, `merge.rs`, `storage.rs`.
  - Mendukung isolasi file per IP klien di direktori `media/<ip>/`.
  - Endpoint utama (`backend/src/main.rs`):
    - Upload & Manajemen Media: `/api/upload/session`, `/api/upload/chunk`, `/api/upload`, `/api/media`, `/api/media/rename`, `/api/media/delete`, `/api/merge`
    - Attack & Recon: `/api/attack/targets`, `/api/attack/probe`, `/api/attack/run`, `/api/attack/assault`
    - Healthcheck: `/api/health`
  - Mode serangan di `Attack Arsenal`:
    - Layer 7: `http_get_flood`, `http_post_flood`, `slowloris`, `tls_flood`
    - Layer 3/4: `tcp_connect_flood`, `udp_flood`, `icmp_flood`, `syn_flood`, `dns_amplification` (raw socket butuh `CAP_NET_RAW`)
    - Recon: `recon` (read-only probe), `shell_hunt` (uji form upload)
  - Semua mode menolak `localhost` dan IP privat.
- **Frontend (`frontend/`)**: SvelteKit (`@sveltejs/adapter-static`), Svelte 5, TypeScript, Vite.
  - Halaman/Routes:
    - `/` (`+page.svelte`)
    - `/preprocessing` — Upload chunked hingga 4 GB, preview/edit/merge dataset CSV/JSON.
    - `/attack` — Attack Console & Hybrid Assault queue per target.
    - `/playbook` — Panduan & generator/validator submission Hackathon 303.
- **Infrastruktur**: `docker-compose.yml` + `Makefile` (`make up`, `make dev`, `make test`, `make health`).

## Dataset yang Sudah Tersedia di `media/`
Terdapat data JSON hasil preprocessing/merge dari beberapa sesi:
- `media/10.42.0.1/sesi1/` (`~198K` json, `~417K` merged) — berisi link kategori seperti `"Streaming Ilegal"`, dll.
- `media/10.42.0.1/sesi2/` & `sesi3/` (`~418K` merged)
- `media/10.42.0.1/sesi4/` (`1.4G` json, `1.9G` merged) dan `sesi5/` (`1.4G` json)
- `media/172.20.0.1/sesi2/` & `sesi3/`

## Peringatan Penting pada Kode Frontend (`hackathonPlaybook.ts`)

Saat mengaudit `frontend/src/lib/utils/hackathonPlaybook.ts`, ditemukan beberapa **ketidaksesuaian** dengan aturan terbaru di `panduan/CONTEXT.md` dan `panduan/HowToWin.md`:
1. **Nama `item_code` lama/tidak cocok**:
   - `hackathonPlaybook.ts` memakai `KLASTER_SEED2` → seharusnya **`KLASTER_SIG2`**
   - `hackathonPlaybook.ts` memakai `AD_NETWORK` → seharusnya **`ADS_NETWORK`**
   - `hackathonPlaybook.ts` memakai `AD_REDIRECT` → seharusnya **`ADS_REDIRECT`**
2. **Poin lama**:
   - `PAY_BANK` & `PAY_QRIS` tertulis 4 poin → di `HowToWin.md` bernilai **8 poin** (dan `PAY_EWALLET` juga 8 poin).
   - `ACT_TICKET` tertulis 2 poin → di `CONTEXT.md` dan `HowToWin.md` bernilai **3 poin**.
3. **Kode yang tidak dikenal oleh server `imphnen.dev` akan diabaikan (bernilai 0)**! Oleh karena itu, jangan mengandalkan `HACKATHON_303_ITEMS` di `hackathonPlaybook.ts` tanpa memperbaikinya terlebih dahulu agar sesuai dengan `panduan/HowToWin.md` dan `panduan/CONTEXT.md`.

## Catatan Kepatuhan Lomba untuk Penggunaan Tools
- Untuk dossier submission Hackathon 303, **hanya gunakan bukti dari halaman/sumber publik** (`curl`, `dig`, `whois`, `crt.sh`, `urlscan.io`, browser/DevTools, halaman `/deposit`, `/link-alternatif`, `/rtp`).
- Jangan mencantumkan bukti yang melanggar aturan (seperti `shell_hunt` atau eksploitasi `.env`/`.git` untuk item `DEEP_*`) ke dalam dossier submission.
