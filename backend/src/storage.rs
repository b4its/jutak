use axum::extract::multipart::Field;
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::Write;
use std::net::IpAddr;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::fs::{self, OpenOptions};
use tokio::io::{AsyncWriteExt, BufWriter};
use tokio::sync::{Mutex, RwLock, Semaphore};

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
    ip_session_counters: Arc<Mutex<HashMap<String, u64>>>,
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
    pub client_ip: String,
    pub session: String,
    pub file_type: String,
    pub bytes: u64,
    pub sha256: String,
}

#[derive(Debug)]
pub enum ChunkStoreOutcome {
    Partial {
        chunk_index: usize,
        total_chunks: usize,
        chunk_bytes: u64,
        total_received_bytes: u64,
    },
    Completed(StoredFileMeta),
}

#[derive(Debug, Clone, Serialize)]
pub struct MediaEntryInfo {
    pub relative_path: String,
    pub filename: String,
    pub client_ip: String,
    pub session: String,
    pub session_number: u64,
    pub file_type: String,
    pub category: String,
    pub size: u64,
    pub modified_ms: u64,
}

#[derive(Debug, Default, Clone, Serialize)]
pub struct MediaInventorySummary {
    pub csv_count: usize,
    pub json_count: usize,
    pub merged_count: usize,
    pub total_bytes: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct SessionInventoryInfo {
    pub client_ip: String,
    pub session: String,
    pub session_number: u64,
    pub csv_count: usize,
    pub json_count: usize,
    pub merged_count: usize,
    pub total_bytes: u64,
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
            ip_session_counters: Arc::new(Mutex::new(HashMap::new())),
            collision_seq: Arc::new(AtomicU64::new(1)),
            total_uploaded_files: Arc::new(AtomicU64::new(0)),
            total_uploaded_bytes: Arc::new(AtomicU64::new(0)),
            active_uploads: Arc::new(AtomicU64::new(0)),
        })
    }

    pub fn normalize_ip_dir(ip: IpAddr) -> String {
        match ip {
            IpAddr::V4(v4) => v4.to_string(),
            IpAddr::V6(v6) => {
                if let Some(v4) = v6.to_ipv4_mapped() {
                    v4.to_string()
                } else if v6.is_loopback() {
                    "127.0.0.1".to_string()
                } else {
                    v6.to_string().replace(':', "_")
                }
            }
        }
    }

    pub fn sanitize_ip_dir(raw: &str) -> String {
        let trimmed = raw.trim();
        if let Ok(ip) = trimmed.parse::<IpAddr>() {
            return Self::normalize_ip_dir(ip);
        }
        let cleaned: String = trimmed
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        let bounded: String = cleaned.trim_matches('.').trim_matches('_').chars().take(64).collect();
        if bounded.is_empty() {
            "127.0.0.1".to_string()
        } else {
            bounded
        }
    }

    pub fn parse_sesi_number(raw: &str) -> Option<u64> {
        let rest = raw.trim().strip_prefix("sesi")?;
        if rest.is_empty() || rest.starts_with('0') || !rest.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        rest.parse::<u64>().ok().filter(|n| *n >= 1)
    }

    pub fn sanitize_custom_output_filename(raw: &str, ext: &str) -> Result<String, String> {
        let normalized_ext = if ext.eq_ignore_ascii_case("csv") {
            "csv"
        } else if ext.eq_ignore_ascii_case("json") {
            "json"
        } else {
            return Err(format!("Unsupported output extension: {ext}"));
        };

        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return Err("Filename cannot be empty.".to_string());
        }
        if trimmed.contains('/') || trimmed.contains('\\') || trimmed.contains('\0') || trimmed.contains("..") {
            return Err("Filename cannot contain path separators or '..'.".to_string());
        }

        // Strip trailing .csv or .json (case-insensitive) so the real format extension is never doubled
        let lower = trimmed.to_ascii_lowercase();
        let base = if lower.ends_with(".csv") || lower.ends_with(".json") {
            let strip_len = if lower.ends_with(".json") { 5 } else { 4 };
            &trimmed[..trimmed.len() - strip_len]
        } else {
            trimmed
        };

        let mut sanitized = String::with_capacity(base.len().min(96));
        let mut prev_dash = false;
        for ch in base.trim().chars() {
            let mapped = if ch.is_ascii_alphanumeric() || ch == '.' || ch == '_' || ch == '-' {
                ch
            } else {
                '-'
            };
            if mapped == '-' && prev_dash {
                continue;
            }
            prev_dash = mapped == '-';
            sanitized.push(mapped);
            if sanitized.len() >= 96 {
                break;
            }
        }

        let clean_stem = sanitized.trim_matches(|c| c == '.' || c == '-' || c == '_');
        if clean_stem.is_empty() || clean_stem == "." || clean_stem == ".." {
            return Err("Please enter a valid filename using letters, numbers, '-' or '_'.".to_string());
        }

        Ok(format!("{clean_stem}.{normalized_ext}"))
    }

    pub fn parse_structured_rel_path(
        rel: &str,
    ) -> Option<(String, String, u64, String, String)> {
        let mut parts = rel.split('/');
        let ip = parts.next()?;
        let session = parts.next()?;
        let cat_dir = parts.next()?;
        let filename = parts.next()?;
        if parts.next().is_some() {
            return None;
        }
        let session_num = Self::parse_sesi_number(session)?;
        if ip.is_empty() || ip == "." || ip == ".." || ip.contains('\\') {
            return None;
        }
        if cat_dir != "csv" && cat_dir != "json" && cat_dir != "merged" {
            return None;
        }
        if filename.is_empty() || filename == "." || filename == ".." {
            return None;
        }
        Some((
            ip.to_string(),
            session.to_string(),
            session_num,
            cat_dir.to_string(),
            filename.to_string(),
        ))
    }

    async fn scan_max_sesi_on_disk(&self, safe_ip: &str) -> u64 {
        let ip_dir = self.root_dir.join(safe_ip);
        let mut rd = match fs::read_dir(&ip_dir).await {
            Ok(rd) => rd,
            Err(_) => return 0,
        };
        let mut max_num = 0u64;
        while let Ok(Some(entry)) = rd.next_entry().await {
            let Ok(ft) = entry.file_type().await else {
                continue;
            };
            if !ft.is_dir() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().to_string();
            if let Some(num) = Self::parse_sesi_number(&name)
                && num > max_num
            {
                max_num = num;
            }
        }
        max_num
    }

    pub async fn peek_next_session(&self, raw_ip: &str) -> (String, u64) {
        let safe_ip = Self::sanitize_ip_dir(raw_ip);
        let disk_max = self.scan_max_sesi_on_disk(&safe_ip).await;
        let guard = self.ip_session_counters.lock().await;
        let cached = guard.get(&safe_ip).copied().unwrap_or(0);
        let next = cached.max(disk_max).saturating_add(1);
        (format!("sesi{next}"), next)
    }

    pub async fn latest_existing_session(&self, raw_ip: &str) -> Option<(String, u64)> {
        let safe_ip = Self::sanitize_ip_dir(raw_ip);
        let max_num = self.scan_max_sesi_on_disk(&safe_ip).await;
        if max_num == 0 {
            None
        } else {
            Some((format!("sesi{max_num}"), max_num))
        }
    }

    pub async fn allocate_next_session(&self, raw_ip: &str) -> (String, u64) {
        let safe_ip = Self::sanitize_ip_dir(raw_ip);
        let disk_max = self.scan_max_sesi_on_disk(&safe_ip).await;
        let mut guard = self.ip_session_counters.lock().await;
        let cached = guard.get(&safe_ip).copied().unwrap_or(0);
        let next = cached.max(disk_max).saturating_add(1);
        guard.insert(safe_ip, next);
        (format!("sesi{next}"), next)
    }

    pub async fn resolve_or_allocate_session(
        &self,
        raw_ip: &str,
        requested: Option<&str>,
    ) -> (String, u64, bool) {
        let safe_ip = Self::sanitize_ip_dir(raw_ip);
        if let Some(req) = requested
            && let Some(num) = Self::parse_sesi_number(req)
        {
            let disk_max = self.scan_max_sesi_on_disk(&safe_ip).await;
            let mut guard = self.ip_session_counters.lock().await;
            let cached = guard.get(&safe_ip).copied().unwrap_or(0);
            guard.insert(safe_ip, cached.max(disk_max).max(num));
            return (format!("sesi{num}"), num, false);
        }

        let (sesi, num) = self.allocate_next_session(&safe_ip).await;
        (sesi, num, true)
    }

    pub async fn rollback_unused_session(&self, raw_ip: &str, session_num: u64) {
        let safe_ip = Self::sanitize_ip_dir(raw_ip);
        let sesi_dir = self.root_dir.join(&safe_ip).join(format!("sesi{session_num}"));
        if fs::try_exists(&sesi_dir).await.unwrap_or(false) {
            return;
        }
        let mut guard = self.ip_session_counters.lock().await;
        if let Some(current) = guard.get_mut(&safe_ip)
            && *current == session_num
        {
            *current = session_num.saturating_sub(1);
        }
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

    #[cfg(test)]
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

    fn split_candidate_parts<'a>(
        candidate: &'a Path,
        fallback_parent: &'a Path,
    ) -> (&'a Path, String, String) {
        let parent = candidate.parent().unwrap_or(fallback_parent);
        let stem = candidate
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "file".to_string());
        let ext = candidate
            .extension()
            .map(|e| format!(".{}", e.to_string_lossy()))
            .unwrap_or_default();
        (parent, stem, ext)
    }

    fn create_new_or_mkdir_sync(
        path: &Path,
        parent: &Path,
    ) -> Result<std::fs::File, std::io::Error> {
        let open = |target: &Path| std::fs::OpenOptions::new().write(true).create_new(true).open(target);
        match open(path) {
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                // Self-heal if media subdirectories were deleted externally while server remained live
                std::fs::create_dir_all(parent)?;
                open(path)
            }
            other => other,
        }
    }

    async fn create_new_or_mkdir_async(
        path: &Path,
        parent: &Path,
    ) -> Result<tokio::fs::File, std::io::Error> {
        match OpenOptions::new().write(true).create_new(true).open(path).await {
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                fs::create_dir_all(parent).await?;
                OpenOptions::new().write(true).create_new(true).open(path).await
            }
            other => other,
        }
    }

    fn open_unique_file_sync(
        candidate: &Path,
        root_dir: &Path,
        collision_seq: &AtomicU64,
    ) -> Result<(PathBuf, std::fs::File), std::io::Error> {
        let (parent, stem, ext) = Self::split_candidate_parts(candidate, root_dir);
        match Self::create_new_or_mkdir_sync(candidate, parent) {
            Ok(file) => Ok((candidate.to_path_buf(), file)),
            Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => {
                for _ in 0..32 {
                    let seq = collision_seq.fetch_add(1, Ordering::Relaxed);
                    let alt = parent.join(format!("{stem}-{seq}{ext}"));
                    match Self::create_new_or_mkdir_sync(&alt, parent) {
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
        let (parent, stem, ext) = Self::split_candidate_parts(candidate, &self.root_dir);
        match Self::create_new_or_mkdir_async(candidate, parent).await {
            Ok(file) => Ok((candidate.to_path_buf(), file)),
            Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => {
                for _ in 0..32 {
                    let seq = self.collision_seq.fetch_add(1, Ordering::Relaxed);
                    let alt = parent.join(format!("{stem}-{seq}{ext}"));
                    match Self::create_new_or_mkdir_async(&alt, parent).await {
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
        client_ip: &str,
        session: &str,
        raw_filename: &str,
        field: &mut Field<'_>,
    ) -> Result<StoredFileMeta, String> {
        let safe_ip = Self::sanitize_ip_dir(client_ip);
        let safe_sesi = if Self::parse_sesi_number(session).is_some() {
            session.trim().to_string()
        } else {
            "sesi1".to_string()
        };
        let safe_rel = Self::sanitize_relative_path(raw_filename);
        let file_type = Self::classify_type_dir(raw_filename, &safe_rel)?;
        let type_dir = self.root_dir.join(&safe_ip).join(&safe_sesi).join(&file_type);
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
            .write_streaming(&candidate_path, raw_filename, &safe_ip, &safe_sesi, &file_type, field)
            .await;
        self.active_uploads.fetch_sub(1, Ordering::Relaxed);

        if let Ok(ref meta) = write_result {
            self.total_uploaded_files.fetch_add(1, Ordering::Relaxed);
            self.total_uploaded_bytes
                .fetch_add(meta.bytes, Ordering::Relaxed);
        }

        write_result
    }

    fn sanitize_upload_id(raw: &str) -> Result<String, String> {
        let cleaned: String = raw
            .trim()
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
            .take(64)
            .collect();
        if cleaned.len() < 4 {
            return Err("Invalid upload_id".to_string());
        }
        Ok(cleaned)
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn store_upload_chunk(
        &self,
        client_ip: &str,
        session: &str,
        upload_id: &str,
        raw_filename: &str,
        chunk_index: usize,
        total_chunks: usize,
        field: &mut Field<'_>,
    ) -> Result<ChunkStoreOutcome, String> {
        if total_chunks == 0 || chunk_index >= total_chunks {
            return Err(format!(
                "Invalid chunk_index {chunk_index} for total_chunks {total_chunks}"
            ));
        }

        let safe_ip = Self::sanitize_ip_dir(client_ip);
        let safe_sesi = if Self::parse_sesi_number(session).is_some() {
            session.trim().to_string()
        } else {
            "sesi1".to_string()
        };
        let safe_id = Self::sanitize_upload_id(upload_id)?;
        let safe_rel = Self::sanitize_relative_path(raw_filename);
        let file_type = Self::classify_type_dir(raw_filename, &safe_rel)?;

        let chunk_dir = self.root_dir.join(".chunks").join(&safe_ip);
        self.ensure_dir_cached(&chunk_dir)
            .await
            .map_err(|e| format!("Failed creating chunk staging directory: {e}"))?;
        let part_path = chunk_dir.join(format!("{safe_id}.part"));

        let _permit = self
            .io_semaphore
            .acquire()
            .await
            .map_err(|_| "Storage semaphore closed".to_string())?;

        self.active_uploads.fetch_add(1, Ordering::Relaxed);
        let append_res: Result<(u64, u64), String> = async {
            let file = if chunk_index == 0 {
                OpenOptions::new()
                    .create(true)
                    .write(true)
                    .truncate(true)
                    .open(&part_path)
                    .await
                    .map_err(|e| format!("Failed creating chunk staging file: {e}"))?
            } else {
                OpenOptions::new()
                    .write(true)
                    .append(true)
                    .open(&part_path)
                    .await
                    .map_err(|e| format!("Chunk staging file missing (restart from chunk 0): {e}"))?
            };

            let mut writer = BufWriter::with_capacity(STREAM_WRITE_BUF_BYTES, file);
            let mut chunk_bytes: u64 = 0;

            loop {
                match field.chunk().await {
                    Ok(Some(bytes)) => {
                        chunk_bytes += bytes.len() as u64;
                        writer
                            .write_all(&bytes)
                            .await
                            .map_err(|e| format!("Chunk disk write error: {e}"))?;
                    }
                    Ok(None) => break,
                    Err(e) => return Err(format!("Multipart chunk stream error: {e}")),
                }
            }

            writer
                .flush()
                .await
                .map_err(|e| format!("Chunk flush error: {e}"))?;

            let meta = fs::metadata(&part_path)
                .await
                .map_err(|e| format!("Failed reading staged chunk size: {e}"))?;
            Ok((chunk_bytes, meta.len()))
        }
        .await;
        self.active_uploads.fetch_sub(1, Ordering::Relaxed);

        let (chunk_bytes, total_received_bytes) = append_res?;

        if chunk_index + 1 < total_chunks {
            return Ok(ChunkStoreOutcome::Partial {
                chunk_index,
                total_chunks,
                chunk_bytes,
                total_received_bytes,
            });
        }

        let type_dir = self.root_dir.join(&safe_ip).join(&safe_sesi).join(&file_type);
        self.ensure_dir_cached(&type_dir)
            .await
            .map_err(|e| format!("Failed creating target directory: {e}"))?;

        let hashed_filename = Self::generate_hashed_filename(&file_type);
        let candidate_path = type_dir.join(&hashed_filename);
        let (final_path, temp_file) = self
            .open_unique_file(&candidate_path)
            .await
            .map_err(|e| format!("Failed allocating final target path: {e}"))?;
        drop(temp_file);

        let part_for_move = part_path.clone();
        let final_for_move = final_path.clone();
        let (final_bytes, sha256) = tokio::task::spawn_blocking(move || -> Result<(u64, String), String> {
            use std::io::Read;
            let mut src = std::fs::File::open(&part_for_move)
                .map_err(|e| format!("Failed opening staged file for hashing: {e}"))?;
            let mut hasher = Sha256::new();
            let mut buf = vec![0u8; 256 * 1024];
            let mut total: u64 = 0;
            loop {
                let n = src
                    .read(&mut buf)
                    .map_err(|e| format!("Failed reading staged file: {e}"))?;
                if n == 0 {
                    break;
                }
                total += n as u64;
                hasher.update(&buf[..n]);
            }
            drop(src);

            if let Err(rename_err) = std::fs::rename(&part_for_move, &final_for_move) {
                std::fs::copy(&part_for_move, &final_for_move).map_err(|copy_err| {
                    format!("Failed finalizing staged file (rename: {rename_err}, copy: {copy_err})")
                })?;
                let _ = std::fs::remove_file(&part_for_move);
            }

            Ok((total, hex::encode(hasher.finalize())))
        })
        .await
        .map_err(|e| format!("Chunk finalization task failed: {e}"))??;

        self.total_uploaded_files.fetch_add(1, Ordering::Relaxed);
        self.total_uploaded_bytes
            .fetch_add(final_bytes, Ordering::Relaxed);

        let relative = final_path
            .strip_prefix(&self.root_dir)
            .map(|p| p.to_string_lossy().replace('\\', "/"))
            .unwrap_or_else(|_| raw_filename.to_string());

        Ok(ChunkStoreOutcome::Completed(StoredFileMeta {
            original_name: raw_filename.to_string(),
            stored_path: final_path.to_string_lossy().to_string(),
            relative_path: relative,
            client_ip: safe_ip,
            session: safe_sesi,
            file_type,
            bytes: final_bytes,
            sha256,
        }))
    }

    async fn write_streaming(
        &self,
        candidate_path: &Path,
        raw_filename: &str,
        client_ip: &str,
        session: &str,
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
                    .write_single_buffer_blocking(
                        candidate_path,
                        raw_filename,
                        client_ip,
                        session,
                        file_type,
                        Vec::new(),
                    )
                    .await;
            }
            Some((first, None)) => {
                return self
                    .write_single_buffer_blocking(
                        candidate_path,
                        raw_filename,
                        client_ip,
                        session,
                        file_type,
                        first,
                    )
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
                    client_ip: client_ip.to_string(),
                    session: session.to_string(),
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
        client_ip: &str,
        session: &str,
        file_type: &str,
        bytes: B,
    ) -> Result<StoredFileMeta, String> {
        let candidate = candidate_path.to_path_buf();
        let root_dir = self.root_dir.clone();
        let collision_seq = Arc::clone(&self.collision_seq);
        let original_name = raw_filename.to_string();
        let owned_ip = client_ip.to_string();
        let owned_session = session.to_string();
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
                client_ip: owned_ip,
                session: owned_session,
                file_type: owned_type,
                bytes: slice.len() as u64,
                sha256: hex::encode(hasher.finalize()),
            })
        })
        .await
        .map_err(|e| format!("Worker join error: {e}"))?
    }

    fn build_entry_info(relative_path: String, meta: &std::fs::Metadata) -> Option<MediaEntryInfo> {
        let (client_ip, session, session_number, cat_dir, filename) =
            Self::parse_structured_rel_path(&relative_path)?;
        let file_type = Path::new(&filename)
            .extension()
            .and_then(|e| e.to_str())
            .map(|s| s.to_ascii_lowercase())
            .filter(|s| s == "csv" || s == "json")?;
        let category = if cat_dir == "merged" {
            "merged".to_string()
        } else {
            "source".to_string()
        };
        let modified_ms = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
            .unwrap_or(0);

        Some(MediaEntryInfo {
            relative_path,
            filename,
            client_ip,
            session,
            session_number,
            file_type,
            category,
            size: meta.len(),
            modified_ms,
        })
    }

    /// Streams directory traversal lazily and stops once `offset + limit` items are collected,
    /// avoiding loading millions of directory entries into memory.
    #[cfg(test)]
    pub async fn list_media_paginated(
        &self,
        type_filter: Option<&str>,
        offset: usize,
        limit: usize,
    ) -> Result<(Vec<MediaEntryInfo>, bool), std::io::Error> {
        let mut results = Vec::with_capacity(limit.min(200));
        let mut stack = vec![self.root_dir.clone()];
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
                    let meta = entry.metadata().await?;
                    let rel = path
                        .strip_prefix(&self.root_dir)
                        .map(|p| p.to_string_lossy().replace('\\', "/"))
                        .unwrap_or_else(|_| entry.file_name().to_string_lossy().to_string());
                    let Some(info) = Self::build_entry_info(rel, &meta) else {
                        continue;
                    };
                    if let Some(ft_filter) = type_filter.map(str::trim).filter(|s| !s.is_empty())
                        && info.file_type != ft_filter
                    {
                        continue;
                    }
                    if seen < offset {
                        seen += 1;
                        continue;
                    }
                    if results.len() >= limit {
                        has_more = true;
                        break;
                    }
                    results.push(info);
                    seen += 1;
                }
            }

            if has_more {
                break;
            }
        }

        Ok((results, has_more))
    }

    /// Collects up to `MAX_SCAN_ENTRIES` media entries, builds inventory and per-session counts,
    /// sorts newest-first, and returns the requested slice.
    pub async fn list_media_with_summary(
        &self,
        ip_filter: Option<&str>,
        session_filter: Option<&str>,
        type_filter: Option<&str>,
        offset: usize,
        limit: usize,
    ) -> Result<
        (
            Vec<MediaEntryInfo>,
            bool,
            usize,
            MediaInventorySummary,
            Vec<SessionInventoryInfo>,
        ),
        std::io::Error,
    > {
        const MAX_SCAN_ENTRIES: usize = 10_000;

        let mut summary = MediaInventorySummary::default();
        let mut session_map: BTreeMap<(String, u64), SessionInventoryInfo> = BTreeMap::new();
        let mut all_matching: Vec<(u128, MediaEntryInfo)> = Vec::new();

        let normalized_ip = ip_filter
            .map(str::trim)
            .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("all"))
            .map(Self::sanitize_ip_dir);
        let normalized_session = session_filter
            .map(str::trim)
            .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("all"))
            .map(|s| s.to_string());
        let normalized_type = type_filter
            .map(str::trim)
            .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("all"))
            .map(|s| s.to_ascii_lowercase());

        let start_dir = match (&normalized_ip, &normalized_session) {
            (Some(ip), Some(sesi)) => self.root_dir.join(ip).join(sesi),
            (Some(ip), None) => self.root_dir.join(ip),
            _ => self.root_dir.clone(),
        };

        if !fs::try_exists(&start_dir).await.unwrap_or(false) {
            return Ok((Vec::new(), false, 0, summary, Vec::new()));
        }

        let mut stack = vec![start_dir];
        let mut scanned = 0usize;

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
                    let meta = entry.metadata().await?;
                    let rel = path
                        .strip_prefix(&self.root_dir)
                        .map(|p| p.to_string_lossy().replace('\\', "/"))
                        .unwrap_or_else(|_| entry.file_name().to_string_lossy().to_string());
                    let Some(info) = Self::build_entry_info(rel, &meta) else {
                        continue;
                    };

                    if let Some(ref ip_f) = normalized_ip
                        && &info.client_ip != ip_f
                    {
                        continue;
                    }
                    if let Some(ref sesi_f) = normalized_session
                        && &info.session != sesi_f
                    {
                        continue;
                    }

                    summary.total_bytes = summary.total_bytes.saturating_add(info.size);
                    let sess_entry = session_map
                        .entry((info.client_ip.clone(), info.session_number))
                        .or_insert_with(|| SessionInventoryInfo {
                            client_ip: info.client_ip.clone(),
                            session: info.session.clone(),
                            session_number: info.session_number,
                            csv_count: 0,
                            json_count: 0,
                            merged_count: 0,
                            total_bytes: 0,
                        });
                    sess_entry.total_bytes = sess_entry.total_bytes.saturating_add(info.size);

                    if info.category == "merged" {
                        summary.merged_count += 1;
                        sess_entry.merged_count += 1;
                    } else if info.file_type == "csv" {
                        summary.csv_count += 1;
                        sess_entry.csv_count += 1;
                    } else if info.file_type == "json" {
                        summary.json_count += 1;
                        sess_entry.json_count += 1;
                    }

                    let matches_type = match normalized_type.as_deref() {
                        Some("csv") => info.category == "source" && info.file_type == "csv",
                        Some("json") => info.category == "source" && info.file_type == "json",
                        Some("merged") => info.category == "merged",
                        Some("source") => info.category == "source",
                        Some(other) => info.file_type == other,
                        None => true,
                    };

                    if matches_type && all_matching.len() < MAX_SCAN_ENTRIES {
                        let modified_ns = meta
                            .modified()
                            .ok()
                            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                            .map(|d| d.as_nanos())
                            .unwrap_or(0);
                        all_matching.push((modified_ns, info));
                    }

                    scanned += 1;
                    if scanned >= MAX_SCAN_ENTRIES * 2 {
                        break;
                    }
                }
            }
        }

        // Newest sessions and newest uploads first
        all_matching.sort_by(|a, b| {
            b.1.session_number
                .cmp(&a.1.session_number)
                .then_with(|| b.0.cmp(&a.0))
                .then_with(|| a.1.relative_path.cmp(&b.1.relative_path))
        });

        let mut sessions: Vec<SessionInventoryInfo> = session_map.into_values().collect();
        sessions.sort_by(|a, b| {
            b.session_number
                .cmp(&a.session_number)
                .then_with(|| a.client_ip.cmp(&b.client_ip))
        });

        let total_matching = all_matching.len();
        let start = offset.min(total_matching);
        let end = start.saturating_add(limit).min(total_matching);
        let has_more = end < total_matching;
        let slice = all_matching[start..end]
            .iter()
            .map(|(_, info)| info.clone())
            .collect();

        Ok((slice, has_more, total_matching, summary, sessions))
    }

    /// Collects uploaded source files from `media/<ip>/<sesiN>/csv/` and/or `json/`
    /// (never `merged/`), ordered chronologically (`session_number ASC`, then `modified_ns ASC`).
    pub async fn list_source_files_for_merge(
        &self,
        ip_filter: Option<&str>,
        session_filter: Option<&str>,
        include_csv: bool,
        include_json: bool,
    ) -> Result<Vec<String>, std::io::Error> {
        let normalized_ip = ip_filter
            .map(str::trim)
            .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("all"))
            .map(Self::sanitize_ip_dir);
        let normalized_session = session_filter
            .map(str::trim)
            .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("all"))
            .map(|s| s.to_string());

        let start_dir = match (&normalized_ip, &normalized_session) {
            (Some(ip), Some(sesi)) => self.root_dir.join(ip).join(sesi),
            (Some(ip), None) => self.root_dir.join(ip),
            _ => self.root_dir.clone(),
        };

        if !fs::try_exists(&start_dir).await.unwrap_or(false) {
            return Ok(Vec::new());
        }

        let mut entries_with_order: Vec<(u64, u128, String)> = Vec::new();
        let mut stack = vec![start_dir];

        while let Some(dir) = stack.pop() {
            let mut rd = match fs::read_dir(&dir).await {
                Ok(rd) => rd,
                Err(_) => continue,
            };

            while let Some(entry) = rd.next_entry().await? {
                let ft = entry.file_type().await?;
                let path = entry.path();
                if ft.is_dir() {
                    stack.push(path);
                    continue;
                }
                if !ft.is_file() {
                    continue;
                }

                let rel = path
                    .strip_prefix(&self.root_dir)
                    .map(|p| p.to_string_lossy().replace('\\', "/"))
                    .unwrap_or_else(|_| entry.file_name().to_string_lossy().to_string());

                let Some((ip, sesi, sesi_num, cat_dir, filename)) =
                    Self::parse_structured_rel_path(&rel)
                else {
                    continue;
                };

                if let Some(ref ip_f) = normalized_ip
                    && &ip != ip_f
                {
                    continue;
                }
                if let Some(ref sesi_f) = normalized_session
                    && &sesi != sesi_f
                {
                    continue;
                }

                let ext = Path::new(&filename)
                    .extension()
                    .and_then(|e| e.to_str())
                    .map(|s| s.to_ascii_lowercase())
                    .unwrap_or_default();

                let keep = (include_csv && cat_dir == "csv" && ext == "csv")
                    || (include_json && cat_dir == "json" && ext == "json");
                if !keep {
                    continue;
                }

                let meta = entry.metadata().await?;
                let modified_ns = meta
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                    .map(|d| d.as_nanos())
                    .unwrap_or(0);
                entries_with_order.push((sesi_num, modified_ns, rel));
            }
        }

        entries_with_order.sort_by(|a, b| {
            a.0.cmp(&b.0)
                .then_with(|| a.1.cmp(&b.1))
                .then_with(|| a.2.cmp(&b.2))
        });
        Ok(entries_with_order.into_iter().map(|(_, _, rel)| rel).collect())
    }

    /// Validates a relative path strictly inside `root_dir` (`<ip>/<sesiN>/<cat_dir>/<filename>`)
    /// where `cat_dir` is in `allowed_categories` (e.g. `["csv", "json"]` or `["csv", "json", "merged"]`).
    pub async fn resolve_safe_media_path(
        &self,
        raw_rel: &str,
        allowed_categories: &[&str],
    ) -> Result<(String, PathBuf), String> {
        let normalized = raw_rel.trim().replace('\\', "/");
        if normalized.is_empty()
            || normalized.starts_with('/')
            || normalized.contains('\0')
            || normalized.contains("..")
        {
            return Err(format!("Invalid media path: {raw_rel}"));
        }

        let Some((_, _, _, cat_dir, filename)) = Self::parse_structured_rel_path(&normalized) else {
            return Err(format!(
                "Path \"{normalized}\" must match <client_ip>/<sesiN>/<csv|json|merged>/<filename>"
            ));
        };

        if !allowed_categories.contains(&cat_dir.as_str()) {
            return Err(format!(
                "Path \"{normalized}\" is outside allowed categories ({})",
                allowed_categories.join(", ")
            ));
        }

        let ext = Path::new(&filename)
            .extension()
            .and_then(|e| e.to_str())
            .map(|s| s.to_ascii_lowercase())
            .unwrap_or_default();
        if ext != "csv" && ext != "json" {
            return Err(format!("Unsupported file extension in \"{normalized}\""));
        }

        let joined = self.root_dir.join(&normalized);
        let canonical = fs::canonicalize(&joined)
            .await
            .map_err(|_| format!("Uploaded file not found: {normalized}"))?;

        if !canonical.starts_with(&self.root_dir) {
            return Err(format!("Path escapes media directory: {normalized}"));
        }
        let meta = fs::metadata(&canonical)
            .await
            .map_err(|e| format!("Failed reading metadata for {normalized}: {e}"))?;
        if !meta.is_file() {
            return Err(format!("Target is not a regular file: {normalized}"));
        }

        Ok((normalized, canonical))
    }

    pub async fn save_merged_bytes(
        &self,
        client_ip: &str,
        session: &str,
        ext: &str,
        custom_name: Option<&str>,
        bytes: Vec<u8>,
    ) -> Result<StoredFileMeta, String> {
        let safe_ip = Self::sanitize_ip_dir(client_ip);
        let safe_sesi = if Self::parse_sesi_number(session).is_some() {
            session.trim().to_string()
        } else {
            "sesi1".to_string()
        };
        let normalized_ext = if ext.eq_ignore_ascii_case("csv") {
            "csv"
        } else if ext.eq_ignore_ascii_case("json") {
            "json"
        } else {
            return Err(format!("Unsupported merged output format: {ext}"));
        };

        let merged_dir = self.root_dir.join(&safe_ip).join(&safe_sesi).join("merged");
        self.ensure_dir_cached(&merged_dir)
            .await
            .map_err(|e| format!("Failed creating merged directory: {e}"))?;

        let target_filename = match custom_name.map(str::trim).filter(|s| !s.is_empty()) {
            Some(raw_name) => Self::sanitize_custom_output_filename(raw_name, normalized_ext)?,
            None => Self::generate_hashed_filename(normalized_ext),
        };
        let candidate_path = merged_dir.join(&target_filename);
        let _permit = self
            .io_semaphore
            .acquire()
            .await
            .map_err(|_| "Storage semaphore closed".to_string())?;

        let mut meta = self
            .write_single_buffer_blocking(
                &candidate_path,
                &target_filename,
                &safe_ip,
                &safe_sesi,
                normalized_ext,
                bytes,
            )
            .await?;

        if let Some(actual_name) = Path::new(&meta.relative_path)
            .file_name()
            .and_then(|n| n.to_str())
        {
            meta.original_name = actual_name.to_string();
        }

        Ok(meta)
    }

    pub async fn rename_media_path(
        &self,
        raw_path: &str,
        raw_new_name: &str,
    ) -> Result<(String, MediaEntryInfo), (u16, String)> {
        let (old_rel, canonical) = self
            .resolve_safe_media_path(raw_path, &["csv", "json", "merged"])
            .await
            .map_err(|e| (400, e))?;

        let (client_ip, session, _sesi_num, cat_dir, old_filename) =
            Self::parse_structured_rel_path(&old_rel)
                .ok_or_else(|| (400, format!("Invalid media path: {old_rel}")))?;

        let ext = Path::new(&old_filename)
            .extension()
            .and_then(|e| e.to_str())
            .map(|s| s.to_ascii_lowercase())
            .filter(|s| s == "csv" || s == "json")
            .ok_or_else(|| (400, "Unsupported media extension.".to_string()))?;

        let new_filename =
            Self::sanitize_custom_output_filename(raw_new_name, &ext).map_err(|e| (400, e))?;

        let parent = canonical
            .parent()
            .ok_or_else(|| (500, "Failed resolving parent directory.".to_string()))?;
        let target_path = parent.join(&new_filename);
        let new_rel = format!("{client_ip}/{session}/{cat_dir}/{new_filename}");

        if new_filename != old_filename {
            if fs::symlink_metadata(&target_path).await.is_ok() {
                let same_inode_file = fs::canonicalize(&target_path)
                    .await
                    .is_ok_and(|target_canon| target_canon == canonical);
                if !same_inode_file {
                    return Err((
                        409,
                        format!(
                            "A file named \"{new_filename}\" already exists in media/{client_ip}/{session}/{cat_dir}/."
                        ),
                    ));
                }
            }
            fs::rename(&canonical, &target_path)
                .await
                .map_err(|e| (500, format!("Failed renaming file: {e}")))?;
        }

        let meta = fs::metadata(&target_path)
            .await
            .map_err(|e| (500, format!("Failed reading renamed file metadata: {e}")))?;
        let entry = Self::build_entry_info(new_rel, &meta)
            .ok_or_else(|| (500, "Failed building metadata for renamed file.".to_string()))?;

        Ok((old_rel, entry))
    }

    pub async fn delete_media_paths(
        &self,
        raw_paths: &[String],
    ) -> (Vec<String>, Vec<String>) {
        let mut deleted = Vec::new();
        let mut errors = Vec::new();

        for raw in raw_paths {
            match self
                .resolve_safe_media_path(raw, &["csv", "json", "merged"])
                .await
            {
                Ok((rel, canonical)) => match fs::remove_file(&canonical).await {
                    Ok(()) => deleted.push(rel),
                    Err(e) => errors.push(format!("{rel}: {e}")),
                },
                Err(err) => errors.push(err),
            }
        }

        (deleted, errors)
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

    #[tokio::test]
    async fn resolve_safe_media_path_blocks_traversal_and_disallowed_dirs() {
        let base = std::env::temp_dir().join(format!(
            "jutak-safe-path-test-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let storage = MediaStorage::new(base.clone(), 8).await.unwrap();
        let saved = storage
            .save_merged_bytes("127.0.0.1", "sesi1", "csv", None, b"a,b\n1,2\n".to_vec())
            .await
            .unwrap();
        assert!(saved.relative_path.starts_with("127.0.0.1/sesi1/merged/"));
        assert!(storage.root_dir.join(&saved.relative_path).is_file());

        // Allowed when "merged" is included
        assert!(
            storage
                .resolve_safe_media_path(&saved.relative_path, &["csv", "json", "merged"])
                .await
                .is_ok()
        );
        // Blocked when only source categories are allowed
        assert!(
            storage
                .resolve_safe_media_path(&saved.relative_path, &["csv", "json"])
                .await
                .is_err()
        );
        // Traversal and invalid prefixes always blocked
        assert!(
            storage
                .resolve_safe_media_path("../Cargo.toml", &["csv", "json", "merged"])
                .await
                .is_err()
        );
        assert!(
            storage
                .resolve_safe_media_path("/etc/passwd", &["csv", "json", "merged"])
                .await
                .is_err()
        );

        let _ = tokio::fs::remove_dir_all(&base).await;
    }

    #[tokio::test]
    async fn ip_and_incremental_sesi_allocation_and_recovery() {
        let base = std::env::temp_dir().join(format!(
            "jutak-sesi-test-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let storage = MediaStorage::new(base.clone(), 8).await.unwrap();

        assert_eq!(MediaStorage::parse_sesi_number("sesi1"), Some(1));
        assert_eq!(MediaStorage::parse_sesi_number("sesi42"), Some(42));
        assert_eq!(MediaStorage::parse_sesi_number("sesi0"), None);
        assert_eq!(MediaStorage::parse_sesi_number("sesi01"), None);
        assert_eq!(MediaStorage::parse_sesi_number("session-1"), None);

        let (s1, n1) = storage.allocate_next_session("10.0.0.5").await;
        assert_eq!((s1.as_str(), n1), ("sesi1", 1));
        // Unused session rollback keeps sesi1 available when nothing was written to disk
        storage.rollback_unused_session("10.0.0.5", 1).await;
        let (s1_again, n1_again) = storage.allocate_next_session("10.0.0.5").await;
        assert_eq!((s1_again.as_str(), n1_again), ("sesi1", 1));

        // Persist sesi1 on disk, then sesi2 allocates next
        let _ = storage
            .save_merged_bytes("10.0.0.5", "sesi1", "json", None, b"[]".to_vec())
            .await
            .unwrap();
        let (s2, n2) = storage.allocate_next_session("10.0.0.5").await;
        assert_eq!((s2.as_str(), n2), ("sesi2", 2));
        let named_csv = storage
            .save_merged_bytes("10.0.0.5", "sesi2", "csv", Some("Laporan Hasil Gabungan.csv"), b"a,b\n1,2\n".to_vec())
            .await
            .unwrap();
        assert_eq!(
            named_csv.relative_path,
            "10.0.0.5/sesi2/merged/Laporan-Hasil-Gabungan.csv"
        );
        assert_eq!(named_csv.original_name, "Laporan-Hasil-Gabungan.csv");

        // Rename persisted file safely within the same session/category directory
        let (old_rel, renamed_entry) = storage
            .rename_media_path(&named_csv.relative_path, "final_output_v2")
            .await
            .unwrap();
        assert_eq!(old_rel, named_csv.relative_path);
        assert_eq!(renamed_entry.filename, "final_output_v2.csv");
        assert_eq!(
            renamed_entry.relative_path,
            "10.0.0.5/sesi2/merged/final_output_v2.csv"
        );
        assert!(storage.root_dir.join(&renamed_entry.relative_path).is_file());
        assert!(!storage.root_dir.join(&old_rel).exists());

        // Renaming onto an already-existing file in the same directory returns 409 Conflict
        let _second_json = storage
            .save_merged_bytes("10.0.0.5", "sesi2", "csv", Some("existing"), b"a,b\n3,4\n".to_vec())
            .await
            .unwrap();
        let conflict = storage
            .rename_media_path(&renamed_entry.relative_path, "existing.csv")
            .await;
        assert!(matches!(conflict, Err((409, _))));

        // Renaming with a mismatched extension preserves the real file format extension
        let (_, kept_ext) = storage
            .rename_media_path(&renamed_entry.relative_path, "kept_format.json")
            .await
            .unwrap();
        assert_eq!(kept_ext.filename, "kept_format.csv");

        // Rename back to same name is an idempotent 200 OK
        let (_, same_name) = storage
            .rename_media_path(&kept_ext.relative_path, "kept_format")
            .await
            .unwrap();
        assert_eq!(same_name.relative_path, kept_ext.relative_path);

        // Traversal attempt during rename is blocked
        assert!(storage
            .rename_media_path(&kept_ext.relative_path, "../escape")
            .await
            .is_err());

        // Different IP starts independently at sesi1
        let (other_s1, other_n1) = storage.allocate_next_session("192.168.1.9").await;
        assert_eq!((other_s1.as_str(), other_n1), ("sesi1", 1));

        // New MediaStorage instance recovers max session from disk (next -> sesi3)
        let restarted = MediaStorage::new(base.clone(), 8).await.unwrap();
        let (peek_s3, peek_n3) = restarted.peek_next_session("10.0.0.5").await;
        assert_eq!((peek_s3.as_str(), peek_n3), ("sesi3", 3));

        // Removing the media root subdirectories externally while server stays alive
        // must self-heal on open rather than failing with os error 2.
        tokio::fs::remove_dir_all(&base).await.unwrap();
        let healed = restarted
            .save_merged_bytes("10.0.0.5", "sesi1", "csv", None, b"a,b\n9,10\n".to_vec())
            .await
            .unwrap();
        assert!(healed.relative_path.starts_with("10.0.0.5/sesi1/merged/"));
        assert!(restarted.root_dir.join(&healed.relative_path).is_file());

        let _ = tokio::fs::remove_dir_all(&base).await;
    }
}
