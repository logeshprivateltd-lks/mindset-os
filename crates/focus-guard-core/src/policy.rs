//! MindSet OS Focus Guard — Policy Schemas, Curated Channels & Argon2id Lock Guard
//! Copyright (c) 2026 LKS PVT LTD. All rights reserved.

use std::fs;
use std::path::Path;

use argon2::password_hash::{
    rand_core::OsRng, PasswordHash, PasswordHasher, PasswordVerifier, SaltString,
};
use argon2::Argon2;
use chrono::Utc;
use serde::{Deserialize, Serialize};

/// Canonical Debian 13 Focus Guard config root (root-owned `0644`).
pub const FOCUS_GUARD_ETC_DIR: &str = "/etc/mindset-os/focus-guard";
pub const FOCUS_GUARD_SOCKET_PATH: &str = "/run/mindset-focus-guard/guard.sock";
pub const FOCUS_GUARD_EVENTS_LOG: &str = "/var/log/mindset-focus-guard/events.jsonl";
pub const FOCUS_GUARD_CACHE_DB: &str = "/var/lib/mindset-focus-guard/cache.db";

/// Navigation enforcement mode inside `policy.toml`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EnforcementMode {
    /// Blocks all social, entertainment, gaming, streaming, gossip, shopping & proxies.
    #[default]
    StrictBlacklist,
    /// Ultra-strict exam mode: permits ONLY Google Search + verified academic domains + allowed YouTube.
    AcademicAllowlistOnly,
}

impl EnforcementMode {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::StrictBlacklist => "strict_blacklist",
            Self::AcademicAllowlistOnly => "academic_allowlist_only",
        }
    }
}

/// Primary configuration loaded from `/etc/mindset-os/focus-guard/policy.toml`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct PolicyConfig {
    pub mode: EnforcementMode,
    pub block_messaging_apps: bool,
    pub block_chess_and_board_games: bool,
    pub block_youtube_subscriptions: bool,
    pub dns_listen_addr: String,
    pub upstream_dns_addr: String,
    pub socket_path: String,
    pub blocklists_dir: String,
    pub edu_channels_path: String,
    pub events_log_path: String,
    pub cache_db_path: String,
    pub mentor_pin_hash_path: String,
    pub ollama_host: String,
    pub ollama_model: String,
    pub ollama_timeout_ms: u64,
    pub ai_confidence_threshold: f32,
    pub cache_ttl_days: i64,
    pub strict_lock_until_epoch: Option<i64>,
    pub academic_allowlist: Vec<String>,
}

impl Default for PolicyConfig {
    fn default() -> Self {
        Self {
            mode: EnforcementMode::StrictBlacklist,
            block_messaging_apps: true,
            block_chess_and_board_games: true,
            block_youtube_subscriptions: false,
            dns_listen_addr: "127.0.0.1:5353".to_string(),
            upstream_dns_addr: "1.1.1.3:53".to_string(),
            socket_path: FOCUS_GUARD_SOCKET_PATH.to_string(),
            blocklists_dir: format!("{FOCUS_GUARD_ETC_DIR}/blocklists"),
            edu_channels_path: format!("{FOCUS_GUARD_ETC_DIR}/edu_channels.toml"),
            events_log_path: FOCUS_GUARD_EVENTS_LOG.to_string(),
            cache_db_path: FOCUS_GUARD_CACHE_DB.to_string(),
            mentor_pin_hash_path: format!("{FOCUS_GUARD_ETC_DIR}/lock.hash"),
            ollama_host: "http://127.0.0.1:11434".to_string(),
            ollama_model: "gemma2:2b".to_string(),
            ollama_timeout_ms: 3500,
            ai_confidence_threshold: 0.80,
            cache_ttl_days: 7,
            strict_lock_until_epoch: None,
            academic_allowlist: default_academic_allowlist(),
        }
    }
}

impl PolicyConfig {
    pub fn load_from_path(path: &Path) -> Result<Self, String> {
        let raw = fs::read_to_string(path)
            .map_err(|e| format!("Failed reading policy '{}': {e}", path.display()))?;
        toml::from_str::<Self>(&raw)
            .map_err(|e| format!("Invalid policy TOML '{}': {e}", path.display()))
    }

    pub fn load_or_default(path: &Path) -> Self {
        Self::load_from_path(path).unwrap_or_default()
    }

    pub fn save_to_path(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("Failed creating dir '{}': {e}", parent.display()))?;
        }
        let body = toml::to_string_pretty(self)
            .map_err(|e| format!("Failed serializing policy TOML: {e}"))?;
        fs::write(path, body).map_err(|e| format!("Failed writing '{}': {e}", path.display()))
    }

    pub fn is_strict_locked(&self, now_epoch: i64) -> bool {
        self.strict_lock_until_epoch
            .is_some_and(|until| until > now_epoch)
    }

    pub fn lock_remaining_secs(&self, now_epoch: i64) -> u64 {
        self.strict_lock_until_epoch
            .map(|until| (until - now_epoch).max(0) as u64)
            .unwrap_or(0)
    }
}

pub fn default_academic_allowlist() -> Vec<String> {
    [
        "google.com",
        "scholar.google.com",
        "gstatic.com",
        "googleapis.com",
        "ncert.nic.in",
        "wikipedia.org",
        "wikimedia.org",
        "khanacademy.org",
        "kastatic.org",
        "libretexts.org",
        "mit.edu",
        "ocw.mit.edu",
        "nptel.ac.in",
        "arxiv.org",
        "desmos.com",
        "wolframalpha.com",
        "geeksforgeeks.org",
        "doc.rust-lang.org",
        "docs.rs",
        "github.com",
        "githubusercontent.com",
        "stackoverflow.com",
        "byjus.com",
        "toppr.com",
        "vedantu.com",
        "physicswallah.live",
        "pw.live",
        "youtube.com",
        "youtu.be",
        "googlevideo.com",
        "ytimg.com",
        "ggpht.com",
        "youtube-nocookie.com",
    ]
    .iter()
    .map(|s| (*s).to_string())
    .collect()
}

/// Curated educational channel entry loaded from `edu_channels.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EduChannelEntry {
    pub channel_id: String,
    pub name: String,
    #[serde(default)]
    pub subject: String,
}

/// Curated allowlist of verified educational YouTube channel IDs + entertainment blocklist.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct EduChannelsConfig {
    pub channels: Vec<EduChannelEntry>,
    pub blocked_channel_ids: Vec<String>,
}

impl Default for EduChannelsConfig {
    fn default() -> Self {
        Self::default_curated()
    }
}

impl EduChannelsConfig {
    pub fn default_curated() -> Self {
        let channels = vec![
            EduChannelEntry {
                channel_id: "UC4a-Gbdw7vOaccHmFo40b9g".into(),
                name: "Khan Academy".into(),
                subject: "Mathematics & Science".into(),
            },
            EduChannelEntry {
                channel_id: "UCYO_jab_esuFRV4b17AJtAw".into(),
                name: "3Blue1Brown".into(),
                subject: "Mathematics".into(),
            },
            EduChannelEntry {
                channel_id: "UCEBb1b_L6zDS3xTUrIALZOw".into(),
                name: "MIT OpenCourseWare".into(),
                subject: "Engineering & Science".into(),
            },
            EduChannelEntry {
                channel_id: "UC640y4UvDAlya_WOj5U4pfA".into(),
                name: "NPTEL-NOC IITM".into(),
                subject: "Engineering & Competitive Exams".into(),
            },
            EduChannelEntry {
                channel_id: "UCT0s92hGjqLX6p7qY9BBrSA".into(),
                name: "NCERT Official".into(),
                subject: "NCERT Class 1-12".into(),
            },
            EduChannelEntry {
                channel_id: "UCiGyWN6DEbnj2alu7iapuKQ".into(),
                name: "Physics Wallah - Alakh Pandey".into(),
                subject: "JEE / NEET / Boards".into(),
            },
            EduChannelEntry {
                channel_id: "UCEWpbFLzoYGPfuWUMFPSaoA".into(),
                name: "The Organic Chemistry Tutor".into(),
                subject: "Chemistry, Physics & Calculus".into(),
            },
            EduChannelEntry {
                channel_id: "UCX6b17PVsYBQ0ip5gyeme-Q".into(),
                name: "CrashCourse".into(),
                subject: "Science & Humanities".into(),
            },
            EduChannelEntry {
                channel_id: "UCHnyfMqiRRG1u-2MsSQLbXA".into(),
                name: "Veritasium".into(),
                subject: "Physics & Engineering".into(),
            },
            EduChannelEntry {
                channel_id: "UCoxcjq-8xIDTYp3uz647V5A".into(),
                name: "Numberphile".into(),
                subject: "Mathematics".into(),
            },
            EduChannelEntry {
                channel_id: "UC9-y-6csu5WGm29I7JiwpnA".into(),
                name: "Computerphile".into(),
                subject: "Computer Science".into(),
            },
            EduChannelEntry {
                channel_id: "UCsBjURrPoezykLs9EqgamOA".into(),
                name: "Fireship".into(),
                subject: "Software Engineering".into(),
            },
            EduChannelEntry {
                channel_id: "UCRzYN32xtBf3Yxsx5BvJWJw".into(),
                name: "Vedantu JEE".into(),
                subject: "JEE Prep".into(),
            },
            EduChannelEntry {
                channel_id: "UC1n9tD0yK-Q4v-f2N9v7Z3g".into(),
                name: "Unacademy".into(),
                subject: "Competitive Exams".into(),
            },
            EduChannelEntry {
                channel_id: "UCoHhuummRZaIVX7bD4t2czg".into(),
                name: "Professor Leonard".into(),
                subject: "University Calculus".into(),
            },
            EduChannelEntry {
                channel_id: "UCJihyK0A38SZ6SdJirEdIOw".into(),
                name: "Gate Smashers".into(),
                subject: "CS & GATE".into(),
            },
            EduChannelEntry {
                channel_id: "UCtBMpbzA63HsZv-96-4fB0g".into(),
                name: "StatQuest with Josh Starmer".into(),
                subject: "Statistics & ML".into(),
            },
            EduChannelEntry {
                channel_id: "UCq0EGvLTyy-LLT1oUSO_0FQ".into(),
                name: "Eddie Woo".into(),
                subject: "Mathematics".into(),
            },
        ];

        Self {
            channels,
            blocked_channel_ids: vec![
                "UC-9-kyTW8ZkZNDHQJ6FgpwQ".to_string(), // YouTube Music Topic
                "UCOpNcN46UbXVtpKMrmU4Abg".to_string(), // YouTube Gaming Topic
                "UCX6OQ3DkcsbYNE6H8uQQuVA".to_string(), // MrBeast Entertainment
            ],
        }
    }

    pub fn load_from_path(path: &Path) -> Result<Self, String> {
        let raw = fs::read_to_string(path)
            .map_err(|e| format!("Failed reading edu_channels '{}': {e}", path.display()))?;
        toml::from_str::<Self>(&raw)
            .map_err(|e| format!("Invalid edu_channels TOML '{}': {e}", path.display()))
    }

    pub fn load_or_default(path: &Path) -> Self {
        Self::load_from_path(path).unwrap_or_default()
    }

    pub fn is_channel_allowlisted(&self, channel_id: &str) -> Option<&EduChannelEntry> {
        let target = channel_id.trim();
        if target.is_empty() {
            return None;
        }
        self.channels.iter().find(|c| c.channel_id == target)
    }

    pub fn is_channel_blocked(&self, channel_id: &str) -> bool {
        let target = channel_id.trim();
        !target.is_empty() && self.blocked_channel_ids.iter().any(|b| b == target)
    }
}

/// Manages salted Argon2id Mentor/Guardian PIN verification and strict lock timers.
pub struct StrictLockManager;

impl StrictLockManager {
    /// Generates a salted Argon2id PHC string for the Mentor/Guardian passphrase.
    pub fn hash_mentor_pin(pin: &str) -> Result<String, String> {
        let trimmed = pin.trim();
        if trimmed.len() < 4 {
            return Err("Mentor PIN must be at least 4 characters".to_string());
        }
        let salt = SaltString::generate(&mut OsRng);
        let argon2 = Argon2::default();
        argon2
            .hash_password(trimmed.as_bytes(), &salt)
            .map(|h| h.to_string())
            .map_err(|e| format!("Argon2id hash error: {e}"))
    }

    /// Verifies a candidate PIN against an Argon2id PHC hash string.
    pub fn verify_mentor_pin_hash(pin: &str, stored_phc: &str) -> bool {
        let Ok(parsed_hash) = PasswordHash::new(stored_phc.trim()) else {
            return false;
        };
        Argon2::default()
            .verify_password(pin.trim().as_bytes(), &parsed_hash)
            .is_ok()
    }

    /// Verifies a Mentor PIN against `/etc/mindset-os/focus-guard/lock.hash` (fail-closed if missing).
    pub fn verify_mentor_pin_file(pin: &str, hash_path: &Path) -> bool {
        let Ok(stored) = fs::read_to_string(hash_path) else {
            return false;
        };
        Self::verify_mentor_pin_hash(pin, &stored)
    }

    pub fn save_mentor_pin_file(pin: &str, hash_path: &Path) -> Result<(), String> {
        let phc = Self::hash_mentor_pin(pin)?;
        if let Some(parent) = hash_path.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("Failed creating lock dir '{}': {e}", parent.display()))?;
        }
        fs::write(hash_path, phc)
            .map_err(|e| format!("Failed writing lock.hash '{}': {e}", hash_path.display()))
    }

    pub fn current_epoch() -> i64 {
        Utc::now().timestamp()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_argon2id_mentor_pin_roundtrip_and_fail_closed() {
        let phc = StrictLockManager::hash_mentor_pin("Mentor99!").expect("hash pin");
        assert!(phc.starts_with("$argon2id$"));
        assert!(StrictLockManager::verify_mentor_pin_hash("Mentor99!", &phc));
        assert!(!StrictLockManager::verify_mentor_pin_hash("wrong", &phc));
        assert!(!StrictLockManager::verify_mentor_pin_hash(
            "Mentor99!",
            "invalid-hash"
        ));

        let missing = Path::new("/tmp/does_not_exist_lock_hash_987654");
        assert!(!StrictLockManager::verify_mentor_pin_file(
            "Mentor99!",
            missing
        ));
    }

    #[test]
    fn test_policy_toml_roundtrip_and_strict_lock_timer() {
        let dir = std::env::temp_dir().join(format!(
            "fg_pol_{}",
            Utc::now().timestamp_nanos_opt().unwrap_or(0)
        ));
        let path = dir.join("policy.toml");
        let cfg = PolicyConfig {
            mode: EnforcementMode::AcademicAllowlistOnly,
            strict_lock_until_epoch: Some(StrictLockManager::current_epoch() + 3600),
            ..Default::default()
        };
        cfg.save_to_path(&path).unwrap();

        let loaded = PolicyConfig::load_from_path(&path).unwrap();
        assert_eq!(loaded.mode, EnforcementMode::AcademicAllowlistOnly);
        assert!(loaded.is_strict_locked(StrictLockManager::current_epoch()));
        assert!(loaded.lock_remaining_secs(StrictLockManager::current_epoch()) > 3500);

        let _ = fs::remove_dir_all(&dir);
    }
}
