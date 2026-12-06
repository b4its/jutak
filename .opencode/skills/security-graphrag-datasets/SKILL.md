---
name: Dataset GraphRAG & White-Box Security
description: Gunakan saat menyiapkan dataset GraphRAG, memetakan MITRE ATT&CK ke Neo4j, memperkaya CVE, atau melakukan SAST dan taint analysis dengan Semgrep. Memuat ATT&CK STIX 2.1, Trickest CVE, dan Semgrep community rules.
---

# Dataset Terstruktur untuk GraphRAG & White-Box Auditing

## Kapan skill ini dipakai

- Ingin model memahami relasi keamanan secara eksplisit, bukan hanya kemiripan embedding.
- Menyiapkan graph ATT&CK, CVE, CWE, dan rule SAST untuk retrieval.
- Menghubungkan temuan runtime dengan source code dan alur data.
- Membangun indeks lokal yang stabil, bisa di-version, dan tidak bergantung crawl NVD manual.

## Dataset acuan

| Dataset | Isi | Kegunaan |
| --- | --- | --- |
| [MITRE ATT&CK STIX Data](https://github.com/mitre-attack/attack-stix-data) | STIX 2.1 untuk Enterprise, Mobile, dan ICS. Berisi tactic, technique, sub-technique, software, group, mitigation, dan relasi. | Graph taktik → teknik → software → mitigasi. |
| [Trickest CVE](https://github.com/trickest/cve) | Kumpulan CVE dari cvelistV5, dipetakan ke versi software terdampak dan dirapikan per tahun, lengkap dengan tautan PoC. | Enrichment CVE yang lebih bersih daripada crawl NVD. |
| [Semgrep Community Rules](https://github.com/semgrep/semgrep-rules) | Rule YAML untuk banyak bahasa, termasuk taint tracking dan deteksi secret. | Indeks rule untuk SAST dan pemetaan CWE. |
| SemSec | Koleksi rule komunitas bergaya Semgrep untuk taint-tracking dan secret. | Bahan tambahan; validasi lisensi dan kualitas rule sebelum dipakai. |

## Pipeline GraphRAG

### 1. Akuisisi dan pin snapshot

- Catat tanggal, commit hash, dan URL sumber untuk setiap dataset.
- Simpan file mentah di direktori immutable, mis. `data/raw/attack/<commit>/`.
- Jangan mencampur snapshot berbeda dalam satu graph tanpa label versi.
- Hormati lisensi dan atribusi masing-masing dataset.

### 2. Ingest ATT&CK STIX

Struktur yang perlu dipahami:

- `objects[]` berisi `attack-pattern`, `intrusion-set`, `malware`, `tool`, `course-of-action`, `campaign`, dan `relationship`.
- `relationship_type` menghubungkan objek, mis. `uses`, `mitigates`, `attributed-to`.
- Properti `revoked` dan `x_mitre_deprecated` harus difilter atau ditandai.
- Sub-technique biasanya punya `x_mitre_is_subtechnique: true` dan relasi ke parent.

Pemetaan ke Neo4j:

| STIX | Label Neo4j |
| --- | --- |
| `attack-pattern` | `Technique` |
| `intrusion-set` | `Group` |
| `malware`, `tool` | `Software` |
| `course-of-action` | `Mitigation` |
| `campaign` | `Campaign` |
| `relationship` | Edge sesuai `relationship_type` |

Edge yang diharapkan:

```text
(Group)-[:USES]->(Technique)
(Software)-[:USES]->(Technique)
(Technique)-[:PART_OF]->(Tactic)
(Technique)-[:DETECTED_BY]->(Detection)
(Mitigation)-[:MITIGATES]->(Technique)
(Technique)-[:SUBTECHNIQUE_OF]->(Technique)
```

Gunakan `external_id` (mis. `T1059`, `G0001`) sebagai kunci stabil, bukan `name`.

### 3. Ingest CVE

Sumber utama:

- `cvelistV5`: satu file JSON per CVE, biasanya `cves/<tahun>/<prefix>/CVE-....json`.
- Trickest: Markdown per CVE per tahun, berisi ringkasan dan tautan PoC.

Field yang perlu diekstrak:

- `cveId`, `state`, `datePublished`, `dateUpdated`
- `descriptions` (pilih bahasa Inggris bila ada)
- `metrics` (CVSS v3/v4, severity, vektor)
- `problemTypes` → CWE
- `containers.cna.affected` → vendor, product, versi, platform
- `references` → advisory, patch, PoC
- `configurations` → CPE (jika tersedia)

Model graph:

```text
(CVE)-[:AFFECTS]->(ProductVersion)
(CVE)-[:HAS_WEAKNESS]->(CWE)
(CVE)-[:HAS_REFERENCE]->(Advisory)
(CVE)-[:HAS_POC]->(Exploit)
(ProductVersion)-[:VERSION_OF]->(Product)
(CWE)-[:RELATED_TO]->(Technique)
```

Aturan:

- Jangan menebak versi yang terdampak. Jika rentang versi tidak jelas, simpan sebagai teks dan tandai `version_confidence: low`.
- Deduplikasi CVE berdasarkan `cveId`, bukan judul.
- Simpan `source` pada setiap klaim (NVD, vendor, Trickest).
- Bedakan PoC yang benar-benar ada dari tautan yang hanya mengklaim.

### 4. Ingest rule Semgrep

Ambil metadata penting dari setiap YAML:

- `id`, `languages`, `severity`, `message`, `metadata`
- `metadata.cwe`, `metadata.owasp`, `metadata.references`
- `patterns`, `pattern-either`, `pattern-inside`
- `taint` mode: `sources`, `sinks`, `sanitizers`
- `options` dan `paths`

Model graph:

```text
(Rule)-[:TARGETS_LANGUAGE]->(Language)
(Rule)-[:DETECTS]->(CWE)
(Rule)-[:HAS_SEVERITY]->(Severity)
(Rule)-[:HAS_SOURCE]->(TaintSource)
(Rule)-[:HAS_SINK]->(TaintSink)
(Finding)-[:MATCHED_RULE]->(Rule)
```

Praktik:

- Indeks rule per bahasa dan per CWE agar retrieval tidak memuat seluruh katalog.
- Simpan potongan pola sebagai teks untuk embedding, tetapi jangan jadikan embedding pengganti metadata.
- Tandai rule yang memakai taint mode; ini yang paling relevan untuk audit alur data.
- Validasi rule baru pada codebase kecil sebelum dipakai massal.
- Perhatikan lisensi Semgrep Rules; jangan menganggapnya public domain.

### 5. Retrieval hybrid

Gunakan dua jalur:

1. **Graph traversal** untuk pertanyaan relasional, mis. "mitigasi untuk teknik yang dipakai grup ini".
2. **Vector search** untuk teks naratif, mis. deskripsi CVE, pesan rule, advisory.

Pola query yang berguna:

- Dari CVE → CWE → teknik ATT&CK → mitigasi.
- Dari teknologi target → CVE yang relevan → PoC yang tersedia.
- Dari endpoint → handler → sink → rule yang mendeteksi pola tersebut.
- Dari temuan → rule → CWE → teknik → deteksi/mitigasi.

Jangan mengandalkan embedding untuk menyimpulkan relasi yang sebenarnya sudah ada di graph.

## White-box auditing

### Indeks source code

- File, simbol, package, dan dependency.
- Route/framework mapping: URL → handler → function.
- Sink berbahaya: query DB, `exec`, deserialisasi, template, file write, HTTP client.
- Source eksternal: query param, body, header, cookie, file upload, message queue.

### Gabungkan dengan runtime

```text
(Endpoint)-[:IMPLEMENTED_BY]->(Function)
(Function)-[:TAINT_FLOWS_TO]->(Sink)
(Endpoint)-[:OBSERVED_AT]->(Host)
(Finding)-[:SUPPORTED_BY]->(Evidence)
```

- CodeQL/Semgrep memberi kandidat alur.
- Request runtime memberi bukti bahwa alur bisa dicapai.
- Jika route dinamis atau di balik rewrite, simpan keyakinan pemetaan dan jangan memaksa edge.
- Gunakan nama parameter dan path sebagai petunjuk, bukan satu-satunya bukti.

## Data hygiene

- Versioning: setiap graph punya `snapshot_id`; jangan mencampur ATT&CK versi lama dan baru tanpa label.
- Revocation: filter `revoked`/`deprecated` dari hasil default, tetapi simpan untuk audit.
- Deduplikasi: kunci berdasarkan ID resmi.
- Provenance: catat sumber dan waktu untuk setiap fakta.
- Lisensi: ATT&CK dan Semgrep punya ketentuan atribusi; Trickest mengumpulkan data pihak ketiga.
- Ukuran: index hanya field yang di-query; simpan teks panjang di object store.
- Evaluasi: uji retrieval dengan pertanyaan berjawaban pasti, bukan hanya "terlihat relevan".

## Pitfall

- Memasukkan seluruh STIX mentah ke vector DB → relasi hilang dan konteks membengkak.
- Menganggap semua CVE punya versi terdampak yang rapi → banyak data kotor.
- Mencampur CWE dari NVD dan vendor tanpa normalisasi.
- Menganggap rule Semgrep sebagai kebenaran mutlak → tetap butuh validasi.
- Embedding model berubah tanpa re-index → hasil tidak konsisten.
- Menyimpan PoC link sebagai bukti exploit tanpa verifikasi.

## Referensi

- ATT&CK STIX: <https://github.com/mitre-attack/attack-stix-data>
- Trickest CVE: <https://github.com/trickest/cve>
- Semgrep Rules: <https://github.com/semgrep/semgrep-rules>
- ATT&CK Python helper: <https://github.com/mitre-attack/mitreattack-python>
