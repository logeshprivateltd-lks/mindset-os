//! MindSet OS Hardened Browser & Educational Gatekeeper Runtime (`ms-runner`)
//!
//! Invoked directly from MindSet OS Desktop (`google.ms` / `youtube.ms`) and system
//! `xdg-open` / `x-www-browser` handlers on Debian 13.
//!
//! Copyright (c) 2026 LKS PVT LTD. All rights reserved.

mod core_logic;
#[cfg(target_os = "linux")]
mod webkit_linux;

fn main() {
    tracing_subscriber::fmt()
        .with_max_level(tracing::Level::INFO)
        .init();

    let args: Vec<String> = std::env::args().collect();
    let cfg = core_logic::RunnerConfig::from_args(&args);

    #[cfg(target_os = "linux")]
    {
        let code = webkit_linux::run_webkit_runner(cfg);
        std::process::exit(code);
    }

    #[cfg(not(target_os = "linux"))]
    {
        println!(
            "ms-runner WebKitGTK runtime is built for Debian 13 Linux (mode={}, initial_url={}, socket={})",
            cfg.app_mode.as_str(),
            cfg.initial_url,
            cfg.socket_path.display()
        );
    }
}
