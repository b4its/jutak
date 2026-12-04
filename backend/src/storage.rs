use axum::extract::multipart::Field;
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::io::Write;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::fs::{self, OpenOptions};
use tokio::io::{AsyncWriteExt, BufWriter};
use tokio::sync::{RwLock, Semaphore};

const STREAM_WRITE_BUF_BYTES: usize = 64 * 1024;
static LAST_FILENAME_TS_NANOS: AtomicU64 = AtomicU64::new(0);

fn next_monotonic_timestamp_nanos() -> u64 {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| u64::try_from(d.as_nanos()).unwrap_or(u64::MAX))
        .unwrap_or(0);

    let mut current = LAST_FILENAME_TS_NANOS.load(Ordering::Relaxed);
    loop {
        let next = if now > current {
            now
        } else {
            current.saturating_add(1)
        };
        match LAST_FILENAME_TS_NANOS.compare_exchange_weak(
            current,
            next,
            Ordering::SeqCst,
            Ordering::Relaxed,
        ) {
            Ok(_) => return next,
            Err(observed) => current = observed,
        }
    }
}

#[derive(Clone)]
pub struct MediaStorage {
    pub root_dir: PathBuf,
    pub io_semaphore: Arc<Semaphore>,
    dir_cache: Arc<RwLock<HashSet<PathBuf>>>,
    collision_seq: Arc<AtomicU64>,
    pub total_uploaded_files: Arc<AtomicU64>,
    pub total_uploaded_bytes: Arc<AtomicU64>,
    pub active_uploads: Arc<AtomicU64>,
}

#[derive(Debug, Serialize)]
pub struct StoredFileMeta {
    pub original_name: String,
    pub stored_path: String,
    pub relative_path: String,
    pub file_type: String,
    pub bytes: u64,
    pub sha256: String,
}

#[derive(Debug, Serialize)]
pub struct MediaEntryInfo {
    pub relative_path: String,
    pub size: u64,
}

impl MediaStorage {
    pub async fn new(root_dir: PathBuf, max_concurrent_io: usize) -> Result<Self, std::io::Error> {
        fs::create_dir_all(&root_dir).await?;
        let canonical = fs::canonicalize(&root_dir).await.unwrap_or(root_dir);
        let mut cache = HashSet::new();
        cache.insert(canonical.clone());

        Ok(Self {
            root_dir: canonical,
            io_semaphore: Arc::new(Semaphore::new(max_concurrent_io.max(8))),
            dir_cache: Arc::new(RwLock::new(cache)),
            collision_seq: Arc::new(AtomicU64::new(1)),
            total_uploaded_files: Arc::new(AtomicU64::new(0)),
            total_uploaded_bytes: Arc::new(AtomicU64::new(0)),
            active_uploads: Arc::new(AtomicU64::new(0)),
        })
    }

    /// Generates a collision-resistant SHA-256 filename from a given UNIX nanosecond
    /// timestamp and file type (`SHA256("{timestamp_nanos}:{ext}")`).
    pub fn hash_filename_from_parts(timestamp_nanos: u64, ext: &str) -> String {
        let normalized_ext = ext.trim().trim_start_matches('.').to_ascii_lowercase();
        let formula = format!("{timestamp_nanos}:{normalized_ext}");
        let digest = hex::encode(Sha256::digest(formula.as_bytes()));
        format!("{digest}.{normalized_ext}")
    }

    /// Generates a unique SHA-256 hashed filename derived from the monotonic UNIX
    /// nanosecond timestamp and validated file type.
    pub fn generate_hashed_filename(ext: &str) -> String {
        let timestamp_nanos = next_monotonic_timestamp_nanos();
        Self::hash_filename_from_parts(timestamp_nanos, ext)
    }

    pub fn sanitize_session(raw: &str) -> String {
        let cleaned: String = raw
            .trim()
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.' {
                    c
                } else {
                    '_'
                }
            })
            .collect();

        let trimmed = cleaned.trim_matches('.').trim_matches('_');
        if trimmed.is_empty() {
            "default-session".to_string()
        } else {
            trimmed.chars().take(64).collect()
        }
    }

    /// Permits only CSV (`.csv`) and JSON (`.json`) files and maps them directly
    /// to `media/csv/` or `media/json/`. Any other extension or extensionless file is rejected.
    pub fn classify_type_dir(raw_filename: &str, safe_rel: &Path) -> Result<String, String> {
        let ext = safe_rel
            .extension()
            .or_else(|| Path::new(raw_filename).extension())
            .and_then(|e| e.to_str())
            .map(|s| s.trim().to_ascii_lowercase())
            .unwrap_or_default();

        match ext.as_str() {
            "csv" => Ok("csv".to_string()),
            "json" => Ok("json".to_string()),
            "" => Err(
                "Unsupported file (missing extension): only CSV (.csv) and JSON (.json) files are allowed."
                    .to_string(),
            ),
            other => Err(format!(
                "Unsupported file type \".{other}\": only CSV (.csv) and JSON (.json) files are allowed."
            )),
        }
    }

    pub fn sanitize_relative_path(raw: &str) -> PathBuf {
        let normalized = raw.replace('\\', "/");
        let mut safe = PathBuf::new();

        for comp in Path::new(&normalized).components() {
            if let Component::Normal(part) = comp {
                let text = part.to_string_lossy();
                let cleaned: String = text
                    .chars()
                    .filter(|c| !c.is_control() && *c != '/' && *c != '\\' && *c != '\0')
                    .collect();
                if !cleaned.is_empty() && cleaned != "." && cleaned != ".." {
                    safe.push(cleaned);
                }
            }
        }

        if safe.as_os_str().is_empty() {
            let seq = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0);
            safe.push(format!("upload-{seq}.bin"));
        }

        safe
    }

    async fn ensure_dir_cached(&self, dir: &Path) -> Result<(), std::io::Error> {
        {
            let guard = self.dir_cache.read().await;
            if guard.contains(dir) {
                return Ok(());
            }
        }

        fs::create_dir_all(dir).await?;
        let mut guard = self.dir_cache.write().await;
        guard.insert(dir.to_path_buf());
        Ok(())
    }

    fn open_unique_file_sync(
        candidate: &Path,
        root_dir: &Path,
        collision_seq: &AtomicU64,
    ) -> Result<(PathBuf, std::fs::File), std::io::Error> {
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(candidate)
        {
            Ok(file) => Ok((candidate.to_path_buf(), file)),
            Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => {
                let parent = candidate.parent().unwrap_or(root_dir);
                let stem = candidate
                    .file_stem()
                    .map(|s| s.to_string_lossy().to_string())
                    .unwrap_or_else(|| "file".to_string());
                let ext = candidate
                    .extension()
                    .map(|e| format!(".{}", e.to_string_lossy()))
                    .unwrap_or_default();

                for _ in 0..32 {
                    let seq = collision_seq.fetch_add(1, Ordering::Relaxed);
                    let alt = parent.join(format!("{stem}-{seq}{ext}"));
                    match std::fs::OpenOptions::new()
                        .write(true)
                        .create_new(true)
                        .open(&alt)
                    {
                        Ok(file) => return Ok((alt, file)),
                        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                        Err(e) => return Err(e),
                    }
                }

                Err(std::io::Error::new(
                    std::io::ErrorKind::AlreadyExists,
                    "Unable to allocate unique filename after retries",
                ))
            }
            Err(err) => Err(err),
        }
    }

    async fn open_unique_file(&self, candidate: &Path) -> Result<(PathBuf, tokio::fs::File), std::io::Error> {
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(candidate)
            .await
        {
            Ok(file) => Ok((candidate.to_path_buf(), file)),
            Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => {
                let parent = candidate.parent().unwrap_or(&self.root_dir);
                let stem = candidate
                    .file_stem()
                    .map(|s| s.to_string_lossy().to_string())
                    .unwrap_or_else(|| "file".to_string());
                let ext = candidate
                    .extension()
                    .map(|e| format!(".{}", e.to_string_lossy()))
                    .unwrap_or_default();

                for _ in 0..32 {
                    let seq = self.collision_seq.fetch_add(1, Ordering::Relaxed);
                    let alt = parent.join(format!("{stem}-{seq}{ext}"));
                    match OpenOptions::new()
                        .write(true)
                        .create_new(true)
                        .open(&alt)
                        .await
                    {
                        Ok(file) => return Ok((alt, file)),
                        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                        Err(e) => return Err(e),
                    }
                }

                Err(std::io::Error::new(
                    std::io::ErrorKind::AlreadyExists,
                    "Unable to allocate unique filename after retries",
                ))
            }
            Err(err) => Err(err),
        }
    }

    pub async fn stream_field_to_disk(
        &self,
        _session: &str,
        raw_filename: &str,
        field: &mut Field<'_>,
    ) -> Result<StoredFileMeta, String> {
        let safe_rel = Self::sanitize_relative_path(raw_filename);
        let file_type = Self::classify_type_dir(raw_filename, &safe_rel)?;
        let type_dir = self.root_dir.join(&file_type);
        let hashed_filename = Self::generate_hashed_filename(&file_type);
        let candidate_path = type_dir.join(&hashed_filename);

        self.ensure_dir_cached(&type_dir)
            .await
            .map_err(|e| format!("Failed creating directory: {e}"))?;

        // Bound simultaneous open file descriptors to keep NVMe/ext4 throughput stable at massive scale
        let _permit = self
            .io_semaphore
            .acquire()
            .await
            .map_err(|_| "Storage semaphore closed".to_string())?;

        self.active_uploads.fetch_add(1, Ordering::Relaxed);
        let write_result = self
            .write_streaming(&candidate_path, raw_filename, &file_type, field)
            .await;
        self.active_uploads.fetch_sub(1, Ordering::Relaxed);

        if let Ok(ref meta) = write_result {
            self.total_uploaded_files.fetch_add(1, Ordering::Relaxed);
            self.total_uploaded_bytes
                .fetch_add(meta.bytes, Ordering::Relaxed);
        }

        write_result
    }

    async fn write_streaming(
        &self,
        candidate_path: &Path,
        raw_filename: &str,
        file_type: &str,
        field: &mut Field<'_>,
    ) -> Result<StoredFileMeta, String> {
        let first_chunk = field
            .chunk()
            .await
            .map_err(|e| format!("Multipart stream error: {e}"))?;

        let second_chunk = match first_chunk {
            Some(ref first) => {
                let next = field
                    .chunk()
                    .await
                    .map_err(|e| format!("Multipart stream error: {e}"))?;
                Some((first.clone(), next))
            }
            None => None,
        };

        // Fast path for empty or single-chunk files: 1 blocking thread hop (ideal for 100k-1M+ small files)
        match second_chunk {
            None => {
                return self
                    .write_single_buffer_blocking(candidate_path, raw_filename, file_type, Vec::new())
                    .await;
            }
            Some((first, None)) => {
                return self
                    .write_single_buffer_blocking(candidate_path, raw_filename, file_type, first)
                    .await;
            }
            Some((first, Some(second))) => {
                // Multi-chunk streaming path with O(1) 64 KB buffer
                let (final_path, file) = self
                    .open_unique_file(candidate_path)
                    .await
                    .map_err(|e| format!("Failed opening target file: {e}"))?;

                let mut writer = BufWriter::with_capacity(STREAM_WRITE_BUF_BYTES, file);
                let mut hasher = Sha256::new();
                let mut total_bytes: u64 = 0;

                for initial in [first, second] {
                    total_bytes += initial.len() as u64;
                    hasher.update(&initial);
                    if let Err(e) = writer.write_all(&initial).await {
                        let _ = fs::remove_file(&final_path).await;
                        return Err(format!("Disk write error: {e}"));
                    }
                }

                loop {
                    match field.chunk().await {
                        Ok(Some(chunk)) => {
                            total_bytes += chunk.len() as u64;
                            hasher.update(&chunk);
                            if let Err(e) = writer.write_all(&chunk).await {
                                let _ = fs::remove_file(&final_path).await;
                                return Err(format!("Disk write error: {e}"));
                            }
                        }
                        Ok(None) => break,
                        Err(e) => {
                            let _ = fs::remove_file(&final_path).await;
                            return Err(format!("Multipart stream error: {e}"));
                        }
                    }
                }

                if let Err(e) = writer.flush().await {
                    let _ = fs::remove_file(&final_path).await;
                    return Err(format!("Flush error: {e}"));
                }

                let relative = final_path
                    .strip_prefix(&self.root_dir)
                    .map(|p| p.to_string_lossy().replace('\\', "/"))
                    .unwrap_or_else(|_| raw_filename.to_string());

                Ok(StoredFileMeta {
                    original_name: raw_filename.to_string(),
                    stored_path: final_path.to_string_lossy().to_string(),
                    relative_path: relative,
                    file_type: file_type.to_string(),
                    bytes: total_bytes,
                    sha256: hex::encode(hasher.finalize()),
                })
            }
        }
    }

    async fn write_single_buffer_blocking<B: AsRef<[u8]> + Send + 'static>(
        &self,
        candidate_path: &Path,
        raw_filename: &str,
        file_type: &str,
        bytes: B,
    ) -> Result<StoredFileMeta, String> {
        let candidate = candidate_path.to_path_buf();
        let root_dir = self.root_dir.clone();
        let collision_seq = Arc::clone(&self.collision_seq);
        let original_name = raw_filename.to_string();
        let owned_type = file_type.to_string();

        tokio::task::spawn_blocking(move || {
            let slice = bytes.as_ref();
            let (final_path, mut file) =
                Self::open_unique_file_sync(&candidate, &root_dir, &collision_seq)
                    .map_err(|e| format!("Failed opening target file: {e}"))?;

            if let Err(e) = file.write_all(slice) {
                let _ = std::fs::remove_file(&final_path);
                return Err(format!("Disk write error: {e}"));
            }

            let mut hasher = Sha256::new();
            hasher.update(slice);
            let relative = final_path
                .strip_prefix(&root_dir)
                .map(|p| p.to_string_lossy().replace('\\', "/"))
                .unwrap_or_else(|_| original_name.clone());

            Ok(StoredFileMeta {
                original_name,
                stored_path: final_path.to_string_lossy().to_string(),
                relative_path: relative,
                file_type: owned_type,
                bytes: slice.len() as u64,
                sha256: hex::encode(hasher.finalize()),
            })
        })
        .await
        .map_err(|e| format!("Worker join error: {e}"))?
    }

    /// Streams directory traversal lazily and stops once `offset + limit` items are collected,
    /// avoiding loading millions of directory entries into memory.
    pub async fn list_media_paginated(
        &self,
        session_filter: Option<&str>,
        offset: usize,
        limit: usize,
    ) -> Result<(Vec<MediaEntryInfo>, bool), std::io::Error> {
        let start_dir = match session_filter {
            Some(s) if !s.trim().is_empty() => self.root_dir.join(Self::sanitize_session(s)),
            _ => self.root_dir.clone(),
        };

        if !fs::try_exists(&start_dir).await.unwrap_or(false) {
            return Ok((Vec::new(), false));
        }

        let mut results = Vec::with_capacity(limit.min(200));
        let mut stack = vec![start_dir];
        let mut seen = 0usize;
        let mut has_more = false;

        while let Some(dir) = stack.pop() {
            let mut entries = match fs::read_dir(&dir).await {
                Ok(rd) => rd,
                Err(_) => continue,
            };

            while let Some(entry) = entries.next_entry().await? {
                let ft = entry.file_type().await?;
                let path = entry.path();
                if ft.is_dir() {
                    stack.push(path);
                } else if ft.is_file() {
                    if seen < offset {
                        seen += 1;
                        continue;
                    }
                    if results.len() >= limit {
                        has_more = true;
                        break;
                    }
                    let meta = entry.metadata().await?;
                    let rel = path
                        .strip_prefix(&self.root_dir)
                        .map(|p| p.to_string_lossy().replace('\\', "/"))
                        .unwrap_or_else(|_| entry.file_name().to_string_lossy().to_string());
                    results.push(MediaEntryInfo {
                        relative_path: rel,
                        size: meta.len(),
                    });
                    seen += 1;
                }
            }

            if has_more {
                break;
            }
        }

        Ok((results, has_more))
    }
}

#[cfg(test)]
mod tests {
    use super::MediaStorage;
    use std::path::{Path, PathBuf};

    #[test]
    fn sanitize_session_blocks_traversal() {
        assert_eq!(MediaStorage::sanitize_session("../etc/passwd"), "etc_passwd");
        assert_eq!(MediaStorage::sanitize_session("  session-01 "), "session-01");
        assert_eq!(MediaStorage::sanitize_session("..."), "default-session");
    }

    #[test]
    fn classify_type_dir_allows_only_csv_and_json() {
        assert_eq!(
            MediaStorage::classify_type_dir("payload.json", Path::new("payload.json")).unwrap(),
            "json"
        );
        assert_eq!(
            MediaStorage::classify_type_dir("PAYLOAD.JSON", Path::new("nested/PAYLOAD.JSON"))
                .unwrap(),
            "json"
        );
        assert_eq!(
            MediaStorage::classify_type_dir("users.csv", Path::new("nested/users.csv")).unwrap(),
            "csv"
        );
        assert!(MediaStorage::classify_type_dir("events.jsonl", Path::new("events.jsonl")).is_err());
        assert!(MediaStorage::classify_type_dir("index.html", Path::new("index.html")).is_err());
        assert!(MediaStorage::classify_type_dir("README.md", Path::new("README.md")).is_err());
        assert!(MediaStorage::classify_type_dir("doc.pdf", Path::new("doc.pdf")).is_err());
        assert!(MediaStorage::classify_type_dir("Makefile", Path::new("Makefile")).is_err());
    }

    #[test]
    fn sanitize_relative_path_strips_parent_and_root() {
        assert_eq!(
            MediaStorage::sanitize_relative_path("../../../../etc/shadow"),
            PathBuf::from("etc/shadow")
        );
        assert_eq!(
            MediaStorage::sanitize_relative_path("/abs/sub\\nested\\payload.html"),
            PathBuf::from("abs/sub/nested/payload.html")
        );
    }

    #[tokio::test]
    async fn unique_file_allocation_prevents_overwrite() {
        let base = std::env::temp_dir().join(format!(
            "jutak-storage-test-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let storage = MediaStorage::new(base.clone(), 16).await.unwrap();
        let target = storage.root_dir.join("dup.txt");

        let (p1, _f1) = storage.open_unique_file(&target).await.unwrap();
        let (p2, _f2) = storage.open_unique_file(&target).await.unwrap();

        assert_ne!(p1, p2);
        assert!(p1.exists() && p2.exists());

        let _ = tokio::fs::remove_dir_all(&base).await;
    }

    #[test]
    fn hashed_filenames_follow_timestamp_and_type_formula() {
        use sha2::{Digest, Sha256};

        let ts: u64 = 1_796_406_947_123_456_789;
        let expected_json = format!(
            "{}.json",
            hex::encode(Sha256::digest(format!("{ts}:json").as_bytes()))
        );
        let expected_csv = format!(
            "{}.csv",
            hex::encode(Sha256::digest(format!("{ts}:csv").as_bytes()))
        );

        assert_eq!(MediaStorage::hash_filename_from_parts(ts, "JSON"), expected_json);
        assert_eq!(MediaStorage::hash_filename_from_parts(ts, ".csv"), expected_csv);
        assert_ne!(expected_json, expected_csv);

        let mut seen = std::collections::HashSet::with_capacity(2000);
        for i in 0..2000 {
            let ext = if i % 2 == 0 { "json" } else { "csv" };
            let name = MediaStorage::generate_hashed_filename(ext);
            let stem = name.strip_suffix(&format!(".{ext}")).expect("extension present");
            assert_eq!(stem.len(), 64, "SHA-256 hex digest must be 64 chars: {name}");
            assert!(
                stem.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')),
                "Filename stem must be lowercase hex: {name}"
            );
            assert!(seen.insert(name), "Collision detected in hashed filenames");
        }
    }
}
