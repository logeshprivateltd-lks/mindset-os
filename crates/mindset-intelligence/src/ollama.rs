//! Resilient Local Ollama Lifecycle, Health Probing & Low-RAM Model Selection
//!
//! Ensures Ollama is auto-started asynchronously with conservative 4GB-VM-safe
//! environment variables (`OLLAMA_NUM_PARALLEL=1`, `OLLAMA_MAX_LOADED_MODELS=1`)
//! and selects the best installed lightweight local model automatically.

use std::fs::OpenOptions;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::LazyLock;
use std::time::Duration;

static PROBE_CLIENT: LazyLock<reqwest::Client> = LazyLock::new(|| {
    reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(2))
        .timeout(Duration::from_secs(2))
        .build()
        .unwrap_or_default()
});

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OllamaHealthState {
    Ready {
        model: String,
        installed_models: Vec<String>,
    },
    Starting,
    OfflineDemo,
}

/// Parses `/api/tags` JSON response into a list of installed model names.
pub fn parse_ollama_tags_json(json_str: &str) -> Vec<String> {
    let Ok(parsed) = serde_json::from_str::<serde_json::Value>(json_str) else {
        return Vec::new();
    };
    parsed
        .get("models")
        .and_then(|m| m.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|item| item.get("name").and_then(|n| n.as_str()))
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect()
        })
        .unwrap_or_default()
}

/// Selects the preferred model if installed, otherwise picks the best available
/// lightweight local model (`qwen2.5:1.5b`, `gemma2:2b`, `llama3.2:1b`, `tinyllama`,
/// or the first installed model).
pub fn select_best_local_model(preferred: Option<&str>, installed: &[String]) -> Option<String> {
    if installed.is_empty() {
        return None;
    }
    if let Some(pref) = preferred {
        let pref_trimmed = pref.trim();
        if !pref_trimmed.is_empty() {
            if let Some(exact) = installed.iter().find(|m| m.as_str() == pref_trimmed) {
                return Some(exact.clone());
            }
        }
    }

    let priority_prefixes = [
        "qwen2.5:1.5b",
        "gemma2:2b",
        "llama3.2:1b",
        "tinyllama",
        "gemma3:1b",
        "maindy-ai",
    ];
    for prefix in priority_prefixes {
        if let Some(found) = installed
            .iter()
            .find(|m| m.to_lowercase().starts_with(prefix))
        {
            return Some(found.clone());
        }
    }

    installed.first().cloned()
}

/// Probes `GET http://<host_port>/api/tags` with a 2-second timeout.
pub async fn probe_ollama_tags(host_port: &str) -> Result<Vec<String>, String> {
    let url = if host_port.starts_with("http://") || host_port.starts_with("https://") {
        format!("{}/api/tags", host_port.trim_end_matches('/'))
    } else {
        format!("http://{}/api/tags", host_port.trim_end_matches('/'))
    };

    let resp = PROBE_CLIENT
        .get(&url)
        .send()
        .await
        .map_err(|e| format!("Ollama unreachable: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("Ollama HTTP {}", resp.status()));
    }
    let body = resp
        .text()
        .await
        .map_err(|e| format!("Failed reading /api/tags: {e}"))?;
    Ok(parse_ollama_tags_json(&body))
}

/// Locates the `ollama` CLI binary across PATH and standard Linux/Windows locations.
pub fn find_ollama_binary() -> Option<PathBuf> {
    #[cfg(target_os = "linux")]
    let candidates: &[&str] = &[
        "/usr/local/bin/ollama",
        "/usr/bin/ollama",
        "/opt/mindset/ollama/bin/ollama",
    ];
    #[cfg(not(target_os = "linux"))]
    let candidates: &[&str] = &[];

    for path in candidates {
        let p = Path::new(path);
        if p.is_file() {
            return Some(p.to_path_buf());
        }
    }

    if let Some(path_var) = std::env::var_os("PATH") {
        let bin_name = if cfg!(windows) {
            "ollama.exe"
        } else {
            "ollama"
        };
        for dir in std::env::split_paths(&path_var) {
            let candidate = dir.join(bin_name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }

    #[cfg(target_os = "windows")]
    if let Some(local_app_data) = std::env::var_os("LOCALAPPDATA") {
        let candidate = PathBuf::from(local_app_data)
            .join("Programs")
            .join("Ollama")
            .join("ollama.exe");
        if candidate.is_file() {
            return Some(candidate);
        }
    }

    None
}

fn ollama_log_path() -> PathBuf {
    #[cfg(target_os = "linux")]
    {
        PathBuf::from("/tmp/mindset-ollama.log")
    }
    #[cfg(not(target_os = "linux"))]
    {
        std::env::temp_dir().join("mindset-ollama.log")
    }
}

/// Spawns `ollama serve` as a detached background process with conservative VM-safe settings.
pub fn spawn_ollama_serve_detached(bin_path: &Path) -> Result<(), String> {
    let log_path = ollama_log_path();
    let stdout_file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&log_path)
        .map(Stdio::from)
        .unwrap_or_else(|_| Stdio::null());
    let stderr_file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&log_path)
        .map(Stdio::from)
        .unwrap_or_else(|_| Stdio::null());

    let mut cmd = tokio::process::Command::new(bin_path);
    cmd.arg("serve")
        .env("OLLAMA_HOST", "127.0.0.1:11434")
        .env("OLLAMA_NUM_PARALLEL", "1")
        .env("OLLAMA_MAX_LOADED_MODELS", "1")
        .stdin(Stdio::null())
        .stdout(stdout_file)
        .stderr(stderr_file);

    #[cfg(target_os = "linux")]
    {
        let opt_models = Path::new("/opt/mindset/ollama/models");
        if opt_models.is_dir() {
            cmd.env("OLLAMA_MODELS", opt_models);
        }
    }

    cmd.spawn()
        .map(|_| ())
        .map_err(|e| format!("Failed to spawn ollama serve: {e}"))
}

/// Ensures Ollama is listening on `127.0.0.1:11434`, auto-spawning `ollama serve` if installed
/// and polling `/api/tags` every 1 second for up to 12 seconds.
pub async fn ensure_ollama_running(preferred_model: Option<&str>) -> OllamaHealthState {
    if let Ok(models) = probe_ollama_tags("127.0.0.1:11434").await {
        if let Some(model) = select_best_local_model(preferred_model, &models) {
            return OllamaHealthState::Ready {
                model,
                installed_models: models,
            };
        }
        return OllamaHealthState::OfflineDemo;
    }

    let Some(bin_path) = find_ollama_binary() else {
        return OllamaHealthState::OfflineDemo;
    };

    if spawn_ollama_serve_detached(&bin_path).is_err() {
        return OllamaHealthState::OfflineDemo;
    }

    for _ in 0..12 {
        tokio::time::sleep(Duration::from_secs(1)).await;
        if let Ok(models) = probe_ollama_tags("127.0.0.1:11434").await {
            if let Some(model) = select_best_local_model(preferred_model, &models) {
                return OllamaHealthState::Ready {
                    model,
                    installed_models: models,
                };
            }
            return OllamaHealthState::OfflineDemo;
        }
    }

    OllamaHealthState::OfflineDemo
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_select_best_local_model_priority() {
        let installed = vec!["llama3:8b".to_string(), "qwen2.5:1.5b".to_string()];
        assert_eq!(
            select_best_local_model(Some("missing-model"), &installed),
            Some("qwen2.5:1.5b".to_string())
        );
        assert_eq!(
            select_best_local_model(Some("llama3:8b"), &installed),
            Some("llama3:8b".to_string())
        );

        let fallback = vec!["phi3:mini".to_string()];
        assert_eq!(
            select_best_local_model(None, &fallback),
            Some("phi3:mini".to_string())
        );
        assert_eq!(select_best_local_model(None, &[]), None);
    }

    #[test]
    fn test_parse_ollama_tags_json() {
        let json = r#"{"models":[{"name":"qwen2.5:1.5b"},{"name":"gemma2:2b"}]}"#;
        assert_eq!(
            parse_ollama_tags_json(json),
            vec!["qwen2.5:1.5b".to_string(), "gemma2:2b".to_string()]
        );
    }
}
