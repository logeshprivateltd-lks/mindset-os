#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! MindSet OS — Native Desktop Visual Computing Shell (Iced 0.14.0)
//!
//! 100% Pure Rust + wgpu presentation layer, zero Electron/WebView overhead.
//! Target: < 60–80 MB Idle RSS. Single-model RAM discipline.
//! Copyright (c) 2026 LKS PVT LTD. All rights reserved.

use mindset_os::{LaunchOptions, MindSetApp};

pub fn main() -> iced::Result {
    if std::env::args().any(|a| a == "--version" || a == "-V") {
        println!("mindset-os {}", env!("CARGO_PKG_VERSION"));
        std::process::exit(0);
    }

    let _ = env_logger::try_init();
    // Auto-detect VM / software renderer (MINDSET_RENDER_PROFILE, /sys/class/dmi/id/product_name
    // for VirtualBox/VMware/QEMU, LIBGL_ALWAYS_SOFTWARE, WGPU_ADAPTER_NAME) -> ICED_BACKEND=tiny-skia.
    mindset_os::configure_runtime_graphics_backend();
    let launch_opts = LaunchOptions::from_env();

    let win_settings = iced::window::Settings {
        transparent: false,
        blur: false,
        ..mindset_os::theme::desktop_window_settings(
            launch_opts.window_size,
            launch_opts.start_maximized,
            launch_opts.fullscreen,
        )
    };

    iced::application(
        move || MindSetApp::new_with_options(launch_opts.clone()),
        MindSetApp::update,
        MindSetApp::view,
    )
    .title("MindSet OS — Uninterrupted Deep Focus")
    .window(win_settings)
    .scale_factor(MindSetApp::scale_factor)
    .theme(MindSetApp::theme)
    .style(MindSetApp::style)
    .subscription(MindSetApp::subscription)
    .font(include_bytes!("../../../assets/fonts/NotoSans-Regular.ttf").as_slice())
    .font(include_bytes!("../../../assets/fonts/NotoSansTamil-Regular.ttf").as_slice())
    .font(include_bytes!("../../../assets/fonts/NotoSansMalayalam-Regular.ttf").as_slice())
    .run()
}
