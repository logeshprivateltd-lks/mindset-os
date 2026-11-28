//! MindSet OS Focus Guard Root Daemon (`mindset-focus-guard.service`)
//!
//! Responsibilities:
//! - Owns `/etc/mindset-os/focus-guard/` policy, blocklists, curated channels & Argon2id lock hash.
//! - Runs the local UDP/TCP filtering DNS proxy (`127.0.0.1:5353` & `127.0.0.1:53`).
//! - Serves synchronous & async fail-closed policy checks over `/run/mindset-focus-guard/guard.sock`.
//! - Evaluates ambiguous YouTube videos via local `ollama` (`gemma2:2b`) with 7-day SQLite caching.
//! - Streams structured JSONL telemetry to `/var/log/mindset-focus-guard/events.jsonl`.
//!
//! Copyright (c) 2026 LKS PVT LTD. All rights reserved.

mod dns;

use std::collections::VecDeque;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use chrono::Utc;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::sync::{mpsc, RwLock};
use tracing::{error, info, warn};

use focus_guard_core::{
    append_event_jsonl, decide_navigation_policy, read_recent_events_jsonl, resolve_shortener_url,
    DomainSuffixTrie, EduChannelsConfig, EnforcementMode, FocusEventRecord, FocusGuardStats,
    IpcRequest, IpcResponse, OllamaGemmaBackend, PolicyConfig, RunnerAppMode, SearchQueryFilter,
    StrictLockManager, VerdictCache, VerdictSource, YouTubeClassifier, YouTubeMetadata,
    YouTubeVerdict, FOCUS_GUARD_ETC_DIR,
};

const MAX_IN_MEMORY_EVENTS: usize = 500;

/// Thread-safe runtime state shared across DNS workers and Unix IPC handlers.
pub struct DaemonState {
    pub policy_path: PathBuf,
    pub policy: RwLock<PolicyConfig>,
    pub edu_channels: RwLock<EduChannelsConfig>,
    pub trie: RwLock<DomainSuffixTrie>,
    pub query_filter: SearchQueryFilter,
    pub cache: Option<Mutex<VerdictCache>>,
    pub ai_backend: RwLock<OllamaGemmaBackend>,
    pub events_tx: mpsc::Sender<FocusEventRecord>,
    pub recent_events: RwLock<VecDeque<FocusEventRecord>>,
    pub started_at: Instant,
    pub dns_queries_total: AtomicU64,
    pub dns_queries_blocked: AtomicU64,
    pub nav_requests_blocked: AtomicU64,
    pub youtube_videos_allowed: AtomicU64,
    pub youtube_videos_blocked: AtomicU64,
    pub youtube_cache_hits: AtomicU64,
    pub ai_classifications: AtomicU64,
}

impl DaemonState {
    pub fn from_config_path(
        config_path: &Path,
        events_tx: mpsc::Sender<FocusEventRecord>,
        in_memory_cache: bool,
    ) -> Self {
        let policy = PolicyConfig::load_or_default(config_path);
        let edu_channels = EduChannelsConfig::load_or_default(Path::new(&policy.edu_channels_path));
        let mut trie = DomainSuffixTrie::from_policy(&policy);
        let _ = trie.load_dir(Path::new(&policy.blocklists_dir));

        let ttl_days = policy.cache_ttl_days.max(1);
        let cache = if in_memory_cache {
            VerdictCache::open_in_memory(ttl_days).ok().map(Mutex::new)
        } else {
            match VerdictCache::open(Path::new(&policy.cache_db_path), ttl_days) {
                Ok(c) => Some(Mutex::new(c)),
                Err(e) => {
                    warn!(
                        path = %policy.cache_db_path,
                        error = %e,
                        "Opening persistent VerdictCache failed; falling back to in-memory cache"
                    );
                    VerdictCache::open_in_memory(ttl_days).ok().map(Mutex::new)
                }
            }
        };

        let existing =
            read_recent_events_jsonl(Path::new(&policy.events_log_path), MAX_IN_MEMORY_EVENTS);
        let mut recent = VecDeque::with_capacity(MAX_IN_MEMORY_EVENTS);
        for ev in existing {
            recent.push_back(ev);
        }

        let ai_backend = OllamaGemmaBackend::from_policy(&policy);

        Self {
            policy_path: config_path.to_path_buf(),
            policy: RwLock::new(policy),
            edu_channels: RwLock::new(edu_channels),
            trie: RwLock::new(trie),
            query_filter: SearchQueryFilter::new(),
            cache,
            ai_backend: RwLock::new(ai_backend),
            events_tx,
            recent_events: RwLock::new(recent),
            started_at: Instant::now(),
            dns_queries_total: AtomicU64::new(0),
            dns_queries_blocked: AtomicU64::new(0),
            nav_requests_blocked: AtomicU64::new(0),
            youtube_videos_allowed: AtomicU64::new(0),
            youtube_videos_blocked: AtomicU64::new(0),
            youtube_cache_hits: AtomicU64::new(0),
            ai_classifications: AtomicU64::new(0),
        }
    }

    pub async fn upstream_dns_addr(&self) -> String {
        self.policy.read().await.upstream_dns_addr.clone()
    }

    pub async fn record_event(&self, event: FocusEventRecord) {
        {
            let mut ring = self.recent_events.write().await;
            if ring.len() >= MAX_IN_MEMORY_EVENTS {
                ring.pop_front();
            }
            ring.push_back(event.clone());
        }
        let _ = self.events_tx.try_send(event);
    }

    pub async fn snapshot_stats(&self) -> FocusGuardStats {
        let policy = self.policy.read().await;
        let now = StrictLockManager::current_epoch();
        FocusGuardStats {
            dns_queries_total: self.dns_queries_total.load(Ordering::Relaxed),
            dns_queries_blocked: self.dns_queries_blocked.load(Ordering::Relaxed),
            nav_requests_blocked: self.nav_requests_blocked.load(Ordering::Relaxed),
            youtube_videos_allowed: self.youtube_videos_allowed.load(Ordering::Relaxed),
            youtube_videos_blocked: self.youtube_videos_blocked.load(Ordering::Relaxed),
            youtube_cache_hits: self.youtube_cache_hits.load(Ordering::Relaxed),
            ai_classifications: self.ai_classifications.load(Ordering::Relaxed),
            active_mode: policy.mode.as_str().to_string(),
            strict_lock_remaining_secs: policy.lock_remaining_secs(now),
            daemon_uptime_secs: self.started_at.elapsed().as_secs(),
        }
    }
}

/// Evaluates an IPC request against the fail-closed policy & 4-stage YouTube gatekeeper.
pub async fn handle_ipc_request(state: Arc<DaemonState>, req: IpcRequest) -> IpcResponse {
    match req {
        IpcRequest::Heartbeat => {
            let policy = state.policy.read().await;
            let now = StrictLockManager::current_epoch();
            IpcResponse::Pong {
                version: env!("CARGO_PKG_VERSION").to_string(),
                mode: policy.mode,
                strict_lock_remaining_secs: policy.lock_remaining_secs(now),
            }
        }
        IpcRequest::DecidePolicy {
            url,
            app_mode,
            resolve_shorteners,
        } => handle_decide_policy(state, url, app_mode, resolve_shorteners).await,
        IpcRequest::ClassifyYouTube { metadata } => handle_classify_youtube(state, metadata).await,
        IpcRequest::GetStats => IpcResponse::Stats {
            stats: state.snapshot_stats().await,
        },
        IpcRequest::ListEvents { limit } => {
            let cap = limit.clamp(1, MAX_IN_MEMORY_EVENTS);
            let ring = state.recent_events.read().await;
            let start = ring.len().saturating_sub(cap);
            let events = ring.iter().skip(start).cloned().collect();
            IpcResponse::Events { events }
        }
        IpcRequest::VerifyMentorPin { pin } => {
            let hash_path = state.policy.read().await.mentor_pin_hash_path.clone();
            let verified = StrictLockManager::verify_mentor_pin_file(&pin, Path::new(&hash_path));
            IpcResponse::AuthResult {
                verified,
                message: if verified {
                    "Mentor PIN verified".to_string()
                } else {
                    "Invalid Mentor PIN (fail-closed)".to_string()
                },
            }
        }
        IpcRequest::ActivateExamLock { duration_secs } => {
            let secs = duration_secs.clamp(60, 12 * 3600) as i64;
            let until = StrictLockManager::current_epoch() + secs;
            {
                let mut policy = state.policy.write().await;
                policy.strict_lock_until_epoch = Some(until);
                policy.mode = EnforcementMode::AcademicAllowlistOnly;
                let _ = policy.save_to_path(&state.policy_path);
            }
            state
                .record_event(FocusEventRecord {
                    timestamp_utc: Utc::now(),
                    source: "tamper".to_string(),
                    target: "strict_exam_lock".to_string(),
                    allowed: true,
                    category: "Policy Lock".to_string(),
                    reason: format!("Academic Exam Lock activated for {secs}s"),
                    latency_us: 0,
                })
                .await;
            IpcResponse::Stats {
                stats: state.snapshot_stats().await,
            }
        }
        IpcRequest::SetEnforcementMode { mode, pin } => {
            let now = StrictLockManager::current_epoch();
            let (hash_path, currently_locked, current_mode) = {
                let p = state.policy.read().await;
                (
                    p.mentor_pin_hash_path.clone(),
                    p.is_strict_locked(now),
                    p.mode,
                )
            };

            let needs_pin = currently_locked
                || (current_mode == EnforcementMode::AcademicAllowlistOnly
                    && mode == EnforcementMode::StrictBlacklist);
            if needs_pin && !StrictLockManager::verify_mentor_pin_file(&pin, Path::new(&hash_path))
            {
                state
                    .record_event(FocusEventRecord {
                        timestamp_utc: Utc::now(),
                        source: "tamper".to_string(),
                        target: "set_enforcement_mode".to_string(),
                        allowed: false,
                        category: "PIN Rejected".to_string(),
                        reason: "Unauthorized attempt to weaken Focus Guard enforcement mode"
                            .to_string(),
                        latency_us: 0,
                    })
                    .await;
                return IpcResponse::AuthResult {
                    verified: false,
                    message: "Valid Mentor PIN required to modify active Focus Guard lock."
                        .to_string(),
                };
            }

            {
                let mut policy = state.policy.write().await;
                policy.mode = mode;
                if mode == EnforcementMode::StrictBlacklist {
                    policy.strict_lock_until_epoch = None;
                }
                let _ = policy.save_to_path(&state.policy_path);
            }
            IpcResponse::AuthResult {
                verified: true,
                message: format!("Enforcement mode updated to {}", mode.as_str()),
            }
        }
    }
}

async fn handle_decide_policy(
    state: Arc<DaemonState>,
    url: String,
    app_mode: RunnerAppMode,
    resolve_shorteners: bool,
) -> IpcResponse {
    let started = Instant::now();
    let effective_url = if resolve_shorteners {
        match resolve_shortener_url(&url).await {
            Ok(resolved) => resolved,
            Err(err) => {
                state.nav_requests_blocked.fetch_add(1, Ordering::Relaxed);
                let elapsed_us = started.elapsed().as_micros() as u64;
                state
                    .record_event(FocusEventRecord {
                        timestamp_utc: Utc::now(),
                        source: "nav".to_string(),
                        target: url.clone(),
                        allowed: false,
                        category: "URL Shortener".to_string(),
                        reason: err.clone(),
                        latency_us: elapsed_us,
                    })
                    .await;
                return IpcResponse::PolicyDecision {
                    allowed: false,
                    normalized_url: url,
                    category: "URL Shortener".to_string(),
                    reason: err,
                };
            }
        }
    } else {
        url
    };

    let decision = {
        let policy = state.policy.read().await;
        let trie = state.trie.read().await;
        decide_navigation_policy(
            &effective_url,
            app_mode,
            &policy,
            &trie,
            &state.query_filter,
        )
    };

    let elapsed_us = started.elapsed().as_micros() as u64;
    if !decision.allowed {
        state.nav_requests_blocked.fetch_add(1, Ordering::Relaxed);
        state
            .record_event(FocusEventRecord {
                timestamp_utc: Utc::now(),
                source: "nav".to_string(),
                target: decision.normalized_url.clone(),
                allowed: false,
                category: decision.category.clone(),
                reason: decision.reason.clone(),
                latency_us: elapsed_us,
            })
            .await;
    }

    IpcResponse::PolicyDecision {
        allowed: decision.allowed,
        normalized_url: decision.normalized_url,
        category: decision.category,
        reason: decision.reason,
    }
}

async fn handle_classify_youtube(
    state: Arc<DaemonState>,
    metadata: YouTubeMetadata,
) -> IpcResponse {
    let started = Instant::now();
    let vid = metadata.video_id.trim().to_string();
    let now = Utc::now().timestamp();

    if vid.is_empty() || metadata.title.trim().is_empty() {
        state.youtube_videos_blocked.fetch_add(1, Ordering::Relaxed);
        return IpcResponse::YouTubeDecision {
            verdict: YouTubeVerdict {
                video_id: metadata.video_id,
                allowed: false,
                source: VerdictSource::FailClosedFallback,
                confidence: 1.0,
                category: metadata.category,
                reason: "Missing video metadata (blocked fail-closed)".to_string(),
            },
        };
    }

    // Stage 1: Synchronous SQLite cache lookup (<1ms, dropped before any `.await`)
    if let Some(cache_mutex) = &state.cache {
        if let Ok(guard) = cache_mutex.lock() {
            if let Some(cached) = guard.get(&vid, now) {
                state.youtube_cache_hits.fetch_add(1, Ordering::Relaxed);
                if cached.allowed {
                    state.youtube_videos_allowed.fetch_add(1, Ordering::Relaxed);
                } else {
                    state.youtube_videos_blocked.fetch_add(1, Ordering::Relaxed);
                }
                return IpcResponse::YouTubeDecision { verdict: cached };
            }
        }
    }

    // Stages 2 & 3: Hard-Deny rules + Curated Educational Channel fast-pass (before AI `.await`)
    let threshold = state.policy.read().await.ai_confidence_threshold;
    let edu_channels = state.edu_channels.read().await.clone();
    let classifier = YouTubeClassifier::new(edu_channels.clone(), threshold);

    let fast_verdict = if let Some(denied) = classifier.evaluate_hard_deny(&metadata) {
        Some(denied)
    } else if let Some(entry) = edu_channels.is_channel_allowlisted(&metadata.channel_id) {
        Some(YouTubeVerdict {
            video_id: vid.clone(),
            allowed: true,
            source: VerdictSource::CuratedChannel,
            confidence: 0.99,
            category: if metadata.category.is_empty() {
                entry.subject.clone()
            } else {
                metadata.category.clone()
            },
            reason: format!("Verified Educational • {}", entry.name),
        })
    } else {
        None
    };

    let verdict = if let Some(v) = fast_verdict {
        if let Some(cache_mutex) = &state.cache {
            if let Ok(guard) = cache_mutex.lock() {
                guard.put(&v, now);
            }
        }
        v
    } else {
        // Stage 4: Local Ollama `gemma2:2b` classification (async, fail-closed >= 0.80)
        state.ai_classifications.fetch_add(1, Ordering::Relaxed);
        let backend = state.ai_backend.read().await.clone();
        let v = classifier.classify_stage4_ai(&metadata, &backend).await;
        if v.source != VerdictSource::FailClosedFallback || v.confidence > 0.0 {
            if let Some(cache_mutex) = &state.cache {
                if let Ok(guard) = cache_mutex.lock() {
                    guard.put(&v, now);
                }
            }
        }
        v
    };

    let elapsed_us = started.elapsed().as_micros() as u64;
    if verdict.allowed {
        state.youtube_videos_allowed.fetch_add(1, Ordering::Relaxed);
    } else {
        state.youtube_videos_blocked.fetch_add(1, Ordering::Relaxed);
        state
            .record_event(FocusEventRecord {
                timestamp_utc: Utc::now(),
                source: "youtube".to_string(),
                target: format!("{} ({})", metadata.title, vid),
                allowed: false,
                category: verdict.category.clone(),
                reason: verdict.reason.clone(),
                latency_us: elapsed_us,
            })
            .await;
    }

    IpcResponse::YouTubeDecision { verdict }
}

#[cfg_attr(not(unix), allow(dead_code))]
async fn handle_ipc_line_stream<S>(state: Arc<DaemonState>, stream: S)
where
    S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin + Send,
{
    let (reader_half, mut writer_half) = tokio::io::split(stream);
    let mut reader = BufReader::new(reader_half);
    let mut line = String::new();

    loop {
        line.clear();
        let Ok(n) = reader.read_line(&mut line).await else {
            break;
        };
        if n == 0 {
            break;
        }
        let resp = match serde_json::from_str::<IpcRequest>(line.trim()) {
            Ok(req) => handle_ipc_request(Arc::clone(&state), req).await,
            Err(e) => IpcResponse::Error {
                message: format!("Malformed IPC request (fail-closed): {e}"),
            },
        };
        let mut out = serde_json::to_string(&resp).unwrap_or_else(|_| {
            r#"{"status":"error","message":"IPC response encode failure"}"#.to_string()
        });
        out.push('\n');
        if writer_half.write_all(out.as_bytes()).await.is_err() {
            break;
        }
        if writer_half.flush().await.is_err() {
            break;
        }
    }
}

#[cfg(unix)]
async fn run_unix_ipc_server(state: Arc<DaemonState>, socket_path: &Path) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    use tokio::net::UnixListener;

    if let Some(parent) = socket_path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("Failed creating socket dir '{}': {e}", parent.display()))?;
        let _ = std::fs::set_permissions(parent, std::fs::Permissions::from_mode(0o755));
    }
    if socket_path.exists() {
        let _ = std::fs::remove_file(socket_path);
    }

    let listener = UnixListener::bind(socket_path).map_err(|e| {
        format!(
            "Failed binding Unix socket '{}': {e}",
            socket_path.display()
        )
    })?;
    std::fs::set_permissions(socket_path, std::fs::Permissions::from_mode(0o666))
        .map_err(|e| format!("Failed setting socket mode 0666: {e}"))?;

    info!(socket = %socket_path.display(), "Focus Guard IPC Unix socket listening");
    loop {
        match listener.accept().await {
            Ok((stream, _)) => {
                let st = Arc::clone(&state);
                tokio::spawn(async move {
                    handle_ipc_line_stream(st, stream).await;
                });
            }
            Err(e) => {
                warn!(error = %e, "Unix IPC accept error");
            }
        }
    }
}

#[cfg(not(unix))]
async fn run_unix_ipc_server(state: Arc<DaemonState>, socket_path: &Path) -> Result<(), String> {
    warn!(
        socket = %socket_path.display(),
        "Unix domain sockets are inactive on Windows dev host; running idle IPC supervisor"
    );
    let _ = state;
    futures_pending().await;
    Ok(())
}

#[cfg(not(unix))]
async fn futures_pending() {
    std::future::pending::<()>().await;
}

fn collect_dns_listen_addrs(primary: &str) -> Vec<SocketAddr> {
    let mut addrs = Vec::new();
    if let Ok(parsed) = primary.parse::<SocketAddr>() {
        addrs.push(parsed);
        // Bind sibling loopback port so both `/etc/resolv.conf` (:53) and `nftables` redirect (:5353) work seamlessly.
        let sibling_port = if parsed.port() == 53 { 5353 } else { 53 };
        let sibling = SocketAddr::new(parsed.ip(), sibling_port);
        if !addrs.contains(&sibling) {
            addrs.push(sibling);
        }
    } else if let Ok(fallback) = "127.0.0.1:5353".parse::<SocketAddr>() {
        addrs.push(fallback);
    }
    addrs
}

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_max_level(tracing::Level::INFO)
        .init();

    let args: Vec<String> = std::env::args().collect();
    let mut config_path = PathBuf::from(format!("{FOCUS_GUARD_ETC_DIR}/policy.toml"));

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--config" if i + 1 < args.len() => {
                config_path = PathBuf::from(&args[i + 1]);
                i += 2;
            }
            "--check-config" => {
                let policy = PolicyConfig::load_or_default(&config_path);
                let mut trie = DomainSuffixTrie::from_policy(&policy);
                let file_count = trie
                    .load_dir(Path::new(&policy.blocklists_dir))
                    .unwrap_or(0);
                println!(
                    "Focus Guard Config OK | mode={} | trie_domains={} (blocklists={})",
                    policy.mode.as_str(),
                    trie.len(),
                    file_count
                );
                return;
            }
            "--check-domain" if i + 1 < args.len() => {
                let domain = &args[i + 1];
                let policy = PolicyConfig::load_or_default(&config_path);
                let mut trie = DomainSuffixTrie::from_policy(&policy);
                let _ = trie.load_dir(Path::new(&policy.blocklists_dir));
                let matched = trie.match_host(domain);
                println!(
                    "{{\"domain\":{},\"blocked\":{},\"category\":{}}}",
                    serde_json::json!(domain),
                    matched.is_some(),
                    serde_json::json!(matched)
                );
                if matched.is_some() {
                    std::process::exit(2);
                }
                return;
            }
            "--set-mentor-pin" if i + 1 < args.len() => {
                let policy = PolicyConfig::load_or_default(&config_path);
                let hash_path = Path::new(&policy.mentor_pin_hash_path);
                match StrictLockManager::save_mentor_pin_file(&args[i + 1], hash_path) {
                    Ok(()) => {
                        #[cfg(unix)]
                        {
                            use std::os::unix::fs::PermissionsExt;
                            let _ = std::fs::set_permissions(
                                hash_path,
                                std::fs::Permissions::from_mode(0o600),
                            );
                        }
                        println!("Mentor PIN updated at {}", hash_path.display());
                        return;
                    }
                    Err(e) => {
                        eprintln!("Failed saving Mentor PIN: {e}");
                        std::process::exit(1);
                    }
                }
            }
            "--classify-json" if i + 1 < args.len() => {
                let raw = if Path::new(&args[i + 1]).exists() {
                    std::fs::read_to_string(&args[i + 1]).unwrap_or_default()
                } else {
                    args[i + 1].clone()
                };
                let meta: YouTubeMetadata = match serde_json::from_str(&raw) {
                    Ok(m) => m,
                    Err(e) => {
                        eprintln!("Invalid YouTube metadata JSON: {e}");
                        std::process::exit(1);
                    }
                };
                let (tx, _rx) = mpsc::channel(8);
                let state = Arc::new(DaemonState::from_config_path(&config_path, tx, true));
                let resp = handle_classify_youtube(state, meta).await;
                println!(
                    "{}",
                    serde_json::to_string_pretty(&resp).unwrap_or_else(|_| "{}".to_string())
                );
                return;
            }
            _ => {
                i += 1;
            }
        }
    }

    let (events_tx, mut events_rx) = mpsc::channel::<FocusEventRecord>(512);
    let state = Arc::new(DaemonState::from_config_path(
        &config_path,
        events_tx,
        false,
    ));

    let events_log_path = PathBuf::from(state.policy.read().await.events_log_path.clone());
    tokio::spawn(async move {
        while let Some(ev) = events_rx.recv().await {
            if let Err(e) = append_event_jsonl(&events_log_path, &ev) {
                warn!(error = %e, "Failed writing Focus Guard events.jsonl");
            }
        }
    });

    let (dns_primary, socket_path) = {
        let p = state.policy.read().await;
        (p.dns_listen_addr.clone(), PathBuf::from(&p.socket_path))
    };

    let dns_addrs = collect_dns_listen_addrs(&dns_primary);
    dns::spawn_dns_listeners(Arc::clone(&state), dns_addrs).await;

    let ipc_state = Arc::clone(&state);
    tokio::spawn(async move {
        if let Err(e) = run_unix_ipc_server(ipc_state, &socket_path).await {
            error!(error = %e, "Focus Guard Unix IPC server stopped");
        }
    });

    info!(
        config = %config_path.display(),
        "MindSet Focus Guard Daemon online (fail-closed)"
    );

    if tokio::signal::ctrl_c().await.is_ok() {
        info!("Shutting down MindSet Focus Guard Daemon cleanly");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use focus_guard_core::{send_ipc_over_stream, DomainSuffixTrie};
    use hickory_proto::op::{Message, Query, ResponseCode};
    use hickory_proto::rr::{Name, RecordType};

    #[tokio::test]
    async fn test_dns_packet_block_returns_nxdomain_for_social_and_proxies() {
        let policy = PolicyConfig {
            mode: EnforcementMode::StrictBlacklist,
            ..Default::default()
        };
        let trie = DomainSuffixTrie::from_policy(&policy);

        for domain in [
            "instagram.com.",
            "reels.instagram.com.",
            "yewtu.be.",
            "croxyproxy.com.",
        ] {
            let mut req = Message::new();
            req.set_id(42);
            req.add_query(Query::query(
                Name::from_ascii(domain).unwrap(),
                RecordType::A,
            ));
            let wire = req.to_vec().unwrap();

            let blocked = dns::evaluate_dns_packet_block(&wire, &trie).unwrap();
            let reply_info = blocked.expect("domain must be blocked");
            assert_eq!(reply_info.host, domain.trim_end_matches('.'));
            let reply = Message::from_vec(&reply_info.wire).unwrap();
            assert_eq!(reply.response_code(), ResponseCode::NXDomain);
            assert_eq!(reply.id(), 42);
        }

        // Academic site must NOT be blocked at DNS level
        let mut req = Message::new();
        req.set_id(77);
        req.add_query(Query::query(
            Name::from_ascii("khanacademy.org.").unwrap(),
            RecordType::A,
        ));
        let wire = req.to_vec().unwrap();
        assert!(dns::evaluate_dns_packet_block(&wire, &trie)
            .unwrap()
            .is_none());
    }

    #[tokio::test]
    async fn test_ipc_duplex_policy_and_youtube_classification() {
        let (tx, _rx) = mpsc::channel(64);
        let dir = std::env::temp_dir().join(format!(
            "mindset_daemon_ipc_{}",
            Utc::now().timestamp_nanos_opt().unwrap_or(0)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let cfg_path = dir.join("policy.toml");
        let pin_path = dir.join("lock.hash");
        StrictLockManager::save_mentor_pin_file("Tutor2026", &pin_path).unwrap();

        let cfg = PolicyConfig {
            mentor_pin_hash_path: pin_path.to_string_lossy().to_string(),
            events_log_path: dir.join("events.jsonl").to_string_lossy().to_string(),
            ..Default::default()
        };
        cfg.save_to_path(&cfg_path).unwrap();

        let state = Arc::new(DaemonState::from_config_path(&cfg_path, tx, true));
        let (mut client_stream, server_stream) = tokio::io::duplex(8192);
        let st = Arc::clone(&state);
        tokio::spawn(async move {
            handle_ipc_line_stream(st, server_stream).await;
        });

        // 1. Heartbeat works
        let pong = send_ipc_over_stream(&mut client_stream, &IpcRequest::Heartbeat)
            .await
            .unwrap();
        assert!(matches!(pong, IpcResponse::Pong { .. }));

        // 2. Social media URL blocked
        let ig = send_ipc_over_stream(
            &mut client_stream,
            &IpcRequest::DecidePolicy {
                url: "https://www.instagram.com/explore".into(),
                app_mode: RunnerAppMode::Google,
                resolve_shorteners: false,
            },
        )
        .await
        .unwrap();
        match ig {
            IpcResponse::PolicyDecision { allowed, .. } => assert!(!allowed),
            other => panic!("Unexpected response: {other:?}"),
        }

        // 3. Curated educational YouTube video allowed immediately
        let yt_ok = send_ipc_over_stream(
            &mut client_stream,
            &IpcRequest::ClassifyYouTube {
                metadata: YouTubeMetadata {
                    video_id: "edu_calc_01".into(),
                    title: "Integration by Parts Full Lecture".into(),
                    channel_id: "UCEWpbFLzoYGPfuWUMFPSaoA".into(),
                    channel_name: "The Organic Chemistry Tutor".into(),
                    category: "Education".into(),
                    length_seconds: 1200,
                    ..Default::default()
                },
            },
        )
        .await
        .unwrap();
        match yt_ok {
            IpcResponse::YouTubeDecision { verdict } => assert!(verdict.allowed),
            other => panic!("Unexpected response: {other:?}"),
        }

        // 4. Stats reflect blocked navigation + allowed video
        let stats_resp = send_ipc_over_stream(&mut client_stream, &IpcRequest::GetStats)
            .await
            .unwrap();
        match stats_resp {
            IpcResponse::Stats { stats } => {
                assert_eq!(stats.nav_requests_blocked, 1);
                assert_eq!(stats.youtube_videos_allowed, 1);
            }
            other => panic!("Unexpected response: {other:?}"),
        }

        let _ = std::fs::remove_dir_all(&dir);
    }
}
