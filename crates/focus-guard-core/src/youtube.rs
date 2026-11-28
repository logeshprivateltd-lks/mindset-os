//! MindSet OS Focus Guard — 3-Stage Educational YouTube Classifier & SQLite Cache
//!
//! Pipeline order:
//! 1. SQLite Verdict Cache (`cache.db`, 7-day TTL, <1ms lookup)
//! 2. Deterministic Hard-Deny Rules (<2ms: sub-75s non-formula clips, blocked categories,
//!    blocked channel IDs, entertainment regexes)
//! 3. Curated Educational Channel Fast-Pass (`edu_channels.toml`, <2ms)
//! 4. Local AI Semantic Classifier (`gemma2:2b` via Ollama, 3.5s hard timeout, FAIL-CLOSED
//!    unless `verdict == "ALLOW" && confidence >= 0.80`)
//!
//! Copyright (c) 2026 LKS PVT LTD. All rights reserved.

use std::path::Path;
use std::time::Duration;

use chrono::Utc;
use regex::Regex;
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};

use crate::policy::{EduChannelsConfig, PolicyConfig};

/// Structured metadata extracted from YouTube `ytInitialPlayerResponse` in `youtube.ms`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct YouTubeMetadata {
    pub video_id: String,
    pub title: String,
    pub channel_id: String,
    pub channel_name: String,
    pub category: String,
    pub length_seconds: u64,
    #[serde(default)]
    pub keywords: Vec<String>,
    #[serde(default)]
    pub short_description: String,
    #[serde(default)]
    pub is_live: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VerdictSource {
    Cache,
    HardDenyRule,
    CuratedChannel,
    LocalAiGemma2b,
    FailClosedFallback,
}

/// Authoritative verdict returned by `focus-guard-daemon` to `youtube.ms`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct YouTubeVerdict {
    pub video_id: String,
    pub allowed: bool,
    pub source: VerdictSource,
    pub confidence: f32,
    pub category: String,
    pub reason: String,
}

/// Hard-blocked YouTube categories (instant BLOCK).
const HARD_BLOCKED_CATEGORIES: &[&str] = &[
    "gaming",
    "comedy",
    "entertainment",
    "music",
    "film & animation",
    "sports",
    "autos & vehicles",
    "pets & animals",
    "travel & events",
];

/// Academic keywords exempting concise (<75s) formula/definition explainer clips.
const FORMULA_EXEMPTION_WORDS: &[&str] = &[
    "formula",
    "theorem",
    "derivation",
    "equation",
    "proof",
    "definition",
    "ncert",
    "cbse",
    "jee",
    "neet",
    "calculus",
    "integral",
    "derivative",
    "physics",
    "chemistry",
    "biology",
    "algorithm",
    "gauss",
    "nernst",
];

#[derive(Debug, Clone, Deserialize)]
struct AiJsonDecision {
    verdict: String,
    confidence: f32,
    reason: Option<String>,
}

/// Abstract local LLM backend so tests can deterministically exercise timeouts,
/// offline states, low-confidence responses, and valid ALLOW verdicts.
#[async_trait::async_trait]
pub trait AiClassificationBackend: Send + Sync {
    async fn classify(&self, metadata: &YouTubeMetadata) -> Result<(bool, f32, String), String>;
}

/// Production Ollama `gemma2:2b` HTTP backend (`127.0.0.1:11434/api/generate`).
#[derive(Debug, Clone)]
pub struct OllamaGemmaBackend {
    pub host: String,
    pub model: String,
    pub timeout_ms: u64,
}

impl OllamaGemmaBackend {
    pub fn from_policy(policy: &PolicyConfig) -> Self {
        Self {
            host: policy.ollama_host.clone(),
            model: policy.ollama_model.clone(),
            timeout_ms: policy.ollama_timeout_ms,
        }
    }
}

#[async_trait::async_trait]
impl AiClassificationBackend for OllamaGemmaBackend {
    async fn classify(&self, metadata: &YouTubeMetadata) -> Result<(bool, f32, String), String> {
        let timeout = Duration::from_millis(self.timeout_ms.max(500));
        let client = reqwest::Client::builder()
            .connect_timeout(timeout)
            .timeout(timeout)
            .build()
            .map_err(|e| format!("Ollama client build error: {e}"))?;

        let prompt = build_classifier_prompt(metadata);
        let url = format!("{}/api/generate", self.host.trim_end_matches('/'));
        let body = serde_json::json!({
            "model": self.model,
            "prompt": prompt,
            "stream": false,
            "format": "json",
            "options": {
                "temperature": 0.0,
                "num_predict": 96
            }
        });

        let resp = client
            .post(&url)
            .json(&body)
            .send()
            .await
            .map_err(|e| format!("Ollama unreachable/timeout: {e}"))?;

        if !resp.status().is_success() {
            return Err(format!("Ollama HTTP status {}", resp.status()));
        }

        let outer: serde_json::Value = resp
            .json()
            .await
            .map_err(|e| format!("Ollama outer JSON error: {e}"))?;
        let raw_text = outer
            .get("response")
            .and_then(|v| v.as_str())
            .ok_or_else(|| "Missing Ollama 'response' field".to_string())?;

        parse_ai_json_response(raw_text)
    }
}

pub fn build_classifier_prompt(metadata: &YouTubeMetadata) -> String {
    let tags = metadata
        .keywords
        .iter()
        .take(12)
        .cloned()
        .collect::<Vec<_>>()
        .join(", ");
    let desc: String = metadata.short_description.chars().take(400).collect();

    format!(
        "System: You are a strict academic content classifier for a high-school/university student OS.\n\
         Allow ONLY genuine educational lectures, tutorials, derivations, exam prep, coding/science lessons, or academic explanations.\n\
         Block ALL entertainment, vlogs, clickbait, gaming, comedy, pop culture, celebrity news, movie/anime recaps, reaction videos, music, sports, or lifestyle content.\n\
         If uncertain, output BLOCK.\n\
         Respond ONLY with valid JSON: {{\"verdict\": \"ALLOW\" | \"BLOCK\", \"confidence\": 0.0-1.0, \"reason\": \"max 12 words\"}}\n\n\
         Video Title: {}\n\
         Channel: {} ({})\n\
         Category: {}\n\
         Duration Seconds: {}\n\
         Is Live: {}\n\
         Tags: {}\n\
         Description: {}",
        metadata.title,
        metadata.channel_name,
        metadata.channel_id,
        metadata.category,
        metadata.length_seconds,
        metadata.is_live,
        tags,
        desc
    )
}

pub fn parse_ai_json_response(raw: &str) -> Result<(bool, f32, String), String> {
    let trimmed = raw.trim();
    let json_slice = if let (Some(start), Some(end)) = (trimmed.find('{'), trimmed.rfind('}')) {
        &trimmed[start..=end]
    } else {
        trimmed
    };
    let parsed: AiJsonDecision =
        serde_json::from_str(json_slice).map_err(|e| format!("Invalid AI classifier JSON: {e}"))?;
    let is_allow = parsed.verdict.trim().eq_ignore_ascii_case("ALLOW");
    let conf = parsed.confidence.clamp(0.0, 1.0);
    let reason = parsed
        .reason
        .unwrap_or_else(|| "Classified by local Focus AI".to_string());
    Ok((is_allow, conf, reason))
}

/// SQLite verdict cache (`cache.db`) ensuring <1ms lookups for repeated videos.
pub struct VerdictCache {
    conn: Connection,
    ttl_secs: i64,
}

impl VerdictCache {
    pub fn open(path: &Path, ttl_days: i64) -> Result<Self, String> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                let _ = std::fs::create_dir_all(parent);
            }
        }
        let conn = Connection::open(path).map_err(|e| format!("Failed opening cache DB: {e}"))?;
        Self::init_conn(conn, ttl_days)
    }

    pub fn open_in_memory(ttl_days: i64) -> Result<Self, String> {
        let conn = Connection::open_in_memory()
            .map_err(|e| format!("Failed opening in-memory cache DB: {e}"))?;
        Self::init_conn(conn, ttl_days)
    }

    fn init_conn(conn: Connection, ttl_days: i64) -> Result<Self, String> {
        conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA synchronous = NORMAL;
             PRAGMA cache_size = -1000;
             CREATE TABLE IF NOT EXISTS youtube_verdict_cache (
                 video_id TEXT PRIMARY KEY,
                 allowed INTEGER NOT NULL,
                 source TEXT NOT NULL,
                 confidence REAL NOT NULL,
                 category TEXT NOT NULL,
                 reason TEXT NOT NULL,
                 expires_at_epoch INTEGER NOT NULL
             );",
        )
        .map_err(|e| format!("Failed initializing cache schema: {e}"))?;
        Ok(Self {
            conn,
            ttl_secs: ttl_days.max(1) * 86_400,
        })
    }

    pub fn get(&self, video_id: &str, now_epoch: i64) -> Option<YouTubeVerdict> {
        let row = self
            .conn
            .query_row(
                "SELECT allowed, confidence, category, reason, expires_at_epoch
                 FROM youtube_verdict_cache WHERE video_id = ?1",
                params![video_id],
                |r| {
                    Ok((
                        r.get::<_, i64>(0)?,
                        r.get::<_, f64>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, String>(3)?,
                        r.get::<_, i64>(4)?,
                    ))
                },
            )
            .ok()?;
        if row.4 <= now_epoch {
            let _ = self.conn.execute(
                "DELETE FROM youtube_verdict_cache WHERE video_id = ?1",
                params![video_id],
            );
            return None;
        }
        Some(YouTubeVerdict {
            video_id: video_id.to_string(),
            allowed: row.0 != 0,
            source: VerdictSource::Cache,
            confidence: row.1 as f32,
            category: row.2,
            reason: row.3,
        })
    }

    pub fn put(&self, verdict: &YouTubeVerdict, now_epoch: i64) {
        let expires = now_epoch + self.ttl_secs;
        let _ = self.conn.execute(
            "INSERT INTO youtube_verdict_cache
             (video_id, allowed, source, confidence, category, reason, expires_at_epoch)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
             ON CONFLICT(video_id) DO UPDATE SET
               allowed = excluded.allowed,
               source = excluded.source,
               confidence = excluded.confidence,
               category = excluded.category,
               reason = excluded.reason,
               expires_at_epoch = excluded.expires_at_epoch",
            params![
                verdict.video_id,
                if verdict.allowed { 1 } else { 0 },
                format!("{:?}", verdict.source),
                verdict.confidence as f64,
                verdict.category,
                verdict.reason,
                expires,
            ],
        );
    }
}

/// Complete 4-stage YouTube educational gatekeeper classifier.
pub struct YouTubeClassifier {
    entertainment_regex: Option<Regex>,
    edu_channels: EduChannelsConfig,
    confidence_threshold: f32,
}

impl YouTubeClassifier {
    pub fn new(edu_channels: EduChannelsConfig, confidence_threshold: f32) -> Self {
        let pattern = r"(?i)\b(roast|prank|vlog|reaction|gameplay|trailer|teaser|official music video|lyrical|full movie|comedy scene|standup|meme|bgmi|free fire|valorant|gta|minecraft|cricket highlights|ipl|bigg boss|podcast clips|motivation edit|sigma|status video|giveaway)\b";
        let entertainment_regex = Regex::new(pattern).ok();
        Self {
            entertainment_regex,
            edu_channels,
            confidence_threshold: confidence_threshold.clamp(0.5, 0.99),
        }
    }

    /// Runs Stages 1, 2, 3 synchronously (<2ms), and Stage 4 (`gemma2:2b` async) if ambiguous.
    pub async fn classify(
        &self,
        metadata: &YouTubeMetadata,
        cache: Option<&VerdictCache>,
        ai_backend: &dyn AiClassificationBackend,
    ) -> YouTubeVerdict {
        let now = Utc::now().timestamp();
        let vid = metadata.video_id.trim();

        if vid.is_empty() || metadata.title.trim().is_empty() {
            return YouTubeVerdict {
                video_id: metadata.video_id.clone(),
                allowed: false,
                source: VerdictSource::FailClosedFallback,
                confidence: 1.0,
                category: metadata.category.clone(),
                reason: "Missing video metadata (blocked fail-closed)".to_string(),
            };
        }

        // Stage 1: SQLite Cache Lookup (<1ms)
        if let Some(c) = cache {
            if let Some(cached) = c.get(vid, now) {
                return cached;
            }
        }

        // Stage 2: Deterministic Hard-Deny Rules (<2ms)
        if let Some(denied) = self.evaluate_hard_deny(metadata) {
            if let Some(c) = cache {
                c.put(&denied, now);
            }
            return denied;
        }

        // Stage 3: Curated Educational Channel Fast-Pass (<2ms)
        if let Some(entry) = self
            .edu_channels
            .is_channel_allowlisted(&metadata.channel_id)
        {
            let allowed = YouTubeVerdict {
                video_id: vid.to_string(),
                allowed: true,
                source: VerdictSource::CuratedChannel,
                confidence: 0.99,
                category: if metadata.category.is_empty() {
                    entry.subject.clone()
                } else {
                    metadata.category.clone()
                },
                reason: format!("Verified Educational • {}", entry.name),
            };
            if let Some(c) = cache {
                c.put(&allowed, now);
            }
            return allowed;
        }

        // Stage 4: Local AI Semantic Classifier (gemma2:2b, fail-closed >= 0.80)
        let verdict = self.classify_stage4_ai(metadata, ai_backend).await;

        // Do NOT cache transient Ollama-offline fallbacks if AI failed due to offline state,
        // so turning Ollama back on immediately restores classification!
        if verdict.source != VerdictSource::FailClosedFallback || verdict.confidence > 0.0 {
            if let Some(c) = cache {
                c.put(&verdict, now);
            }
        }

        verdict
    }

    /// Executes Stage 4 (`gemma2:2b` async fail-closed classification) without holding any
    /// non-`Sync` SQLite `VerdictCache` reference across `.await` points.
    pub async fn classify_stage4_ai(
        &self,
        metadata: &YouTubeMetadata,
        ai_backend: &dyn AiClassificationBackend,
    ) -> YouTubeVerdict {
        let vid = metadata.video_id.trim();
        match ai_backend.classify(metadata).await {
            Ok((true, conf, reason)) if conf >= self.confidence_threshold => YouTubeVerdict {
                video_id: vid.to_string(),
                allowed: true,
                source: VerdictSource::LocalAiGemma2b,
                confidence: conf,
                category: if metadata.category.is_empty() {
                    "Education".to_string()
                } else {
                    metadata.category.clone()
                },
                reason,
            },
            Ok((true, conf, _)) => YouTubeVerdict {
                video_id: vid.to_string(),
                allowed: false,
                source: VerdictSource::FailClosedFallback,
                confidence: conf,
                category: metadata.category.clone(),
                reason: "Unverified educational content (strict mode)".to_string(),
            },
            Ok((false, conf, reason)) => YouTubeVerdict {
                video_id: vid.to_string(),
                allowed: false,
                source: VerdictSource::LocalAiGemma2b,
                confidence: conf,
                category: metadata.category.clone(),
                reason: format!("Blocked: {reason}"),
            },
            Err(_) => YouTubeVerdict {
                video_id: vid.to_string(),
                allowed: false,
                source: VerdictSource::FailClosedFallback,
                confidence: 0.0,
                category: metadata.category.clone(),
                reason: "Unverified educational content (strict mode)".to_string(),
            },
        }
    }

    pub fn evaluate_hard_deny(&self, metadata: &YouTubeMetadata) -> Option<YouTubeVerdict> {
        let vid = metadata.video_id.trim().to_string();
        let cat_lower = metadata.category.trim().to_ascii_lowercase();

        // 2a. Blocked categories
        if HARD_BLOCKED_CATEGORIES.iter().any(|c| *c == cat_lower) {
            return Some(YouTubeVerdict {
                video_id: vid,
                allowed: false,
                source: VerdictSource::HardDenyRule,
                confidence: 1.0,
                category: metadata.category.clone(),
                reason: format!("Blocked: {} category is restricted", metadata.category),
            });
        }

        // 2b. Blocked channel ID
        if self.edu_channels.is_channel_blocked(&metadata.channel_id) {
            return Some(YouTubeVerdict {
                video_id: vid,
                allowed: false,
                source: VerdictSource::HardDenyRule,
                confidence: 1.0,
                category: metadata.category.clone(),
                reason: "Blocked: entertainment channel".to_string(),
            });
        }

        // 2c. Entertainment regex across title and tags (even on allowlisted coaching channels!)
        let mut combined_text = metadata.title.clone();
        if !metadata.keywords.is_empty() {
            combined_text.push(' ');
            combined_text.push_str(&metadata.keywords.join(" "));
        }
        if let Some(m) = self
            .entertainment_regex
            .as_ref()
            .and_then(|re| re.find(&combined_text))
        {
            return Some(YouTubeVerdict {
                video_id: vid,
                allowed: false,
                source: VerdictSource::HardDenyRule,
                confidence: 0.99,
                category: metadata.category.clone(),
                reason: format!(
                    "Blocked: Entertainment / Non-educational keyword ('{}')",
                    m.as_str()
                ),
            });
        }

        // 2d. Sub-75s Short re-upload check unless explicit formula/definition keywords present
        if metadata.length_seconds > 0 && metadata.length_seconds < 75 {
            let lower_combined = combined_text.to_ascii_lowercase();
            let has_formula = FORMULA_EXEMPTION_WORDS
                .iter()
                .any(|kw| lower_combined.contains(kw));
            if !has_formula {
                return Some(YouTubeVerdict {
                    video_id: vid,
                    allowed: false,
                    source: VerdictSource::HardDenyRule,
                    confidence: 0.96,
                    category: metadata.category.clone(),
                    reason: "Blocked: sub-75s short clip without academic formula context"
                        .to_string(),
                });
            }
        }

        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct MockAi {
        result: Result<(bool, f32, String), String>,
    }

    #[async_trait::async_trait]
    impl AiClassificationBackend for MockAi {
        async fn classify(
            &self,
            _metadata: &YouTubeMetadata,
        ) -> Result<(bool, f32, String), String> {
            self.result.clone()
        }
    }

    #[tokio::test]
    async fn test_youtube_classifier_stages_and_cache_latency() {
        let clf = YouTubeClassifier::new(EduChannelsConfig::default_curated(), 0.80);
        let cache = VerdictCache::open_in_memory(7).unwrap();
        let offline_ai = MockAi {
            result: Err("Ollama offline".to_string()),
        };

        // 1. Curated educational channel fast-pass (Khan Academy)
        let khan = YouTubeMetadata {
            video_id: "gauss123".into(),
            title: "Gauss Law Electric Flux Complete Lecture".into(),
            channel_id: "UC4a-Gbdw7vOaccHmFo40b9g".into(),
            channel_name: "Khan Academy".into(),
            category: "Education".into(),
            length_seconds: 940,
            ..Default::default()
        };
        let v1 = clf.classify(&khan, Some(&cache), &offline_ai).await;
        assert!(v1.allowed);
        assert_eq!(v1.source, VerdictSource::CuratedChannel);

        // 2. Cached lookup hits <5ms
        let start = std::time::Instant::now();
        let v1_cached = clf.classify(&khan, Some(&cache), &offline_ai).await;
        let elapsed = start.elapsed();
        assert!(v1_cached.allowed);
        assert_eq!(v1_cached.source, VerdictSource::Cache);
        assert!(elapsed < Duration::from_millis(5));

        // 3. Allowlisted channel posting a vlog/giveaway MUST still be blocked by Hard-Deny regex!
        let coaching_vlog = YouTubeMetadata {
            video_id: "vlog999".into(),
            title: "My Morning Vlog & iPhone Giveaway!".into(),
            channel_id: "UCiGyWN6DEbnj2alu7iapuKQ".into(),
            channel_name: "Physics Wallah".into(),
            category: "Education".into(),
            length_seconds: 600,
            ..Default::default()
        };
        let v_vlog = clf
            .classify(&coaching_vlog, Some(&cache), &offline_ai)
            .await;
        assert!(!v_vlog.allowed);
        assert_eq!(v_vlog.source, VerdictSource::HardDenyRule);

        // 4. Hard-blocked category (Gaming) blocked immediately
        let gaming = YouTubeMetadata {
            video_id: "game01".into(),
            title: "Pro Gameplay Highlights".into(),
            channel_id: "UCunknown".into(),
            channel_name: "Gamer".into(),
            category: "Gaming".into(),
            length_seconds: 1200,
            ..Default::default()
        };
        assert!(
            !clf.classify(&gaming, Some(&cache), &offline_ai)
                .await
                .allowed
        );

        // 5. Sub-75s non-formula clip blocked
        let short_clip = YouTubeMetadata {
            video_id: "short70".into(),
            title: "Cool Trick You Need To See".into(),
            channel_id: "UCunknown".into(),
            channel_name: "Creator".into(),
            category: "Science & Technology".into(),
            length_seconds: 45,
            ..Default::default()
        };
        assert!(
            !clf.classify(&short_clip, Some(&cache), &offline_ai)
                .await
                .allowed
        );

        // 6. Unknown channel + Ollama offline -> FAIL CLOSED
        let unknown_vid = YouTubeMetadata {
            video_id: "unk001".into(),
            title: "Understanding Linear Algebra Eigenvalues".into(),
            channel_id: "UCunknown2".into(),
            channel_name: "IndieProf".into(),
            category: "Education".into(),
            length_seconds: 800,
            ..Default::default()
        };
        let v_off = clf.classify(&unknown_vid, Some(&cache), &offline_ai).await;
        assert!(!v_off.allowed);
        assert_eq!(v_off.source, VerdictSource::FailClosedFallback);

        // 7. Unknown channel + AI low confidence (0.79 < 0.80) -> FAIL CLOSED
        let low_conf_ai = MockAi {
            result: Ok((true, 0.79, "Maybe lecture".into())),
        };
        let v_low = clf.classify(&unknown_vid, None, &low_conf_ai).await;
        assert!(!v_low.allowed);

        // 8. Unknown channel + AI >= 0.80 -> ALLOW
        let high_conf_ai = MockAi {
            result: Ok((true, 0.92, "University linear algebra lecture".into())),
        };
        let v_hi = clf
            .classify(&unknown_vid, Some(&cache), &high_conf_ai)
            .await;
        assert!(v_hi.allowed);
        assert_eq!(v_hi.source, VerdictSource::LocalAiGemma2b);
    }
}
