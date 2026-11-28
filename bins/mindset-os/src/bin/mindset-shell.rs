#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! MindSet Shell — Bootable Pure-Rust Wayland/DRM Desktop Shell Entrypoint (`mindset-shell`)

use mindset_os::{LaunchOptions, MindSetApp};

pub fn main() -> iced::Result {
    let _ = env_logger::try_init();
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
    .font(include_bytes!("../../../../assets/fonts/NotoSans-Regular.ttf").as_slice())
    .font(include_bytes!("../../../../assets/fonts/NotoSansTamil-Regular.ttf").as_slice())
    .font(include_bytes!("../../../../assets/fonts/NotoSansMalayalam-Regular.ttf").as_slice())
    .run()
}
