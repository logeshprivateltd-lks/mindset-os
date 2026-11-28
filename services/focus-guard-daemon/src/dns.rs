//! MindSet OS Focus Guard — Local Filtering DNS Proxy (UDP & TCP via `hickory-proto`)
//!
//! Matches queried domains against the compiled `DomainSuffixTrie` (`domain.com` and
//! `*.domain.com`). Returns `NXDOMAIN` for blocked social/entertainment/gaming/proxy/DoH
//! domains, logs every block to `/var/log/mindset-focus-guard/events.jsonl`, and forwards
//! permitted academic/general queries to the configured family-safe upstream (`1.1.1.3:53`).
//!
//! Copyright (c) 2026 LKS PVT LTD. All rights reserved.

use std::net::SocketAddr;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::{Duration, Instant};

use chrono::Utc;
use hickory_proto::op::{Message, MessageType, ResponseCode};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream, UdpSocket};
use tracing::{debug, info, warn};

use focus_guard_core::{DomainSuffixTrie, FocusEventRecord};

use crate::DaemonState;

const UPSTREAM_TIMEOUT: Duration = Duration::from_millis(3200);
const MAX_DNS_UDP_BYTES: usize = 4096;

/// Starts both UDP and TCP DNS listeners on `listen_addr` (and optional secondary addr).
pub async fn spawn_dns_listeners(state: Arc<DaemonState>, listen_addrs: Vec<SocketAddr>) {
    for addr in listen_addrs {
        match UdpSocket::bind(addr).await {
            Ok(udp_sock) => {
                let udp_sock = Arc::new(udp_sock);
                let udp_state = Arc::clone(&state);
                info!(address = %addr, "Focus Guard DNS UDP listener active");
                tokio::spawn(async move {
                    run_udp_loop(udp_state, udp_sock).await;
                });
            }
            Err(e) => {
                warn!(address = %addr, error = %e, "Unable to bind DNS UDP socket");
            }
        }

        match TcpListener::bind(addr).await {
            Ok(tcp_listener) => {
                let tcp_state = Arc::clone(&state);
                info!(address = %addr, "Focus Guard DNS TCP listener active");
                tokio::spawn(async move {
                    run_tcp_loop(tcp_state, tcp_listener).await;
                });
            }
            Err(e) => {
                warn!(address = %addr, error = %e, "Unable to bind DNS TCP socket");
            }
        }
    }
}

async fn run_udp_loop(state: Arc<DaemonState>, socket: Arc<UdpSocket>) {
    let mut buf = vec![0u8; MAX_DNS_UDP_BYTES];
    loop {
        let Ok((len, peer)) = socket.recv_from(&mut buf).await else {
            continue;
        };
        let packet = buf[..len].to_vec();
        let st = Arc::clone(&state);
        let sock = Arc::clone(&socket);
        tokio::spawn(async move {
            if let Some(reply) = handle_dns_wire_query(st, &packet).await {
                let _ = sock.send_to(&reply, peer).await;
            }
        });
    }
}

async fn run_tcp_loop(state: Arc<DaemonState>, listener: TcpListener) {
    loop {
        let Ok((stream, _peer)) = listener.accept().await else {
            continue;
        };
        let st = Arc::clone(&state);
        tokio::spawn(async move {
            let _ = handle_tcp_dns_client(st, stream).await;
        });
    }
}

async fn handle_tcp_dns_client(
    state: Arc<DaemonState>,
    mut stream: TcpStream,
) -> Result<(), String> {
    let mut len_buf = [0u8; 2];
    tokio::time::timeout(Duration::from_secs(5), stream.read_exact(&mut len_buf))
        .await
        .map_err(|_| "DNS TCP read length timeout".to_string())?
        .map_err(|e| format!("DNS TCP read error: {e}"))?;

    let msg_len = u16::from_be_bytes(len_buf) as usize;
    if msg_len == 0 {
        return Ok(());
    }
    let mut payload = vec![0u8; msg_len];
    tokio::time::timeout(Duration::from_secs(5), stream.read_exact(&mut payload))
        .await
        .map_err(|_| "DNS TCP read payload timeout".to_string())?
        .map_err(|e| format!("DNS TCP read payload error: {e}"))?;

    if let Some(reply) = handle_dns_wire_query_tcp(state, &payload).await {
        let reply_len = u16::try_from(reply.len()).unwrap_or(u16::MAX);
        stream
            .write_all(&reply_len.to_be_bytes())
            .await
            .map_err(|e| format!("DNS TCP write length error: {e}"))?;
        stream
            .write_all(&reply)
            .await
            .map_err(|e| format!("DNS TCP write payload error: {e}"))?;
        let _ = stream.flush().await;
    }
    Ok(())
}

/// Structured NXDOMAIN reply emitted when a queried host hits the Focus Guard suffix trie.
pub struct BlockedDnsReply {
    pub wire: Vec<u8>,
    pub host: String,
    pub category: &'static str,
}

/// Core filtering evaluator shared by UDP/TCP servers and unit/integration tests.
pub fn evaluate_dns_packet_block(
    packet: &[u8],
    trie: &DomainSuffixTrie,
) -> Result<Option<BlockedDnsReply>, String> {
    let req = Message::from_vec(packet).map_err(|e| format!("Malformed DNS packet: {e}"))?;
    for query in req.queries() {
        let raw_name = query.name().to_ascii();
        let host = raw_name.trim_end_matches('.').to_ascii_lowercase();
        if let Some(category) = trie.match_host(&host) {
            let wire = build_error_response(&req, ResponseCode::NXDomain)?;
            return Ok(Some(BlockedDnsReply {
                wire,
                host,
                category,
            }));
        }
    }
    Ok(None)
}

pub fn build_error_response(req: &Message, code: ResponseCode) -> Result<Vec<u8>, String> {
    let mut resp = Message::new();
    resp.set_id(req.id());
    resp.set_message_type(MessageType::Response);
    resp.set_op_code(req.op_code());
    resp.set_recursion_desired(req.recursion_desired());
    resp.set_recursion_available(true);
    resp.set_response_code(code);
    for q in req.queries() {
        resp.add_query(q.clone());
    }
    resp.to_vec()
        .map_err(|e| format!("Failed serializing DNS response: {e}"))
}

async fn handle_dns_wire_query(state: Arc<DaemonState>, packet: &[u8]) -> Option<Vec<u8>> {
    process_dns_query(state, packet, false).await
}

async fn handle_dns_wire_query_tcp(state: Arc<DaemonState>, packet: &[u8]) -> Option<Vec<u8>> {
    process_dns_query(state, packet, true).await
}

async fn process_dns_query(
    state: Arc<DaemonState>,
    packet: &[u8],
    use_tcp: bool,
) -> Option<Vec<u8>> {
    let started = Instant::now();
    state.dns_queries_total.fetch_add(1, Ordering::Relaxed);

    let blocked = {
        let trie = state.trie.read().await;
        evaluate_dns_packet_block(packet, &trie)
    };

    match blocked {
        Ok(Some(reply_info)) => {
            state.dns_queries_blocked.fetch_add(1, Ordering::Relaxed);
            let elapsed_us = started.elapsed().as_micros() as u64;
            let proto_label = if use_tcp { "TCP" } else { "UDP" };
            let rec = FocusEventRecord {
                timestamp_utc: Utc::now(),
                source: "dns".to_string(),
                target: reply_info.host.clone(),
                allowed: false,
                category: reply_info.category.to_string(),
                reason: format!(
                    "Blocked DNS {proto_label} query for {} ({})",
                    reply_info.host, reply_info.category
                ),
                latency_us: elapsed_us,
            };
            state.record_event(rec).await;
            debug!(host = %reply_info.host, category = %reply_info.category, proto = proto_label, "DNS blocked -> NXDOMAIN");
            Some(reply_info.wire)
        }
        Ok(None) => {
            let upstream = state.upstream_dns_addr().await;
            let res = if use_tcp {
                forward_tcp_dns(&upstream, packet).await
            } else {
                forward_udp_dns(&upstream, packet).await
            };
            match res {
                Ok(resp) => Some(resp),
                Err(e) => {
                    warn!(upstream = %upstream, tcp = use_tcp, error = %e, "Upstream DNS failed");
                    Message::from_vec(packet)
                        .ok()
                        .and_then(|req| build_error_response(&req, ResponseCode::ServFail).ok())
                }
            }
        }
        Err(e) => {
            debug!(error = %e, "Ignoring malformed DNS query");
            None
        }
    }
}

async fn forward_udp_dns(upstream: &str, packet: &[u8]) -> Result<Vec<u8>, String> {
    let sock = UdpSocket::bind("0.0.0.0:0")
        .await
        .map_err(|e| format!("Upstream UDP bind error: {e}"))?;
    sock.send_to(packet, upstream)
        .await
        .map_err(|e| format!("Upstream UDP send error: {e}"))?;
    let mut buf = vec![0u8; MAX_DNS_UDP_BYTES];
    let (n, _) = tokio::time::timeout(UPSTREAM_TIMEOUT, sock.recv_from(&mut buf))
        .await
        .map_err(|_| "Upstream UDP timeout".to_string())?
        .map_err(|e| format!("Upstream UDP recv error: {e}"))?;
    buf.truncate(n);
    Ok(buf)
}

async fn forward_tcp_dns(upstream: &str, packet: &[u8]) -> Result<Vec<u8>, String> {
    let mut stream = tokio::time::timeout(UPSTREAM_TIMEOUT, TcpStream::connect(upstream))
        .await
        .map_err(|_| "Upstream TCP connect timeout".to_string())?
        .map_err(|e| format!("Upstream TCP connect error: {e}"))?;
    let len = u16::try_from(packet.len()).unwrap_or(u16::MAX);
    stream
        .write_all(&len.to_be_bytes())
        .await
        .map_err(|e| format!("Upstream TCP write len error: {e}"))?;
    stream
        .write_all(packet)
        .await
        .map_err(|e| format!("Upstream TCP write payload error: {e}"))?;

    let mut resp_len_buf = [0u8; 2];
    tokio::time::timeout(UPSTREAM_TIMEOUT, stream.read_exact(&mut resp_len_buf))
        .await
        .map_err(|_| "Upstream TCP read len timeout".to_string())?
        .map_err(|e| format!("Upstream TCP read len error: {e}"))?;
    let resp_len = u16::from_be_bytes(resp_len_buf) as usize;
    let mut resp = vec![0u8; resp_len];
    tokio::time::timeout(UPSTREAM_TIMEOUT, stream.read_exact(&mut resp))
        .await
        .map_err(|_| "Upstream TCP read payload timeout".to_string())?
        .map_err(|e| format!("Upstream TCP read payload error: {e}"))?;
    Ok(resp)
}
