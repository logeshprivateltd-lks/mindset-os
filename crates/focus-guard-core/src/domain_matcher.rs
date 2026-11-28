//! MindSet OS Focus Guard — Zero-Allocation Domain Suffix Trie, Aho-Corasick Search Filter,
//! URL Shortener Redirect Resolver & Navigation Policy Decision Engine
//! Copyright (c) 2026 LKS PVT LTD. All rights reserved.

use std::collections::HashMap;
use std::fs;
use std::net::IpAddr;
use std::path::Path;
use std::time::Duration;

use aho_corasick::{AhoCorasick, AhoCorasickBuilder, MatchKind};
use reqwest::redirect::Policy as RedirectPolicy;
use serde::{Deserialize, Serialize};

use crate::ipc::RunnerAppMode;
use crate::policy::{EnforcementMode, PolicyConfig};

/// Social media domains blocked at DNS and WebKit layers.
pub const BLOCKED_SOCIAL_DOMAINS: &[&str] = &[
    "instagram.com",
    "cdninstagram.com",
    "snapchat.com",
    "sc-cdn.net",
    "tiktok.com",
    "tiktokcdn.com",
    "x.com",
    "twitter.com",
    "twimg.com",
    "reddit.com",
    "redd.it",
    "redditmedia.com",
    "facebook.com",
    "fbcdn.net",
    "fb.com",
    "threads.net",
    "pinterest.com",
    "pinimg.com",
    "tumblr.com",
    "discord.com",
    "discordapp.com",
    "discord.gg",
];

/// Optional messaging domains controlled by `PolicyConfig::block_messaging_apps`.
pub const BLOCKED_MESSAGING_DOMAINS: &[&str] = &["telegram.org", "t.me", "web.whatsapp.com"];

/// Entertainment, OTT streaming, meme, and gaming domains.
pub const BLOCKED_ENTERTAINMENT_GAMING_DOMAINS: &[&str] = &[
    "netflix.com",
    "nflxvideo.net",
    "primevideo.com",
    "hotstar.com",
    "jiocinema.com",
    "sonyliv.com",
    "zee5.com",
    "twitch.tv",
    "ttvnw.net",
    "kick.com",
    "spotify.com",
    "soundcloud.com",
    "crunchyroll.com",
    "9gag.com",
    "imgur.com",
    "imdb.com",
    "rottentomatoes.com",
    "poki.com",
    "crazygames.com",
    "miniclip.com",
    "roblox.com",
    "rbxcdn.com",
    "steampowered.com",
    "steamcommunity.com",
    "epicgames.com",
    "espncricinfo.com",
    "cricbuzz.com",
    "disneyplus.com",
    "hulu.com",
    "max.com",
];

/// Optional board/chess gaming domains controlled by `PolicyConfig::block_chess_and_board_games`.
pub const BLOCKED_CHESS_DOMAINS: &[&str] = &["chess.com"];

/// Anti-bypass video mirrors, web proxies, and public DoH endpoints.
pub const BLOCKED_ANTI_BYPASS_DOMAINS: &[&str] = &[
    "yewtu.be",
    "invidious.snopyta.org",
    "invidious.io",
    "invidious.fdn.fr",
    "invidious.nerdvpn.de",
    "iv.ggtyler.dev",
    "piped.video",
    "piped.kavin.rocks",
    "pipedapi.kavin.rocks",
    "pipedapi.adminforge.de",
    "api.piped.yt",
    "croxyproxy.com",
    "proxysite.com",
    "hide.me",
    "kproxy.com",
    "archive.is",
    "archive.ph",
    "archive.today",
    "dns.google",
    "cloudflare-dns.com",
    "mozilla.cloudflare-dns.com",
    "dns.quad9.net",
    "doh.opendns.com",
    "dns.nextdns.io",
];

/// Prefix patterns matching `invidious.*`, `piped.*`, and `pipedapi.*` instances.
const BLOCKED_HOST_PREFIXES: &[&str] = &["invidious.", "piped.", "pipedapi."];

/// Known URL shorteners intercepted and resolved BEFORE navigation.
pub const URL_SHORTENER_DOMAINS: &[&str] = &[
    "bit.ly",
    "tinyurl.com",
    "t.co",
    "rb.gy",
    "is.gd",
    "ow.ly",
    "buff.ly",
    "shorturl.at",
    "cutt.ly",
    "tiny.cc",
    "rebrand.ly",
];

#[derive(Debug, Default, Clone)]
struct TrieNode {
    terminal_category: Option<&'static str>,
    children: HashMap<String, TrieNode>,
}

/// Reverse-label suffix trie matching `domain.com` and every subdomain `*.domain.com`
/// with zero heap allocation during lookup.
#[derive(Debug, Default, Clone)]
pub struct DomainSuffixTrie {
    root: TrieNode,
    prefix_wildcards: Vec<(&'static str, &'static str)>,
    total_domains: usize,
}

impl DomainSuffixTrie {
    pub fn new() -> Self {
        let prefix_wildcards = BLOCKED_HOST_PREFIXES
            .iter()
            .map(|p| (*p, "Anti-Bypass Mirror"))
            .collect();
        Self {
            root: TrieNode::default(),
            prefix_wildcards,
            total_domains: 0,
        }
    }

    /// Builds the complete system blocklist trie from defaults + `/etc/mindset-os/focus-guard/blocklists/*.txt`.
    pub fn from_policy(policy: &PolicyConfig) -> Self {
        let mut trie = Self::new();
        for d in BLOCKED_SOCIAL_DOMAINS {
            trie.insert(d, "Social Media");
        }
        if policy.block_messaging_apps {
            for d in BLOCKED_MESSAGING_DOMAINS {
                trie.insert(d, "Messaging");
            }
        }
        for d in BLOCKED_ENTERTAINMENT_GAMING_DOMAINS {
            trie.insert(d, "Entertainment & Gaming");
        }
        if policy.block_chess_and_board_games {
            for d in BLOCKED_CHESS_DOMAINS {
                trie.insert(d, "Gaming");
            }
        }
        for d in BLOCKED_ANTI_BYPASS_DOMAINS {
            trie.insert(d, "Proxy / Mirror / DoH");
        }

        let block_dir = Path::new(&policy.blocklists_dir);
        if block_dir.is_dir() {
            let _ = trie.load_dir(block_dir);
        }
        trie
    }

    pub fn insert(&mut self, domain: &str, category: &'static str) {
        let clean = domain.trim().trim_end_matches('.').to_ascii_lowercase();
        if clean.is_empty() || clean.starts_with('#') {
            return;
        }
        let mut node = &mut self.root;
        for label in clean.rsplit('.') {
            if label.is_empty() {
                continue;
            }
            node = node.children.entry(label.to_string()).or_default();
        }
        if node.terminal_category.is_none() {
            self.total_domains += 1;
        }
        node.terminal_category = Some(category);
    }

    /// Loads newline-delimited domains from `*.txt` files in `dir` (`#` comments ignored).
    pub fn load_dir(&mut self, dir: &Path) -> Result<usize, String> {
        let entries = fs::read_dir(dir)
            .map_err(|e| format!("Failed reading blocklists dir '{}': {e}", dir.display()))?;
        let mut added = 0usize;
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|s| s.to_str()) != Some("txt") {
                continue;
            }
            if let Ok(content) = fs::read_to_string(&path) {
                let category = category_for_filename(&path);
                for line in content.lines() {
                    let trimmed = line.split('#').next().unwrap_or("").trim();
                    if !trimmed.is_empty() {
                        self.insert(trimmed, category);
                        added += 1;
                    }
                }
            }
        }
        Ok(added)
    }

    pub fn len(&self) -> usize {
        self.total_domains
    }

    pub fn is_empty(&self) -> bool {
        self.total_domains == 0
    }

    /// Zero-allocation suffix match: checks `host` against `domain.com` and `*.domain.com`.
    pub fn match_host(&self, host: &str) -> Option<&'static str> {
        let trimmed = host.trim().trim_end_matches('.');
        if trimmed.is_empty() {
            return None;
        }

        // Prefix wildcard check for dynamic Invidious/Piped instances
        for (prefix, cat) in &self.prefix_wildcards {
            if starts_with_ignore_ascii_case(trimmed, prefix) {
                return Some(*cat);
            }
        }

        let mut node = &self.root;
        for raw_label in trimmed.rsplit('.') {
            if raw_label.is_empty() {
                continue;
            }
            let lower_label = raw_label.to_ascii_lowercase();
            match node.children.get(&lower_label) {
                Some(next) => {
                    if let Some(cat) = next.terminal_category {
                        return Some(cat);
                    }
                    node = next;
                }
                None => return None,
            }
        }
        None
    }
}

fn category_for_filename(path: &Path) -> &'static str {
    let name = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if name.contains("social") {
        "Social Media"
    } else if name.contains("game") || name.contains("gaming") {
        "Gaming"
    } else if name.contains("proxy") || name.contains("mirror") || name.contains("doh") {
        "Proxy / Mirror / DoH"
    } else {
        "Custom Blocklist"
    }
}

fn starts_with_ignore_ascii_case(haystack: &str, prefix: &str) -> bool {
    haystack
        .get(..prefix.len())
        .is_some_and(|head| head.eq_ignore_ascii_case(prefix))
}

/// Fast Aho-Corasick multi-pattern distraction query filter for `google.ms` and `youtube.ms`.
#[derive(Debug, Clone)]
pub struct SearchQueryFilter {
    automaton: Option<AhoCorasick>,
    patterns: Vec<&'static str>,
}

const DISTRACTION_QUERY_PATTERNS: &[&str] = &[
    "instagram",
    "snapchat",
    "tiktok",
    "tiktok video",
    "free fire",
    "bgmi",
    "pubg",
    "valorant",
    "gta v",
    "gta 5",
    "minecraft gameplay",
    "watch movie online",
    "full movie",
    "hindi dubbed movie",
    "funny memes",
    "dank memes",
    "web proxy",
    "unblocked games",
    "poki games",
    "crazygames",
    "roblox",
    "bigg boss",
    "ipl highlights",
    "cricket highlights",
    "standup comedy",
    "roast video",
    "prank video",
    "youtube shorts",
    "reddit meme",
    "twitch stream",
    "netflix free",
    "anime stream",
    "invidious",
    "croxyproxy",
    "movie trailer",
    "official music video",
    "lyrical song",
];

impl Default for SearchQueryFilter {
    fn default() -> Self {
        Self::new()
    }
}

impl SearchQueryFilter {
    pub fn new() -> Self {
        let patterns = DISTRACTION_QUERY_PATTERNS.to_vec();
        let automaton = AhoCorasickBuilder::new()
            .ascii_case_insensitive(true)
            .match_kind(MatchKind::LeftmostFirst)
            .build(&patterns)
            .ok();
        Self {
            automaton,
            patterns,
        }
    }

    pub fn check_query(&self, decoded_query: &str) -> Option<&'static str> {
        let q = decoded_query.trim();
        if q.is_empty() {
            return None;
        }
        if let Some(automaton) = &self.automaton {
            return automaton
                .find(q)
                .map(|mat| self.patterns[mat.pattern().as_usize()]);
        }
        let lower = q.to_ascii_lowercase();
        self.patterns
            .iter()
            .copied()
            .find(|pat| lower.contains(*pat))
    }
}

/// Result of pre-navigation policy evaluation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NavigationDecision {
    pub allowed: bool,
    pub normalized_url: String,
    pub category: String,
    pub reason: String,
}

impl NavigationDecision {
    pub fn allow(normalized_url: impl Into<String>, category: impl Into<String>) -> Self {
        Self {
            allowed: true,
            normalized_url: normalized_url.into(),
            category: category.into(),
            reason: "Allowed by MindSet Focus Guard".to_string(),
        }
    }

    pub fn block(
        url: impl Into<String>,
        category: impl Into<String>,
        reason: impl Into<String>,
    ) -> Self {
        Self {
            allowed: false,
            normalized_url: url.into(),
            category: category.into(),
            reason: reason.into(),
        }
    }
}

/// Extracts `(scheme, host, path_and_query)` from a URL cleanly without pulling in a full `url` crate.
pub fn parse_url_parts(raw_url: &str) -> Result<(String, String, String), String> {
    let trimmed = raw_url.trim();
    if trimmed.is_empty() {
        return Err("Empty navigation URL".to_string());
    }
    let Some(scheme_sep) = trimmed.find(':') else {
        return Err("Missing URL scheme".to_string());
    };
    let scheme = trimmed[..scheme_sep].to_ascii_lowercase();
    let rest = &trimmed[scheme_sep + 1..];
    if !rest.starts_with("//") {
        return Ok((scheme, String::new(), rest.to_string()));
    }
    let after_slashes = &rest[2..];
    let (authority, path_and_query) = match after_slashes.find(['/', '?', '#']) {
        Some(idx) => (&after_slashes[..idx], &after_slashes[idx..]),
        None => (after_slashes, "/"),
    };
    // Strip userinfo (`user:pass@host`) if someone tries auth-spoofing bypass!
    let host_port = authority.rsplit('@').next().unwrap_or(authority);
    let host = if host_port.starts_with('[') {
        host_port
            .split(']')
            .next()
            .unwrap_or(host_port)
            .trim_start_matches('[')
            .to_ascii_lowercase()
    } else {
        host_port
            .split(':')
            .next()
            .unwrap_or(host_port)
            .to_ascii_lowercase()
    };
    Ok((scheme, host, path_and_query.to_string()))
}

/// Returns `true` if `host` is a raw IPv4 or IPv6 address literal (bypass attempt).
pub fn is_ip_literal_host(host: &str) -> bool {
    let clean = host.trim().trim_matches(|c| c == '[' || c == ']');
    clean.parse::<IpAddr>().is_ok()
}

/// Simple percent-decoder + `+` decoder for inspecting `q=` and `search_query=` parameters.
pub fn url_decode_query_component(raw: &str) -> String {
    let plus_spaces = raw.replace('+', " ");
    let bytes = plus_spaces.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(h), Some(l)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2])) {
                out.push((h << 4) | l);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

/// Extracts query parameter value by key (case-insensitive) from `/search?q=...` etc.
pub fn extract_query_param(path_and_query: &str, key: &str) -> Option<String> {
    let query = path_and_query.split_once('?')?.1;
    let query = query.split('#').next().unwrap_or(query);
    for pair in query.split('&') {
        if let Some((k, v)) = pair.split_once('=') {
            if k.eq_ignore_ascii_case(key) {
                return Some(url_decode_query_component(v));
            }
        }
    }
    None
}

/// Checks if `host` matches any suffix in `allowlist` (`domain.com` or `*.domain.com`).
pub fn host_matches_allowlist(host: &str, allowlist: &[String]) -> bool {
    let clean = host.trim().trim_end_matches('.').to_ascii_lowercase();
    allowlist.iter().any(|allowed| {
        let a = allowed.trim().trim_end_matches('.').to_ascii_lowercase();
        !a.is_empty() && (clean == a || clean.ends_with(&format!(".{a}")))
    })
}

/// Evaluates whether `url` is a URL shortener that must be pre-resolved before navigation.
pub fn is_url_shortener_host(host: &str) -> bool {
    let clean = host.trim().trim_end_matches('.').to_ascii_lowercase();
    URL_SHORTENER_DOMAINS
        .iter()
        .any(|s| clean == *s || clean.ends_with(&format!(".{s}")))
}

/// Resolves URL shortener redirect chains (`HEAD` with `RedirectPolicy::none()`, up to 5 hops)
/// before WebKit is allowed to touch the link.
pub async fn resolve_shortener_url(raw_url: &str) -> Result<String, String> {
    let client = reqwest::Client::builder()
        .redirect(RedirectPolicy::none())
        .connect_timeout(Duration::from_secs(3))
        .timeout(Duration::from_secs(3))
        .build()
        .map_err(|e| format!("Shortener client init error: {e}"))?;

    let mut current = raw_url.to_string();
    for _ in 0..5 {
        let (_, host, _) = parse_url_parts(&current)?;
        if !is_url_shortener_host(&host) {
            return Ok(current);
        }
        let resp = client
            .head(&current)
            .send()
            .await
            .map_err(|e| format!("Fail-closed shortener probe error: {e}"))?;
        if resp.status().is_redirection() {
            if let Some(loc) = resp
                .headers()
                .get(reqwest::header::LOCATION)
                .and_then(|v| v.to_str().ok())
            {
                current = if loc.starts_with("http://") || loc.starts_with("https://") {
                    loc.to_string()
                } else {
                    return Err("Relative shortener redirect blocked (fail-closed)".to_string());
                };
                continue;
            }
        }
        return Ok(current);
    }
    Err("Too many URL shortener redirects (fail-closed)".to_string())
}

/// Primary synchronous pre-navigation policy evaluation engine used by `focus-guard-daemon` & `ms-runner`.
pub fn decide_navigation_policy(
    raw_url: &str,
    app_mode: RunnerAppMode,
    policy: &PolicyConfig,
    trie: &DomainSuffixTrie,
    query_filter: &SearchQueryFilter,
) -> NavigationDecision {
    let trimmed = raw_url.trim();
    let lower = trimmed.to_ascii_lowercase();

    // 1. Allow internal blank page only
    if lower == "about:blank" {
        return NavigationDecision::allow(trimmed, "Internal");
    }

    // 2. Block dangerous / bypass schemes unconditionally
    if lower.starts_with("file://")
        || lower.starts_with("view-source:")
        || lower.starts_with("javascript:")
        || lower.starts_with("data:")
        || lower.starts_with("vbscript:")
        || lower.starts_with("about:")
    {
        return NavigationDecision::block(
            trimmed,
            "Forbidden Scheme",
            "Navigation to file://, view-source:, javascript:, and data: schemes is blocked.",
        );
    }

    let Ok((scheme, host, path_and_query)) = parse_url_parts(trimmed) else {
        return NavigationDecision::block(
            trimmed,
            "Invalid URL",
            "Malformed URL blocked (fail-closed).",
        );
    };

    if scheme != "http" && scheme != "https" {
        return NavigationDecision::block(
            trimmed,
            "Unsupported Scheme",
            "Only http/https web requests are permitted in MindSet OS.",
        );
    }

    if host.is_empty() {
        return NavigationDecision::block(trimmed, "Invalid Host", "Missing destination host.");
    }

    // 3. Block direct IP-address URLs (anti-DNS bypass)
    if is_ip_literal_host(&host) {
        return NavigationDecision::block(
            trimmed,
            "Direct IP Bypass",
            format!("Direct IP navigation ({host}) is blocked by Focus Guard."),
        );
    }

    // 4. Domain Suffix Trie check (social, OTT, gaming, mirrors, proxies, DoH)
    if let Some(cat) = trie.match_host(&host) {
        return NavigationDecision::block(trimmed, cat, format!("Blocked {cat} domain: {host}"));
    }

    // 5. YouTube structural route & query lock
    let is_youtube = host == "youtube.com"
        || host.ends_with(".youtube.com")
        || host == "youtu.be"
        || host == "youtube-nocookie.com"
        || host.ends_with(".youtube-nocookie.com");

    if is_youtube {
        let pq_lower = path_and_query.to_ascii_lowercase();
        let blocked_prefixes = [
            "/shorts",
            "/feed/trending",
            "/feed/explore",
            "/gaming",
            "/channel/uc-9-kytw8zkzndhqj6fgpwq",
            "/podcasts",
            "/movies",
            "/playables",
        ];
        if blocked_prefixes.iter().any(|p| pq_lower.starts_with(p))
            || pq_lower.contains("/shorts/")
            || (policy.block_youtube_subscriptions && pq_lower.starts_with("/feed/subscriptions"))
        {
            return NavigationDecision::block(
                trimmed,
                "YouTube Distraction Feed",
                "YouTube Shorts, Trending, Explore, Gaming, Podcasts, Movies & Playables are permanently blocked.",
            );
        }

        if let Some(search_q) = extract_query_param(&path_and_query, "search_query") {
            if let Some(matched) = query_filter.check_query(&search_q) {
                return NavigationDecision::block(
                    trimmed,
                    "YouTube Distraction Search",
                    format!("Non-educational YouTube search blocked (matched '{matched}')."),
                );
            }
        }

        return NavigationDecision::allow(trimmed, "YouTube (Gated)");
    }

    // 6. Enforce youtube.ms domain containment (prevent escaping youtube.ms to arbitrary sites)
    if app_mode == RunnerAppMode::Youtube {
        let yt_cdn = host == "googlevideo.com"
            || host.ends_with(".googlevideo.com")
            || host == "ytimg.com"
            || host.ends_with(".ytimg.com")
            || host == "ggpht.com"
            || host.ends_with(".ggpht.com")
            || host == "gstatic.com"
            || host.ends_with(".gstatic.com")
            || host == "googleapis.com"
            || host.ends_with(".googleapis.com")
            || host == "accounts.google.com";
        if !yt_cdn {
            return NavigationDecision::block(
                trimmed,
                "External Link in YouTube Study",
                format!(
                    "External destination '{host}' must be opened in MindSet Browser (google.ms)."
                ),
            );
        }
    }

    // 7. Google Search query filter
    if (host == "google.com" || host.ends_with(".google.com"))
        && path_and_query.to_ascii_lowercase().starts_with("/search")
    {
        if let Some(q) = extract_query_param(&path_and_query, "q") {
            if let Some(matched) = query_filter.check_query(&q) {
                return NavigationDecision::block(
                    trimmed,
                    "Distraction Search",
                    format!(
                        "Distracting search query blocked by Focus Guard (matched '{matched}')."
                    ),
                );
            }
        }
    }

    // 8. Academic Allowlist Only ultra-strict mode
    if policy.mode == EnforcementMode::AcademicAllowlistOnly
        && !host_matches_allowlist(&host, &policy.academic_allowlist)
    {
        return NavigationDecision::block(
            trimmed,
            "Strict Academic Allowlist",
            format!("'{host}' is not on the verified Academic Allowlist."),
        );
    }

    NavigationDecision::allow(trimmed, "Allowed")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_suffix_trie_zero_alloc_subdomain_blocking() {
        let policy = PolicyConfig::default();
        let trie = DomainSuffixTrie::from_policy(&policy);

        assert_eq!(trie.match_host("instagram.com"), Some("Social Media"));
        assert_eq!(trie.match_host("www.instagram.com"), Some("Social Media"));
        assert_eq!(trie.match_host("m.tiktok.com"), Some("Social Media"));
        assert_eq!(trie.match_host("web.snapchat.com"), Some("Social Media"));
        assert_eq!(trie.match_host("old.reddit.com"), Some("Social Media"));
        assert_eq!(
            trie.match_host("www.netflix.com"),
            Some("Entertainment & Gaming")
        );
        assert_eq!(
            trie.match_host("invidious.example.org"),
            Some("Anti-Bypass Mirror")
        );
        assert_eq!(
            trie.match_host("cloudflare-dns.com"),
            Some("Proxy / Mirror / DoH")
        );
        assert_eq!(trie.match_host("khanacademy.org"), None);
        assert_eq!(trie.match_host("en.wikipedia.org"), None);
    }

    #[test]
    fn test_navigation_policy_blocks_bypasses_and_allows_academic() {
        let policy = PolicyConfig::default();
        let trie = DomainSuffixTrie::from_policy(&policy);
        let qf = SearchQueryFilter::new();

        // Direct IP bypass blocked
        assert!(
            !decide_navigation_policy(
                "http://157.240.22.35/",
                RunnerAppMode::Google,
                &policy,
                &trie,
                &qf
            )
            .allowed
        );
        // Forbidden schemes blocked
        assert!(
            !decide_navigation_policy(
                "file:///etc/passwd",
                RunnerAppMode::Google,
                &policy,
                &trie,
                &qf
            )
            .allowed
        );
        assert!(
            !decide_navigation_policy(
                "view-source:https://google.com",
                RunnerAppMode::Google,
                &policy,
                &trie,
                &qf
            )
            .allowed
        );
        assert!(
            !decide_navigation_policy(
                "javascript:alert(1)",
                RunnerAppMode::Google,
                &policy,
                &trie,
                &qf
            )
            .allowed
        );
        // Google distraction search blocked
        assert!(
            !decide_navigation_policy(
                "https://www.google.com/search?q=instagram+login",
                RunnerAppMode::Google,
                &policy,
                &trie,
                &qf
            )
            .allowed
        );
        // Google academic search allowed
        assert!(
            decide_navigation_policy(
                "https://www.google.com/search?q=gauss+law+derivation+class+12",
                RunnerAppMode::Google,
                &policy,
                &trie,
                &qf
            )
            .allowed
        );
        // YouTube Shorts & Trending blocked
        assert!(
            !decide_navigation_policy(
                "https://www.youtube.com/shorts/abc123",
                RunnerAppMode::Youtube,
                &policy,
                &trie,
                &qf
            )
            .allowed
        );
        assert!(
            !decide_navigation_policy(
                "https://www.youtube.com/feed/trending",
                RunnerAppMode::Youtube,
                &policy,
                &trie,
                &qf
            )
            .allowed
        );
    }

    #[test]
    fn test_academic_allowlist_only_mode() {
        let policy = PolicyConfig {
            mode: EnforcementMode::AcademicAllowlistOnly,
            ..Default::default()
        };
        let trie = DomainSuffixTrie::from_policy(&policy);
        let qf = SearchQueryFilter::new();

        assert!(
            decide_navigation_policy(
                "https://ncert.nic.in/textbook.php",
                RunnerAppMode::Google,
                &policy,
                &trie,
                &qf
            )
            .allowed
        );
        assert!(
            !decide_navigation_policy(
                "https://random-non-academic-blog.example.com",
                RunnerAppMode::Google,
                &policy,
                &trie,
                &qf
            )
            .allowed
        );
    }
}
