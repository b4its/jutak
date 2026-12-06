mod attack;
mod flood;
mod merge;
mod storage;

use crate::attack::{
    AttackProbeRequest, AttackProbeResponse, AttackService, AttackTargetsRequest,
    AttackTargetsResponse,
};
use crate::flood::{
    AttackAssaultRequest, AttackAssaultResponse, AttackRunRequest, AttackRunResponse, FloodEngine,
};
use crate::merge::{
    MAX_PREVIEW_BYTES, MergeLinkAudit, MergeMode, MergeOptions, merge_files_blocking,
    truncate_utf8_preview,
};
use crate::storage::{
    ChunkStoreOutcome, MediaEntryInfo, MediaStorage, SessionInventoryInfo, StoredFileMeta,
};
use axum::body::Body;
use axum::extract::{ConnectInfo, DefaultBodyLimit, FromRequestParts, Multipart, Query, State};
use axum::http::request::Parts;
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::convert::Infallible;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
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

struct ClientIp(String);

impl<S> FromRequestParts<S> for ClientIp
where
    S: Send + Sync,
{
    type Rejection = Infallible;

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<Self, Self::Rejection> {
        let from_xff = parts
            .headers
            .get("x-forwarded-for")
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.split(',').next())
            .map(str::trim)
            .and_then(|s| s.parse::<IpAddr>().ok());

        let from_real_ip = parts
            .headers
            .get("x-real-ip")
            .and_then(|v| v.to_str().ok())
            .map(str::trim)
            .and_then(|s| s.parse::<IpAddr>().ok());

        let from_socket = parts
            .extensions
            .get::<ConnectInfo<SocketAddr>>()
            .map(|ci| ci.0.ip());

        let ip = from_xff
            .or(from_real_ip)
            .or(from_socket)
            .unwrap_or(IpAddr::V4(Ipv4Addr::LOCALHOST));

        Ok(Self(MediaStorage::normalize_ip_dir(ip)))
    }
}

#[derive(Clone)]
struct AppState {
    storage: MediaStorage,
    attack: AttackService,
    flood: FloodEngine,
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
struct UploadSessionResponse {
    ok: bool,
    client_ip: String,
    session: String,
    session_number: u64,
}

#[derive(Serialize)]
struct UploadBatchResponse {
    ok: bool,
    client_ip: String,
    session: String,
    session_number: u64,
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
struct UploadChunkQuery {
    session: Option<String>,
    upload_id: String,
    filename: String,
    chunk_index: usize,
    total_chunks: usize,
}

#[derive(Serialize)]
struct UploadChunkResponse {
    ok: bool,
    completed: bool,
    client_ip: String,
    session: String,
    session_number: u64,
    chunk_index: usize,
    total_chunks: usize,
    chunk_bytes: u64,
    total_received_bytes: u64,
    target_dir: String,
    file: Option<StoredFileMeta>,
}

#[derive(Deserialize)]
struct MediaListQuery {
    ip: Option<String>,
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
    client_ip: String,
    next_session: String,
    next_session_number: u64,
    sessions: Vec<SessionInventoryInfo>,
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
    scope: Option<String>,
    session: Option<String>,
    client_ip: Option<String>,
    output_name: Option<String>,
    #[serde(default)]
    include_source: bool,
    #[serde(default)]
    deduplicate: bool,
    #[serde(default)]
    deduplicate_by_link: bool,
    #[serde(default)]
    deduplicate_domain_farm: bool,
    #[serde(default = "default_true")]
    skip_invalid: bool,
    #[serde(default = "default_true")]
    pretty_json: bool,
}

#[derive(Serialize)]
struct MergeResponse {
    ok: bool,
    mode: String,
    client_ip: String,
    session: String,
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
    link_audit: MergeLinkAudit,
}

#[derive(Deserialize)]
struct MediaFileQuery {
    path: String,
    download: Option<String>,
    max_bytes: Option<usize>,
    filename: Option<String>,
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

#[derive(Deserialize)]
struct RenameMediaRequest {
    path: String,
    new_name: String,
}

#[derive(Serialize)]
struct RenameMediaResponse {
    ok: bool,
    old_relative_path: String,
    entry: MediaEntryInfo,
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
    let attack = AttackService::new().expect("Failed to initialize attack HTTP client");
    let flood = FloodEngine::new().expect("Failed to initialize flood HTTP client");

    info!(
        media_dir = %storage.root_dir.display(),
        max_concurrent_io,
        port,
        "JUTAK Rust high-throughput media engine initialized"
    );

    let state = AppState {
        storage,
        attack,
        flood,
        max_concurrent_io,
    };

    let app = build_router(state);

    let bind_addr = format!("0.0.0.0:{port}");
    let listener = TcpListener::bind(&bind_addr)
        .await
        .expect("Failed to bind TCP listener");

    info!("Listening on http://{bind_addr}");

    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<SocketAddr>(),
    )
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
        .route("/api/upload/session", post(allocate_upload_session_handler))
        .route("/api/upload/chunk", post(upload_chunk_handler))
        .route("/api/upload", post(upload_handler))
        .route("/api/media", get(media_list_handler))
        .route(
            "/api/media/file",
            get(media_file_handler).delete(delete_media_file_handler),
        )
        .route("/api/media/rename", post(rename_media_handler))
        .route("/api/media/delete", post(delete_media_batch_handler))
        .route("/api/merge", post(merge_handler))
        .route("/api/attack/targets", post(attack_targets_handler))
        .route("/api/attack/probe", post(attack_probe_handler))
        .route("/api/attack/run", post(attack_run_handler))
        .route("/api/attack/assault", post(attack_assault_handler))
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

async fn allocate_upload_session_handler(
    State(state): State<AppState>,
    ClientIp(client_ip): ClientIp,
) -> Json<UploadSessionResponse> {
    let (session, session_number) = state.storage.allocate_next_session(&client_ip).await;
    Json(UploadSessionResponse {
        ok: true,
        client_ip,
        session,
        session_number,
    })
}

async fn upload_handler(
    State(state): State<AppState>,
    ClientIp(client_ip): ClientIp,
    Query(query): Query<UploadQuery>,
    mut multipart: Multipart,
) -> Result<Json<UploadBatchResponse>, (StatusCode, Json<ApiError>)> {
    let started = Instant::now();
    let mut requested_session = query
        .session
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string());
    let mut allocated_session: Option<(String, u64, bool)> = None;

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
            if let Ok(val) = field.text().await {
                let trimmed = val.trim();
                if !trimmed.is_empty() && allocated_session.is_none() {
                    requested_session = Some(trimmed.to_string());
                }
            }
            continue;
        }

        let (session_name, _session_num, _) = match allocated_session {
            Some(ref resolved) => resolved.clone(),
            None => {
                let resolved = state
                    .storage
                    .resolve_or_allocate_session(&client_ip, requested_session.as_deref())
                    .await;
                allocated_session = Some(resolved.clone());
                resolved
            }
        };

        let filename = field
            .file_name()
            .map(|s| s.to_string())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| format!("part-{}", uploaded_count + failed_count + 1));

        match state
            .storage
            .stream_field_to_disk(&client_ip, &session_name, &filename, &mut field)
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

    let (session, session_number, _) = match allocated_session {
        Some(resolved) => resolved,
        None => {
            state
                .storage
                .resolve_or_allocate_session(&client_ip, requested_session.as_deref())
                .await
        }
    };

    if uploaded_count == 0 {
        state
            .storage
            .rollback_unused_session(&client_ip, session_number)
            .await;
    }

    let elapsed_ms = started.elapsed().as_millis();
    let elapsed_secs = started.elapsed().as_secs_f64().max(0.0001);
    let throughput_mb_s = (total_bytes as f64 / (1024.0 * 1024.0)) / elapsed_secs;
    let type_dirs: Vec<String> = type_set.into_iter().collect();

    if uploaded_count == 0 && failed_count > 0 {
        let all_unsupported = !errors.is_empty()
            && errors
                .iter()
                .all(|e| e.contains("only CSV (.csv) and JSON (.json) files are allowed."));
        let status = if all_unsupported {
            StatusCode::UNSUPPORTED_MEDIA_TYPE
        } else {
            StatusCode::INTERNAL_SERVER_ERROR
        };
        return Err((
            status,
            Json(ApiError {
                ok: false,
                error: errors
                    .first()
                    .cloned()
                    .unwrap_or_else(|| "Only CSV (.csv) and JSON (.json) files are allowed.".to_string()),
            }),
        ));
    }

    let session_dir = state.storage.root_dir.join(&client_ip).join(&session);
    let target_dir = if type_dirs.len() == 1 {
        session_dir.join(&type_dirs[0]).to_string_lossy().to_string()
    } else {
        session_dir.to_string_lossy().to_string()
    };

    Ok(Json(UploadBatchResponse {
        ok: failed_count == 0,
        client_ip,
        session,
        session_number,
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

async fn upload_chunk_handler(
    State(state): State<AppState>,
    ClientIp(client_ip): ClientIp,
    Query(query): Query<UploadChunkQuery>,
    mut multipart: Multipart,
) -> Result<Json<UploadChunkResponse>, (StatusCode, Json<ApiError>)> {
    let requested_session = query
        .session
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());

    let (session, session_number, _) = state
        .storage
        .resolve_or_allocate_session(&client_ip, requested_session)
        .await;

    while let Some(mut field) = multipart.next_field().await.map_err(|e| {
        (
            StatusCode::BAD_REQUEST,
            Json(ApiError {
                ok: false,
                error: format!("Malformed chunk multipart stream: {e}"),
            }),
        )
    })? {
        let field_name = field.name().unwrap_or("");
        if field_name != "chunk" && field_name != "file" && field_name != "files" {
            continue;
        }

        let outcome = state
            .storage
            .store_upload_chunk(
                &client_ip,
                &session,
                &query.upload_id,
                &query.filename,
                query.chunk_index,
                query.total_chunks,
                &mut field,
            )
            .await
            .map_err(|err| {
                let status = if err.contains("only CSV (.csv) and JSON (.json) files are allowed.") {
                    StatusCode::UNSUPPORTED_MEDIA_TYPE
                } else if err.contains("Invalid") {
                    StatusCode::BAD_REQUEST
                } else {
                    StatusCode::INTERNAL_SERVER_ERROR
                };
                if query.chunk_index == 0 {
                    // Best-effort rollback if first chunk failed before saving anything
                    let storage = state.storage.clone();
                    let ip = client_ip.clone();
                    tokio::spawn(async move {
                        storage.rollback_unused_session(&ip, session_number).await;
                    });
                }
                (
                    status,
                    Json(ApiError {
                        ok: false,
                        error: err,
                    }),
                )
            })?;

        let target_dir = state
            .storage
            .root_dir
            .join(&client_ip)
            .join(&session)
            .to_string_lossy()
            .to_string();

        return match outcome {
            ChunkStoreOutcome::Partial {
                chunk_index,
                total_chunks,
                chunk_bytes,
                total_received_bytes,
            } => Ok(Json(UploadChunkResponse {
                ok: true,
                completed: false,
                client_ip,
                session,
                session_number,
                chunk_index,
                total_chunks,
                chunk_bytes,
                total_received_bytes,
                target_dir,
                file: None,
            })),
            ChunkStoreOutcome::Completed(meta) => Ok(Json(UploadChunkResponse {
                ok: true,
                completed: true,
                client_ip,
                session,
                session_number,
                chunk_index: query.chunk_index,
                total_chunks: query.total_chunks,
                chunk_bytes: meta.bytes,
                total_received_bytes: meta.bytes,
                target_dir,
                file: Some(meta),
            })),
        };
    }

    Err((
        StatusCode::BAD_REQUEST,
        Json(ApiError {
            ok: false,
            error: "Missing 'chunk' field in multipart payload".to_string(),
        }),
    ))
}

async fn media_list_handler(
    State(state): State<AppState>,
    ClientIp(client_ip): ClientIp,
    Query(query): Query<MediaListQuery>,
) -> Result<Json<MediaListResponse>, (StatusCode, Json<ApiError>)> {
    let offset = query.offset.unwrap_or(0);
    let limit = query.limit.unwrap_or(100).clamp(1, 500);
    let ip_filter_owned = query.ip.as_deref().and_then(|raw| {
        let t = raw.trim();
        if t.is_empty() || t.eq_ignore_ascii_case("all") {
            None
        } else if t.eq_ignore_ascii_case("mine") {
            Some(client_ip.clone())
        } else {
            Some(t.to_string())
        }
    });

    let (entries, has_more, total_matching, summary, sessions) = state
        .storage
        .list_media_with_summary(
            ip_filter_owned.as_deref(),
            query.session.as_deref(),
            query.file_type.as_deref(),
            offset,
            limit,
        )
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

    let (next_session, next_session_number) = state.storage.peek_next_session(&client_ip).await;

    Ok(Json(MediaListResponse {
        ok: true,
        media_dir: state.storage.root_dir.to_string_lossy().to_string(),
        client_ip,
        next_session,
        next_session_number,
        sessions,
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
    ClientIp(detected_ip): ClientIp,
    Json(req): Json<MergeRequest>,
) -> Result<Json<MergeResponse>, (StatusCode, Json<ApiError>)> {
    let started = Instant::now();
    let mode = MergeMode::parse(&req.mode).map_err(|e| err_response(StatusCode::BAD_REQUEST, e))?;
    let target_ip = req
        .client_ip
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(MediaStorage::sanitize_ip_dir)
        .unwrap_or(detected_ip);
    let scope = req
        .scope
        .as_deref()
        .map(str::trim)
        .unwrap_or("ip")
        .to_ascii_lowercase();

    let requested_session = req
        .session
        .as_deref()
        .map(str::trim)
        .filter(|s| MediaStorage::parse_sesi_number(s).is_some())
        .map(|s| s.to_string());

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
                    .resolve_safe_media_path(&raw, &["csv", "json"])
                    .await
                    .map_err(|e| err_response(StatusCode::BAD_REQUEST, e))?;
                if seen.insert(rel.clone()) {
                    out.push((rel, canonical));
                }
            }
            out
        }
        None => {
            let (ip_filter, sesi_filter): (Option<&str>, Option<String>) = match scope.as_str() {
                "all" => (None, None),
                "session" => {
                    let sesi = match requested_session.clone() {
                        Some(s) => s,
                        None => state
                            .storage
                            .latest_existing_session(&target_ip)
                            .await
                            .map(|(s, _)| s)
                            .unwrap_or_else(|| "sesi1".to_string()),
                    };
                    (Some(target_ip.as_str()), Some(sesi))
                }
                _ => (Some(target_ip.as_str()), None),
            };

            let source_rels = state
                .storage
                .list_source_files_for_merge(
                    ip_filter,
                    sesi_filter.as_deref(),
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

    // Store merged file inside <target_ip>/<target_session>/merged/
    let target_session = if let Some(sesi) = requested_session {
        sesi
    } else if let Some((_, sesi)) = resolved_files
        .iter()
        .filter_map(|(rel, _)| MediaStorage::parse_structured_rel_path(rel))
        .filter(|(ip, _, _, _, _)| ip == &target_ip)
        .max_by_key(|(_, _, num, _, _)| *num)
        .map(|(ip, sesi, _, _, _)| (ip, sesi))
    {
        sesi
    } else if let Some((latest, _)) = state.storage.latest_existing_session(&target_ip).await {
        latest
    } else {
        "sesi1".to_string()
    };

    let validated_output_name = match req
        .output_name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Some(raw) => {
            let safe = MediaStorage::sanitize_custom_output_filename(raw, mode.output_ext())
                .map_err(|e| err_response(StatusCode::BAD_REQUEST, e))?;
            Some(safe)
        }
        None => None,
    };

    let options = MergeOptions {
        include_source: req.include_source,
        deduplicate: req.deduplicate,
        deduplicate_by_link: req.deduplicate_by_link,
        deduplicate_domain_farm: req.deduplicate_domain_farm,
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
        .save_merged_bytes(
            &target_ip,
            &target_session,
            mode.output_ext(),
            validated_output_name.as_deref(),
            merge_payload.bytes,
        )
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
        client_ip = %target_ip,
        session = %target_session,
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
        client_ip: target_ip,
        session: target_session,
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
        link_audit: merge_payload.link_audit,
    }))
}

async fn media_file_handler(
    State(state): State<AppState>,
    Query(query): Query<MediaFileQuery>,
) -> Result<Response, (StatusCode, Json<ApiError>)> {
    let (rel, canonical) = state
        .storage
        .resolve_safe_media_path(&query.path, &["csv", "json", "merged"])
        .await
        .map_err(|e| err_response(StatusCode::BAD_REQUEST, e))?;

    let filename = rel.rsplit('/').next().unwrap_or("dataset").to_string();
    let is_csv = rel.ends_with(".csv");
    let file_type = if is_csv { "csv" } else { "json" };

    if query.is_download() {
        let download_name = query
            .filename
            .as_deref()
            .and_then(|raw| MediaStorage::sanitize_custom_output_filename(raw, file_type).ok())
            .unwrap_or_else(|| filename.clone());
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
        let disposition = format!("attachment; filename=\"{download_name}\"");

        return Response::builder()
            .status(StatusCode::OK)
            .header(header::CONTENT_TYPE, content_type)
            .header(header::CONTENT_DISPOSITION, disposition)
            .header(header::CACHE_CONTROL, "no-store")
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
        .clamp(1024, 64 * 1024 * 1024);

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

    let mut resp = Json(MediaFilePreviewResponse {
        ok: true,
        relative_path: rel,
        filename,
        file_type: file_type.to_string(),
        size: meta.len(),
        truncated,
        content,
    })
    .into_response();
    resp.headers_mut().insert(
        header::CACHE_CONTROL,
        header::HeaderValue::from_static("no-store"),
    );
    Ok(resp)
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

async fn rename_media_handler(
    State(state): State<AppState>,
    Json(req): Json<RenameMediaRequest>,
) -> Result<Json<RenameMediaResponse>, (StatusCode, Json<ApiError>)> {
    match state
        .storage
        .rename_media_path(&req.path, &req.new_name)
        .await
    {
        Ok((old_relative_path, entry)) => {
            info!(
                old_path = %old_relative_path,
                new_path = %entry.relative_path,
                "Renamed stored media file"
            );
            Ok(Json(RenameMediaResponse {
                ok: true,
                old_relative_path,
                entry,
            }))
        }
        Err((409, msg)) => Err(err_response(StatusCode::CONFLICT, msg)),
        Err((400, msg)) => Err(err_response(StatusCode::BAD_REQUEST, msg)),
        Err((_, msg)) => Err(err_response(StatusCode::INTERNAL_SERVER_ERROR, msg)),
    }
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

async fn attack_targets_handler(
    State(state): State<AppState>,
    ClientIp(client_ip): ClientIp,
    Json(req): Json<AttackTargetsRequest>,
) -> Result<Json<AttackTargetsResponse>, (StatusCode, Json<ApiError>)> {
    let response = state
        .attack
        .collect_targets(&state.storage, &client_ip, req)
        .await
        .map_err(|e| err_response(StatusCode::BAD_REQUEST, e))?;

    info!(
        client_ip = %response.client_ip,
        scanned_files = response.scanned_files,
        unique_targets = response.unique_targets,
        total_candidates = response.total_candidates,
        truncated = response.truncated,
        "Collected isolated attack targets"
    );

    Ok(Json(response))
}

async fn attack_probe_handler(
    State(state): State<AppState>,
    ClientIp(client_ip): ClientIp,
    Json(req): Json<AttackProbeRequest>,
) -> Json<AttackProbeResponse> {
    let response = state.attack.probe(&client_ip, req).await;
    info!(
        client_ip = %client_ip,
        url = %response.url,
        status = ?response.status,
        latency_ms = response.latency_ms,
        queue_wait_ms = response.queue_wait_ms,
        error_kind = ?response.error_kind,
        "Attack probe finished"
    );
    Json(response)
}

async fn attack_run_handler(
    State(state): State<AppState>,
    ClientIp(client_ip): ClientIp,
    Json(req): Json<AttackRunRequest>,
) -> Json<AttackRunResponse> {
    let mode = req.mode.as_str().to_string();
    let response = state.flood.run(req).await;
    info!(
        client_ip = %client_ip,
        mode = %mode,
        url = %response.url,
        sent = response.sent,
        bytes_sent = response.bytes_sent,
        errors = response.errors,
        findings = response.findings.len(),
        "Attack run finished"
    );
    Json(response)
}

async fn attack_assault_handler(
    State(state): State<AppState>,
    ClientIp(client_ip): ClientIp,
    Json(req): Json<AttackAssaultRequest>,
) -> Json<AttackAssaultResponse> {
    let response = state.flood.assault(req).await;
    info!(
        client_ip = %client_ip,
        url = %response.url,
        status = %response.status,
        cycles_run = response.cycles_run,
        sent = response.sent,
        bytes_sent = response.bytes_sent,
        errors = response.errors,
        shells = response.shells.len(),
        "Attack assault finished"
    );
    Json(response)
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
            attack: AttackService::new().unwrap(),
            flood: FloodEngine::new().unwrap(),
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
        assert!(temp_media.join("127.0.0.1/sesi1").is_dir());
        assert!(temp_media.join("127.0.0.1/sesi8").is_dir());
        assert!(!temp_media.join("127.0.0.1/sesi9").exists());

        let (listed_json, has_more_json) = storage
            .list_media_paginated(Some("json"), 0, 50)
            .await
            .unwrap();
        assert_eq!(listed_json.len(), 50);
        assert!(has_more_json);
        assert!(listed_json.iter().all(|e| {
            e.client_ip == "127.0.0.1"
                && e.session.starts_with("sesi")
                && e.relative_path.contains("/json/")
        }));
        assert!(
            listed_json
                .iter()
                .all(|e| !e.filename.starts_with("item-")),
            "Stored files should use timestamp+type SHA-256 filenames instead of original names"
        );

        server.abort();
        let _ = tokio::fs::remove_dir_all(&temp_media).await;
    }

    async fn send_multipart_with_ip(
        addr: std::net::SocketAddr,
        boundary: &str,
        forwarded_ip: Option<&str>,
        session_query: Option<&str>,
        files: &[(&str, &str)],
    ) -> String {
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

        let path = match session_query {
            Some(s) => format!("/api/upload?session={s}"),
            None => "/api/upload".to_string(),
        };
        let ip_hdr = forwarded_ip
            .map(|ip| format!("X-Forwarded-For: {ip}\r\n"))
            .unwrap_or_default();

        let mut stream = tokio::net::TcpStream::connect(addr).await.unwrap();
        let req = format!(
            "POST {path} HTTP/1.1\r\nHost: {addr}\r\n{ip_hdr}Content-Type: multipart/form-data; boundary={boundary}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        );
        stream.write_all(req.as_bytes()).await.unwrap();
        stream.write_all(&body).await.unwrap();
        stream.flush().await.unwrap();

        let mut resp = String::new();
        stream.read_to_string(&mut resp).await.unwrap();
        resp
    }

    async fn send_multipart(addr: std::net::SocketAddr, boundary: &str, files: &[(&str, &str)]) -> String {
        send_multipart_with_ip(addr, boundary, None, None, files).await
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
            attack: AttackService::new().unwrap(),
            flood: FloodEngine::new().unwrap(),
            max_concurrent_io: 16,
        };
        let app = build_router(state);
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            axum::serve(listener, app).await.unwrap();
        });

        // 1. All-invalid batch returns 415 Unsupported Media Type and creates no folders (and doesn't consume sesi1)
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
        assert!(!temp_media.join("127.0.0.1/sesi1").exists());

        // 2. Mixed batch saves CSV & JSON under 127.0.0.1/sesi1/ while rejecting invalid files cleanly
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
        assert!(mixed_resp.contains("\"client_ip\":\"127.0.0.1\""));
        assert!(mixed_resp.contains("\"session\":\"sesi1\""));
        assert!(mixed_resp.contains("\"uploaded_count\":2"), "Expected 2 uploaded: {mixed_resp}");
        assert!(mixed_resp.contains("\"failed_count\":1"), "Expected 1 failed: {mixed_resp}");
        assert!(mixed_resp.contains("\"original_name\":\"good.json\""));
        assert!(mixed_resp.contains("\"original_name\":\"good.csv\""));

        let json_entries: Vec<_> = std::fs::read_dir(temp_media.join("127.0.0.1/sesi1/json"))
            .unwrap()
            .filter_map(|e| e.ok())
            .collect();
        let csv_entries: Vec<_> = std::fs::read_dir(temp_media.join("127.0.0.1/sesi1/csv"))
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
        assert!(!temp_media.join("127.0.0.1/sesi1/pdf").exists());

        server.abort();
        let _ = tokio::fs::remove_dir_all(&temp_media).await;
    }

    async fn send_http_request_with_ip(
        addr: std::net::SocketAddr,
        method: &str,
        path: &str,
        forwarded_ip: Option<&str>,
        json_body: Option<&str>,
    ) -> (u16, String, String) {
        let mut stream = tokio::net::TcpStream::connect(addr).await.unwrap();
        let body = json_body.unwrap_or("");
        let ip_hdr = forwarded_ip
            .map(|ip| format!("X-Forwarded-For: {ip}\r\n"))
            .unwrap_or_default();
        let mut req = format!(
            "{method} {path} HTTP/1.1\r\nHost: {addr}\r\n{ip_hdr}Connection: close\r\n"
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
    async fn merge_requires_uploaded_files_and_tracks_ip_and_incremental_sessions() {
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
            attack: AttackService::new().unwrap(),
            flood: FloodEngine::new().unwrap(),
            max_concurrent_io: 16,
        };
        let app = build_router(state);
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            axum::serve(listener, app).await.unwrap();
        });

        let client_ip = Some("203.0.113.42");

        // 1. Before any upload, merge must reject with 400
        let (status, _, err_body) = send_http_request_with_ip(
            addr,
            "POST",
            "/api/merge",
            client_ip,
            Some(r#"{"mode":"csv"}"#),
        )
        .await;
        assert_eq!(status, 400, "Expected 400 before upload, got {status}: {err_body}");

        // 2. Allocate session -> sesi1 and upload 1 CSV + 1 JSON across two parallel requests sharing sesi1
        let (sess_status, _, sess_body) =
            send_http_request_with_ip(addr, "POST", "/api/upload/session", client_ip, None).await;
        assert_eq!(sess_status, 200);
        let sess_json: serde_json::Value = serde_json::from_str(&sess_body).unwrap();
        assert_eq!(sess_json["client_ip"], "203.0.113.42");
        assert_eq!(sess_json["session"], "sesi1");

        let up1 = send_multipart_with_ip(
            addr,
            "----MergeSesi1A",
            client_ip,
            Some("sesi1"),
            &[("part1.csv", "id,name\n1,Alpha\n")],
        )
        .await;
        assert!(up1.contains("200 OK"), "Upload 1 failed: {up1}");

        let up2 = send_multipart_with_ip(
            addr,
            "----MergeSesi1B",
            client_ip,
            Some("sesi1"),
            &[("obj.json", r#"{"id":10,"tag":"one"}"#)],
        )
        .await;
        assert!(up2.contains("200 OK"), "Upload 2 failed: {up2}");

        // 3. Second upload (without explicit session) auto-increments to sesi2
        let up3 = send_multipart_with_ip(
            addr,
            "----MergeSesi2",
            client_ip,
            None,
            &[
                ("part2.csv", "name,id,tier\nBeta,2,pro\n"),
                ("arr.json", r#"[{"id":11,"tag":"two"},{"id":12,"tag":"three"}]"#),
            ],
        )
        .await;
        assert!(up3.contains("200 OK"));
        assert!(up3.contains("\"session\":\"sesi2\""));
        assert!(temp_media.join("203.0.113.42/sesi1/csv").is_dir());
        assert!(temp_media.join("203.0.113.42/sesi1/json").is_dir());
        assert!(temp_media.join("203.0.113.42/sesi2/csv").is_dir());
        assert!(temp_media.join("203.0.113.42/sesi2/json").is_dir());

        // 4. Verify /api/media summary counts & next_session=sesi3
        let (list_status, _, list_body) =
            send_http_request_with_ip(addr, "GET", "/api/media?ip=mine", client_ip, None).await;
        assert_eq!(list_status, 200);
        let list_json: serde_json::Value = serde_json::from_str(&list_body).unwrap();
        assert_eq!(list_json["client_ip"], "203.0.113.42");
        assert_eq!(list_json["next_session"], "sesi3");
        assert_eq!(list_json["csv_count"], 2);
        assert_eq!(list_json["json_count"], 2);
        assert_eq!(list_json["merged_count"], 0);
        assert_eq!(list_json["sessions"].as_array().unwrap().len(), 2);

        // 5. Merge all uploaded CSV + JSON -> 1 unified CSV saved into 203.0.113.42/sesi2/merged/
        let (all_csv_status, _, all_csv_body) = send_http_request_with_ip(
            addr,
            "POST",
            "/api/merge",
            client_ip,
            Some(r#"{"mode":"all_to_csv","scope":"ip","session":"sesi2"}"#),
        )
        .await;
        assert_eq!(all_csv_status, 200, "Unified CSV merge failed: {all_csv_body}");
        let csv_merge: serde_json::Value = serde_json::from_str(&all_csv_body).unwrap();
        assert_eq!(csv_merge["output_format"], "csv");
        assert_eq!(csv_merge["merged_file_count"], 4);
        assert_eq!(csv_merge["record_count"], 5);
        let merged_csv_rel = csv_merge["stored_file"]["relative_path"].as_str().unwrap().to_string();
        assert!(merged_csv_rel.starts_with("203.0.113.42/sesi2/merged/"));
        assert!(temp_media.join(&merged_csv_rel).is_file());

        // 6. Merging again must NOT recursively include merged/ output, and accepts custom output_name
        let (all_json_status, _, all_json_body) = send_http_request_with_ip(
            addr,
            "POST",
            "/api/merge",
            client_ip,
            Some(r#"{"mode":"all_to_json","scope":"ip","session":"sesi2","output_name":"hasil-gabungan-custom"}"#),
        )
        .await;
        assert_eq!(all_json_status, 200, "Unified JSON merge failed: {all_json_body}");
        let json_merge: serde_json::Value = serde_json::from_str(&all_json_body).unwrap();
        assert_eq!(json_merge["output_format"], "json");
        assert_eq!(json_merge["merged_file_count"], 4);
        assert_eq!(json_merge["record_count"], 5);
        assert_eq!(
            json_merge["stored_file"]["relative_path"],
            "203.0.113.42/sesi2/merged/hasil-gabungan-custom.json"
        );
        assert_eq!(
            json_merge["stored_file"]["original_name"],
            "hasil-gabungan-custom.json"
        );

        // 7. Reject explicit merge referencing merged/ or traversal
        let bad_merge_body = format!(r#"{{"mode":"csv","paths":["{merged_csv_rel}"]}}"#);
        let (bad_status, _, _) = send_http_request_with_ip(
            addr,
            "POST",
            "/api/merge",
            client_ip,
            Some(&bad_merge_body),
        )
        .await;
        assert_eq!(bad_status, 400);

        let (trav_status, _, _) = send_http_request_with_ip(
            addr,
            "POST",
            "/api/merge",
            client_ip,
            Some(r#"{"mode":"csv","paths":["../secret.csv"]}"#),
        )
        .await;
        assert_eq!(trav_status, 400);

        // 8. Rename merged CSV file via POST /api/media/rename, then preview & download
        let rename_body = format!(
            r#"{{"path":"{merged_csv_rel}","new_name":"rekap-gabungan-imphnen.csv"}}"#
        );
        let (rename_status, _, rename_resp_body) = send_http_request_with_ip(
            addr,
            "POST",
            "/api/media/rename",
            client_ip,
            Some(&rename_body),
        )
        .await;
        assert_eq!(rename_status, 200, "Rename failed: {rename_resp_body}");
        let rename_json: serde_json::Value = serde_json::from_str(&rename_resp_body).unwrap();
        assert_eq!(rename_json["ok"], true);
        let renamed_csv_rel = rename_json["entry"]["relative_path"]
            .as_str()
            .unwrap()
            .to_string();
        assert_eq!(renamed_csv_rel, "203.0.113.42/sesi2/merged/rekap-gabungan-imphnen.csv");
        assert!(!temp_media.join(&merged_csv_rel).exists());
        assert!(temp_media.join(&renamed_csv_rel).is_file());

        let (dl_status, dl_head, dl_body) = send_http_request_with_ip(
            addr,
            "GET",
            &format!("/api/media/file?path={renamed_csv_rel}&download=1"),
            client_ip,
            None,
        )
        .await;
        assert_eq!(dl_status, 200);
        let dl_head_lower = dl_head.to_ascii_lowercase();
        assert!(dl_head_lower.contains("content-disposition: attachment"));
        assert!(dl_head_lower.contains("rekap-gabungan-imphnen.csv"));
        assert!(dl_head_lower.contains("cache-control: no-store"));
        assert!(dl_body.contains("Alpha"));
        assert!(dl_body.contains("Beta"));
        assert!(dl_body.contains("three"));

        // Optional sanitized filename query override works on download while preserving real ext
        let (dl_custom_status, dl_custom_head, _) = send_http_request_with_ip(
            addr,
            "GET",
            &format!("/api/media/file?path={renamed_csv_rel}&download=1&filename=Export%20Final.json"),
            client_ip,
            None,
        )
        .await;
        assert_eq!(dl_custom_status, 200);
        assert!(dl_custom_head
            .to_ascii_lowercase()
            .contains("filename=\"export-final.csv\""));

        // Renaming onto an existing file in the same directory returns 409 Conflict
        let conflict_body = format!(
            r#"{{"path":"203.0.113.42/sesi2/merged/hasil-gabungan-custom.json","new_name":"{}"}}"#,
            "hasil-gabungan-custom"
        );
        let (same_status, _, _) = send_http_request_with_ip(
            addr,
            "POST",
            "/api/media/rename",
            client_ip,
            Some(&conflict_body),
        )
        .await;
        assert_eq!(same_status, 200);

        let dup_merge = send_http_request_with_ip(
            addr,
            "POST",
            "/api/merge",
            client_ip,
            Some(r#"{"mode":"all_to_json","scope":"ip","session":"sesi2","output_name":"target-lain"}"#),
        )
        .await;
        assert_eq!(dup_merge.0, 200);
        let dup_json: serde_json::Value = serde_json::from_str(&dup_merge.2).unwrap();
        let dup_rel = dup_json["stored_file"]["relative_path"].as_str().unwrap();
        let conflict_real_body = format!(
            r#"{{"path":"{dup_rel}","new_name":"hasil-gabungan-custom"}}"#
        );
        let (conflict_status, _, _) = send_http_request_with_ip(
            addr,
            "POST",
            "/api/media/rename",
            client_ip,
            Some(&conflict_real_body),
        )
        .await;
        assert_eq!(conflict_status, 409);

        let (prev_status, _, prev_body) = send_http_request_with_ip(
            addr,
            "GET",
            &format!("/api/media/file?path={renamed_csv_rel}"),
            client_ip,
            None,
        )
        .await;
        assert_eq!(prev_status, 200);
        let prev_json: serde_json::Value = serde_json::from_str(&prev_body).unwrap();
        assert_eq!(prev_json["ok"], true);
        assert_eq!(prev_json["filename"], "rekap-gabungan-imphnen.csv");
        assert!(prev_json["content"].as_str().unwrap().contains("id,name,tag,tier"));

        // Large file (>2 MB) respects max_bytes up to 64 MB for full preview expansion
        let big_rows: String = (0..120_000)
            .map(|idx| format!("{idx},row-{idx},ok\n"))
            .collect();
        let big_csv = format!("id,name,status\n{big_rows}");
        assert!(big_csv.len() > 2 * 1024 * 1024);
        let saved_big = storage
            .save_merged_bytes("203.0.113.42", "sesi2", "csv", Some("large-full-preview"), big_csv.into_bytes())
            .await
            .unwrap();
        let (big_prev_status, _, big_prev_body) = send_http_request_with_ip(
            addr,
            "GET",
            &format!("/api/media/file?path={}&max_bytes=67108864", saved_big.relative_path),
            client_ip,
            None,
        )
        .await;
        assert_eq!(big_prev_status, 200);
        let big_prev_json: serde_json::Value = serde_json::from_str(&big_prev_body).unwrap();
        assert_eq!(big_prev_json["truncated"], false);
        assert!(big_prev_json["content"].as_str().unwrap().contains("row-119999"));

        // 9. Delete renamed merged file cleanly
        let (del_status, _, del_body) = send_http_request_with_ip(
            addr,
            "DELETE",
            &format!("/api/media/file?path={renamed_csv_rel}"),
            client_ip,
            None,
        )
        .await;
        assert_eq!(del_status, 200, "Delete failed: {del_body}");
        assert!(!temp_media.join(&renamed_csv_rel).exists());

        server.abort();
        let _ = tokio::fs::remove_dir_all(&temp_media).await;
    }

    #[tokio::test]
    async fn attack_assault_route_rejects_loopback_targets() {
        let temp_media = std::env::temp_dir().join(format!(
            "jutak-assault-test-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let storage = MediaStorage::new(temp_media.clone(), 16).await.unwrap();
        let state = AppState {
            storage,
            attack: AttackService::new().unwrap(),
            flood: FloodEngine::new().unwrap(),
            max_concurrent_io: 16,
        };
        let app = build_router(state);
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            axum::serve(listener, app).await.unwrap();
        });

        let payload = serde_json::json!({
            "url": "http://127.0.0.1:8080/",
            "cycles": 2,
            "stage_ms": 1000,
            "concurrency": 4,
            "include_raw": false,
            "shell_hunt": false
        })
        .to_string();
        let (status, _, body) = send_http_request_with_ip(
            addr,
            "POST",
            "/api/attack/assault",
            Some("203.0.113.55"),
            Some(&payload),
        )
        .await;
        assert_eq!(status, 200, "Unexpected status: {body}");
        let json: serde_json::Value = serde_json::from_str(&body).unwrap();
        assert_eq!(json["ok"], false);
        assert_eq!(json["status"], "invalid");
        assert_eq!(json["cycles_requested"], 2);

        server.abort();
        let _ = tokio::fs::remove_dir_all(&temp_media).await;
    }
}
