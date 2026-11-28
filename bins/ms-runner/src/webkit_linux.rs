//! MindSet OS Hardened WebKitGTK 4.1 Browser Engine (`google.ms` / `youtube.ms`)
//!
//! Enforces:
//! - Disabled developer extras, stdout console logs, and local file URL escapes
//! - Native compiled `WebKitUserContentFilter` rules
//! - Stripped context menus (`Inspect Element`, `View Source`, `Open in New Window`, unsafe downloads)
//! - Blocked inspection shortcuts (`F12`, `Ctrl+Shift+I/J/C`, `Ctrl+U`)
//! - Pre-navigation synchronous IPC (`DecidePolicy`) with URL shortener resolution
//! - `youtube.ms` pre-playback `<video>` pause gate & 4-stage AI classification via `window.ipc`
//! - 3-second fail-closed heartbeat lock screen if `focus-guard-daemon` goes offline
//!
//! Copyright (c) 2026 LKS PVT LTD. All rights reserved.

use std::cell::{Cell, RefCell};
use std::ffi::CString;
use std::rc::Rc;

use gdk::ModifierType;
use gio::prelude::*;
use glib::translate::ToGlibPtr;
use gtk::prelude::*;
use tracing::{error, info, warn};
use webkit2gtk::{ContextMenuAction, ContextMenuExt, ContextMenuItemExt, SettingsExt, WebViewExt};
use wry::{NewWindowResponse, WebView, WebViewBuilder, WebViewBuilderExtUnix, WebViewExtUnix};

use focus_guard_core::{
    build_webkit_content_filter_json, daemon_offline_html, send_ipc_unix_blocking, RunnerAppMode,
    GOOGLE_DOCUMENT_START_JS, YOUTUBE_DOCUMENT_START_JS,
};

use crate::core_logic::{
    check_daemon_heartbeat, classify_youtube_with, default_home_url, default_study_vault_dir,
    evaluate_navigation_ipc, format_verdict_callback_js, is_blocked_inspector_shortcut,
    sanitize_study_download_target, shield_html_for_decision, RunnerConfig, WebBridgeMessage,
    HEARTBEAT_INTERVAL_SECS, YOUTUBE_CLASSIFY_TIMEOUT,
};

pub fn run_webkit_runner(config: RunnerConfig) -> i32 {
    let vm_marker = [
        "/sys/class/dmi/id/product_name",
        "/sys/class/dmi/id/sys_vendor",
        "/sys/class/dmi/id/board_vendor",
    ]
    .iter()
    .filter_map(|p| std::fs::read_to_string(p).ok())
    .chain(std::env::var("WGPU_ADAPTER_NAME").ok())
    .chain(std::env::var("LIBGL_ALWAYS_SOFTWARE").ok())
    .any(|v| {
        let l = v.trim().to_ascii_lowercase();
        matches!(l.as_str(), "1" | "true" | "yes")
            || l.contains("virtualbox")
            || l.contains("vmware")
            || l.contains("qemu")
            || l.contains("llvmpipe")
    });

    if config.disable_gpu || vm_marker {
        if std::env::var_os("WEBKIT_DISABLE_COMPOSITING_MODE").is_none() {
            std::env::set_var("WEBKIT_DISABLE_COMPOSITING_MODE", "1");
        }
        if std::env::var_os("WEBKIT_DISABLE_DMABUF_RENDERER").is_none() {
            std::env::set_var("WEBKIT_DISABLE_DMABUF_RENDERER", "1");
        }
    }

    if let Err(e) = gtk::init() {
        error!("GTK initialization failed: {e}");
        return 1;
    }

    let app_id = match config.app_mode {
        RunnerAppMode::Google => "com.mindsetos.msrunner.google",
        RunnerAppMode::Youtube => "com.mindsetos.msrunner.youtube",
    };

    let app = gtk::Application::builder()
        .application_id(app_id)
        .flags(gio::ApplicationFlags::NON_UNIQUE)
        .build();

    let cfg = config.clone();
    app.connect_activate(move |gtk_app| {
        build_runner_window(gtk_app, cfg.clone());
    });

    app.run_with_args::<String>(&[]).into()
}

fn build_runner_window(gtk_app: &gtk::Application, config: RunnerConfig) {
    let window = gtk::ApplicationWindow::builder()
        .application(gtk_app)
        .title(config.window_title())
        .default_width(1240)
        .default_height(820)
        .build();

    let root_box = gtk::Box::new(gtk::Orientation::Vertical, 0);

    // Compact Focus Guard Status Header Bar
    let top_bar = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    top_bar.set_margin_start(10);
    top_bar.set_margin_end(10);
    top_bar.set_margin_top(6);
    top_bar.set_margin_bottom(6);

    let back_btn = gtk::Button::with_label("← Back");
    let home_btn = gtk::Button::with_label("⌂ Study Home");
    let status_label = gtk::Label::new(Some("🛡️ Focus Guard Verifying..."));
    status_label.set_xalign(1.0);
    status_label.set_hexpand(true);

    top_bar.pack_start(&back_btn, false, false, 0);
    top_bar.pack_start(&home_btn, false, false, 0);
    top_bar.pack_end(&status_label, true, true, 0);

    let web_container = gtk::Box::new(gtk::Orientation::Vertical, 0);
    root_box.pack_start(&top_bar, false, false, 0);
    root_box.pack_start(&web_container, true, true, 0);
    window.add(&root_box);

    let webview_slot: Rc<RefCell<Option<WebView>>> = Rc::new(RefCell::new(None));
    let daemon_locked = Rc::new(Cell::new(false));
    let active_mode_label = Rc::new(RefCell::new("strict_blacklist".to_string()));

    // Verify initial daemon state and pre-check initial URL (fail-closed)
    match check_daemon_heartbeat(&config.socket_path) {
        Ok(badge) => {
            status_label.set_text(&format!("🛡️ Focus Guard Active • {badge}"));
            *active_mode_label.borrow_mut() = badge;
        }
        Err(err) => {
            warn!("Focus Guard Daemon offline on startup: {err}");
            daemon_locked.set(true);
            status_label.set_text("🔒 Focus Guard Daemon Offline • Browsing Locked");
        }
    }

    let initial_decision =
        evaluate_navigation_ipc(&config.initial_url, config.app_mode, &config.socket_path);
    let initial_is_allowed = !daemon_locked.get() && initial_decision.allowed;
    let doc_start_js = match config.app_mode {
        RunnerAppMode::Google => GOOGLE_DOCUMENT_START_JS,
        RunnerAppMode::Youtube => YOUTUBE_DOCUMENT_START_JS,
    };

    // Build hardened wry WebView inside GTK container
    let nav_slot = Rc::clone(&webview_slot);
    let nav_sock = config.socket_path.clone();
    let nav_mode = config.app_mode;
    let nav_mode_label = Rc::clone(&active_mode_label);

    let popup_slot = Rc::clone(&webview_slot);
    let popup_sock = config.socket_path.clone();
    let popup_mode = config.app_mode;
    let popup_mode_label = Rc::clone(&active_mode_label);

    let ipc_slot = Rc::clone(&webview_slot);
    let ipc_sock = config.socket_path.clone();
    let ipc_mode = config.app_mode;
    let ipc_status_label = status_label.clone();

    let vault_dir = default_study_vault_dir();

    let mut builder = WebViewBuilder::new()
        .with_devtools(false)
        .with_initialization_script(doc_start_js)
        .with_navigation_handler(move |url| {
            if url.eq_ignore_ascii_case("about:blank") {
                return true;
            }
            let decision = evaluate_navigation_ipc(&url, nav_mode, &nav_sock);
            if !decision.allowed {
                let mode_str = nav_mode_label.borrow().clone();
                let html = shield_html_for_decision(&decision, &mode_str);
                let slot = Rc::clone(&nav_slot);
                glib::idle_add_local_once(move || {
                    if let Some(wv) = slot.borrow().as_ref() {
                        let _ = wv.load_html(&html);
                    }
                });
                return false;
            }
            if decision.normalized_url != url {
                let target = decision.normalized_url;
                let slot = Rc::clone(&nav_slot);
                glib::idle_add_local_once(move || {
                    if let Some(wv) = slot.borrow().as_ref() {
                        let _ = wv.load_url(&target);
                    }
                });
                return false;
            }
            true
        })
        .with_new_window_req_handler(move |url, _features| {
            let decision = evaluate_navigation_ipc(&url, popup_mode, &popup_sock);
            let slot = Rc::clone(&popup_slot);
            if decision.allowed {
                let target = decision.normalized_url;
                glib::idle_add_local_once(move || {
                    if let Some(wv) = slot.borrow().as_ref() {
                        let _ = wv.load_url(&target);
                    }
                });
            } else {
                let html = shield_html_for_decision(&decision, &popup_mode_label.borrow());
                glib::idle_add_local_once(move || {
                    if let Some(wv) = slot.borrow().as_ref() {
                        let _ = wv.load_html(&html);
                    }
                });
            }
            NewWindowResponse::Deny
        })
        .with_download_started_handler(move |url, suggested_path| {
            let Some(safe_target) =
                sanitize_study_download_target(&url, suggested_path, &vault_dir)
            else {
                warn!(url = %url, "Blocked unsafe file download outside StudyVault whitelist");
                return false;
            };
            if let Some(parent) = safe_target.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            *suggested_path = safe_target;
            true
        })
        .with_ipc_handler(move |req| {
            let Ok(msg) = serde_json::from_str::<WebBridgeMessage>(req.body()) else {
                return;
            };
            match msg {
                WebBridgeMessage::FocusShieldAction { action } => {
                    let slot = Rc::clone(&ipc_slot);
                    glib::idle_add_local_once(move || {
                        if let Some(wv) = slot.borrow().as_ref() {
                            if action == "reload" {
                                let _ = wv.reload();
                            } else {
                                let _ = wv.load_url(default_home_url(ipc_mode));
                            }
                        }
                    });
                }
                other @ WebBridgeMessage::YoutubeMetadata { .. } => {
                    let Some(meta) = other.into_youtube_metadata() else {
                        return;
                    };
                    let sock = ipc_sock.clone();
                    let slot = Rc::clone(&ipc_slot);
                    let lbl = ipc_status_label.clone();

                    // Dispatch blocking Unix socket / Ollama classification off the GTK main thread
                    let (tx, rx) = std::sync::mpsc::channel();
                    std::thread::spawn(move || {
                        let verdict = classify_youtube_with(meta, |ipc_req| {
                            send_ipc_unix_blocking(&sock, ipc_req, YOUTUBE_CLASSIFY_TIMEOUT)
                        });
                        let _ = tx.send(verdict);
                    });

                    glib::timeout_add_local(std::time::Duration::from_millis(40), move || match rx
                        .try_recv()
                    {
                        Ok(verdict) => {
                            if verdict.allowed {
                                let cat = if verdict.category.is_empty() {
                                    "Academic"
                                } else {
                                    &verdict.category
                                };
                                lbl.set_text(&format!("✅ Verified Educational • {cat}"));
                            } else {
                                lbl.set_text(&format!("🚫 Blocked • {}", verdict.reason));
                            }
                            let script = format_verdict_callback_js(&verdict);
                            if let Some(wv) = slot.borrow().as_ref() {
                                let _ = wv.evaluate_script(&script);
                            }
                            glib::ControlFlow::Break
                        }
                        Err(std::sync::mpsc::TryRecvError::Empty) => glib::ControlFlow::Continue,
                        Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                            glib::ControlFlow::Break
                        }
                    });
                }
            }
        });

    if initial_is_allowed {
        builder = builder.with_url(initial_decision.normalized_url);
    } else {
        let initial_html = if daemon_locked.get() {
            daemon_offline_html().to_string()
        } else {
            shield_html_for_decision(&initial_decision, &active_mode_label.borrow())
        };
        builder = builder.with_html(initial_html);
    }

    match builder.build_gtk(&web_container) {
        Ok(wv) => {
            let native_wk = wv.webview();
            apply_webkit_security_hardening(&native_wk, config.app_mode);
            install_native_content_filter(&native_wk);
            *webview_slot.borrow_mut() = Some(wv);
        }
        Err(e) => {
            error!("Failed creating WebKitGTK WebView: {e}");
        }
    }

    // Back & Home button actions
    let back_slot = Rc::clone(&webview_slot);
    back_btn.connect_clicked(move |_| {
        if let Some(wv) = back_slot.borrow().as_ref() {
            let wk = wv.webview();
            if wk.can_go_back() {
                wk.go_back();
            }
        }
    });

    let home_slot = Rc::clone(&webview_slot);
    let home_mode = config.app_mode;
    home_btn.connect_clicked(move |_| {
        if let Some(wv) = home_slot.borrow().as_ref() {
            let _ = wv.load_url(default_home_url(home_mode));
        }
    });

    // Block inspection shortcuts (`F12`, `Ctrl+Shift+I/J/C`, `Ctrl+U`) at GTK level
    window.connect_key_press_event(|_, ev| {
        let state = ev.state();
        let ctrl = state.contains(ModifierType::CONTROL_MASK);
        let shift = state.contains(ModifierType::SHIFT_MASK);
        if let Some(key_name) = ev.keyval().name() {
            let upper = key_name.to_ascii_uppercase();
            if is_blocked_inspector_shortcut(&upper, ctrl, shift) {
                return glib::Propagation::Stop;
            }
        }
        glib::Propagation::Proceed
    });

    // Mandatory 3-second Fail-Closed Heartbeat Timer against `/run/mindset-focus-guard/guard.sock`
    let hb_sock = config.socket_path.clone();
    let hb_slot = Rc::clone(&webview_slot);
    let hb_locked = Rc::clone(&daemon_locked);
    let hb_label = status_label.clone();
    let hb_mode_label = Rc::clone(&active_mode_label);
    let hb_mode = config.app_mode;

    glib::timeout_add_seconds_local(HEARTBEAT_INTERVAL_SECS as u32, move || {
        match check_daemon_heartbeat(&hb_sock) {
            Ok(badge) => {
                *hb_mode_label.borrow_mut() = badge.clone();
                if hb_locked.get() {
                    hb_locked.set(false);
                    hb_label.set_text(&format!("🛡️ Focus Guard Restored • {badge}"));
                    if let Some(wv) = hb_slot.borrow().as_ref() {
                        let _ = wv.load_url(default_home_url(hb_mode));
                    }
                } else {
                    hb_label.set_text(&format!("🛡️ Focus Guard Active • {badge}"));
                }
            }
            Err(_) => {
                if !hb_locked.get() {
                    hb_locked.set(true);
                    hb_label.set_text("🔒 Focus Guard Daemon Offline • Browsing Locked");
                    if let Some(wv) = hb_slot.borrow().as_ref() {
                        let _ = wv.load_html(daemon_offline_html());
                    }
                }
            }
        }
        glib::ControlFlow::Continue
    });

    info!(
        mode = %config.app_mode.as_str(),
        socket = %config.socket_path.display(),
        "Hardened WebKitGTK 4.1 ms-runner active"
    );

    window.show_all();
}

fn apply_webkit_security_hardening(wk: &webkit2gtk::WebView, app_mode: RunnerAppMode) {
    if let Some(settings) = WebViewExt::settings(wk) {
        settings.set_enable_developer_extras(false);
        settings.set_enable_write_console_messages_to_stdout(false);
        settings.set_enable_webaudio(app_mode == RunnerAppMode::Youtube);
        settings.set_allow_file_access_from_file_urls(false);
        settings.set_allow_universal_access_from_file_urls(false);
    }

    // Strip Inspect Element, View Source, Open in New Window & restricted Downloads
    wk.connect_context_menu(|_wv, menu, _event, _hit| {
        for item in menu.items() {
            let strip_by_action = matches!(
                item.stock_action(),
                ContextMenuAction::InspectElement
                    | ContextMenuAction::OpenLinkInNewWindow
                    | ContextMenuAction::OpenImageInNewWindow
                    | ContextMenuAction::OpenFrameInNewWindow
                    | ContextMenuAction::OpenVideoInNewWindow
                    | ContextMenuAction::OpenAudioInNewWindow
                    | ContextMenuAction::DownloadLinkToDisk
                    | ContextMenuAction::DownloadImageToDisk
                    | ContextMenuAction::DownloadVideoToDisk
                    | ContextMenuAction::DownloadAudioToDisk
            );
            let strip_by_action_name = item.gaction().is_some_and(|act| {
                let lower = act.name().to_ascii_lowercase();
                lower.contains("inspect")
                    || lower.contains("source")
                    || lower.contains("new-window")
            });
            if strip_by_action || strip_by_action_name {
                menu.remove(&item);
            }
        }
        false
    });
}

fn install_native_content_filter(wk: &webkit2gtk::WebView) {
    let Some(ucm) = WebViewExt::user_content_manager(wk) else {
        return;
    };
    let filter_json = build_webkit_content_filter_json(&[]);
    let store_dir = std::env::temp_dir().join("mindset-ms-runner-filters");
    let _ = std::fs::create_dir_all(&store_dir);

    let Ok(dir_cstr) = CString::new(store_dir.to_string_lossy().as_bytes()) else {
        return;
    };
    let Ok(id_cstr) = CString::new("mindset-focus-guard-filter-v1") else {
        return;
    };

    struct FilterSaveCtx {
        store: *mut webkit2gtk_sys::WebKitUserContentFilterStore,
        ucm: *mut webkit2gtk_sys::WebKitUserContentManager,
    }

    unsafe extern "C" fn on_filter_saved(
        _source: *mut glib::gobject_ffi::GObject,
        res: *mut gio::ffi::GAsyncResult,
        user_data: glib::ffi::gpointer,
    ) {
        if user_data.is_null() {
            return;
        }
        let ctx = Box::from_raw(user_data as *mut FilterSaveCtx);
        let mut err: *mut glib::ffi::GError = std::ptr::null_mut();
        let filter =
            webkit2gtk_sys::webkit_user_content_filter_store_save_finish(ctx.store, res, &mut err);
        if !filter.is_null() {
            webkit2gtk_sys::webkit_user_content_manager_add_filter(ctx.ucm, filter);
            webkit2gtk_sys::webkit_user_content_filter_unref(filter);
        }
        if !err.is_null() {
            glib::ffi::g_error_free(err);
        }
        glib::gobject_ffi::g_object_unref(ctx.ucm as *mut _);
        glib::gobject_ffi::g_object_unref(ctx.store as *mut _);
    }

    unsafe {
        let store = webkit2gtk_sys::webkit_user_content_filter_store_new(dir_cstr.as_ptr());
        if store.is_null() {
            return;
        }
        let ucm_ptr: *mut webkit2gtk_sys::WebKitUserContentManager = ucm.to_glib_none().0;
        glib::gobject_ffi::g_object_ref(ucm_ptr as *mut _);

        let bytes = glib::Bytes::from_owned(filter_json.into_bytes());
        let bytes_ptr: *mut glib::ffi::GBytes = bytes.to_glib_none().0;
        let ctx = Box::into_raw(Box::new(FilterSaveCtx {
            store,
            ucm: ucm_ptr,
        }));

        webkit2gtk_sys::webkit_user_content_filter_store_save(
            store,
            id_cstr.as_ptr(),
            bytes_ptr,
            std::ptr::null_mut(),
            Some(on_filter_saved),
            ctx as glib::ffi::gpointer,
        );
    }
}
