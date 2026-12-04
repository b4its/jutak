mod storage;

use crate::storage::{MediaEntryInfo, MediaStorage, StoredFileMeta};
use axum::extract::{DefaultBodyLimit, Multipart, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::time::Instant;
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
    entries: Vec<MediaEntryInfo>,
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
    let limit = query.limit.unwrap_or(50).clamp(1, 500);
    let dir_filter = query.file_type.as_deref().or(query.session.as_deref());

    let (entries, has_more) = state
        .storage
        .list_media_paginated(dir_filter, offset, limit)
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
        entries,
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
}
