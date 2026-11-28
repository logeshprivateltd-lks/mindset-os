//! MindSet OS Focus Guard — WebKitGTK 4.1 Content Filter JSON, DocumentStart Scripts,
//! YouTube SPA MutationObserver & Pre-Playback Pause Gate, and Focus Shield HTML Pages.
//! Copyright (c) 2026 LKS PVT LTD. All rights reserved.

/// Builds a WebKitGTK `WebKitUserContentFilter` JSON array blocking third-party
/// social/entertainment/proxy requests, embedded iframes, and YouTube Shorts/Ads.
pub fn build_webkit_content_filter_json(extra_blocked_domains: &[String]) -> String {
    let mut rules: Vec<serde_json::Value> = Vec::new();

    // 1. Block YouTube Shorts, Trending, Explore, Gaming, Playables & Ad Endpoints
    let url_patterns = [
        "^https?://([^/]+\\.)?youtube\\.com/shorts(/|\\?|$)",
        "^https?://([^/]+\\.)?youtu\\.be/shorts(/|\\?|$)",
        "^https?://([^/]+\\.)?youtube\\.com/feed/(trending|explore)",
        "^https?://([^/]+\\.)?youtube\\.com/(gaming|podcasts|movies|playables)(/|\\?|$)",
        "^https?://([^/]+\\.)?youtube\\.com/channel/UC-9-kyTW8ZkZNDHQJ6FgpwQ",
        "^https?://([^/]+\\.)?doubleclick\\.net/",
        "^https?://([^/]+\\.)?googlesyndication\\.com/",
        "^https?://([^/]+\\.)?googleadservices\\.com/",
    ];
    for pat in url_patterns {
        rules.push(serde_json::json!({
            "trigger": { "url-filter": pat },
            "action": { "type": "block" }
        }));
    }

    // 2. Block all configured social, entertainment, gaming, mirror & proxy domains
    let mut all_domains: Vec<String> = [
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
        "facebook.com",
        "fbcdn.net",
        "threads.net",
        "pinterest.com",
        "tumblr.com",
        "discord.com",
        "discordapp.com",
        "netflix.com",
        "primevideo.com",
        "hotstar.com",
        "jiocinema.com",
        "sonyliv.com",
        "zee5.com",
        "twitch.tv",
        "kick.com",
        "spotify.com",
        "crunchyroll.com",
        "9gag.com",
        "imgur.com",
        "poki.com",
        "crazygames.com",
        "roblox.com",
        "steampowered.com",
        "epicgames.com",
        "yewtu.be",
        "piped.video",
        "croxyproxy.com",
        "proxysite.com",
        "kproxy.com",
        "hide.me",
    ]
    .iter()
    .map(|s| (*s).to_string())
    .collect();
    for d in extra_blocked_domains {
        let s = d.trim();
        if !s.is_empty() && !all_domains.iter().any(|existing| existing == s) {
            all_domains.push(s.to_string());
        }
    }

    for dom in all_domains {
        let escaped = dom.replace('.', "\\.");
        rules.push(serde_json::json!({
            "trigger": {
                "url-filter": format!("^https?://([^/]+\\.)?{escaped}(/|:|\\?|$)")
            },
            "action": { "type": "block" }
        }));
    }

    serde_json::to_string(&rules).unwrap_or_else(|_| "[]".to_string())
}

/// Hardened `DocumentStart` script for `google.ms` (strips Discover, trending, shopping,
/// and distracting embedded iframes, and disables Ctrl+Shift+I/F12 inspection in-page).
pub const GOOGLE_DOCUMENT_START_JS: &str = r#"
(function() {
  'use strict';

  // Block DevTools / view-source keybindings inside WebView DOM as defense-in-depth
  window.addEventListener('keydown', function(e) {
    const k = (e.key || '').toLowerCase();
    if (
      e.key === 'F12' ||
      (e.ctrlKey && e.shiftKey && (k === 'i' || k === 'j' || k === 'c')) ||
      (e.ctrlKey && k === 'u')
    ) {
      e.preventDefault();
      e.stopPropagation();
      return false;
    }
  }, true);

  // Strip Google Discover feed, trending search dropdowns, shopping carousels & social embeds
  const style = document.createElement('style');
  style.id = 'mindset-google-lockdown';
  style.textContent = `
    #discover, .discover-container, [aria-label="Trending searches"],
    .uuo9Ne, .g-scrolling-carousel, [data-async-type="trending"],
    iframe[src*="instagram.com"], iframe[src*="tiktok.com"],
    iframe[src*="twitter.com"], iframe[src*="x.com"],
    iframe[src*="twitch.tv"], iframe[src*="facebook.com"],
    iframe[src*="reddit.com"] {
      display: none !important;
      visibility: hidden !important;
      height: 0 !important;
      pointer-events: none !important;
    }
  `;
  (document.head || document.documentElement).appendChild(style);

  function scrubDistractingEmbeds() {
    const blockedHosts = [
      'instagram.com', 'tiktok.com', 'twitter.com', 'x.com',
      'facebook.com', 'twitch.tv', 'reddit.com', 'discord.com'
    ];
    document.querySelectorAll('iframe').forEach((frame) => {
      const src = (frame.getAttribute('src') || '').toLowerCase();
      if (blockedHosts.some((h) => src.includes(h))) {
        frame.remove();
      }
    });
  }

  const obs = new MutationObserver(scrubDistractingEmbeds);
  obs.observe(document.documentElement, { childList: true, subtree: true });
})();
"#;

/// Hardened Stage A + Stage B `DocumentStart` script for `youtube.ms`:
/// - Continuous `MutationObserver` hiding Home feed, `#related`, `#comments`, Shorts shelves,
///   end-screen cards, notification bell, and disabling Autoplay.
/// - Clean MindSet Study Search landing overlay on Home route.
/// - Hooks SPA transitions (`yt-navigate-start`, `yt-navigate-finish`, `yt-page-data-updated`,
///   `history.pushState`, `history.replaceState`).
/// - Immediately pauses/mutes `<video>` on `/watch?v=` until `focus-guard-daemon` approves.
pub const YOUTUBE_DOCUMENT_START_JS: &str = r#"
(function() {
  'use strict';

  // Block inspection key shortcuts inside DOM
  window.addEventListener('keydown', function(e) {
    const k = (e.key || '').toLowerCase();
    if (
      e.key === 'F12' ||
      (e.ctrlKey && e.shiftKey && (k === 'i' || k === 'j' || k === 'c')) ||
      (e.ctrlKey && k === 'u')
    ) {
      e.preventDefault();
      e.stopPropagation();
      return false;
    }
  }, true);

  // Stage A: Structural Zero-Discovery CSS Lockdown
  const style = document.createElement('style');
  style.id = 'mindset-yt-lockdown';
  style.textContent = `
    ytd-browse[page-subtype="home"] #contents,
    ytd-browse[page-subtype="home"] ytd-rich-grid-renderer,
    #related,
    #secondary,
    ytd-watch-next-secondary-results-renderer,
    #comments,
    ytd-comments,
    ytd-reel-shelf-renderer,
    grid-shelf-view-model,
    ytd-rich-shelf-renderer[is-shorts],
    ytd-notification-topbar-button-renderer,
    .ytp-ce-element,
    .ytp-endscreen-content,
    .ytp-suggestion-set,
    a[title="Shorts"],
    ytd-mini-guide-entry-renderer[aria-label="Shorts"],
    ytd-guide-entry-renderer:has(a[href*="/shorts"]),
    ytd-ad-slot-renderer,
    .video-ads {
      display: none !important;
      visibility: hidden !important;
      opacity: 0 !important;
      pointer-events: none !important;
      height: 0 !important;
      overflow: hidden !important;
    }
  `;
  (document.head || document.documentElement).appendChild(style);

  let approvedVideoIds = new Set();
  let blockedVideoIds = new Set();
  let lastSubmittedKey = '';

  function postToRunner(payload) {
    try {
      const msg = JSON.stringify(payload);
      if (window.ipc && typeof window.ipc.postMessage === 'function') {
        window.ipc.postMessage(msg);
      } else if (window.webkit && window.webkit.messageHandlers && window.webkit.messageHandlers.ipc) {
        window.webkit.messageHandlers.ipc.postMessage(msg);
      }
    } catch (_) {}
  }

  function currentVideoId() {
    try {
      const u = new URL(window.location.href);
      if (u.pathname === '/watch') {
        return u.searchParams.get('v') || '';
      }
    } catch (_) {}
    return '';
  }

  function showGateOverlay(titleText, subtitleText, isBlocked) {
    let overlay = document.getElementById('mindset-yt-gate-overlay');
    if (!overlay) {
      overlay = document.createElement('div');
      overlay.id = 'mindset-yt-gate-overlay';
      (document.body || document.documentElement).appendChild(overlay);
    }
    const accent = isBlocked ? '#F87171' : '#38BDF8';
    overlay.setAttribute('style', [
      'position: fixed',
      'inset: 0',
      'z-index: 2147483646',
      'background: rgba(8, 12, 22, 0.94)',
      'backdrop-filter: blur(18px)',
      'display: flex',
      'flex-direction: column',
      'align-items: center',
      'justify-content: center',
      'color: #F1F5F9',
      'font-family: Inter, system-ui, -apple-system, sans-serif',
      'text-align: center',
      'padding: 32px'
    ].join('; '));
    overlay.innerHTML =
      '<div style="max-width:480px;padding:28px 32px;border-radius:20px;background:rgba(17,24,39,0.88);border:1px solid rgba(148,163,184,0.22);box-shadow:0 20px 50px rgba(0,0,0,0.6);">' +
        '<div style="font-size:12px;letter-spacing:0.12em;text-transform:uppercase;color:' + accent + ';font-weight:700;margin-bottom:10px;">MindSet Focus Guard</div>' +
        '<div id="ms-gate-title" style="font-size:20px;font-weight:600;margin-bottom:8px;"></div>' +
        '<div id="ms-gate-sub" style="font-size:13.5px;color:#94A3B8;line-height:1.5;"></div>' +
      '</div>';
    const tEl = document.getElementById('ms-gate-title');
    const sEl = document.getElementById('ms-gate-sub');
    if (tEl) tEl.textContent = titleText;
    if (sEl) sEl.textContent = subtitleText;
  }

  function removeGateOverlay() {
    const ov = document.getElementById('mindset-yt-gate-overlay');
    if (ov) ov.remove();
  }

  function injectHomeStudyLanding() {
    const isHome = window.location.pathname === '/' || window.location.pathname === '';
    let landing = document.getElementById('mindset-yt-home-landing');
    if (!isHome) {
      if (landing) landing.remove();
      return;
    }
    if (landing) return;
    landing = document.createElement('div');
    landing.id = 'mindset-yt-home-landing';
    landing.setAttribute('style', [
      'position: fixed',
      'top: 64px',
      'left: 0',
      'right: 0',
      'bottom: 0',
      'z-index: 9000',
      'background: #070B14',
      'display: flex',
      'flex-direction: column',
      'align-items: center',
      'justify-content: center',
      'padding: 24px',
      'font-family: Inter, system-ui, sans-serif',
      'color: #F8FAFC'
    ].join('; '));
    landing.innerHTML =
      '<div style="max-width:560px;width:100%;text-align:center;background:rgba(15,23,42,0.85);border:1px solid rgba(56,189,248,0.22);border-radius:22px;padding:34px 28px;">' +
        '<div style="font-size:11px;letter-spacing:0.14em;text-transform:uppercase;color:#38BDF8;font-weight:700;margin-bottom:10px;">Zero-Discovery Study Mode</div>' +
        '<h1 style="font-size:24px;margin:0 0 10px 0;font-weight:700;">What concept are you mastering right now?</h1>' +
        '<p style="font-size:13.5px;color:#94A3B8;margin:0 0 20px 0;">Home feed, Shorts, recommendations, and comments are locked. Search directly for lectures, derivations, or tutorials.</p>' +
        '<form id="ms-yt-search-form" style="display:flex;gap:8px;">' +
          '<input id="ms-yt-search-input" type="text" placeholder="e.g. Gauss law derivation, Calculus integration, Rust traits..." style="flex:1;padding:12px 14px;border-radius:12px;border:1px solid rgba(148,163,184,0.3);background:#0F172A;color:#F8FAFC;font-size:14px;outline:none;" />' +
          '<button type="submit" style="padding:12px 18px;border-radius:12px;border:none;background:#0284C7;color:#FFFFFF;font-weight:600;cursor:pointer;">Search</button>' +
        '</form>' +
      '</div>';
    (document.body || document.documentElement).appendChild(landing);
    const form = document.getElementById('ms-yt-search-form');
    if (form) {
      form.addEventListener('submit', function(ev) {
        ev.preventDefault();
        const inp = document.getElementById('ms-yt-search-input');
        const q = inp ? inp.value.trim() : '';
        if (q.length > 0) {
          window.location.assign('https://www.youtube.com/results?search_query=' + encodeURIComponent(q));
        }
      });
    }
  }

  function scrubDomAndShorts() {
    // Strip any Shorts result cards dynamically
    document.querySelectorAll('ytd-video-renderer, ytd-rich-item-renderer').forEach((el) => {
      if (el.querySelector('a[href*="/shorts/"]')) {
        el.remove();
      }
    });
    // Force Autoplay OFF
    const autoplayBtn = document.querySelector('.ytp-autonav-toggle-button[aria-checked="true"]');
    if (autoplayBtn) {
      autoplayBtn.click();
    }
    injectHomeStudyLanding();
    enforcePlaybackLockIfUnverified();
  }

  function enforcePlaybackLockIfUnverified() {
    const vid = currentVideoId();
    if (!vid) return;
    if (approvedVideoIds.has(vid)) return;

    document.querySelectorAll('video').forEach((v) => {
      if (!v.paused) {
        v.pause();
      }
      v.muted = true;
      if (blockedVideoIds.has(vid)) {
        v.removeAttribute('src');
        try { v.load(); } catch (_) {}
      }
      if (!v.__msPlayGuarded) {
        v.__msPlayGuarded = true;
        v.addEventListener('play', function() {
          const cur = currentVideoId();
          if (cur && !approvedVideoIds.has(cur)) {
            v.pause();
            v.muted = true;
          }
        }, true);
      }
    });
  }

  function extractMetadata(vid) {
    const pr = window.ytInitialPlayerResponse || {};
    const vd = pr.videoDetails || {};
    const mf = (pr.microformat && pr.microformat.playerMicroformatRenderer) || {};
    const title =
      vd.title ||
      (document.querySelector('meta[name="title"]') || {}).content ||
      document.title.replace(/\s*-\s*YouTube$/i, '').trim();
    const channelId = vd.channelId || mf.externalChannelId || '';
    const channelName = vd.author || mf.ownerChannelName || '';
    const category = mf.category || '';
    const lengthSeconds = parseInt(vd.lengthSeconds || mf.lengthSeconds || '0', 10) || 0;
    const keywords = Array.isArray(vd.keywords) ? vd.keywords : [];
    const shortDescription = String(vd.shortDescription || '').slice(0, 400);
    const isLive = Boolean(vd.isLiveContent || vd.isLive);

    return {
      video_id: vid,
      title: String(title || ''),
      channel_id: String(channelId),
      channel_name: String(channelName),
      category: String(category),
      length_seconds: lengthSeconds,
      keywords: keywords.map(String),
      short_description: shortDescription,
      is_live: isLive
    };
  }

  function triggerWatchGate() {
    // Hard redirect away from /shorts/
    if (window.location.pathname.startsWith('/shorts/')) {
      postToRunner({ kind: 'blocked_route', url: window.location.href, reason: 'YouTube Shorts are permanently blocked' });
      window.location.replace('https://www.youtube.com/');
      return;
    }

    const vid = currentVideoId();
    if (!vid) {
      removeGateOverlay();
      return;
    }

    if (blockedVideoIds.has(vid)) {
      enforcePlaybackLockIfUnverified();
      showGateOverlay('Blocked by MindSet Focus Guard', 'Entertainment / non-educational video cannot be played.', true);
      return;
    }
    if (approvedVideoIds.has(vid)) {
      removeGateOverlay();
      return;
    }

    enforcePlaybackLockIfUnverified();
    showGateOverlay('Focus Guard: Verifying Educational Value...', 'Checking channel credentials and academic topic before playback.', false);

    // Wait briefly if ytInitialPlayerResponse hasn't hydrated yet on SPA navigation
    const attemptSubmit = (tries) => {
      const meta = extractMetadata(vid);
      if ((!meta.title || meta.title === 'YouTube') && tries < 12) {
        setTimeout(() => attemptSubmit(tries + 1), 120);
        return;
      }
      const key = vid + '|' + meta.title + '|' + meta.channel_id;
      if (key === lastSubmittedKey) return;
      lastSubmittedKey = key;
      postToRunner({ kind: 'youtube_metadata', metadata: meta });
    };
    attemptSubmit(0);
  }

  // Called by ms-runner once focus-guard-daemon returns ALLOW or BLOCK
  window.__mindsetApplyVerdict = function(verdict) {
    if (!verdict || !verdict.video_id) return;
    const vid = verdict.video_id;
    if (verdict.allowed) {
      approvedVideoIds.add(vid);
      blockedVideoIds.delete(vid);
      if (currentVideoId() === vid) {
        removeGateOverlay();
        document.querySelectorAll('video').forEach((v) => {
          v.muted = false;
        });
      }
    } else {
      blockedVideoIds.add(vid);
      approvedVideoIds.delete(vid);
      if (currentVideoId() === vid) {
        enforcePlaybackLockIfUnverified();
        showGateOverlay('Video Blocked by Focus Guard', verdict.reason || 'Non-educational content blocked (strict mode).', true);
      }
    }
  };

  // Hook SPA navigation transitions
  window.addEventListener('yt-navigate-start', () => { lastSubmittedKey = ''; triggerWatchGate(); }, true);
  window.addEventListener('yt-navigate-finish', () => { scrubDomAndShorts(); triggerWatchGate(); }, true);
  window.addEventListener('yt-page-data-updated', () => { scrubDomAndShorts(); triggerWatchGate(); }, true);

  const origPush = history.pushState;
  history.pushState = function() {
    const ret = origPush.apply(this, arguments);
    setTimeout(() => { scrubDomAndShorts(); triggerWatchGate(); }, 40);
    return ret;
  };
  const origReplace = history.replaceState;
  history.replaceState = function() {
    const ret = origReplace.apply(this, arguments);
    setTimeout(() => { scrubDomAndShorts(); triggerWatchGate(); }, 40);
    return ret;
  };

  const obs = new MutationObserver(scrubDomAndShorts);
  obs.observe(document.documentElement, { childList: true, subtree: true });

  if (document.readyState === 'loading') {
    document.addEventListener('DOMContentLoaded', () => { scrubDomAndShorts(); triggerWatchGate(); });
  } else {
    scrubDomAndShorts();
    triggerWatchGate();
  }
})();
"#;

/// Escapes HTML special characters safely to prevent XSS in Focus Shield pages.
fn escape_html(input: &str) -> String {
    input
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

/// Renders the calm, zero-shame MindSet Focus Shield HTML block page.
pub fn focus_shield_html(target: &str, reason: &str, mode_label: &str) -> String {
    let safe_target = escape_html(target);
    let safe_reason = escape_html(reason);
    let safe_mode = escape_html(mode_label);
    format!(
        r#"<!DOCTYPE html>
<html lang="en">
<head>
  <meta charset="utf-8" />
  <title>MindSet Focus Shield</title>
  <style>
    body {{
      margin: 0; min-height: 100vh; display: flex; align-items: center; justify-content: center;
      background: radial-gradient(circle at top, #131c31 0%, #070b14 70%);
      color: #f1f5f9; font-family: Inter, system-ui, -apple-system, sans-serif;
    }}
    .card {{
      max-width: 520px; width: 90%; padding: 34px 32px; border-radius: 22px;
      background: rgba(15, 23, 42, 0.88);
      border: 1px solid rgba(56, 189, 248, 0.25);
      box-shadow: 0 24px 60px rgba(0, 0, 0, 0.55);
    }}
    .badge {{
      display: inline-block; padding: 4px 12px; border-radius: 999px;
      background: rgba(248, 113, 113, 0.14); color: #fca5a5;
      border: 1px solid rgba(248, 113, 113, 0.35);
      font-size: 11px; font-weight: 700; letter-spacing: 0.08em; text-transform: uppercase;
    }}
    h1 {{ font-size: 22px; margin: 14px 0 8px; }}
    p {{ color: #94a3b8; font-size: 14px; line-height: 1.55; margin: 0 0 14px; }}
    .meta {{
      background: rgba(2, 6, 23, 0.6); border: 1px solid rgba(148, 163, 184, 0.18);
      border-radius: 12px; padding: 12px 14px; font-size: 12.5px; color: #cbd5e1;
      word-break: break-all; margin-bottom: 18px;
    }}
    .actions {{ display: flex; gap: 10px; }}
    a.btn {{
      text-decoration: none; padding: 10px 16px; border-radius: 10px; font-size: 13px;
      font-weight: 600; background: #0284c7; color: #fff;
    }}
    a.sec {{
      text-decoration: none; padding: 10px 16px; border-radius: 10px; font-size: 13px;
      font-weight: 600; background: rgba(148, 163, 184, 0.14); color: #e2e8f0;
    }}
  </style>
</head>
<body>
  <div class="card">
    <span class="badge">Focus Shield Active • {safe_mode}</span>
    <h1>Protected for Deep Focus</h1>
    <p>{safe_reason}</p>
    <div class="meta"><strong>Blocked Target:</strong> {safe_target}</div>
    <div class="actions">
      <a class="btn" href="https://www.google.com">Return to Study Search</a>
      <a class="sec" href="https://ncert.nic.in/textbook.php">Open NCERT</a>
    </div>
  </div>
</body>
</html>"#
    )
}

/// Fail-closed locked screen shown immediately if `focus-guard-daemon` heartbeat stops.
pub fn daemon_offline_html() -> &'static str {
    r#"<!DOCTYPE html>
<html lang="en">
<head>
  <meta charset="utf-8" />
  <title>Focus Guard Daemon Offline</title>
  <style>
    body {
      margin: 0; min-height: 100vh; display: flex; align-items: center; justify-content: center;
      background: #070b14; color: #f8fafc; font-family: Inter, system-ui, sans-serif;
    }
    .panel {
      max-width: 460px; padding: 32px; border-radius: 20px; text-align: center;
      background: rgba(30, 41, 59, 0.85); border: 1px solid rgba(248, 113, 113, 0.45);
    }
    h1 { font-size: 20px; color: #fca5a5; margin: 0 0 10px; }
    p { font-size: 13.5px; color: #cbd5e1; line-height: 1.5; margin: 0; }
  </style>
</head>
<body>
  <div class="panel">
    <h1>Focus Guard Daemon Offline — Browsing Paused</h1>
    <p>MindSet OS operates fail-closed. Network navigation and video playback remain locked until <code>mindset-focus-guard.service</code> responds on its heartbeat socket.</p>
  </div>
</body>
</html>"#
}
