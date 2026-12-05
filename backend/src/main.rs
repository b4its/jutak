mod merge;
mod storage;

use crate::merge::{
    MAX_PREVIEW_BYTES, MergeMode, MergeOptions, merge_files_blocking, truncate_utf8_preview,
};
use crate::storage::{MediaEntryInfo, MediaStorage, StoredFileMeta};
use axum::body::Body;
use axum::extract::{DefaultBodyLimit, Multipart, Query, State};
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::time::Instant;
use tokio::io::AsyncReadExt;
use tokio::net::TcpListener;
use tower_http::cors::{Any, CorsLayer};
use tracing::{info, warn};

const DEFAULT_PORT: u16 = 8080;
const MAX_RETURNED_META_PER_BATCH: usize = 500;

fn resolve_default_media_dir() -> PathBuf {
    if let Ok(raw) = std::env::var("JUTAK_MEDIA_DIR") {
        let trimmed = raw.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed);
        }
    }

    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    // When started directly inside backend/, share the workspace-level ../media folder
    if cwd.join("Cargo.toml").is_file()
        && (cwd.join("../media").exists() || cwd.join("../frontend").is_dir())
    {
        return cwd.join("../media");
    }

    cwd.join("media")
}

#[derive(Clone)]
struct AppState {
    storage: MediaStorage,
    max_concurrent_io: usize,
}

#[derive(Serialize)]
struct HealthResponse {
    ok: bool,
    engine: &'static str,
    media_dir: String,
    max_concurrent_io: usize,
    total_uploaded_files: u64,
    total_uploaded_bytes: u64,
    active_uploads: u64,
}

#[derive(Serialize)]
struct UploadBatchResponse {
    ok: bool,
    session: String,
    target_dir: String,
    type_dirs: Vec<String>,
    uploaded_count: usize,
    failed_count: usize,
    total_bytes: u64,
    duration_ms: u128,
    throughput_mb_s: f64,
    files_truncated: bool,
    files: Vec<StoredFileMeta>,
    errors: Vec<String>,
}

#[derive(Deserialize)]
struct UploadQuery {
    session: Option<String>,
}

#[derive(Deserialize)]
struct MediaListQuery {
    #[serde(rename = "type")]
    file_type: Option<String>,
    session: Option<String>,
    offset: Option<usize>,
    limit: Option<usize>,
}

#[derive(Serialize)]
struct MediaListResponse {
    ok: bool,
    media_dir: String,
    count: usize,
    has_more: bool,
    total_matching: usize,
    csv_count: usize,
    json_count: usize,
    merged_count: usize,
    total_bytes: u64,
    entries: Vec<MediaEntryInfo>,
}

const fn default_true() -> bool {
    true
}

#[derive(Deserialize)]
struct MergeRequest {
    mode: String,
    paths: Option<Vec<String>>,
    #[serde(default)]
    include_source: bool,
    #[serde(default)]
    deduplicate: bool,
    #[serde(default = "default_true")]
    skip_invalid: bool,
    #[serde(default = "default_true")]
    pretty_json: bool,
}

#[derive(Serialize)]
struct MergeResponse {
    ok: bool,
    mode: String,
    output_format: String,
    stored_file: StoredFileMeta,
    source_file_count: usize,
    merged_file_count: usize,
    skipped_count: usize,
    source_files: Vec<String>,
    skipped_files: Vec<String>,
    record_count: usize,
    field_count: usize,
    fields: Vec<String>,
    duration_ms: u128,
    preview_text: String,
    preview_truncated: bool,
}

#[derive(Deserialize)]
struct MediaFileQuery {
    path: String,
    download: Option<String>,
    max_bytes: Option<usize>,
}

impl MediaFileQuery {
    fn is_download(&self) -> bool {
        self.download
            .as_deref()
            .is_some_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "true" | "yes"))
    }
}

#[derive(Serialize)]
struct MediaFilePreviewResponse {
    ok: bool,
    relative_path: String,
    filename: String,
    file_type: String,
    size: u64,
    truncated: bool,
    content: String,
}

#[derive(Deserialize)]
struct DeleteBatchRequest {
    paths: Vec<String>,
}

#[derive(Serialize)]
struct DeleteMediaResponse {
    ok: bool,
    deleted_count: usize,
    deleted: Vec<String>,
    errors: Vec<String>,
}

#[derive(Serialize)]
struct ApiError {
    ok: bool,
    error: String,
}

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "backend=info,tower_http=warn".into()),
        )
        .init();

    let media_dir = resolve_default_media_dir();

    let port: u16 = std::env::var("JUTAK_PORT")
        .or_else(|_| std::env::var("PORT"))
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(DEFAULT_PORT);

    let cpus = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4);
    let max_concurrent_io = std::env::var("JUTAK_MAX_IO")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or_else(|| (cpus * 16).clamp(32, 256));

    let storage = MediaStorage::new(media_dir, max_concurrent_io)
        .await
        .expect("Failed to initialize media upload directory");

    info!(
        media_dir = %storage.root_dir.display(),
        max_concurrent_io,
        port,
        "JUTAK Rust high-throughput media engine initialized"
    );

    let state = AppState {
        storage,
        max_concurrent_io,
    };

    let app = build_router(state);

    let bind_addr = format!("0.0.0.0:{port}");
    let listener = TcpListener::bind(&bind_addr)
        .await
        .expect("Failed to bind TCP listener");

    info!("Listening on http://{bind_addr}");

    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await
        .expect("Server failed unexpectedly");
}

fn build_router(state: AppState) -> Router {
    let cors = CorsLayer::new()
        .allow_origin(Any)
        .allow_methods(Any)
        .allow_headers(Any);

    Router::new()
        .route("/api/health", get(health_handler))
        .route("/api/upload", post(upload_handler))
        .route("/api/media", get(media_list_handler))
        .route(
            "/api/media/file",
            get(media_file_handler).delete(delete_media_file_handler),
        )
        .route("/api/media/delete", post(delete_media_batch_handler))
        .route("/api/merge", post(merge_handler))
        .layer(DefaultBodyLimit::disable())
        .layer(cors)
        .with_state(state)
}

async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };

    #[cfg(unix)]
    let terminate = async {
        if let Ok(mut sigterm) =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        {
            sigterm.recv().await;
        } else {
            std::future::pending::<()>().await;
        }
    };

    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        _ = ctrl_c => {},
        _ = terminate => {},
    }
    info!("Shutdown signal received, draining active uploads...");
}

async fn health_handler(State(state): State<AppState>) -> Json<HealthResponse> {
    Json(HealthResponse {
        ok: true,
        engine: "jutak-rust-axum-tokio",
        media_dir: state.storage.root_dir.to_string_lossy().to_string(),
        max_concurrent_io: state.max_concurrent_io,
        total_uploaded_files: state.storage.total_uploaded_files.load(Ordering::Relaxed),
        total_uploaded_bytes: state.storage.total_uploaded_bytes.load(Ordering::Relaxed),
        active_uploads: state.storage.active_uploads.load(Ordering::Relaxed),
    })
}

async fn upload_handler(
    State(state): State<AppState>,
    Query(query): Query<UploadQuery>,
    mut multipart: Multipart,
) -> Result<Json<UploadBatchResponse>, (StatusCode, Json<ApiError>)> {
    let started = Instant::now();
    let mut session = query
        .session
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .map(MediaStorage::sanitize_session)
        .unwrap_or_else(|| String::from("default-session"));
    let mut uploaded_count: usize = 0;
    let mut failed_count: usize = 0;
    let mut total_bytes: u64 = 0;
    let mut files: Vec<StoredFileMeta> = Vec::new();
    let mut type_set: BTreeSet<String> = BTreeSet::new();
    let mut files_truncated = false;
    let mut errors: Vec<String> = Vec::new();

    while let Some(mut field) = multipart.next_field().await.map_err(|e| {
        (
            StatusCode::BAD_REQUEST,
            Json(ApiError {
                ok: false,
                error: format!("Malformed multipart stream: {e}"),
            }),
        )
    })? {
        let field_name = field.name().unwrap_or("").to_string();

        if field_name == "session" {
            if let Ok(val) = field.text().await
                && !val.trim().is_empty()
            {
                session = MediaStorage::sanitize_session(&val);
            }
            continue;
        }

        let filename = field
            .file_name()
            .map(|s| s.to_string())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| format!("part-{}", uploaded_count + failed_count + 1));

        match state
            .storage
            .stream_field_to_disk(&session, &filename, &mut field)
            .await
        {
            Ok(meta) => {
                uploaded_count += 1;
                total_bytes += meta.bytes;
                type_set.insert(meta.file_type.clone());
                if files.len() < MAX_RETURNED_META_PER_BATCH {
                    files.push(meta);
                } else {
                    files_truncated = true;
                }
            }
            Err(err) => {
                failed_count += 1;
                warn!(file = %filename, error = %err, "Failed streaming uploaded file");
                if errors.len() < 50 {
                    errors.push(format!("{filename}: {err}"));
                }
            }
        }
    }

    let elapsed_ms = started.elapsed().as_millis();
    let elapsed_secs = started.elapsed().as_secs_f64().max(0.0001);
    let throughput_mb_s = (total_bytes as f64 / (1024.0 * 1024.0)) / elapsed_secs;
    let type_dirs: Vec<String> = type_set.into_iter().collect();

    if uploaded_count == 0 && failed_count > 0 {
        return Err((
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            Json(ApiError {
                ok: false,
                error: errors
                    .first()
                    .cloned()
                    .unwrap_or_else(|| "Only CSV (.csv) and JSON (.json) files are allowed.".to_string()),
            }),
        ));
    }

    let target_dir = if type_dirs.len() == 1 {
        state
            .storage
            .root_dir
            .join(&type_dirs[0])
            .to_string_lossy()
            .to_string()
    } else {
        state.storage.root_dir.to_string_lossy().to_string()
    };

    Ok(Json(UploadBatchResponse {
        ok: failed_count == 0,
        session,
        target_dir,
        type_dirs,
        uploaded_count,
        failed_count,
        total_bytes,
        duration_ms: elapsed_ms,
        throughput_mb_s: (throughput_mb_s * 100.0).round() / 100.0,
        files_truncated,
        files,
        errors,
    }))
}

async fn media_list_handler(
    State(state): State<AppState>,
    Query(query): Query<MediaListQuery>,
) -> Result<Json<MediaListResponse>, (StatusCode, Json<ApiError>)> {
    let offset = query.offset.unwrap_or(0);
    let limit = query.limit.unwrap_or(100).clamp(1, 500);
    let dir_filter = query.file_type.as_deref().or(query.session.as_deref());

    let (entries, has_more, total_matching, summary) = state
        .storage
        .list_media_with_summary(dir_filter, offset, limit)
        .await
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(ApiError {
                    ok: false,
                    error: format!("Failed reading media directory: {e}"),
                }),
            )
        })?;

    Ok(Json(MediaListResponse {
        ok: true,
        media_dir: state.storage.root_dir.to_string_lossy().to_string(),
        count: entries.len(),
        has_more,
        total_matching,
        csv_count: summary.csv_count,
        json_count: summary.json_count,
        merged_count: summary.merged_count,
        total_bytes: summary.total_bytes,
        entries,
    }))
}

fn err_response(status: StatusCode, msg: impl Into<String>) -> (StatusCode, Json<ApiError>) {
    (
        status,
        Json(ApiError {
            ok: false,
            error: msg.into(),
        }),
    )
}

async fn merge_handler(
    State(state): State<AppState>,
    Json(req): Json<MergeRequest>,
) -> Result<Json<MergeResponse>, (StatusCode, Json<ApiError>)> {
    let started = Instant::now();
    let mode = MergeMode::parse(&req.mode).map_err(|e| err_response(StatusCode::BAD_REQUEST, e))?;

    let resolved_files: Vec<(String, PathBuf)> = match req.paths {
        Some(explicit_paths) => {
            if explicit_paths.is_empty() {
                return Err(err_response(
                    StatusCode::BAD_REQUEST,
                    "Select at least one uploaded CSV or JSON file to merge.",
                ));
            }
            let mut out = Vec::with_capacity(explicit_paths.len());
            let mut seen = BTreeSet::new();
            for raw in explicit_paths {
                let (rel, canonical) = state
                    .storage
                    .resolve_safe_media_path(&raw, &["csv/", "json/"])
                    .await
                    .map_err(|e| err_response(StatusCode::BAD_REQUEST, e))?;
                if seen.insert(rel.clone()) {
                    out.push((rel, canonical));
                }
            }
            out
        }
        None => {
            let source_rels = state
                .storage
                .list_source_files_for_merge(
                    mode.allows_csv_sources(),
                    mode.allows_json_sources(),
                )
                .await
                .map_err(|e| {
                    err_response(
                        StatusCode::INTERNAL_SERVER_ERROR,
                        format!("Failed reading uploaded files: {e}"),
                    )
                })?;

            if source_rels.is_empty() {
                return Err(err_response(
                    StatusCode::BAD_REQUEST,
                    "No uploaded CSV or JSON files found in media/. Upload files first before merging.",
                ));
            }

            source_rels
                .into_iter()
                .map(|rel| {
                    let full = state.storage.root_dir.join(&rel);
                    (rel, full)
                })
                .collect()
        }
    };

    // Ensure at least one file matches the requested mode when explicit paths were given
    let matching_count = resolved_files
        .iter()
        .filter(|(rel, _)| {
            (rel.ends_with(".csv") && mode.allows_csv_sources())
                || (rel.ends_with(".json") && mode.allows_json_sources())
        })
        .count();

    if matching_count == 0 {
        return Err(err_response(
            StatusCode::BAD_REQUEST,
            format!(
                "None of the selected uploaded files match merge mode \"{}\".",
                mode.as_str()
            ),
        ));
    }

    let options = MergeOptions {
        include_source: req.include_source,
        deduplicate: req.deduplicate,
        skip_invalid: req.skip_invalid,
        pretty_json: req.pretty_json,
    };

    let merge_payload = tokio::task::spawn_blocking(move || {
        merge_files_blocking(mode, &resolved_files, options)
    })
    .await
    .map_err(|e| {
        err_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("Merge worker failed: {e}"),
        )
    })?
    .map_err(|e| err_response(StatusCode::UNPROCESSABLE_ENTITY, e))?;

    let stored_file = state
        .storage
        .save_merged_bytes(mode.output_ext(), merge_payload.bytes)
        .await
        .map_err(|e| {
            err_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("Failed saving merged output: {e}"),
            )
        })?;

    let duration_ms = started.elapsed().as_millis();
    info!(
        mode = mode.as_str(),
        output = %stored_file.relative_path,
        merged_files = merge_payload.merged_file_count,
        records = merge_payload.record_count,
        bytes = stored_file.bytes,
        duration_ms,
        "Merged uploaded datasets into unified file"
    );

    Ok(Json(MergeResponse {
        ok: true,
        mode: mode.as_str().to_string(),
        output_format: merge_payload.output_format,
        stored_file,
        source_file_count: merge_payload.source_file_count,
        merged_file_count: merge_payload.merged_file_count,
        skipped_count: merge_payload.skipped_count,
        source_files: merge_payload.source_files,
        skipped_files: merge_payload.skipped_files,
        record_count: merge_payload.record_count,
        field_count: merge_payload.field_count,
        fields: merge_payload.fields,
        duration_ms,
        preview_text: merge_payload.preview_text,
        preview_truncated: merge_payload.preview_truncated,
    }))
}

async fn media_file_handler(
    State(state): State<AppState>,
    Query(query): Query<MediaFileQuery>,
) -> Result<Response, (StatusCode, Json<ApiError>)> {
    let (rel, canonical) = state
        .storage
        .resolve_safe_media_path(&query.path, &["csv/", "json/", "merged/"])
        .await
        .map_err(|e| err_response(StatusCode::BAD_REQUEST, e))?;

    let filename = rel.rsplit('/').next().unwrap_or("dataset").to_string();
    let is_csv = rel.ends_with(".csv");
    let file_type = if is_csv { "csv" } else { "json" };

    if query.is_download() {
        let bytes = tokio::fs::read(&canonical).await.map_err(|e| {
            err_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("Failed reading file: {e}"),
            )
        })?;
        let content_type = if is_csv {
            "text/csv; charset=utf-8"
        } else {
            "application/json; charset=utf-8"
        };
        let disposition = format!("attachment; filename=\"{filename}\"");

        return Response::builder()
            .status(StatusCode::OK)
            .header(header::CONTENT_TYPE, content_type)
            .header(header::CONTENT_DISPOSITION, disposition)
            .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
            .body(Body::from(bytes))
            .map_err(|e| {
                err_response(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    format!("Failed building response: {e}"),
                )
            });
    }

    let meta = tokio::fs::metadata(&canonical).await.map_err(|e| {
        err_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("Failed reading file metadata: {e}"),
        )
    })?;

    let max_bytes = query
        .max_bytes
        .unwrap_or(MAX_PREVIEW_BYTES)
        .clamp(1024, 2 * 1024 * 1024);

    let file = tokio::fs::File::open(&canonical).await.map_err(|e| {
        err_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("Failed opening file: {e}"),
        )
    })?;
    let mut buf = Vec::with_capacity(max_bytes.min(meta.len() as usize + 1));
    file.take((max_bytes as u64).saturating_add(1))
        .read_to_end(&mut buf)
        .await
        .map_err(|e| {
            err_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("Failed reading preview bytes: {e}"),
            )
        })?;

    let (content, truncated) = truncate_utf8_preview(&buf, max_bytes);

    Ok(Json(MediaFilePreviewResponse {
        ok: true,
        relative_path: rel,
        filename,
        file_type: file_type.to_string(),
        size: meta.len(),
        truncated,
        content,
    })
    .into_response())
}

async fn delete_media_file_handler(
    State(state): State<AppState>,
    Query(query): Query<MediaFileQuery>,
) -> Result<Json<DeleteMediaResponse>, (StatusCode, Json<ApiError>)> {
    let (deleted, errors) = state.storage.delete_media_paths(&[query.path]).await;
    if deleted.is_empty() && !errors.is_empty() {
        return Err(err_response(StatusCode::BAD_REQUEST, errors[0].clone()));
    }
    Ok(Json(DeleteMediaResponse {
        ok: errors.is_empty(),
        deleted_count: deleted.len(),
        deleted,
        errors,
    }))
}

async fn delete_media_batch_handler(
    State(state): State<AppState>,
    Json(req): Json<DeleteBatchRequest>,
) -> Result<Json<DeleteMediaResponse>, (StatusCode, Json<ApiError>)> {
    if req.paths.is_empty() {
        return Err(err_response(
            StatusCode::BAD_REQUEST,
            "Provide at least one media path to delete.",
        ));
    }
    let (deleted, errors) = state.storage.delete_media_paths(&req.paths).await;
    if deleted.is_empty() && !errors.is_empty() {
        return Err(err_response(StatusCode::BAD_REQUEST, errors[0].clone()));
    }
    Ok(Json(DeleteMediaResponse {
        ok: errors.is_empty(),
        deleted_count: deleted.len(),
        deleted,
        errors,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    #[tokio::test]
    async fn concurrent_multipart_batches_upload_to_media_dir() {
        let temp_media = std::env::temp_dir().join(format!(
            "jutak-http-test-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let storage = MediaStorage::new(temp_media.clone(), 64).await.unwrap();
        let state = AppState {
            storage: storage.clone(),
            max_concurrent_io: 64,
        };
        let app = build_router(state);
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();

        let server = tokio::spawn(async move {
            axum::serve(listener, app).await.unwrap();
        });

        // Blast 8 concurrent batches x 50 files = 400 files simultaneously
        let mut handles = Vec::new();
        for batch_id in 0..8 {
            handles.push(tokio::spawn(async move {
                let boundary = format!("----JutakBoundary{batch_id}");
                let mut body = Vec::new();
                body.extend_from_slice(
                    format!(
                        "--{boundary}\r\nContent-Disposition: form-data; name=\"session\"\r\n\r\nbatch-stress\r\n"
                    )
                    .as_bytes(),
                );
                for file_idx in 0..50 {
                    let (fname, content) = if file_idx % 2 == 0 {
                        (
                            format!("item-{batch_id}-{file_idx}.json"),
                            format!("{{\"batch\":{batch_id},\"idx\":{file_idx}}}"),
                        )
                    } else {
                        (
                            format!("item-{batch_id}-{file_idx}.csv"),
                            format!("batch,idx\n{batch_id},{file_idx}\n"),
                        )
                    };
                    body.extend_from_slice(
                        format!(
                            "--{boundary}\r\nContent-Disposition: form-data; name=\"files\"; filename=\"{fname}\"\r\nContent-Type: application/octet-stream\r\n\r\n{content}\r\n"
                        )
                        .as_bytes(),
                    );
                }
                body.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());

                let mut stream = tokio::net::TcpStream::connect(addr).await.unwrap();
                let req = format!(
                    "POST /api/upload HTTP/1.1\r\nHost: {addr}\r\nContent-Type: multipart/form-data; boundary={boundary}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                stream.write_all(req.as_bytes()).await.unwrap();
                stream.write_all(&body).await.unwrap();
                stream.flush().await.unwrap();

                let mut resp = String::new();
                stream.read_to_string(&mut resp).await.unwrap();
                assert!(resp.contains("200 OK"), "Unexpected HTTP response: {resp}");
                assert!(resp.contains("\"uploaded_count\":50"), "Missing count in: {resp}");
            }));
        }

        for h in handles {
            h.await.unwrap();
        }

        assert_eq!(storage.total_uploaded_files.load(Ordering::Relaxed), 400);
        assert!(temp_media.join("json").is_dir());
        assert!(temp_media.join("csv").is_dir());
        assert!(!temp_media.join("txt").exists());

        let (listed_json, has_more_json) = storage
            .list_media_paginated(Some("json"), 0, 50)
            .await
            .unwrap();
        assert_eq!(listed_json.len(), 50);
        assert!(has_more_json);
        assert!(listed_json.iter().all(|e| e.relative_path.starts_with("json/")));
        assert!(
            listed_json
                .iter()
                .all(|e| !e.relative_path.starts_with("json/item-")),
            "Stored files should use timestamp+type SHA-256 filenames instead of original names"
        );

        server.abort();
        let _ = tokio::fs::remove_dir_all(&temp_media).await;
    }

    async fn send_multipart(addr: std::net::SocketAddr, boundary: &str, files: &[(&str, &str)]) -> String {
        let mut body = Vec::new();
        for (fname, content) in files {
            body.extend_from_slice(
                format!(
                    "--{boundary}\r\nContent-Disposition: form-data; name=\"files\"; filename=\"{fname}\"\r\nContent-Type: application/octet-stream\r\n\r\n{content}\r\n"
                )
                .as_bytes(),
            );
        }
        body.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());

        let mut stream = tokio::net::TcpStream::connect(addr).await.unwrap();
        let req = format!(
            "POST /api/upload HTTP/1.1\r\nHost: {addr}\r\nContent-Type: multipart/form-data; boundary={boundary}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        );
        stream.write_all(req.as_bytes()).await.unwrap();
        stream.write_all(&body).await.unwrap();
        stream.flush().await.unwrap();

        let mut resp = String::new();
        stream.read_to_string(&mut resp).await.unwrap();
        resp
    }

    #[tokio::test]
    async fn upload_rejects_non_csv_json_files() {
        let temp_media = std::env::temp_dir().join(format!(
            "jutak-reject-test-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let storage = MediaStorage::new(temp_media.clone(), 16).await.unwrap();
        let state = AppState {
            storage: storage.clone(),
            max_concurrent_io: 16,
        };
        let app = build_router(state);
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            axum::serve(listener, app).await.unwrap();
        });

        // 1. All-invalid batch returns 415 Unsupported Media Type and creates no folders
        let bad_resp = send_multipart(
            addr,
            "----BadOnlyBoundary",
            &[
                ("page.html", "<h1>No</h1>"),
                ("notes.md", "# No"),
                ("compose.yml", "service: x"),
            ],
        )
        .await;
        assert!(bad_resp.contains("415 Unsupported Media Type"), "Expected 415, got: {bad_resp}");
        assert!(!temp_media.join("html").exists());
        assert!(!temp_media.join("md").exists());
        assert!(!temp_media.join("yml").exists());

        // 2. Mixed batch saves CSV & JSON while rejecting invalid files cleanly
        let mixed_resp = send_multipart(
            addr,
            "----MixedBoundary",
            &[
                ("good.json", "{\"ok\":true}"),
                ("bad.pdf", "%PDF-1.4"),
                ("good.csv", "a,b\n1,2\n"),
            ],
        )
        .await;
        assert!(mixed_resp.contains("200 OK"), "Expected 200 partial response, got: {mixed_resp}");
        assert!(mixed_resp.contains("\"uploaded_count\":2"), "Expected 2 uploaded: {mixed_resp}");
        assert!(mixed_resp.contains("\"failed_count\":1"), "Expected 1 failed: {mixed_resp}");
        assert!(mixed_resp.contains("\"original_name\":\"good.json\""));
        assert!(mixed_resp.contains("\"original_name\":\"good.csv\""));
        assert!(
            !temp_media.join("json/good.json").exists(),
            "Original filename should be replaced by hashed filename"
        );
        assert!(
            !temp_media.join("csv/good.csv").exists(),
            "Original filename should be replaced by hashed filename"
        );

        let json_entries: Vec<_> = std::fs::read_dir(temp_media.join("json"))
            .unwrap()
            .filter_map(|e| e.ok())
            .collect();
        let csv_entries: Vec<_> = std::fs::read_dir(temp_media.join("csv"))
            .unwrap()
            .filter_map(|e| e.ok())
            .collect();
        assert_eq!(json_entries.len(), 1);
        assert_eq!(csv_entries.len(), 1);
        let json_name = json_entries[0].file_name().to_string_lossy().to_string();
        let csv_name = csv_entries[0].file_name().to_string_lossy().to_string();
        let json_stem = json_name.strip_suffix(".json").expect("json ext");
        let csv_stem = csv_name.strip_suffix(".csv").expect("csv ext");
        assert!(
            json_stem.len() == 64
                && json_stem.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')),
            "Unexpected json hashed name: {json_name}"
        );
        assert!(
            csv_stem.len() == 64
                && csv_stem.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')),
            "Unexpected csv hashed name: {csv_name}"
        );
        assert!(!temp_media.join("pdf").exists());

        server.abort();
        let _ = tokio::fs::remove_dir_all(&temp_media).await;
    }

    async fn send_http_request(
        addr: std::net::SocketAddr,
        method: &str,
        path: &str,
        json_body: Option<&str>,
    ) -> (u16, String, String) {
        let mut stream = tokio::net::TcpStream::connect(addr).await.unwrap();
        let body = json_body.unwrap_or("");
        let mut req = format!(
            "{method} {path} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n"
        );
        if json_body.is_some() {
            req.push_str(&format!(
                "Content-Type: application/json\r\nContent-Length: {}\r\n",
                body.len()
            ));
        }
        req.push_str("\r\n");
        stream.write_all(req.as_bytes()).await.unwrap();
        if !body.is_empty() {
            stream.write_all(body.as_bytes()).await.unwrap();
        }
        stream.flush().await.unwrap();

        let mut raw = String::new();
        stream.read_to_string(&mut raw).await.unwrap();
        let (head, resp_body) = raw.split_once("\r\n\r\n").unwrap_or((&raw, ""));
        let status: u16 = head
            .lines()
            .next()
            .and_then(|line| line.split_whitespace().nth(1))
            .and_then(|code| code.parse().ok())
            .unwrap_or(0);
        (status, head.to_string(), resp_body.to_string())
    }

    #[tokio::test]
    async fn merge_requires_uploaded_files_and_merges_uploaded_csv_and_json() {
        let temp_media = std::env::temp_dir().join(format!(
            "jutak-merge-http-test-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let storage = MediaStorage::new(temp_media.clone(), 16).await.unwrap();
        let state = AppState {
            storage: storage.clone(),
            max_concurrent_io: 16,
        };
        let app = build_router(state);
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            axum::serve(listener, app).await.unwrap();
        });

        // 1. Before any upload, merge must reject with 400
        let (status, _, err_body) =
            send_http_request(addr, "POST", "/api/merge", Some(r#"{"mode":"csv"}"#)).await;
        assert_eq!(status, 400, "Expected 400 before upload, got {status}: {err_body}");

        // 2. Upload 2 CSVs and 2 JSONs
        let upload_resp = send_multipart(
            addr,
            "----MergeFlowBoundary",
            &[
                ("part1.csv", "id,name\n1,Alpha\n"),
                ("part2.csv", "name,id,tier\nBeta,2,pro\n"),
                ("obj.json", r#"{"id":10,"tag":"one"}"#),
                ("arr.json", r#"[{"id":11,"tag":"two"},{"id":12,"tag":"three"}]"#),
            ],
        )
        .await;
        assert!(upload_resp.contains("200 OK"), "Upload failed: {upload_resp}");

        // 3. Verify /api/media summary counts
        let (list_status, _, list_body) = send_http_request(addr, "GET", "/api/media", None).await;
        assert_eq!(list_status, 200);
        let list_json: serde_json::Value = serde_json::from_str(&list_body).unwrap();
        assert_eq!(list_json["csv_count"], 2);
        assert_eq!(list_json["json_count"], 2);
        assert_eq!(list_json["merged_count"], 0);

        // 4. Merge uploaded CSVs into 1 unified CSV
        let (csv_status, _, csv_body) =
            send_http_request(addr, "POST", "/api/merge", Some(r#"{"mode":"csv"}"#)).await;
        assert_eq!(csv_status, 200, "CSV merge failed: {csv_body}");
        let csv_merge: serde_json::Value = serde_json::from_str(&csv_body).unwrap();
        assert_eq!(csv_merge["output_format"], "csv");
        assert_eq!(csv_merge["merged_file_count"], 2);
        assert_eq!(csv_merge["record_count"], 2);
        let merged_csv_rel = csv_merge["stored_file"]["relative_path"].as_str().unwrap().to_string();
        assert!(merged_csv_rel.starts_with("merged/"));
        assert!(temp_media.join(&merged_csv_rel).is_file());

        // 5. Merging CSVs again must NOT recursively include media/merged/*.csv
        let (csv2_status, _, csv2_body) =
            send_http_request(addr, "POST", "/api/merge", Some(r#"{"mode":"csv"}"#)).await;
        assert_eq!(csv2_status, 200);
        let csv2_merge: serde_json::Value = serde_json::from_str(&csv2_body).unwrap();
        assert_eq!(csv2_merge["merged_file_count"], 2);
        assert_eq!(csv2_merge["record_count"], 2);

        // 6. Merge uploaded JSONs into 1 unified JSON
        let (json_status, _, json_body) =
            send_http_request(addr, "POST", "/api/merge", Some(r#"{"mode":"json"}"#)).await;
        assert_eq!(json_status, 200, "JSON merge failed: {json_body}");
        let json_merge: serde_json::Value = serde_json::from_str(&json_body).unwrap();
        assert_eq!(json_merge["output_format"], "json");
        assert_eq!(json_merge["merged_file_count"], 2);
        assert_eq!(json_merge["record_count"], 3);

        // 7. Cross-format unify all (CSV + JSON -> 1 JSON)
        let (all_status, _, all_body) =
            send_http_request(addr, "POST", "/api/merge", Some(r#"{"mode":"all_to_json"}"#)).await;
        assert_eq!(all_status, 200, "Unified merge failed: {all_body}");
        let all_merge: serde_json::Value = serde_json::from_str(&all_body).unwrap();
        assert_eq!(all_merge["merged_file_count"], 4);
        assert_eq!(all_merge["record_count"], 5);

        // 8. Reject explicit merge referencing merged/ or traversal
        let bad_merge_body = format!(r#"{{"mode":"csv","paths":["{merged_csv_rel}"]}}"#);
        let (bad_status, _, _) =
            send_http_request(addr, "POST", "/api/merge", Some(&bad_merge_body)).await;
        assert_eq!(bad_status, 400);

        let (trav_status, _, _) = send_http_request(
            addr,
            "POST",
            "/api/merge",
            Some(r#"{"mode":"csv","paths":["../secret.csv"]}"#),
        )
        .await;
        assert_eq!(trav_status, 400);

        // 9. Download and preview merged file
        let (dl_status, dl_head, dl_body) = send_http_request(
            addr,
            "GET",
            &format!("/api/media/file?path={merged_csv_rel}&download=1"),
            None,
        )
        .await;
        assert_eq!(dl_status, 200);
        assert!(dl_head.to_ascii_lowercase().contains("content-disposition: attachment"));
        assert!(dl_body.contains("Alpha"));
        assert!(dl_body.contains("Beta"));

        let (prev_status, _, prev_body) = send_http_request(
            addr,
            "GET",
            &format!("/api/media/file?path={merged_csv_rel}"),
            None,
        )
        .await;
        assert_eq!(prev_status, 200);
        let prev_json: serde_json::Value = serde_json::from_str(&prev_body).unwrap();
        assert_eq!(prev_json["ok"], true);
        assert!(prev_json["content"].as_str().unwrap().contains("id,name,tier"));

        // 10. Delete merged file cleanly
        let (del_status, _, del_body) = send_http_request(
            addr,
            "DELETE",
            &format!("/api/media/file?path={merged_csv_rel}"),
            None,
        )
        .await;
        assert_eq!(del_status, 200, "Delete failed: {del_body}");
        assert!(!temp_media.join(&merged_csv_rel).exists());

        server.abort();
        let _ = tokio::fs::remove_dir_all(&temp_media).await;
    }
}
