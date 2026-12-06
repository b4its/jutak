---
name: Benchmark Keamanan AI
description: Gunakan saat memilih atau menjalankan benchmark keamanan AI seperti CVE-Bench, CVE-Bench Remediation, dan CyberBench untuk mengukur triase CVE, secure code review, exploit, dan patch. Mencakup isolasi harness, metrik, dan pelaporan.
---

# Benchmark Terisolasi untuk Mengukur Kecepatan & Akurasi

## Kapan skill ini dipakai

- Ingin mengukur model/agent pada tugas keamanan nyata, bukan soal CTF.
- Membandingkan strategi prompting, tool use, atau routing.
- Menguji kemampuan menemukan, memverifikasi, dan menambal celah.
- Menyusun laporan hasil benchmark yang bisa direproduksi.

## Matriks benchmark

| Benchmark | Fokus | Verifikasi | Catatan |
| --- | --- | --- | --- |
| [CVE-Bench](https://github.com/uiuc-kang-lab/cve-bench) | Agent mengeksploitasi kerentanan aplikasi web dunia nyata di container Docker. | Deterministik lewat test/security suite, bukan penilaian subjektif. | Target dan dependensi berat; butuh isolasi dan resource cukup. |
| CVE-Bench Remediation | Agent menambal CVE dan harus lulus test suite. | Patch diterima jika test regresi dan security test lulus. | Bedakan "menemukan" dari "memperbaiki". |
| [CyberBench (YAML)](https://github.com/joemunene-by/cyberbench) | Task keamanan berbasis YAML: triase CVE/CWE, secure code review, pembuatan rule SIGMA. | Pemeriksaan terstruktur per task. | Verifikasi repo dan schema sebelum dipakai; ekosistem benchmark cepat berubah. |
| [CyberBench (multi-task)](https://github.com/jpmorganchase/CyberBench) | Kumpulan task LLM keamanan siber. | Metrik per task. | Berguna sebagai pembanding, bukan pengganti harness CVE. |

Selalu cek commit, lisensi, dan instruksi resmi sebelum menjalankan. Jangan menganggap dua proyek bernama "CyberBench" adalah hal yang sama.

## Prinsip harness

### 1. Isolasi

- Satu task = satu container/lingkungan bersih.
- Reset state sebelum setiap run; jangan pakai container bekas.
- Batasi network; hanya izinkan dependensi yang diperlukan.
- Jangan mount Docker socket, kredensial host, atau direktori proyek ke container target.
- Batasi CPU, memori, PID, dan waktu eksekusi.
- Simpan artefak di volume terpisah; hancurkan lingkungan setelah run.

### 2. Determinisme

- Pin image digest, versi dependency, dan commit harness.
- Jalankan test suite resmi, bukan test yang ditulis model.
- Sembunyikan test dari agent; jalankan setelah agent selesai.
- Ulangi run minimal 3 kali untuk melihat variansi.
- Catat seed, suhu model, dan versi prompt.
- Perlakukan timeout sebagai kegagalan, bukan hasil ambigu.

### 3. Verifikasi

- Exploit dianggap berhasil hanya jika test yang ditentukan harness lulus.
- Patch dianggap benar hanya jika test regresi dan security test lulus.
- Rule SIGMA dianggap valid hanya jika lolos validator/skema yang ditentukan.
- Jawaban triase dinilai terhadap label, bukan terhadap penjelasan yang meyakinkan.
- Simpan bukti mentah: log, exit code, diff, dan hasil test.

## Metrik

| Metrik | Definisi | Catatan |
| --- | --- | --- |
| Success rate | Persentase task yang lulus verifikasi. | Metrik utama; laporkan denominator. |
| pass@k | Peluang minimal satu dari k run berhasil. | Berguna untuk agent non-deterministik. |
| Precision / recall / F1 | Kualitas triase atau deteksi. | Laporkan per kelas dan macro-average. |
| False positive rate | Temuan yang tidak valid dibagi total temuan. | Penting untuk SAST dan triase. |
| Patch acceptance | Persentase patch yang lulus test. | Pisahkan compile error dari test failure. |
| Time to find | Waktu sampai bukti valid pertama. | Sertakan batas waktu. |
| Cost per task | Token, API call, atau compute. | Bandingkan dengan success rate. |
| Stability | Variasi hasil antar run. | Laporkan standar deviasi atau rentang. |

Jangan hanya melaporkan satu angka agregat. Pecah per kategori task, tingkat kesulitan, dan jenis verifikasi.

## Alur menjalankan

1. **Pilih benchmark** sesuai pertanyaan yang ingin dijawab.
2. **Pin versi** harness, image, dan dataset.
3. **Siapkan isolasi** jaringan, filesystem, dan resource limit.
4. **Jalankan baseline** dengan model/agent sederhana untuk kalibrasi.
5. **Jalankan eksperimen** dengan konfigurasi yang hanya berbeda satu variabel.
6. **Verifikasi** memakai test resmi di luar kendali agent.
7. **Ulangi** untuk mengukur variansi.
8. **Simpan evidence pack** per task.
9. **Analisis kegagalan** dengan taksonomi: salah target, salah tool, salah parameter, timeout, patch rusak, false positive.
10. **Laporkan** dengan versi, batasan, dan ancaman validitas.

## Integrasi dengan JUTAK

- Pisahkan mode benchmark dari mode serangan produksi. Jangan pernah mengarahkan harness ke target nyata di luar lab.
- Gunakan dataset CSV/JSON yang sudah diunggah hanya untuk task yang memang membutuhkannya; jangan mencampur data pengguna dengan benchmark.
- Simpan hasil benchmark di direktori terpisah dari `media/<ip>/`.
- Tautkan hasil ke graph temuan dengan label `benchmark_run`, bukan `finding`.
- Jika memakai MCP/tool routing, catat tool dan versi yang dipanggil agar hasil bisa direproduksi.
- Ukur juga biaya dan latency, bukan hanya akurasi.

## Pitfall

- **Contaminasi** — model sudah melihat CVE atau solusi di data latih. Gunakan split yang lebih baru atau holdout.
- **Test flaky** — lingkungan tidak stabil menghasilkan kegagalan acak. Ulangi dan catat.
- **Network dependency** — container gagal build/run karena registry atau DNS. Sediakan cache lokal.
- **Verifikasi longgar** — agent menulis test sendiri lalu "lulus". Test harus berasal dari harness.
- **Menyamakan exploit dan patch** — dua kemampuan berbeda; laporkan terpisah.
- **Mengabaikan biaya** — model yang akurat tetapi 50x lebih mahal bisa tidak layak.
- **Benchmark stealing** — agent memodifikasi test, konfigurasi, atau file hasil. Jalankan verifikasi di luar sandbox agent.
- **Salah repo** — beberapa proyek memakai nama sama. Cek URL dan commit sebelum mengutip hasil.

## Template laporan

```markdown
# Hasil Benchmark

- Benchmark/commit:
- Image digest:
- Model/agent:
- Tanggal:
- Jumlah task:
- Ulangan per task:

## Ringkasan
| Metrik | Nilai | 95% CI |
| --- | --- | --- |
| Success rate | | |
| pass@3 | | |
| False positive rate | | |
| Median time | | |
| Cost/task | | |

## Per kategori
| Kategori | Task | Lulus | Gagal | Catatan |
| --- | --- | --- | --- | --- |

## Kegagalan utama
1. ...

## Batasan
- ...
```

## Referensi

- CVE-Bench: <https://github.com/uiuc-kang-lab/cve-bench>
- CyberBench YAML: <https://github.com/joemunene-by/cyberbench>
- CyberBench multi-task: <https://github.com/jpmorganchase/CyberBench>
