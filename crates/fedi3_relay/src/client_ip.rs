/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Address of the client and IP allow lists.
use super::*;

pub(super) fn peer_ip(peer: &SocketAddr) -> String {
    peer.ip().to_string()
}

pub(super) fn client_ip(cfg: &RelayConfig, peer: &SocketAddr, headers: &HeaderMap) -> String {
    if !cfg.trust_proxy_headers {
        return peer_ip(peer);
    }

    // The relay only trusts these headers when deployed behind a reverse proxy
    // that overwrites them. Caddy *appends* the real client IP to any inbound
    // X-Forwarded-For, so the last element is the only trustworthy one; taking
    // the first let clients spoof the rate-limit/allowlist key (H-13 / RL-06).
    if let Some(v) = headers.get("X-Forwarded-For").and_then(|v| v.to_str().ok()) {
        for part in v.split(',').rev() {
            if let Some(ip) = parse_ip_str(part) {
                return ip;
            }
        }
    }
    if let Some(v) = headers.get("X-Real-IP").and_then(|v| v.to_str().ok()) {
        if let Some(ip) = parse_ip_str(v) {
            return ip;
        }
    }
    if let Some(v) = headers.get("Forwarded").and_then(|v| v.to_str().ok()) {
        if let Some(ip) = parse_forwarded_for_ip(v) {
            return ip;
        }
    }

    peer_ip(peer)
}

pub(super) fn client_ip_addr(cfg: &RelayConfig, peer: &SocketAddr, headers: &HeaderMap) -> IpAddr {
    client_ip(cfg, peer, headers)
        .parse()
        .unwrap_or_else(|_| peer.ip())
}

pub(super) fn is_ip_allowed(cfg: &RelayConfig, ip: IpAddr) -> bool {
    if ip_in_rules(&cfg.ip_denylist, ip) {
        return false;
    }
    if !cfg.ip_allowlist.is_empty() && !ip_in_rules(&cfg.ip_allowlist, ip) {
        return false;
    }
    true
}

pub(super) fn parse_ip_str(s: &str) -> Option<String> {
    let s = s.trim().trim_matches('"').trim();
    // Bracketed IPv6, optionally with a port: [::1] or [::1]:443
    if let Some(rest) = s.strip_prefix('[') {
        let ip_part = rest.split(']').next()?.trim();
        return ip_part.parse::<IpAddr>().ok().map(|ip| ip.to_string());
    }
    // Bare address (IPv4 or IPv6).
    if let Ok(ip) = s.parse::<IpAddr>() {
        return Some(ip.to_string());
    }
    // host:port (IPv4 only; bare IPv6 already matched above).
    if let Some((host, port)) = s.rsplit_once(':') {
        if !port.is_empty() && port.chars().all(|c| c.is_ascii_digit()) {
            if let Ok(ip) = host.parse::<IpAddr>() {
                return Some(ip.to_string());
            }
        }
    }
    None
}

#[derive(Debug, Clone)]
pub(super) enum IpRule {
    Single(IpAddr),
    Cidr(IpAddr, u8),
}

pub(super) fn parse_ip_rules(env: Option<String>) -> Vec<IpRule> {
    let Some(raw) = env else {
        return Vec::new();
    };
    raw.split([',', ' ', '\n', '\t'])
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .filter_map(parse_ip_rule)
        .collect()
}

pub(super) fn parse_ip_rule(s: &str) -> Option<IpRule> {
    let s = s.trim();
    if let Some((addr, prefix)) = s.split_once('/') {
        let ip: IpAddr = addr.trim().parse().ok()?;
        let prefix: u8 = prefix.trim().parse().ok()?;
        return Some(IpRule::Cidr(ip, prefix));
    }
    let ip: IpAddr = s.parse().ok()?;
    Some(IpRule::Single(ip))
}

pub(super) fn ip_in_rules(rules: &[IpRule], ip: IpAddr) -> bool {
    rules.iter().any(|rule| match rule {
        IpRule::Single(addr) => *addr == ip,
        IpRule::Cidr(addr, prefix) => ip_in_cidr(ip, *addr, *prefix),
    })
}

pub(super) fn ip_in_cidr(ip: IpAddr, base: IpAddr, prefix: u8) -> bool {
    match (ip, base) {
        (IpAddr::V4(ip), IpAddr::V4(base)) => {
            let prefix = prefix.min(32);
            let mask = if prefix == 0 {
                0
            } else {
                u32::MAX << (32 - prefix)
            };
            (u32::from(ip) & mask) == (u32::from(base) & mask)
        }
        (IpAddr::V6(ip), IpAddr::V6(base)) => {
            let prefix = prefix.min(128);
            let mask = if prefix == 0 {
                0
            } else {
                u128::MAX << (128 - prefix)
            };
            (u128::from(ip) & mask) == (u128::from(base) & mask)
        }
        _ => false,
    }
}

pub(super) fn parse_forwarded_for_ip(forwarded: &str) -> Option<String> {
    // Forwarded: for=...;proto=https;host=...
    // Multiple forwarded elements may be present; the last one is the one added
    // by our trusted proxy.
    let mut last = None;
    for part in forwarded.split(';') {
        let part = part.trim();
        let lower = part.to_ascii_lowercase();
        if !lower.starts_with("for=") {
            continue;
        }
        let raw = part.split_once('=')?.1.trim();
        if let Some(ip) = parse_ip_str(raw) {
            last = Some(ip);
        }
    }
    last
}
