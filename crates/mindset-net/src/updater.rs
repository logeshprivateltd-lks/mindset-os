//! Two-Tier Hot Update & Patch Engine for MindSet OS
//!
//! Tier 1: Zero-Restart Hot UI Patching (`active_ui_patch.json` -> live theme/i18n/Focus Guard updates)
//! Tier 2: 1-Second Atomic System Binary Updates & Rollback (SHA-256 verified, smoke-tested `--version`,
//!         Linux `sudo -n /usr/local/bin/mindset-apply-update` + exit code 42 hot-reload, Windows `self-replace`).

use std::collections::HashMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;

use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

pub const DEFAULT_UPDATE_MANIFEST_URL: &str = "https://updates.mindset-os.org/manifest.json";
pub const HOT_RELOAD_EXIT_CODE: i32 = 42;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PatchType {
    UiHotPatch,
    SystemBinaryPatch,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiPatchPayload {
    pub url: String,
    pub sha256: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BinaryAsset {
    pub url: String,
    pub sha256: String,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateManifest {
    pub latest_version: String,
    pub channel: String,
    pub release_date: String,
    pub patch_type: PatchType,
    #[serde(default)]
    pub changelog: Vec<String>,
    #[serde(default)]
    pub ui_patch: Option<UiPatchPayload>,
    #[serde(default)]
    pub linux_binary: Option<BinaryAsset>,
    #[serde(default)]
    pub windows_binary: Option<BinaryAsset>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct UiPatchBundle {
    pub version: String,
    #[serde(default)]
    pub accent_color: Option<String>,
    #[serde(default)]
    pub corner_radius: Option<f32>,
    #[serde(default)]
    pub ui_scale: Option<f32>,
    #[serde(default)]
    pub i18n_overrides: HashMap<String, String>,
    #[serde(default)]
    pub extra_blocked_domains: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateApplyOutcome {
    HotReloadExitCode(i32),
    ReplacedRestartRequired,
}

/// Resolves the update manifest URL from `MINDSET_UPDATE_URL`, an optional saved Settings URL,
/// or the default production endpoint.
pub fn resolve_update_url(configured: Option<&str>) -> String {
    if let Ok(env_url) = std::env::var("MINDSET_UPDATE_URL") {
        let trimmed = env_url.trim();
        if !trimmed.is_empty() {
            return trimmed.to_string();
        }
    }
    if let Some(cfg) = configured {
        let trimmed = cfg.trim();
        if !trimmed.is_empty() {
            return trimmed.to_string();
        }
    }
    DEFAULT_UPDATE_MANIFEST_URL.to_string()
}

/// Returns the writable hot-patch overlay directory:
/// `~/.local/share/mindset-os/hot-patches/` on Linux, `%APPDATA%/mindset-os/hot-patches/` on Windows.
pub fn hot_patches_dir() -> PathBuf {
    #[cfg(target_os = "windows")]
    let base = dirs::data_dir().unwrap_or_else(std::env::temp_dir);
    #[cfg(not(target_os = "windows"))]
    let base = dirs::data_local_dir()
        .or_else(dirs::data_dir)
        .unwrap_or_else(std::env::temp_dir);

    base.join("mindset-os").join("hot-patches")
}

pub fn active_ui_patch_path() -> PathBuf {
    hot_patches_dir().join("active_ui_patch.json")
}

/// Computes lowercase hex SHA-256 digest.
pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    let digest = hasher.finalize();
    let mut out = String::with_capacity(digest.len() * 2);
    for b in digest {
        out.push_str(&format!("{b:02x}"));
    }
    out
}

/// Verifies that `bytes` match `expected_sha256` (case-insensitive hex).
pub fn verify_sha256(bytes: &[u8], expected_sha256: &str) -> Result<(), String> {
    let expected = expected_sha256.trim().to_lowercase();
    if expected.is_empty() {
        return Err("Missing expected SHA-256 digest".to_string());
    }
    let actual = sha256_hex(bytes);
    if actual != expected {
        return Err(format!(
            "SHA-256 mismatch: expected {expected}, got {actual}"
        ));
    }
    Ok(())
}

/// Atomically writes `data` to `target` via a sibling temp file + rename.
pub fn atomic_write_bytes(target: &Path, data: &[u8]) -> Result<(), String> {
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Failed to create directory {}: {e}", parent.display()))?;
    }
    let tmp = target.with_extension("tmp");
    {
        let mut f = fs::File::create(&tmp)
            .map_err(|e| format!("Failed to create temp file {}: {e}", tmp.display()))?;
        f.write_all(data)
            .map_err(|e| format!("Failed to write temp file: {e}"))?;
        let _ = f.sync_all();
    }
    fs::rename(&tmp, target).map_err(|e| format!("Atomic rename failed: {e}"))?;
    Ok(())
}

/// Fetches and parses [`UpdateManifest`] from `url`.
pub async fn fetch_manifest(url: &str) -> Result<UpdateManifest, String> {
    let client = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(5))
        .timeout(Duration::from_secs(15))
        .build()
        .map_err(|e| format!("HTTP client error: {e}"))?;

    let resp = client
        .get(url)
        .send()
        .await
        .map_err(|e| format!("Failed to fetch update manifest: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("Manifest HTTP {}", resp.status()));
    }
    resp.json::<UpdateManifest>()
        .await
        .map_err(|e| format!("Invalid manifest JSON: {e}"))
}

/// Downloads, SHA-256 verifies, and atomically persists a Tier 1 [`UiPatchBundle`].
pub async fn download_and_verify_ui_patch(
    url: &str,
    expected_sha256: &str,
) -> Result<UiPatchBundle, String> {
    let client = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(5))
        .timeout(Duration::from_secs(30))
        .build()
        .map_err(|e| format!("HTTP client error: {e}"))?;

    let resp = client
        .get(url)
        .send()
        .await
        .map_err(|e| format!("Failed to download UI patch: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("UI patch HTTP {}", resp.status()));
    }
    let bytes = resp
        .bytes()
        .await
        .map_err(|e| format!("Failed reading UI patch body: {e}"))?;

    verify_sha256(&bytes, expected_sha256)?;
    let bundle: UiPatchBundle =
        serde_json::from_slice(&bytes).map_err(|e| format!("Invalid UI patch JSON: {e}"))?;
    atomic_write_bytes(&active_ui_patch_path(), &bytes)?;
    Ok(bundle)
}

/// Loads a local `.json` UI patch file from disk (offline showcase mode) and persists it atomically.
pub fn load_local_ui_patch(path: &Path) -> Result<UiPatchBundle, String> {
    let bytes = fs::read(path).map_err(|e| format!("Failed to read local UI patch: {e}"))?;
    let bundle: UiPatchBundle =
        serde_json::from_slice(&bytes).map_err(|e| format!("Invalid UI patch JSON: {e}"))?;
    atomic_write_bytes(&active_ui_patch_path(), &bytes)?;
    Ok(bundle)
}

/// Loads the persisted `active_ui_patch.json` on startup if present.
pub fn load_active_ui_patch() -> Option<UiPatchBundle> {
    let path = active_ui_patch_path();
    let bytes = fs::read(path).ok()?;
    serde_json::from_slice(&bytes).ok()
}

/// Streams a binary download to `dest`, reporting `(bytes_downloaded, total_bytes)` progress,
/// and aborts immediately if the SHA-256 digest does not match `expected_sha256`.
pub async fn stream_download_with_progress<F>(
    url: &str,
    dest: &Path,
    expected_sha256: &str,
    mut on_progress: F,
) -> Result<PathBuf, String>
where
    F: FnMut(u64, u64),
{
    let client = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(5))
        .timeout(Duration::from_secs(300))
        .build()
        .map_err(|e| format!("HTTP client error: {e}"))?;

    let resp = client
        .get(url)
        .send()
        .await
        .map_err(|e| format!("Binary download failed: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("Binary download HTTP {}", resp.status()));
    }

    let total_bytes = resp.content_length().unwrap_or(0);
    if let Some(parent) = dest.parent() {
        let _ = fs::create_dir_all(parent);
    }

    let mut file = fs::File::create(dest)
        .map_err(|e| format!("Failed to create staging file {}: {e}", dest.display()))?;
    let mut hasher = Sha256::new();
    let mut downloaded: u64 = 0;

    let mut stream = resp.bytes_stream();
    while let Some(chunk_res) = stream.next().await {
        let chunk = chunk_res.map_err(|e| format!("Stream read error: {e}"))?;
        file.write_all(&chunk)
            .map_err(|e| format!("Write error: {e}"))?;
        hasher.update(&chunk);
        downloaded = downloaded.saturating_add(chunk.len() as u64);
        on_progress(downloaded, total_bytes);
    }
    let _ = file.sync_all();

    let digest = hasher.finalize();
    let mut actual_hex = String::with_capacity(digest.len() * 2);
    for b in digest {
        actual_hex.push_str(&format!("{b:02x}"));
    }
    let expected = expected_sha256.trim().to_lowercase();
    if !expected.is_empty() && actual_hex != expected {
        let _ = fs::remove_file(dest);
        return Err(format!(
            "SHA-256 mismatch: expected {expected}, got {actual_hex}"
        ));
    }

    Ok(dest.to_path_buf())
}

/// Applies a staged system binary update after smoke-testing `--version`.
pub fn apply_system_binary_update(staged_path: &Path) -> Result<UpdateApplyOutcome, String> {
    if !staged_path.is_file() {
        return Err(format!(
            "Staged binary not found: {}",
            staged_path.display()
        ));
    }

    #[cfg(target_os = "linux")]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut perms = fs::metadata(staged_path)
            .map_err(|e| format!("stat failed: {e}"))?
            .permissions();
        perms.set_mode(0o755);
        fs::set_permissions(staged_path, perms).map_err(|e| format!("chmod +x failed: {e}"))?;

        let smoke = std::process::Command::new(staged_path)
            .arg("--version")
            .output()
            .map_err(|e| format!("Smoke test failed to launch: {e}"))?;
        if !smoke.status.success() {
            return Err(format!("Smoke test exited with {:?}", smoke.status.code()));
        }
        let stdout = String::from_utf8_lossy(&smoke.stdout);
        if !stdout.trim().starts_with("mindset-os ") {
            return Err(format!("Unexpected --version output: {stdout}"));
        }

        let apply_status = std::process::Command::new("sudo")
            .args(["-n", "/usr/local/bin/mindset-apply-update", "apply"])
            .arg(staged_path)
            .status()
            .map_err(|e| format!("Failed to run mindset-apply-update: {e}"))?;
        if !apply_status.success() {
            return Err(format!(
                "mindset-apply-update failed with {:?}",
                apply_status.code()
            ));
        }

        Ok(UpdateApplyOutcome::HotReloadExitCode(HOT_RELOAD_EXIT_CODE))
    }

    #[cfg(target_os = "windows")]
    {
        let smoke = std::process::Command::new(staged_path)
            .arg("--version")
            .output()
            .map_err(|e| format!("Smoke test failed to launch: {e}"))?;
        if !smoke.status.success() {
            return Err(format!("Smoke test exited with {:?}", smoke.status.code()));
        }
        if let Ok(exe) = std::env::current_exe() {
            let bak = exe.with_extension("exe.bak");
            let _ = fs::copy(&exe, &bak);
        }
        self_replace::self_replace(staged_path).map_err(|e| format!("self-replace failed: {e}"))?;
        Ok(UpdateApplyOutcome::ReplacedRestartRequired)
    }

    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        let _ = staged_path;
        Err("Binary hot-swap is supported on Linux and Windows only".to_string())
    }
}

/// Rolls back to the previous `.bak` binary and triggers a 1-second hot reload.
pub fn rollback_previous_version() -> Result<UpdateApplyOutcome, String> {
    #[cfg(target_os = "linux")]
    {
        let bak = Path::new("/usr/local/bin/mindset-os.bak");
        if !bak.is_file() {
            return Err("No previous backup binary (/usr/local/bin/mindset-os.bak) found".into());
        }
        let status = std::process::Command::new("sudo")
            .args(["-n", "/usr/local/bin/mindset-apply-update", "rollback"])
            .status()
            .map_err(|e| format!("Failed to invoke rollback helper: {e}"))?;
        if !status.success() {
            return Err(format!("Rollback helper failed with {:?}", status.code()));
        }
        Ok(UpdateApplyOutcome::HotReloadExitCode(HOT_RELOAD_EXIT_CODE))
    }

    #[cfg(target_os = "windows")]
    {
        let exe = std::env::current_exe().map_err(|e| format!("current_exe failed: {e}"))?;
        let bak = exe.with_extension("exe.bak");
        if !bak.is_file() {
            return Err(format!("No backup binary found at {}", bak.display()));
        }
        self_replace::self_replace(&bak)
            .map_err(|e| format!("Windows rollback self-replace failed: {e}"))?;
        Ok(UpdateApplyOutcome::ReplacedRestartRequired)
    }

    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        Err("Rollback is supported on Linux and Windows only".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_sha256_verify_and_atomic_ui_patch_roundtrip() {
        let data = br#"{"version":"2.0.1","accent_color":"Teal","corner_radius":10.0,"extra_blocked_domains":["twitch.tv"]}"#;
        let digest = sha256_hex(data);
        assert!(verify_sha256(data, &digest).is_ok());
        assert!(verify_sha256(data, "deadbeef").is_err());

        let tmp_dir = std::env::temp_dir().join("mindset_updater_test");
        let _ = fs::create_dir_all(&tmp_dir);
        let patch_file = tmp_dir.join("ui_patch.json");
        atomic_write_bytes(&patch_file, data).unwrap();
        let parsed: UiPatchBundle =
            serde_json::from_slice(&fs::read(&patch_file).unwrap()).unwrap();
        assert_eq!(parsed.version, "2.0.1");
        assert_eq!(parsed.accent_color.as_deref(), Some("Teal"));
        assert_eq!(parsed.extra_blocked_domains, vec!["twitch.tv".to_string()]);
        let _ = fs::remove_dir_all(&tmp_dir);
    }

    #[test]
    fn test_update_manifest_deserialization() {
        let json = r#"{
            "latest_version": "2.0.1",
            "channel": "stable",
            "release_date": "2026-12-02",
            "patch_type": "UiHotPatch",
            "changelog": ["Instant matte accent patch"],
            "ui_patch": { "url": "https://example.com/ui.json", "sha256": "abc" }
        }"#;
        let m: UpdateManifest = serde_json::from_str(json).unwrap();
        assert_eq!(m.latest_version, "2.0.1");
        assert_eq!(m.patch_type, PatchType::UiHotPatch);
        assert!(m.ui_patch.is_some());
    }
}
