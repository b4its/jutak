use crate::merge::{
    canonicalize_competition_link, check_competition_link_rules, extract_link_from_json_item,
    extract_link_from_row, extract_registered_domain, find_link_column_order, parse_csv_rows,
};
use crate::storage::MediaStorage;
use reqwest::header::{ACCEPT, CONTENT_TYPE, SERVER};
use reqwest::{Client, Url};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::net::IpAddr;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::{Mutex, OwnedMutexGuard};

const DEFAULT_PROBE_TIMEOUT_MS: u64 = 20_000;
const MAX_PROBE_TIMEOUT_MS: u64 = 60_000;
const MAX_TARGETS: usize = 5_000;
const MAX_ATTACK_FILE_BYTES: u64 = 4 * 1024 * 1024 * 1024;
const MAX_URL_LEN: usize = 2_048;
const MAX_REDIRECTS: usize = 6;

#[derive(Clone)]
pub struct AttackService {
    client: Client,
    per_ip_locks: Arc<Mutex<HashMap<String, Arc<Mutex<()>>>>>,
}

#[derive(Debug, Deserialize)]
pub struct AttackTargetsRequest {
    pub session: Option<String>,
    #[serde(default = "default_true")]
    pub include_merged: bool,
    pub paths: Option<Vec<String>>,
    pub limit: Option<usize>,
}

#[derive(Debug, Clone, Serialize)]
pub struct AttackTarget {
    pub id: String,
    pub url: String,
    pub raw: String,
    pub canonical: String,
    pub registered_domain: String,
    pub source_path: String,
    pub source_name: String,
    pub source_row: Option<usize>,
    pub source_kind: String,
    pub has_scheme: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct AttackSourceFile {
    pub relative_path: String,
    pub filename: String,
    pub category: String,
    pub file_type: String,
    pub size: u64,
    pub target_count: usize,
}

#[derive(Debug, Serialize)]
pub struct AttackTargetsResponse {
    pub ok: bool,
    pub client_ip: String,
    pub targets: Vec<AttackTarget>,
    pub source_files: Vec<AttackSourceFile>,
    pub scanned_files: usize,
    pub skipped_files: Vec<String>,
    pub total_candidates: usize,
    pub unique_targets: usize,
    pub invalid_candidates: usize,
    pub truncated: bool,
}

#[derive(Debug, Deserialize)]
pub struct AttackProbeRequest {
    pub url: String,
    pub timeout_ms: Option<u64>,
}

#[derive(Debug, Serialize)]
pub struct AttackProbeResponse {
    pub ok: bool,
    pub url: String,
    pub final_url: Option<String>,
    pub status: Option<u16>,
    pub status_text: Option<String>,
    pub latency_ms: u64,
    pub queue_wait_ms: u64,
    pub content_type: Option<String>,
    pub server: Option<String>,
    pub error_kind: Option<String>,
    pub error: Option<String>,
}

impl AttackService {
    pub fn new() -> Result<Self, reqwest::Error> {
        let client = Client::builder()
            .redirect(reqwest::redirect::Policy::limited(MAX_REDIRECTS))
            .user_agent("JutakAttackBot/1.0 (+https://imphnen.dev)")
            .connect_timeout(Duration::from_secs(8))
            .pool_idle_timeout(Duration::from_secs(30))
            .build()?;

        Ok(Self {
            client,
            per_ip_locks: Arc::new(Mutex::new(HashMap::new())),
        })
    }

    async fn ip_guard(&self, client_ip: &str) -> OwnedMutexGuard<()> {
        let lock = {
            let mut locks = self.per_ip_locks.lock().await;
            locks
                .entry(client_ip.to_string())
                .or_insert_with(|| Arc::new(Mutex::new(())))
                .clone()
        };
        lock.lock_owned().await
    }

    async fn read_attack_text(
        &self,
        storage: &MediaStorage,
        client_ip: &str,
        rel_path: &str,
    ) -> Result<String, String> {
        if !rel_path.starts_with(&format!("{client_ip}/")) {
            return Err("File belongs to another client IP".to_string());
        }

        let (safe_rel, disk_path) = storage
            .resolve_safe_media_path(rel_path, &["csv", "json", "merged"])
            .await?;

        let meta = tokio::fs::metadata(&disk_path)
            .await
            .map_err(|e| format!("failed reading metadata for {safe_rel}: {e}"))?;
        if meta.len() > MAX_ATTACK_FILE_BYTES {
            return Err(format!(
                "file is too large to scan ({} bytes, max {} bytes)",
                meta.len(),
                MAX_ATTACK_FILE_BYTES
            ));
        }

        let bytes = tokio::fs::read(&disk_path)
            .await
            .map_err(|e| format!("failed reading {safe_rel}: {e}"))?;
        if bytes.contains(&0) {
            return Err("binary NUL byte detected".to_string());
        }

        Ok(match String::from_utf8(bytes) {
            Ok(text) => text,
            Err(err) => String::from_utf8_lossy(err.as_bytes()).into_owned(),
        })
    }

    pub async fn collect_targets(
        &self,
        storage: &MediaStorage,
        client_ip: &str,
        req: AttackTargetsRequest,
    ) -> Result<AttackTargetsResponse, String> {
        let session = req
            .session
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("all"))
            .and_then(|s| MediaStorage::parse_sesi_number(s).map(|_| s.to_string()));

        let limit = req.limit.unwrap_or(MAX_TARGETS).clamp(1, MAX_TARGETS);
        let mut files = if let Some(raw_paths) = req.paths {
            let mut out = Vec::new();
            let mut seen = HashSet::new();
            for raw in raw_paths {
                if !raw.trim().starts_with(&format!("{client_ip}/")) {
                    return Err(format!(
                        "Path \"{}\" is outside isolated IP workspace {client_ip}",
                        raw.trim()
                    ));
                }
                let (safe_rel, _) = storage
                    .resolve_safe_media_path(&raw, &["csv", "json", "merged"])
                    .await?;
                if session.as_deref().is_some_and(|sesi| {
                    MediaStorage::parse_structured_rel_path(&safe_rel)
                        .map(|(_, file_sesi, _, _, _)| file_sesi != sesi)
                        .unwrap_or(true)
                }) {
                    continue;
                }
                if seen.insert(safe_rel.clone()) {
                    out.push((safe_rel, 0u64, String::new(), String::new()));
                }
            }
            out
        } else {
            let (entries, _, _, _, _) = storage
                .list_media_with_summary(
                    Some(client_ip),
                    session.as_deref(),
                    None,
                    0,
                    MAX_TARGETS * 2,
                )
                .await
                .map_err(|e| format!("failed scanning uploaded media: {e}"))?;

            entries
                .into_iter()
                .filter(|entry| {
                    entry.file_type == "csv"
                        || entry.file_type == "json"
                        || entry.category == "merged"
                })
                .filter(|entry| req.include_merged || entry.category != "merged")
                .map(|entry| {
                    (
                        entry.relative_path,
                        entry.size,
                        entry.category,
                        entry.file_type,
                    )
                })
                .collect()
        };

        files.sort_by(|a, b| a.0.cmp(&b.0));

        let mut extractor = TargetExtractor::new(limit);
        let mut scanned_files = 0usize;
        let mut skipped_files = Vec::new();
        let mut source_meta = BTreeMap::new();

        for (rel_path, size, category, file_type) in files {
            let text = match self.read_attack_text(storage, client_ip, &rel_path).await {
                Ok(text) => text,
                Err(err) => {
                    if skipped_files.len() < 100 {
                        skipped_files.push(format!("{rel_path}: {err}"));
                    }
                    continue;
                }
            };

            scanned_files += 1;
            let filename = rel_path.rsplit('/').next().unwrap_or(&rel_path).to_string();
            let source = SourceContext {
                relative_path: rel_path.clone(),
                filename: filename.clone(),
                source_kind: if rel_path.ends_with(".csv") {
                    "csv".to_string()
                } else {
                    "json".to_string()
                },
            };

            extract_targets_from_text(&text, &source, &mut extractor, limit);
            source_meta.insert(
                rel_path.clone(),
                AttackSourceFile {
                    relative_path: rel_path,
                    filename,
                    category,
                    file_type,
                    size,
                    target_count: 0,
                },
            );

            if extractor.truncated {
                break;
            }
        }

        for target in &extractor.targets {
            if let Some(meta) = source_meta.get_mut(&target.source_path) {
                meta.target_count += 1;
            }
        }

        let unique_targets = extractor.targets.len();
        Ok(AttackTargetsResponse {
            ok: true,
            client_ip: client_ip.to_string(),
            targets: extractor.targets,
            source_files: source_meta.into_values().collect(),
            scanned_files,
            skipped_files,
            total_candidates: extractor.total_candidates,
            unique_targets,
            invalid_candidates: extractor.invalid_candidates,
            truncated: extractor.truncated,
        })
    }

    pub async fn probe(&self, client_ip: &str, req: AttackProbeRequest) -> AttackProbeResponse {
        let queued_at = Instant::now();
        let _guard = self.ip_guard(client_ip).await;
        let queue_wait_ms = queued_at.elapsed().as_millis() as u64;

        let raw_url = req.url.trim().to_string();
        let timeout_ms = req
            .timeout_ms
            .unwrap_or(DEFAULT_PROBE_TIMEOUT_MS)
            .clamp(1_000, MAX_PROBE_TIMEOUT_MS);

        let parsed = match validate_attack_url(&raw_url).await {
            Ok(url) => url,
            Err((kind, msg)) => {
                return AttackProbeResponse {
                    ok: false,
                    url: raw_url,
                    final_url: None,
                    status: None,
                    status_text: None,
                    latency_ms: 0,
                    queue_wait_ms,
                    content_type: None,
                    server: None,
                    error_kind: Some(kind.to_string()),
                    error: Some(msg),
                };
            }
        };

        let started = Instant::now();
        let response = self
            .client
            .get(parsed.clone())
            .timeout(Duration::from_millis(timeout_ms))
            .header(
                ACCEPT,
                "text/html,application/xhtml+xml,application/json;q=0.9,*/*;q=0.8",
            )
            .send()
            .await;

        let latency_ms = started.elapsed().as_millis() as u64;

        match response {
            Ok(resp) => {
                let status = resp.status();
                let final_url = resp.url().to_string();
                let content_type = resp
                    .headers()
                    .get(CONTENT_TYPE)
                    .and_then(|v| v.to_str().ok())
                    .map(|s| s.chars().take(180).collect::<String>());
                let server = resp
                    .headers()
                    .get(SERVER)
                    .and_then(|v| v.to_str().ok())
                    .map(|s| s.chars().take(120).collect::<String>());

                AttackProbeResponse {
                    ok: true,
                    url: raw_url,
                    final_url: Some(final_url),
                    status: Some(status.as_u16()),
                    status_text: status.canonical_reason().map(|s| s.to_string()),
                    latency_ms,
                    queue_wait_ms,
                    content_type,
                    server,
                    error_kind: None,
                    error: None,
                }
            }
            Err(err) => {
                let kind = classify_reqwest_error(&err);
                AttackProbeResponse {
                    ok: false,
                    url: raw_url,
                    final_url: err.url().map(|u| u.to_string()),
                    status: None,
                    status_text: None,
                    latency_ms,
                    queue_wait_ms,
                    content_type: None,
                    server: None,
                    error_kind: Some(kind.to_string()),
                    error: Some(err.to_string().chars().take(360).collect()),
                }
            }
        }
    }
}

fn default_true() -> bool {
    true
}

fn classify_reqwest_error(err: &reqwest::Error) -> &'static str {
    if err.is_timeout() {
        "timeout"
    } else if err.is_connect() {
        let text = err.to_string().to_ascii_lowercase();
        if text.contains("certificate") || text.contains("tls") || text.contains("ssl") {
            "tls"
        } else {
            "connect"
        }
    } else if err.is_redirect() {
        "redirect"
    } else if err.is_builder() {
        "invalid_url"
    } else if err.is_decode() {
        "decode"
    } else if err.is_body() {
        "body"
    } else {
        "network"
    }
}

pub(crate) async fn validate_attack_url(raw: &str) -> Result<Url, (&'static str, String)> {
    if raw.is_empty() {
        return Err(("invalid_url", "URL is empty".to_string()));
    }
    if raw.chars().count() > MAX_URL_LEN {
        return Err((
            "invalid_url",
            format!("URL exceeds {MAX_URL_LEN} characters"),
        ));
    }

    let candidate = if raw.starts_with("http://") || raw.starts_with("https://") {
        raw.to_string()
    } else if raw.starts_with("//") {
        format!("https:{raw}")
    } else {
        format!("https://{raw}")
    };

    let parsed =
        Url::parse(&candidate).map_err(|e| ("invalid_url", format!("Cannot parse URL: {e}")))?;

    if !matches!(parsed.scheme(), "http" | "https") {
        return Err((
            "invalid_url",
            format!(
                "Only http:// and https:// URLs are allowed (got {})",
                parsed.scheme()
            ),
        ));
    }

    let host = parsed
        .host_str()
        .map(str::trim)
        .filter(|h| !h.is_empty())
        .ok_or_else(|| ("invalid_url", "URL has no host".to_string()))?;

    if host.eq_ignore_ascii_case("localhost") || host.ends_with(".localhost") {
        return Err((
            "blocked_host",
            "localhost targets are blocked because the attack runs on the server".to_string(),
        ));
    }

    let port = parsed.port_or_known_default().unwrap_or(443);
    let literal_ip = host.parse::<IpAddr>().ok();

    if let Some(ip) = literal_ip {
        if !is_public_ip(ip) {
            return Err((
                "blocked_host",
                format!("Private, loopback, or reserved IP targets are blocked ({ip})"),
            ));
        }
        return Ok(parsed);
    }

    if !host.contains('.') {
        return Err((
            "invalid_url",
            format!("Host \"{host}\" is not a public domain name"),
        ));
    }

    let resolved = tokio::net::lookup_host((host, port))
        .await
        .map_err(|e| ("dns", format!("DNS resolution failed for {host}: {e}")))?;
    let mut any_public = false;
    let mut addresses = Vec::new();
    for addr in resolved {
        addresses.push(addr.ip());
        if is_public_ip(addr.ip()) {
            any_public = true;
        }
    }

    if addresses.is_empty() {
        return Err(("dns", format!("DNS returned no address for {host}")));
    }
    if !any_public {
        return Err((
            "blocked_host",
            format!("All resolved addresses for {host} are private, loopback, or reserved"),
        ));
    }

    Ok(parsed)
}

pub(crate) fn is_public_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            !(v4.is_private()
                || v4.is_loopback()
                || v4.is_link_local()
                || v4.is_broadcast()
                || v4.is_documentation()
                || v4.is_unspecified()
                || v4.is_multicast()
                || v4.octets()[0] == 0)
        }
        IpAddr::V6(v6) => {
            let segments = v6.segments();
            let is_documentation = segments[0] == 0x2001 && segments[1] == 0x0db8;
            !(v6.is_loopback()
                || v6.is_unspecified()
                || v6.is_multicast()
                || v6.is_unique_local()
                || v6.is_unicast_link_local()
                || is_documentation)
        }
    }
}

struct SourceContext {
    relative_path: String,
    filename: String,
    source_kind: String,
}

struct TargetExtractor {
    targets: Vec<AttackTarget>,
    seen: HashSet<String>,
    total_candidates: usize,
    invalid_candidates: usize,
    truncated: bool,
    limit: usize,
}

impl TargetExtractor {
    fn new(limit: usize) -> Self {
        Self {
            targets: Vec::with_capacity(limit.min(512)),
            seen: HashSet::new(),
            total_candidates: 0,
            invalid_candidates: 0,
            truncated: false,
            limit,
        }
    }

    fn push_cell(
        &mut self,
        raw: &str,
        source: &SourceContext,
        source_row: Option<usize>,
        allow_split: bool,
    ) {
        if self.truncated {
            return;
        }

        let cleaned = trim_candidate(raw);
        if cleaned.is_empty() {
            return;
        }

        if let Some(candidate) = build_candidate(cleaned) {
            self.accept_candidate(candidate, cleaned, source, source_row);
            return;
        }

        let discovered = discover_url_tokens(cleaned);
        for token in discovered {
            if self.truncated {
                return;
            }
            match build_candidate(&token) {
                Some(candidate) => self.accept_candidate(candidate, &token, source, source_row),
                None => self.invalid_candidates += 1,
            }
        }

        if allow_split {
            for token in cleaned.split(|c: char| c.is_whitespace() || matches!(c, ',' | ';')) {
                if self.truncated {
                    return;
                }
                let token = trim_candidate(token);
                if token.is_empty() {
                    continue;
                }
                match build_candidate(token) {
                    Some(candidate) => self.accept_candidate(candidate, token, source, source_row),
                    None => {
                        if looks_candidateish(token) {
                            self.invalid_candidates += 1;
                        }
                    }
                }
            }
        }
    }

    fn accept_candidate(
        &mut self,
        candidate: AttackCandidate,
        raw: &str,
        source: &SourceContext,
        source_row: Option<usize>,
    ) {
        self.total_candidates += 1;
        if !self.seen.insert(candidate.canonical.clone()) {
            return;
        }

        self.targets.push(AttackTarget {
            id: candidate.canonical.clone(),
            url: candidate.attack_url,
            raw: raw.chars().take(500).collect(),
            canonical: candidate.canonical,
            registered_domain: candidate.registered_domain,
            source_path: source.relative_path.clone(),
            source_name: source.filename.clone(),
            source_row,
            source_kind: source.source_kind.clone(),
            has_scheme: candidate.has_scheme,
        });

        if self.targets.len() >= self.limit {
            self.truncated = true;
        }
    }
}

struct AttackCandidate {
    attack_url: String,
    canonical: String,
    registered_domain: String,
    has_scheme: bool,
}

fn looks_candidateish(raw: &str) -> bool {
    raw.contains("://") || raw.contains('.')
}

fn trim_candidate(raw: &str) -> &str {
    raw.trim().trim_matches(|c: char| {
        matches!(
            c,
            '"' | '\'' | ',' | ';' | '(' | ')' | '[' | ']' | '{' | '}' | '<' | '>' | '.'
        )
    })
}

fn discover_url_tokens(raw: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let lower = raw.to_ascii_lowercase();
    let mut cursor = 0usize;

    while cursor < raw.len() {
        let rest = &lower[cursor..];
        let http_pos = rest.find("http://");
        let https_pos = rest.find("https://");
        let pos = match (http_pos, https_pos) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (Some(a), None) => Some(a),
            (None, Some(b)) => Some(b),
            (None, None) => None,
        };
        let Some(start_rel) = pos else {
            break;
        };
        let start = cursor + start_rel;
        let tail = &raw[start..];
        let end_rel = tail
            .char_indices()
            .find(|(_, c)| c.is_whitespace() || matches!(c, '"' | '\'' | '<' | '>' | ')' | ']'))
            .map(|(idx, _)| idx)
            .unwrap_or(tail.len());
        let token = trim_candidate(&tail[..end_rel]).trim_end_matches('.');
        if !token.is_empty() {
            tokens.push(token.to_string());
        }
        let advance = start + end_rel.max(1);
        if advance <= cursor {
            break;
        }
        cursor = advance;
    }

    tokens
}

fn build_candidate(raw: &str) -> Option<AttackCandidate> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.chars().count() > MAX_URL_LEN
        || trimmed.chars().any(char::is_whitespace)
    {
        return None;
    }

    let (_, has_scheme) = check_competition_link_rules(trimmed);
    let canonical = canonicalize_competition_link(trimmed);
    if canonical.is_empty() {
        return None;
    }

    let authority = canonical
        .split(['/', '?', '#'])
        .next()
        .unwrap_or("")
        .rsplit('@')
        .next()
        .unwrap_or("");
    let authority_host = authority
        .trim_start_matches('[')
        .split(']')
        .next()
        .unwrap_or("")
        .split(':')
        .next()
        .unwrap_or("");
    let numeric_authority = !authority_host.is_empty()
        && authority_host
            .chars()
            .all(|c| c.is_ascii_digit() || c == '.');
    if numeric_authority && authority_host.parse::<std::net::Ipv4Addr>().is_err() {
        return None;
    }

    let attack_url = if has_scheme {
        trimmed.trim_end_matches('.').to_string()
    } else if trimmed.starts_with("//") {
        format!("https:{trimmed}")
    } else {
        format!("https://{}", canonical)
    };

    let parsed = Url::parse(&attack_url).ok()?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return None;
    }
    let host = parsed.host_str()?.trim();
    if host.is_empty() {
        return None;
    }
    if host.eq_ignore_ascii_case("localhost") || host.ends_with(".localhost") {
        return None;
    }

    let host_for_shape = host.trim_start_matches('[').trim_end_matches(']');
    if host_for_shape.parse::<IpAddr>().is_err() {
        if !host_for_shape.contains('.') {
            return None;
        }
        let tld = host_for_shape.rsplit('.').next().unwrap_or("");
        if tld.is_empty()
            || (tld.chars().all(|c| c.is_ascii_digit()))
            || !tld
                .chars()
                .any(|c| c.is_ascii_alphabetic() || !c.is_ascii())
        {
            return None;
        }
    }

    Some(AttackCandidate {
        attack_url: parsed.to_string(),
        canonical,
        registered_domain: extract_registered_domain(trimmed),
        has_scheme,
    })
}

fn extract_targets_from_text(
    text: &str,
    source: &SourceContext,
    extractor: &mut TargetExtractor,
    limit: usize,
) {
    let clean = text.strip_prefix('\u{feff}').unwrap_or(text);
    let trimmed = clean.trim();
    if trimmed.is_empty() {
        return;
    }

    if (trimmed.starts_with('{') || trimmed.starts_with('['))
        && let Ok(value) = serde_json::from_str::<serde_json::Value>(trimmed)
    {
        walk_json_value(&value, source, extractor, None, limit);
        return;
    }

    if let Ok(rows) = parse_csv_rows(clean)
        && !rows.is_empty()
    {
        let headers = rows.first().cloned().unwrap_or_default();
        let link_columns = find_link_column_order(&headers);
        for (row_idx, row) in rows.iter().enumerate() {
            if extractor.truncated {
                return;
            }

            if !link_columns.is_empty()
                && let Some(raw) = extract_link_from_row(row, &link_columns)
            {
                extractor.push_cell(raw, source, Some(row_idx + 1), false);
            }

            for cell in row {
                if extractor.truncated {
                    return;
                }
                extractor.push_cell(cell, source, Some(row_idx + 1), true);
            }
            if extractor.targets.len() >= limit {
                return;
            }
        }
        return;
    }

    for (line_idx, line) in clean.lines().enumerate() {
        if extractor.truncated {
            return;
        }
        extractor.push_cell(line, source, Some(line_idx + 1), true);
    }
}

fn walk_json_value(
    value: &serde_json::Value,
    source: &SourceContext,
    extractor: &mut TargetExtractor,
    row: Option<usize>,
    limit: usize,
) {
    if extractor.truncated {
        return;
    }

    match value {
        serde_json::Value::String(raw) => {
            extractor.push_cell(raw, source, row, true);
        }
        serde_json::Value::Array(items) => {
            for (idx, item) in items.iter().enumerate() {
                if extractor.truncated {
                    return;
                }
                walk_json_value(item, source, extractor, Some(idx + 1), limit);
            }
        }
        serde_json::Value::Object(map) => {
            if let Some(raw) = extract_link_from_json_item(value) {
                extractor.push_cell(&raw, source, row, false);
            }
            for (_key, item) in map {
                if extractor.truncated {
                    return;
                }
                walk_json_value(item, source, extractor, row, limit);
            }
        }
        _ => {}
    }

    if extractor.targets.len() >= limit {
        extractor.truncated = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn source(kind: &str) -> SourceContext {
        SourceContext {
            relative_path: format!("203.0.113.9/sesi1/{kind}/sample.{kind}"),
            filename: format!("sample.{kind}"),
            source_kind: kind.to_string(),
        }
    }

    #[test]
    fn extracts_link_columns_from_csv_and_dedupes_canonical_targets() {
        let csv = "id,link,note\n1,https://www.Example.com/path?utm=1,ok\n2,example.com/path,duplicate\n3,https://another-slot.xyz,second\n4,1.5,not-a-domain\n";
        let mut extractor = TargetExtractor::new(100);
        extract_targets_from_text(csv, &source("csv"), &mut extractor, 100);

        assert_eq!(extractor.targets.len(), 2);
        assert_eq!(extractor.targets[0].canonical, "example.com/path");
        assert_eq!(extractor.targets[0].registered_domain, "example.com");
        assert_eq!(extractor.targets[1].url, "https://another-slot.xyz/");
        assert!(
            extractor
                .targets
                .iter()
                .all(|target| target.source_kind == "csv")
        );
    }

    #[test]
    fn recursively_extracts_links_from_json_strings_and_cluster_claims() {
        let json = r#"{
            "seed_domain": "slot123.example",
            "cluster_claim": ["a.slot123.example", "b.slot123.example"],
            "claims": [{"item_code": "EVID_BASIC", "evidence_page": 3}],
            "note": "check https://fallback.example/promo and (cdn.example.net).",
            "ai_used": ["deepseek/deepseek-v4.1-flash:uncensored via Netra (api.netraruntime.com)"]
        }"#;
        let mut extractor = TargetExtractor::new(100);
        extract_targets_from_text(json, &source("json"), &mut extractor, 100);

        let urls: Vec<&str> = extractor.targets.iter().map(|t| t.url.as_str()).collect();
        assert!(urls.contains(&"https://slot123.example/"));
        assert!(urls.contains(&"https://a.slot123.example/"));
        assert!(urls.contains(&"https://b.slot123.example/"));
        assert!(urls.iter().any(|u| u.contains("fallback.example/promo")));
        assert!(urls.iter().any(|u| u.contains("cdn.example.net")));
        assert!(urls.iter().any(|u| u.contains("api.netraruntime.com")));
        assert!(!urls.iter().any(|u| u.contains("deepseek")));
    }

    #[test]
    fn keeps_public_ip_targets_but_filters_numeric_pseudo_hosts() {
        assert!(build_candidate("https://8.8.8.8/status").is_some());
        let public_ip = build_candidate("https://8.8.8.8/status").unwrap();
        assert_eq!(public_ip.registered_domain, "8.8.8.8");
        assert!(build_candidate("1.5").is_none());
        assert!(build_candidate("2026-12-05T14:20:00+07:00").is_none());
        assert!(build_candidate("file.csv").is_some());
        assert!(build_candidate("not a url").is_none());
    }
}
