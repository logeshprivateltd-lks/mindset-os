//! MindSet OS Focus Guard Core Library (`focus-guard-core`)
//! Shared policy schemas, zero-allocation domain suffix trie, Aho-Corasick query
//! filter, 3-stage fail-closed YouTube classifier, SQLite cache, WebKit content
//! filter builder, and IPC protocol structs.
//! Copyright (c) 2026 LKS PVT LTD. All rights reserved.

pub mod domain_matcher;
pub mod ipc;
pub mod policy;
pub mod webkit_scripts;
pub mod youtube;

pub use domain_matcher::{
    decide_navigation_policy, extract_query_param, host_matches_allowlist, is_ip_literal_host,
    is_url_shortener_host, parse_url_parts, resolve_shortener_url, DomainSuffixTrie,
    NavigationDecision, SearchQueryFilter, BLOCKED_ANTI_BYPASS_DOMAINS, BLOCKED_CHESS_DOMAINS,
    BLOCKED_ENTERTAINMENT_GAMING_DOMAINS, BLOCKED_MESSAGING_DOMAINS, BLOCKED_SOCIAL_DOMAINS,
    URL_SHORTENER_DOMAINS,
};
pub use ipc::{
    append_event_jsonl, read_recent_events_jsonl, send_ipc_over_stream, send_ipc_unix_blocking,
    FocusEventRecord, FocusGuardStats, IpcRequest, IpcResponse, RunnerAppMode,
};
pub use policy::{
    default_academic_allowlist, EduChannelEntry, EduChannelsConfig, EnforcementMode, PolicyConfig,
    StrictLockManager, FOCUS_GUARD_CACHE_DB, FOCUS_GUARD_ETC_DIR, FOCUS_GUARD_EVENTS_LOG,
    FOCUS_GUARD_SOCKET_PATH,
};
pub use webkit_scripts::{
    build_webkit_content_filter_json, daemon_offline_html, focus_shield_html,
    GOOGLE_DOCUMENT_START_JS, YOUTUBE_DOCUMENT_START_JS,
};
pub use youtube::{
    build_classifier_prompt, parse_ai_json_response, AiClassificationBackend, OllamaGemmaBackend,
    VerdictCache, VerdictSource, YouTubeClassifier, YouTubeMetadata, YouTubeVerdict,
};
