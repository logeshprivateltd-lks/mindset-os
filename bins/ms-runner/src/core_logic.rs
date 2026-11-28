#![cfg_attr(not(target_os = "linux"), allow(dead_code))]
//! MindSet OS `ms-runner` Core Policy, CLI, Download Sanitization & JS-Bridge Logic
//!
//! Cross-platform pure-Rust core (tested cleanly on both Windows dev hosts and Debian 13).
//! Enforces fail-closed policy evaluation, safe `StudyVault` downloads, keyboard shortcut
//! hardening, and `window.ipc` YouTube classification dispatch.
//!
//! Copyright (c) 2026 LKS PVT LTD. All rights reserved.

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use focus_guard_core::{
    daemon_offline_html, focus_shield_html, parse_url_parts, send_ipc_unix_blocking, IpcRequest,
    IpcResponse, NavigationDecision, RunnerAppMode, VerdictSource, YouTubeMetadata, YouTubeVerdict,
    FOCUS_GUARD_SOCKET_PATH,
};

pub const IPC_TIMEOUT: Duration = Duration::from_millis(2500);
pub const YOUTUBE_CLASSIFY_TIMEOUT: Duration = Duration::from_millis(5000);
pub const HEARTBEAT_INTERVAL_SECS: u64 = 3;

const SAFE_STUDY_EXTENSIONS: &[&str] = &["pdf", "txt", "png", "jpg", "jpeg"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunnerConfig {
    pub app_mode: RunnerAppMode,
    pub initial_url: String,
    pub socket_path: PathBuf,
    pub disable_gpu: bool,
}

impl RunnerConfig {
    /// Parses `--app google|youtube`, `--url <url>`, `--socket <sock>`, `--disable-gpu`,
    /// `--disable-gpu-compositing`, and positional `xdg-open` URLs.
    pub fn from_args(args: &[String]) -> Self {
        let mut app_mode: Option<RunnerAppMode> = None;
        let mut explicit_url: Option<String> = None;
        let mut socket_path = PathBuf::from(FOCUS_GUARD_SOCKET_PATH);
        let mut disable_gpu = false;

        let mut i = 1;
        while i < args.len() {
            match args[i].as_str() {
                "--app" if i + 1 < args.len() => {
                    app_mode = Some(parse_app_mode(&args[i + 1]));
                    i += 2;
                }
                arg if arg.starts_with("--app=") => {
                    app_mode = Some(parse_app_mode(&arg["--app=".len()..]));
                    i += 1;
                }
                "--url" if i + 1 < args.len() => {
                    explicit_url = Some(args[i + 1].clone());
                    i += 2;
                }
                arg if arg.starts_with("--url=") => {
                    explicit_url = Some(arg["--url=".len()..].to_string());
                    i += 1;
                }
                "--socket" if i + 1 < args.len() => {
                    socket_path = PathBuf::from(&args[i + 1]);
                    i += 2;
                }
                "--disable-gpu" | "--disable-gpu-compositing" => {
                    disable_gpu = true;
                    i += 1;
                }
                arg if !arg.starts_with('-') && explicit_url.is_none() => {
                    explicit_url = Some(arg.to_string());
                    i += 1;
                }
                _ => {
                    i += 1;
                }
            }
        }

        let resolved_mode = match app_mode {
            Some(m) => m,
            None => {
                if let Some(url) = &explicit_url {
                    infer_mode_from_url(url)
                } else {
                    RunnerAppMode::Google
                }
            }
        };

        let initial_url =
            explicit_url.unwrap_or_else(|| default_home_url(resolved_mode).to_string());

        Self {
            app_mode: resolved_mode,
            initial_url,
            socket_path,
            disable_gpu,
        }
    }

    pub fn window_title(&self) -> &'static str {
        match self.app_mode {
            RunnerAppMode::Google => "MindSet Browser (google.ms) • Protected",
            RunnerAppMode::Youtube => "MindSet StudyTube (youtube.ms) • Educational Gate",
        }
    }
}

pub fn parse_app_mode(raw: &str) -> RunnerAppMode {
    match raw.trim().to_ascii_lowercase().as_str() {
        "youtube" | "youtube.ms" | "yt" => RunnerAppMode::Youtube,
        _ => RunnerAppMode::Google,
    }
}

pub fn default_home_url(mode: RunnerAppMode) -> &'static str {
    match mode {
        RunnerAppMode::Google => "https://www.google.com/",
        RunnerAppMode::Youtube => "https://www.youtube.com/",
    }
}

pub fn infer_mode_from_url(raw_url: &str) -> RunnerAppMode {
    if let Ok((_, host, _)) = parse_url_parts(raw_url) {
        if host == "youtube.com"
            || host.ends_with(".youtube.com")
            || host == "youtu.be"
            || host == "youtube-nocookie.com"
        {
            return RunnerAppMode::Youtube;
        }
    }
    RunnerAppMode::Google
}

/// Evaluates navigation against `focus-guard-daemon` via injected transport (fail-closed on any error).
pub fn evaluate_navigation_with<F>(
    raw_url: &str,
    app_mode: RunnerAppMode,
    mut transport: F,
) -> NavigationDecision
where
    F: FnMut(&IpcRequest) -> Result<IpcResponse, String>,
{
    let req = IpcRequest::DecidePolicy {
        url: raw_url.to_string(),
        app_mode,
        resolve_shorteners: true,
    };

    match transport(&req) {
        Ok(IpcResponse::PolicyDecision {
            allowed,
            normalized_url,
            category,
            reason,
        }) => {
            if allowed {
                NavigationDecision::allow(normalized_url, category)
            } else {
                NavigationDecision::block(normalized_url, category, reason)
            }
        }
        Ok(other) => NavigationDecision::block(
            raw_url,
            "Daemon Protocol Mismatch",
            format!("Unexpected policy daemon response (fail-closed): {other:?}"),
        ),
        Err(err) => NavigationDecision::block(
            raw_url,
            "Daemon Offline",
            format!("Focus Guard Daemon unreachable (fail-closed): {err}"),
        ),
    }
}

pub fn evaluate_navigation_ipc(
    raw_url: &str,
    app_mode: RunnerAppMode,
    socket_path: &Path,
) -> NavigationDecision {
    // Allow internal Focus Shield & blank buffer without leaving WebView stuck
    if raw_url.eq_ignore_ascii_case("about:blank") {
        return NavigationDecision::allow(raw_url, "Internal");
    }
    evaluate_navigation_with(raw_url, app_mode, |req| {
        send_ipc_unix_blocking(socket_path, req, IPC_TIMEOUT)
    })
}

pub fn check_daemon_heartbeat_with<F>(mut transport: F) -> Result<String, String>
where
    F: FnMut(&IpcRequest) -> Result<IpcResponse, String>,
{
    match transport(&IpcRequest::Heartbeat) {
        Ok(IpcResponse::Pong {
            mode,
            strict_lock_remaining_secs,
            ..
        }) => {
            if strict_lock_remaining_secs > 0 {
                Ok(format!(
                    "Exam Lock Active ({}m remaining)",
                    (strict_lock_remaining_secs / 60).max(1)
                ))
            } else {
                Ok(format!("Protected ({})", mode.as_str()))
            }
        }
        Ok(_) => Err("Unexpected heartbeat response (fail-closed)".to_string()),
        Err(e) => Err(e),
    }
}

pub fn check_daemon_heartbeat(socket_path: &Path) -> Result<String, String> {
    check_daemon_heartbeat_with(|req| send_ipc_unix_blocking(socket_path, req, IPC_TIMEOUT))
}

/// Validates and redirects WebKit downloads strictly into `study_vault_dir`.
/// Returns `Some(safe_path)` ONLY for `.pdf`, `.txt`, `.png`, `.jpg`, `.jpeg`.
pub fn sanitize_study_download_target(
    url: &str,
    suggested_path: &Path,
    study_vault_dir: &Path,
) -> Option<PathBuf> {
    let raw_name = suggested_path
        .file_name()
        .and_then(|s| s.to_str())
        .or_else(|| extract_filename_from_url(url))?;

    let clean_name: String = raw_name
        .chars()
        .filter(|c| !matches!(c, '/' | '\\' | '\0' | ':'))
        .collect();
    let trimmed = clean_name.trim().trim_start_matches('.');
    if trimmed.is_empty() || trimmed.contains("..") {
        return None;
    }

    let ext = Path::new(trimmed)
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())?;

    if !SAFE_STUDY_EXTENSIONS.contains(&ext.as_str()) {
        return None;
    }

    Some(study_vault_dir.join(trimmed))
}

fn extract_filename_from_url(url: &str) -> Option<&str> {
    let without_query = url.split(['?', '#']).next()?;
    let last = without_query.rsplit('/').next()?;
    if last.is_empty() {
        None
    } else {
        Some(last)
    }
}

pub fn default_study_vault_dir() -> PathBuf {
    dirs::document_dir()
        .or_else(|| dirs::home_dir().map(|h| h.join("Documents")))
        .unwrap_or_else(|| PathBuf::from("/tmp"))
        .join("StudyVault")
}

/// Returns `true` when key combination matches a restricted browser inspection shortcut.
/// Blocks: `F12`, `Ctrl+Shift+I`, `Ctrl+Shift+J`, `Ctrl+Shift+C`, `Ctrl+U`.
pub fn is_blocked_inspector_shortcut(key_upper: &str, ctrl: bool, shift: bool) -> bool {
    if key_upper == "F12" {
        return true;
    }
    if ctrl && key_upper == "U" {
        return true;
    }
    if ctrl && shift && matches!(key_upper, "I" | "J" | "C") {
        return true;
    }
    false
}

/// Incoming JSON bridge message sent via `window.ipc.postMessage(...)` from `DocumentStart` JS.
#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum WebBridgeMessage {
    YoutubeMetadata {
        video_id: String,
        #[serde(default)]
        title: String,
        #[serde(default)]
        channel_id: String,
        #[serde(default)]
        channel_name: String,
        #[serde(default)]
        category: String,
        #[serde(default)]
        length_seconds: u64,
        #[serde(default)]
        keywords: Vec<String>,
        #[serde(default)]
        is_live: bool,
        #[serde(default)]
        short_description: String,
    },
    FocusShieldAction {
        action: String,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JsVerdictPayload {
    pub allowed: bool,
    pub reason: String,
    pub category: String,
    pub source: String,
}

impl WebBridgeMessage {
    pub fn into_youtube_metadata(self) -> Option<YouTubeMetadata> {
        match self {
            Self::YoutubeMetadata {
                video_id,
                title,
                channel_id,
                channel_name,
                category,
                length_seconds,
                keywords,
                is_live,
                short_description,
            } => Some(YouTubeMetadata {
                video_id,
                title,
                channel_id,
                channel_name,
                category,
                length_seconds,
                keywords,
                is_live,
                short_description,
            }),
            Self::FocusShieldAction { .. } => None,
        }
    }
}

/// Dispatches `ClassifyYouTube` over IPC (fail-closed on any transport error).
pub fn classify_youtube_with<F>(metadata: YouTubeMetadata, mut transport: F) -> YouTubeVerdict
where
    F: FnMut(&IpcRequest) -> Result<IpcResponse, String>,
{
    let vid = metadata.video_id.clone();
    let cat = metadata.category.clone();
    let req = IpcRequest::ClassifyYouTube { metadata };
    match transport(&req) {
        Ok(IpcResponse::YouTubeDecision { verdict }) => verdict,
        Ok(other) => YouTubeVerdict {
            video_id: vid,
            allowed: false,
            source: VerdictSource::FailClosedFallback,
            confidence: 0.0,
            category: cat,
            reason: format!("Unexpected daemon response (fail-closed): {other:?}"),
        },
        Err(err) => YouTubeVerdict {
            video_id: vid,
            allowed: false,
            source: VerdictSource::FailClosedFallback,
            confidence: 0.0,
            category: cat,
            reason: format!("Focus Guard Daemon unreachable (fail-closed): {err}"),
        },
    }
}

pub fn format_verdict_callback_js(verdict: &YouTubeVerdict) -> String {
    let payload = JsVerdictPayload {
        allowed: verdict.allowed,
        reason: verdict.reason.clone(),
        category: verdict.category.clone(),
        source: format!("{:?}", verdict.source),
    };
    let json = serde_json::to_string(&payload).unwrap_or_else(|_| {
        r#"{"allowed":false,"reason":"Fail-closed serialization error","category":"","source":"FailClosedFallback"}"#.to_string()
    });
    format!("if (window.__mindsetApplyVerdict) {{ window.__mindsetApplyVerdict({json}); }}")
}

pub fn shield_html_for_decision(decision: &NavigationDecision, mode_label: &str) -> String {
    if decision.category == "Daemon Offline" {
        daemon_offline_html().to_string()
    } else {
        focus_shield_html(&decision.normalized_url, &decision.reason, mode_label)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_runner_cli_parsing_supports_apps_and_positional_xdg_open_urls() {
        let args = vec![
            "ms-runner".to_string(),
            "--app".to_string(),
            "youtube".to_string(),
        ];
        let cfg = RunnerConfig::from_args(&args);
        assert_eq!(cfg.app_mode, RunnerAppMode::Youtube);
        assert_eq!(cfg.initial_url, "https://www.youtube.com/");

        let xdg_yt = vec![
            "ms-runner".to_string(),
            "https://youtu.be/dQw4w9WgXcQ".to_string(),
        ];
        let cfg2 = RunnerConfig::from_args(&xdg_yt);
        assert_eq!(cfg2.app_mode, RunnerAppMode::Youtube);

        let xdg_doc = vec![
            "ms-runner".to_string(),
            "https://doc.rust-lang.org/book/".to_string(),
        ];
        let cfg3 = RunnerConfig::from_args(&xdg_doc);
        assert_eq!(cfg3.app_mode, RunnerAppMode::Google);
        assert!(!cfg3.disable_gpu);

        let vm_args = vec![
            "ms-runner".to_string(),
            "--app".to_string(),
            "google".to_string(),
            "--disable-gpu".to_string(),
            "--disable-gpu-compositing".to_string(),
        ];
        let cfg4 = RunnerConfig::from_args(&vm_args);
        assert!(cfg4.disable_gpu);
    }

    #[test]
    fn test_fail_closed_navigation_and_heartbeat_when_daemon_offline() {
        let decision = evaluate_navigation_with(
            "https://khanacademy.org/math",
            RunnerAppMode::Google,
            |_| Err("Connection refused".to_string()),
        );
        assert!(!decision.allowed);
        assert_eq!(decision.category, "Daemon Offline");
        assert!(shield_html_for_decision(&decision, "strict").contains("Daemon Offline"));

        let hb = check_daemon_heartbeat_with(|_| Err("socket missing".to_string()));
        assert!(hb.is_err());
    }

    #[test]
    fn test_download_sanitization_restricts_extensions_and_forces_study_vault() {
        let vault = Path::new("/home/live/Documents/StudyVault");

        let pdf = sanitize_study_download_target(
            "https://ncert.nic.in/textbook/pdf/jemh101.pdf",
            Path::new("/tmp/jemh101.pdf"),
            vault,
        );
        assert_eq!(pdf, Some(vault.join("jemh101.pdf")));

        let sh = sanitize_study_download_target(
            "https://example.com/bypass.sh",
            Path::new("/tmp/bypass.sh"),
            vault,
        );
        assert_eq!(sh, None);

        let deb = sanitize_study_download_target(
            "https://example.com/firefox.deb",
            Path::new("/tmp/firefox.deb"),
            vault,
        );
        assert_eq!(deb, None);

        let traversal = sanitize_study_download_target(
            "https://example.com/notes.pdf",
            Path::new("..evil..notes.pdf"),
            vault,
        );
        assert_eq!(traversal, None);
    }

    #[test]
    fn test_blocked_devtools_shortcuts_and_youtube_verdict_js_callback() {
        assert!(is_blocked_inspector_shortcut("F12", false, false));
        assert!(is_blocked_inspector_shortcut("I", true, true));
        assert!(is_blocked_inspector_shortcut("J", true, true));
        assert!(is_blocked_inspector_shortcut("C", true, true));
        assert!(is_blocked_inspector_shortcut("U", true, false));
        assert!(!is_blocked_inspector_shortcut("C", true, false)); // normal copy allowed

        let verdict = classify_youtube_with(
            YouTubeMetadata {
                video_id: "vid123".into(),
                title: "Calculus Lecture".into(),
                ..Default::default()
            },
            |_| Err("daemon down".to_string()),
        );
        assert!(!verdict.allowed);
        let js = format_verdict_callback_js(&verdict);
        assert!(js.contains("__mindsetApplyVerdict"));
        assert!(js.contains(r#""allowed":false"#));
    }
}
