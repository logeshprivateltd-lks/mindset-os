//! MindSet OS — Asynchronous Network & Wi-Fi Management Subsystem (`network.rs`)
//!
//! Provides live network connectivity detection, nearby SSID scanning,
//! Wi-Fi radio toggling, profile/password connection, and clean disconnect handling.
//!
//! - On Linux (Debian 13): Runs `nmcli` and `rfkill` asynchronously via `tokio::process::Command`
//!   with 15-second timeouts so the Iced UI thread never blocks on subprocess I/O.
//! - Under `#[cfg(not(target_os = "linux"))]`: Returns realistic mock Wi-Fi networks and
//!   simulates scan/connect/wrong-password/disconnect flows smoothly for Windows 11 development.
//! - Fast 800ms TCP reachability checks to `1.1.1.1:53` / `8.8.8.8:53`.
//!
//! Copyright (c) 2026 LKS PVT LTD. All rights reserved.

use serde::{Deserialize, Serialize};
use std::net::{SocketAddr, TcpStream as StdTcpStream};
use std::time::{Duration, Instant};
use tokio::net::TcpStream as AsyncTcpStream;

#[cfg(target_os = "linux")]
const WIFI_CMD_TIMEOUT: Duration = Duration::from_secs(15);

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct WifiNetwork {
    pub ssid: String,
    pub signal: u8,
    pub security: String,
    pub in_use: bool,
}

impl WifiNetwork {
    /// Returns `true` when the network requires authentication credentials.
    pub fn is_secured(&self) -> bool {
        !is_open_security(Some(&self.security))
    }

    /// Maps `0..=100` signal percentage into `0..=4` signal strength bars.
    pub fn signal_bars(&self) -> u8 {
        match self.signal {
            80..=100 => 4,
            55..=79 => 3,
            30..=54 => 2,
            1..=29 => 1,
            _ => 0,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum WifiStatus {
    Disabled,
    Scanning,
    #[default]
    Disconnected,
    Connecting(String),
    Connected {
        ssid: String,
        signal: u8,
    },
    Error(String),
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct NetworkStatus {
    pub is_wifi_enabled: bool,
    pub is_online: bool,
    pub connected_ssid: Option<String>,
    pub ip_address: Option<String>,
    pub signal_percent: u8,
    pub latency_ms: Option<u32>,
}

impl Default for NetworkStatus {
    fn default() -> Self {
        Self {
            is_wifi_enabled: true,
            is_online: false,
            connected_ssid: None,
            ip_address: None,
            signal_percent: 0,
            latency_ms: None,
        }
    }
}

impl NetworkStatus {
    /// Converts current link state into a `WifiStatus` enum value.
    pub fn to_wifi_status(&self) -> WifiStatus {
        if !self.is_wifi_enabled {
            WifiStatus::Disabled
        } else if let Some(ref ssid) = self.connected_ssid {
            WifiStatus::Connected {
                ssid: ssid.clone(),
                signal: self.signal_percent,
            }
        } else {
            WifiStatus::Disconnected
        }
    }
}

/// Splits an `nmcli -t` colon-delimited line while respecting `\:` and `\\` escapes.
pub fn split_nmcli_terse_line(line: &str) -> Vec<String> {
    let mut fields = Vec::new();
    let mut current = String::new();
    let mut chars = line.chars();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            if let Some(escaped) = chars.next() {
                current.push(escaped);
            } else {
                current.push('\\');
            }
        } else if ch == ':' {
            fields.push(std::mem::take(&mut current));
        } else {
            current.push(ch);
        }
    }
    fields.push(current);
    fields
}

/// Returns `true` when `security` denotes an open network (`""`, `"--"`, or `"Open"`).
pub fn is_open_security(security: Option<&str>) -> bool {
    security.is_none_or(|s| {
        let trimmed = s.trim();
        trimmed.is_empty() || trimmed == "--" || trimmed.eq_ignore_ascii_case("open")
    })
}

/// Parses `nmcli -t -f IN-USE,SSID,SIGNAL,SECURITY dev wifi list --rescan yes` output.
/// Skips blank/hidden SSIDs, deduplicates identical SSIDs keeping the strongest signal,
/// and sorts active network first followed by descending signal strength.
pub fn parse_nmcli_wifi_list(output: &str) -> Vec<WifiNetwork> {
    let mut results: Vec<WifiNetwork> = Vec::new();

    for line in output.lines() {
        let trimmed_line = line.trim_end_matches(&['\r', '\n'][..]);
        if trimmed_line.is_empty() {
            continue;
        }
        let parts = split_nmcli_terse_line(trimmed_line);
        if parts.len() < 4 {
            continue;
        }
        let in_use = parts[0].contains('*');
        let ssid = parts[1].trim().to_string();
        if ssid.is_empty() || ssid == "--" {
            continue;
        }
        let signal = parts[2].trim().parse::<u8>().unwrap_or(0).min(100);
        let raw_sec = parts[3].trim();
        let security = if raw_sec.is_empty() || raw_sec == "--" {
            "Open".to_string()
        } else {
            raw_sec.to_string()
        };

        if let Some(existing) = results.iter_mut().find(|n| n.ssid == ssid) {
            if in_use {
                existing.in_use = true;
            }
            if signal > existing.signal {
                existing.signal = signal;
            }
            if existing.security == "Open" && security != "Open" {
                existing.security = security;
            }
        } else {
            results.push(WifiNetwork {
                ssid,
                signal,
                security,
                in_use,
            });
        }
    }

    results.sort_by(|a, b| {
        b.in_use
            .cmp(&a.in_use)
            .then_with(|| b.signal.cmp(&a.signal))
            .then_with(|| a.ssid.cmp(&b.ssid))
    });
    results
}

/// Extracts `(ssid, signal)` for the active Wi-Fi network from `nmcli -t -f IN-USE,SSID,SIGNAL`.
pub fn parse_nmcli_active_wifi(output: &str) -> Option<(String, u8)> {
    for line in output.lines() {
        let parts = split_nmcli_terse_line(line.trim());
        if parts.len() >= 3 && parts[0].contains('*') {
            let ssid = parts[1].trim();
            if !ssid.is_empty() && ssid != "--" {
                let signal = parts[2].trim().parse::<u8>().unwrap_or(0).min(100);
                return Some((ssid.to_string(), signal));
            }
        }
    }
    None
}

/// Detects the active or first available `wifi` interface from `nmcli -t -f DEVICE,TYPE,STATE dev`.
pub fn find_wifi_device_from_nmcli(output: &str) -> Option<String> {
    let mut fallback: Option<String> = None;
    for line in output.lines() {
        let parts = split_nmcli_terse_line(line.trim());
        if parts.len() >= 2 && parts[1].trim().eq_ignore_ascii_case("wifi") {
            let dev = parts[0].trim();
            if dev.is_empty() {
                continue;
            }
            let is_connected = parts
                .get(2)
                .is_some_and(|st| st.trim().to_ascii_lowercase().starts_with("connected"));
            if is_connected {
                return Some(dev.to_string());
            }
            if fallback.is_none() {
                fallback = Some(dev.to_string());
            }
        }
    }
    fallback
}

/// Maps raw `nmcli` / `rfkill` error text into clear, user-facing diagnostics.
pub fn map_nmcli_error(ssid: &str, stderr: &str, stdout: &str) -> String {
    let combined = format!("{stderr} {stdout}").to_ascii_lowercase();

    if combined.contains("secrets were required")
        || combined.contains("no secrets")
        || combined.contains("802-11-wireless-security")
        || combined.contains("wrong password")
        || combined.contains("bad password")
        || combined.contains("invalid key")
        || combined.contains("psk")
        || combined.contains("authentication")
    {
        return if ssid.is_empty() {
            "Wrong password — please verify your Wi-Fi key.".to_string()
        } else {
            format!("Wrong password for \"{ssid}\". Please check and try again.")
        };
    }

    if combined.contains("no suitable device")
        || combined.contains("no wi-fi device")
        || combined.contains("wifi plugin")
        || combined.contains("not found: dev")
        || combined.contains("no such device")
        || combined.contains("networkmanager is not running")
    {
        return "No Wi-Fi adapter detected".to_string();
    }

    if combined.contains("wi-fi is turned off")
        || combined.contains("radio is disabled")
        || combined.contains("sw-disabled")
        || combined.contains("hw-disabled")
    {
        return "Wi-Fi radio is disabled".to_string();
    }

    if combined.contains("no network with ssid") {
        return format!("Network \"{ssid}\" is out of range or not found");
    }

    if combined.contains("not authorized")
        || combined.contains("insufficient privileges")
        || combined.contains("permission denied")
    {
        return "Permission denied by NetworkManager policy".to_string();
    }

    let trimmed_err = stderr.trim();
    if !trimmed_err.is_empty() {
        return trimmed_err.to_string();
    }
    let trimmed_out = stdout.trim();
    if !trimmed_out.is_empty() {
        return trimmed_out.to_string();
    }
    if ssid.is_empty() {
        "Wi-Fi operation failed".to_string()
    } else {
        format!("Failed to connect to \"{ssid}\"")
    }
}

#[cfg(target_os = "linux")]
async fn run_cmd_with_timeout(
    program: &str,
    args: &[&str],
) -> Result<std::process::Output, String> {
    let child = tokio::process::Command::new(program)
        .args(args)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .map_err(|e| format!("Failed to invoke {program}: {e}"))?;

    match tokio::time::timeout(WIFI_CMD_TIMEOUT, child.wait_with_output()).await {
        Ok(Ok(output)) => Ok(output),
        Ok(Err(e)) => Err(format!("{program} execution failed: {e}")),
        Err(_) => Err(format!(
            "{program} timed out after {} seconds",
            WIFI_CMD_TIMEOUT.as_secs()
        )),
    }
}

#[cfg(not(target_os = "linux"))]
mod mock_wifi {
    use super::WifiNetwork;
    use std::sync::{Mutex, OnceLock};

    pub struct MockWifiState {
        pub enabled: bool,
        pub networks: Vec<WifiNetwork>,
        pub saved_profiles: Vec<String>,
    }

    fn default_networks() -> Vec<WifiNetwork> {
        vec![
            WifiNetwork {
                ssid: "MindSet-Campus-5G".to_string(),
                signal: 92,
                security: "WPA2".to_string(),
                in_use: true,
            },
            WifiNetwork {
                ssid: "Hostel-Study-Mesh".to_string(),
                signal: 78,
                security: "WPA2 WPA3".to_string(),
                in_use: false,
            },
            WifiNetwork {
                ssid: "Library-Open-Guest".to_string(),
                signal: 66,
                security: "Open".to_string(),
                in_use: false,
            },
            WifiNetwork {
                ssid: "Lab-Science-6G".to_string(),
                signal: 54,
                security: "WPA3".to_string(),
                in_use: false,
            },
            WifiNetwork {
                ssid: "Home:TamilStudy".to_string(),
                signal: 41,
                security: "WPA2".to_string(),
                in_use: false,
            },
        ]
    }

    pub fn state() -> &'static Mutex<MockWifiState> {
        static STATE: OnceLock<Mutex<MockWifiState>> = OnceLock::new();
        STATE.get_or_init(|| {
            Mutex::new(MockWifiState {
                enabled: true,
                networks: default_networks(),
                saved_profiles: vec!["MindSet-Campus-5G".to_string()],
            })
        })
    }
}

pub struct NetworkManager;

impl NetworkManager {
    /// Asynchronous TCP reachability check (800ms timeout) to verify actual internet access.
    pub async fn ping_check_async() -> (bool, Option<u32>) {
        let targets: [SocketAddr; 2] = [
            SocketAddr::from(([1, 1, 1, 1], 53)),
            SocketAddr::from(([8, 8, 8, 8], 53)),
        ];

        for addr in targets {
            let start = Instant::now();
            if matches!(
                tokio::time::timeout(Duration::from_millis(800), AsyncTcpStream::connect(addr))
                    .await,
                Ok(Ok(_))
            ) {
                let ms = start.elapsed().as_millis() as u32;
                return (true, Some(ms.max(8)));
            }
        }
        (false, None)
    }

    /// Synchronous TCP reachability helper for unit/offline diagnostics.
    pub fn ping_check() -> (bool, Option<u32>) {
        let targets: [SocketAddr; 2] = [
            SocketAddr::from(([1, 1, 1, 1], 53)),
            SocketAddr::from(([8, 8, 8, 8], 53)),
        ];

        for &addr in &targets {
            let start = Instant::now();
            if StdTcpStream::connect_timeout(&addr, Duration::from_millis(800)).is_ok() {
                let ms = start.elapsed().as_millis() as u32;
                return (true, Some(ms.max(8)));
            }
        }
        (false, None)
    }

    /// Queries the current network connectivity and active Wi-Fi status without blocking UI.
    pub async fn get_status_async() -> NetworkStatus {
        let (is_online, latency_ms) = Self::ping_check_async().await;

        #[cfg(target_os = "linux")]
        {
            Self::get_linux_status_async(is_online, latency_ms).await
        }

        #[cfg(not(target_os = "linux"))]
        {
            Self::get_mock_status(is_online, latency_ms)
        }
    }

    /// Scans nearby Wi-Fi networks asynchronously (`nmcli --rescan yes` on Linux, mock on Windows).
    pub async fn scan_networks_async() -> Result<Vec<WifiNetwork>, String> {
        #[cfg(target_os = "linux")]
        {
            Self::scan_linux_networks_async().await
        }

        #[cfg(not(target_os = "linux"))]
        {
            tokio::time::sleep(Duration::from_millis(120)).await;
            let guard = mock_wifi::state().lock().unwrap_or_else(|e| e.into_inner());
            if !guard.enabled {
                return Err("Wi-Fi radio is disabled".to_string());
            }
            let mut list = guard.networks.clone();
            list.sort_by(|a, b| {
                b.in_use
                    .cmp(&a.in_use)
                    .then_with(|| b.signal.cmp(&a.signal))
                    .then_with(|| a.ssid.cmp(&b.ssid))
            });
            Ok(list)
        }
    }

    /// Toggles Wi-Fi radio state asynchronously (`rfkill unblock wifi` + `nmcli radio wifi on/off`).
    pub async fn set_wifi_enabled_async(enable: bool) -> Result<WifiStatus, String> {
        #[cfg(target_os = "linux")]
        {
            if enable {
                let rf_ok = run_cmd_with_timeout("rfkill", &["unblock", "wifi"])
                    .await
                    .is_ok_and(|o| o.status.success());
                if !rf_ok {
                    let _ = run_cmd_with_timeout(
                        "sudo",
                        &["-n", "/usr/sbin/rfkill", "unblock", "wifi"],
                    )
                    .await;
                }
            }

            let state_arg = if enable { "on" } else { "off" };
            let output = run_cmd_with_timeout("nmcli", &["radio", "wifi", state_arg]).await?;
            if !output.status.success() {
                let stderr = String::from_utf8_lossy(&output.stderr);
                let stdout = String::from_utf8_lossy(&output.stdout);
                return Err(map_nmcli_error("", &stderr, &stdout));
            }

            Ok(if enable {
                WifiStatus::Scanning
            } else {
                WifiStatus::Disabled
            })
        }

        #[cfg(not(target_os = "linux"))]
        {
            let mut guard = mock_wifi::state().lock().unwrap_or_else(|e| e.into_inner());
            guard.enabled = enable;
            if !enable {
                for net in &mut guard.networks {
                    net.in_use = false;
                }
                Ok(WifiStatus::Disabled)
            } else {
                Ok(WifiStatus::Scanning)
            }
        }
    }

    /// Connects to a Wi-Fi SSID asynchronously with saved-profile, open, or password handling.
    pub async fn connect_async(
        ssid: &str,
        password: Option<&str>,
        security: Option<&str>,
    ) -> Result<(String, NetworkStatus), String> {
        let ssid_trimmed = ssid.trim();
        if ssid_trimmed.is_empty() {
            return Err("Cannot connect to an empty SSID".to_string());
        }

        #[cfg(target_os = "linux")]
        {
            Self::connect_linux_async(ssid_trimmed, password, security).await
        }

        #[cfg(not(target_os = "linux"))]
        {
            Self::connect_mock_async(ssid_trimmed, password, security).await
        }
    }

    /// Disconnects the active Wi-Fi interface asynchronously.
    pub async fn disconnect_async() -> Result<(String, NetworkStatus), String> {
        #[cfg(target_os = "linux")]
        {
            let dev_out =
                run_cmd_with_timeout("nmcli", &["-t", "-f", "DEVICE,TYPE,STATE", "dev"]).await?;
            if !dev_out.status.success() {
                let stderr = String::from_utf8_lossy(&dev_out.stderr);
                let stdout = String::from_utf8_lossy(&dev_out.stdout);
                return Err(map_nmcli_error("", &stderr, &stdout));
            }
            let dev_text = String::from_utf8_lossy(&dev_out.stdout);
            let iface = find_wifi_device_from_nmcli(&dev_text)
                .ok_or_else(|| "No Wi-Fi adapter detected".to_string())?;

            let disc_out = run_cmd_with_timeout("nmcli", &["dev", "disconnect", &iface]).await?;
            if !disc_out.status.success() {
                let stderr = String::from_utf8_lossy(&disc_out.stderr);
                let stdout = String::from_utf8_lossy(&disc_out.stdout);
                return Err(map_nmcli_error("", &stderr, &stdout));
            }

            let status = Self::get_status_async().await;
            Ok((format!("Disconnected {iface}"), status))
        }

        #[cfg(not(target_os = "linux"))]
        {
            tokio::time::sleep(Duration::from_millis(80)).await;
            {
                let mut guard = mock_wifi::state().lock().unwrap_or_else(|e| e.into_inner());
                for net in &mut guard.networks {
                    net.in_use = false;
                }
            }
            let status = Self::get_status_async().await;
            Ok(("Disconnected from Wi-Fi".to_string(), status))
        }
    }

    // ------------------------------------------------------------------------
    // Linux `nmcli` Async Execution Helpers
    // ------------------------------------------------------------------------
    #[cfg(target_os = "linux")]
    async fn connect_linux_async(
        ssid: &str,
        password: Option<&str>,
        security: Option<&str>,
    ) -> Result<(String, NetworkStatus), String> {
        let pwd = password.map(str::trim).filter(|p| !p.is_empty());
        let open = is_open_security(security);

        let output = if let Some(secret) = pwd {
            run_cmd_with_timeout(
                "nmcli",
                &["dev", "wifi", "connect", ssid, "password", secret],
            )
            .await?
        } else if open {
            run_cmd_with_timeout("nmcli", &["dev", "wifi", "connect", ssid]).await?
        } else {
            // Try saved NetworkManager connection profile first before prompting for password
            let saved = run_cmd_with_timeout("nmcli", &["connection", "up", ssid]).await?;
            if saved.status.success() {
                saved
            } else {
                let err_txt = String::from_utf8_lossy(&saved.stderr).to_ascii_lowercase();
                if err_txt.contains("unknown connection") || err_txt.contains("not found") {
                    run_cmd_with_timeout("nmcli", &["dev", "wifi", "connect", ssid]).await?
                } else {
                    saved
                }
            }
        };

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            let stdout = String::from_utf8_lossy(&output.stdout);
            return Err(map_nmcli_error(ssid, &stderr, &stdout));
        }

        let mut status = Self::get_status_async().await;
        if status.connected_ssid.is_none() {
            status.connected_ssid = Some(ssid.to_string());
        }
        status.is_wifi_enabled = true;
        let msg = String::from_utf8_lossy(&output.stdout).trim().to_string();
        Ok((
            if msg.is_empty() {
                format!("Connected to {ssid}")
            } else {
                msg
            },
            status,
        ))
    }

    #[cfg(target_os = "linux")]
    async fn get_linux_status_async(is_online: bool, latency_ms: Option<u32>) -> NetworkStatus {
        let mut is_wifi_enabled = true;
        let mut connected_ssid = None;
        let mut signal_percent = 0;
        let mut ip_address = None;

        if let Some(output) = run_cmd_with_timeout("nmcli", &["radio", "wifi"])
            .await
            .ok()
            .filter(|o| o.status.success())
        {
            let text = String::from_utf8_lossy(&output.stdout)
                .trim()
                .to_ascii_lowercase();
            is_wifi_enabled = text.contains("enabled");
        }

        if is_wifi_enabled {
            if let Some(output) =
                run_cmd_with_timeout("nmcli", &["-t", "-f", "IN-USE,SSID,SIGNAL", "dev", "wifi"])
                    .await
                    .ok()
                    .filter(|o| o.status.success())
            {
                let text = String::from_utf8_lossy(&output.stdout);
                if let Some((ssid, sig)) = parse_nmcli_active_wifi(&text) {
                    connected_ssid = Some(ssid);
                    signal_percent = sig;
                }
            }
        }

        if let Some(output) =
            run_cmd_with_timeout("nmcli", &["-t", "-f", "IP4.ADDRESS", "dev", "show"])
                .await
                .ok()
                .filter(|o| o.status.success())
        {
            let text = String::from_utf8_lossy(&output.stdout);
            for line in text.lines() {
                if let Some(pos) = line.find(':') {
                    let ip_with_subnet = line[pos + 1..].trim();
                    if let Some(slash_pos) = ip_with_subnet.find('/') {
                        let ip = ip_with_subnet[..slash_pos].trim();
                        if !ip.is_empty() && ip != "127.0.0.1" {
                            ip_address = Some(ip.to_string());
                            break;
                        }
                    }
                }
            }
        }

        if is_online && connected_ssid.is_none() {
            connected_ssid = Some("Ethernet / Wired Link".to_string());
            signal_percent = 100;
        }

        NetworkStatus {
            is_wifi_enabled,
            is_online,
            connected_ssid,
            ip_address,
            signal_percent,
            latency_ms,
        }
    }

    #[cfg(target_os = "linux")]
    async fn scan_linux_networks_async() -> Result<Vec<WifiNetwork>, String> {
        let output = run_cmd_with_timeout(
            "nmcli",
            &[
                "-t",
                "-f",
                "IN-USE,SSID,SIGNAL,SECURITY",
                "dev",
                "wifi",
                "list",
                "--rescan",
                "yes",
            ],
        )
        .await?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            let stdout = String::from_utf8_lossy(&output.stdout);
            return Err(map_nmcli_error("", &stderr, &stdout));
        }

        let text = String::from_utf8_lossy(&output.stdout);
        Ok(parse_nmcli_wifi_list(&text))
    }

    // ------------------------------------------------------------------------
    // Windows / Non-Linux Realistic Mock Fallback
    // ------------------------------------------------------------------------
    #[cfg(not(target_os = "linux"))]
    fn get_mock_status(is_online: bool, latency_ms: Option<u32>) -> NetworkStatus {
        let guard = mock_wifi::state().lock().unwrap_or_else(|e| e.into_inner());
        let active = guard.networks.iter().find(|n| n.in_use);
        let (connected_ssid, signal_percent) = if !guard.enabled {
            (None, 0)
        } else if let Some(net) = active {
            (Some(net.ssid.clone()), net.signal)
        } else if is_online {
            (Some("Ethernet / Wired Link".to_string()), 100)
        } else {
            (None, 0)
        };

        NetworkStatus {
            is_wifi_enabled: guard.enabled,
            is_online: is_online || (guard.enabled && active.is_some()),
            connected_ssid,
            ip_address: active.map(|_| "192.168.1.42".to_string()),
            signal_percent,
            latency_ms,
        }
    }

    #[cfg(not(target_os = "linux"))]
    async fn connect_mock_async(
        ssid: &str,
        password: Option<&str>,
        security: Option<&str>,
    ) -> Result<(String, NetworkStatus), String> {
        tokio::time::sleep(Duration::from_millis(140)).await;
        let pwd = password.map(str::trim).filter(|p| !p.is_empty());

        {
            let mut guard = mock_wifi::state().lock().unwrap_or_else(|e| e.into_inner());
            if !guard.enabled {
                return Err("Wi-Fi radio is disabled".to_string());
            }

            let net_secured = guard
                .networks
                .iter()
                .find(|n| n.ssid == ssid)
                .map(WifiNetwork::is_secured)
                .unwrap_or_else(|| !is_open_security(security));

            if net_secured {
                match pwd {
                    Some("wrong") | Some("invalid") => {
                        return Err(format!(
                            "Wrong password for \"{ssid}\". Please check and try again."
                        ));
                    }
                    None if !guard.saved_profiles.iter().any(|p| p == ssid) => {
                        return Err(format!(
                            "Wrong password for \"{ssid}\". Please check and try again."
                        ));
                    }
                    Some(secret) if secret.len() < 8 => {
                        return Err(format!(
                            "Wrong password for \"{ssid}\" (minimum 8 characters for WPA2/WPA3)."
                        ));
                    }
                    _ => {
                        if !guard.saved_profiles.iter().any(|p| p == ssid) {
                            guard.saved_profiles.push(ssid.to_string());
                        }
                    }
                }
            }

            let mut found = false;
            for net in &mut guard.networks {
                if net.ssid == ssid {
                    net.in_use = true;
                    found = true;
                } else {
                    net.in_use = false;
                }
            }
            if !found {
                guard.networks.insert(
                    0,
                    WifiNetwork {
                        ssid: ssid.to_string(),
                        signal: 86,
                        security: security.unwrap_or("WPA2").to_string(),
                        in_use: true,
                    },
                );
            }
        }

        let status = Self::get_status_async().await;
        Ok((format!("Connected to {ssid} (Simulation)"), status))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_ping_check_does_not_panic() {
        let (online, latency) = NetworkManager::ping_check();
        if online {
            assert!(latency.is_some());
        }
    }

    #[test]
    fn test_parse_nmcli_wifi_list_escapes_dedups_and_sorts() {
        let sample = "\
 : :40:WPA2
 :--:55:WPA2
 :Hostel\\:North:52:WPA2
*:Campus-5G:88:WPA2 WPA3
 :Hostel\\:North:79:WPA2
 :Open-Library:64:--
 :Weak-AP:22:WPA2
";
        let parsed = parse_nmcli_wifi_list(sample);
        assert_eq!(parsed.len(), 4);
        assert_eq!(parsed[0].ssid, "Campus-5G");
        assert!(parsed[0].in_use);
        assert_eq!(parsed[0].signal, 88);

        assert_eq!(parsed[1].ssid, "Hostel:North");
        assert_eq!(parsed[1].signal, 79);
        assert!(parsed[1].is_secured());

        assert_eq!(parsed[2].ssid, "Open-Library");
        assert_eq!(parsed[2].security, "Open");
        assert!(!parsed[2].is_secured());

        assert_eq!(parsed[3].ssid, "Weak-AP");
        assert_eq!(parsed[3].signal, 22);
    }

    #[test]
    fn test_find_wifi_device_and_error_mapping() {
        let dev_out = "\
eth0:ethernet:unavailable
wlan0:wifi:connected
wlan1:wifi:disconnected
";
        assert_eq!(
            find_wifi_device_from_nmcli(dev_out).as_deref(),
            Some("wlan0")
        );

        let err_pwd = map_nmcli_error(
            "HomeNet",
            "Error: Connection activation failed: Secrets were required, but not provided.",
            "",
        );
        assert!(err_pwd.contains("Wrong password"));

        let err_dev = map_nmcli_error("HomeNet", "Error: No Wi-Fi device found.", "");
        assert_eq!(err_dev, "No Wi-Fi adapter detected");

        let active = parse_nmcli_active_wifi(" :Other:50\n*:My\\:Home:81\n");
        assert_eq!(active, Some(("My:Home".to_string(), 81)));
    }

    #[cfg(not(target_os = "linux"))]
    #[tokio::test]
    async fn test_async_scan_and_connect_mock_flow() {
        assert!(NetworkManager::set_wifi_enabled_async(true).await.is_ok());
        let nets = NetworkManager::scan_networks_async().await.unwrap();
        assert!(!nets.is_empty());

        let bad = NetworkManager::connect_async("Hostel-Study-Mesh", Some("wrong"), Some("WPA2"))
            .await
            .unwrap_err();
        assert!(bad.contains("Wrong password"));

        let (msg, status) = NetworkManager::connect_async(
            "Hostel-Study-Mesh",
            Some("StudyFocus2026"),
            Some("WPA2"),
        )
        .await
        .unwrap();
        assert!(msg.contains("Hostel-Study-Mesh"));
        assert_eq!(status.connected_ssid.as_deref(), Some("Hostel-Study-Mesh"));

        let (_dmsg, dstatus) = NetworkManager::disconnect_async().await.unwrap();
        assert!(
            !matches!(dstatus.to_wifi_status(), WifiStatus::Connected { ssid, .. } if ssid == "Hostel-Study-Mesh")
        );
    }
}
