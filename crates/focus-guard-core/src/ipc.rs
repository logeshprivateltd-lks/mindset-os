//! MindSet OS Focus Guard — IPC Protocol, Telemetry Events & Unix Socket Transport
//! Copyright (c) 2026 LKS PVT LTD. All rights reserved.

use std::fs::{self, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::path::Path;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader as AsyncBufReader};

use crate::policy::EnforcementMode;
use crate::youtube::{YouTubeMetadata, YouTubeVerdict};

/// Target runtime mode for `ms-runner`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RunnerAppMode {
    Google,
    Youtube,
}

impl RunnerAppMode {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Google => "google",
            Self::Youtube => "youtube",
        }
    }
}

/// Aggregated Focus Guard telemetry exposed to MindSet OS UI & Focus Stats.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FocusGuardStats {
    pub dns_queries_total: u64,
    pub dns_queries_blocked: u64,
    pub nav_requests_blocked: u64,
    pub youtube_videos_allowed: u64,
    pub youtube_videos_blocked: u64,
    pub youtube_cache_hits: u64,
    pub ai_classifications: u64,
    pub active_mode: String,
    pub strict_lock_remaining_secs: u64,
    pub daemon_uptime_secs: u64,
}

/// Persistent JSONL audit event written to `/var/log/mindset-focus-guard/events.jsonl`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FocusEventRecord {
    pub timestamp_utc: DateTime<Utc>,
    pub source: String, // "dns" | "nav" | "youtube" | "tamper"
    pub target: String,
    pub allowed: bool,
    pub category: String,
    pub reason: String,
    pub latency_us: u64,
}

/// Request envelope over `/run/mindset-focus-guard/guard.sock`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum IpcRequest {
    Heartbeat,
    DecidePolicy {
        url: String,
        app_mode: RunnerAppMode,
        resolve_shorteners: bool,
    },
    ClassifyYouTube {
        metadata: YouTubeMetadata,
    },
    GetStats,
    ListEvents {
        limit: usize,
    },
    VerifyMentorPin {
        pin: String,
    },
    ActivateExamLock {
        duration_secs: u64,
    },
    SetEnforcementMode {
        mode: EnforcementMode,
        pin: String,
    },
}

/// Response envelope returned by `focus-guard-daemon`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum IpcResponse {
    Pong {
        version: String,
        mode: EnforcementMode,
        strict_lock_remaining_secs: u64,
    },
    PolicyDecision {
        allowed: bool,
        normalized_url: String,
        category: String,
        reason: String,
    },
    YouTubeDecision {
        verdict: YouTubeVerdict,
    },
    Stats {
        stats: FocusGuardStats,
    },
    Events {
        events: Vec<FocusEventRecord>,
    },
    AuthResult {
        verified: bool,
        message: String,
    },
    Error {
        message: String,
    },
}

/// Writes one JSON line and flushes on any async reader/writer transport.
pub async fn send_ipc_over_stream<S>(
    stream: &mut S,
    req: &IpcRequest,
) -> Result<IpcResponse, String>
where
    S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin,
{
    let mut payload =
        serde_json::to_string(req).map_err(|e| format!("IPC serialize error: {e}"))?;
    payload.push('\n');
    stream
        .write_all(payload.as_bytes())
        .await
        .map_err(|e| format!("IPC write error: {e}"))?;
    stream
        .flush()
        .await
        .map_err(|e| format!("IPC flush error: {e}"))?;

    let mut reader = AsyncBufReader::new(stream);
    let mut line = String::new();
    let n = reader
        .read_line(&mut line)
        .await
        .map_err(|e| format!("IPC read error: {e}"))?;
    if n == 0 {
        return Err("IPC connection closed unexpectedly (fail-closed)".to_string());
    }
    serde_json::from_str::<IpcResponse>(line.trim()).map_err(|e| format!("IPC decode error: {e}"))
}

/// Synchronous Unix domain socket client for GTK / WebKit `decide-policy` callbacks.
#[cfg(unix)]
pub fn send_ipc_unix_blocking(
    socket_path: &Path,
    req: &IpcRequest,
    timeout: std::time::Duration,
) -> Result<IpcResponse, String> {
    use std::os::unix::net::UnixStream;
    let mut stream = UnixStream::connect(socket_path)
        .map_err(|e| format!("Daemon socket unreachable ({}): {e}", socket_path.display()))?;
    let _ = stream.set_read_timeout(Some(timeout));
    let _ = stream.set_write_timeout(Some(timeout));

    let mut payload =
        serde_json::to_string(req).map_err(|e| format!("IPC serialize error: {e}"))?;
    payload.push('\n');
    stream
        .write_all(payload.as_bytes())
        .map_err(|e| format!("IPC write error: {e}"))?;
    stream
        .flush()
        .await_noop_or_ok()
        .map_err(|e| format!("IPC flush error: {e}"))?;

    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    let n = reader
        .read_line(&mut line)
        .map_err(|e| format!("IPC read error: {e}"))?;
    if n == 0 {
        return Err("Daemon closed IPC connection".to_string());
    }
    serde_json::from_str::<IpcResponse>(line.trim()).map_err(|e| format!("IPC decode error: {e}"))
}

#[cfg(unix)]
trait SyncFlushHelper {
    fn await_noop_or_ok(&mut self) -> std::io::Result<()>;
}

#[cfg(unix)]
impl<W: Write> SyncFlushHelper for W {
    fn await_noop_or_ok(&mut self) -> std::io::Result<()> {
        self.flush()
    }
}

/// Non-Unix fallback stub returning explicit unavailable error (fail-closed).
#[cfg(not(unix))]
pub fn send_ipc_unix_blocking(
    socket_path: &Path,
    _req: &IpcRequest,
    _timeout: std::time::Duration,
) -> Result<IpcResponse, String> {
    Err(format!(
        "Unix socket '{}' is only active on Debian Linux target",
        socket_path.display()
    ))
}

/// Appends a structured event record to `/var/log/mindset-focus-guard/events.jsonl`.
pub fn append_event_jsonl(path: &Path, event: &FocusEventRecord) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Failed creating log dir '{}': {e}", parent.display()))?;
    }
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .map_err(|e| format!("Failed opening events log '{}': {e}", path.display()))?;
    let line = serde_json::to_string(event).map_err(|e| format!("Event serialize error: {e}"))?;
    writeln!(file, "{line}").map_err(|e| format!("Event write error: {e}"))
}

/// Reads the most recent `limit` Focus Guard events from a JSONL file.
pub fn read_recent_events_jsonl(path: &Path, limit: usize) -> Vec<FocusEventRecord> {
    let Ok(file) = fs::File::open(path) else {
        return Vec::new();
    };
    let reader = BufReader::new(file);
    let mut all = Vec::new();
    for line in reader.lines().map_while(Result::ok) {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Ok(rec) = serde_json::from_str::<FocusEventRecord>(trimmed) {
            all.push(rec);
        }
    }
    if all.len() > limit {
        all.split_off(all.len() - limit)
    } else {
        all
    }
}
