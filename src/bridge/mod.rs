pub mod actions;
pub mod mdns;
pub mod pairing;
pub mod tls;

use crate::paths::HerdallPaths;
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::ffi::CStr;
use std::fs;
use std::net::{IpAddr, Ipv4Addr};

pub const DEFAULT_BRIDGE_BIND: &str = "0.0.0.0";
pub const DEFAULT_BRIDGE_PORT: u16 = 7338;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BridgeConfig {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default = "default_bind_addr")]
    pub bind_addr: String,
    #[serde(default = "default_tls_port")]
    pub tls_port: u16,
    #[serde(default = "default_advertise_mdns")]
    pub advertise_mdns: bool,
}

fn default_bind_addr() -> String {
    DEFAULT_BRIDGE_BIND.to_string()
}

fn default_tls_port() -> u16 {
    DEFAULT_BRIDGE_PORT
}

fn default_advertise_mdns() -> bool {
    true
}

impl Default for BridgeConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            bind_addr: default_bind_addr(),
            tls_port: default_tls_port(),
            advertise_mdns: default_advertise_mdns(),
        }
    }
}

pub fn load_bridge_config(paths: &HerdallPaths) -> Result<BridgeConfig> {
    let path = paths.bridge_config_path();
    if !path.exists() {
        return Ok(BridgeConfig::default());
    }
    let raw = fs::read_to_string(&path)
        .with_context(|| format!("failed to read bridge config {}", path.display()))?;
    if raw.trim().is_empty() {
        return Ok(BridgeConfig::default());
    }
    serde_json::from_str(&raw)
        .with_context(|| format!("invalid bridge config JSON in {}", path.display()))
}

pub fn save_bridge_config(paths: &HerdallPaths, cfg: &BridgeConfig) -> Result<()> {
    paths.ensure_dirs()?;
    let mut bytes = serde_json::to_vec_pretty(cfg)?;
    bytes.push(b'\n');
    HerdallPaths::atomic_write(&paths.bridge_config_path(), &bytes, Some(0o600))
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DetectedEndpoints {
    pub hostname: String,
    pub local_mdns_host: Option<String>,
    pub tailscale_ips: Vec<String>,
    pub lan_ips: Vec<String>,
}

impl DetectedEndpoints {
    /// Ordered host candidates for mobile clients: LAN IPs first (lowest latency at home),
    /// then `.local` mDNS host, then Tailscale IPs (seamless remote failover).
    pub fn ordered_pair_hosts(&self) -> Vec<String> {
        let mut out = Vec::new();
        for ip in &self.lan_ips {
            if !out.contains(ip) {
                out.push(ip.clone());
            }
        }
        if let Some(ref mdns) = self.local_mdns_host {
            if !out.contains(mdns) {
                out.push(mdns.clone());
            }
        }
        for ip in &self.tailscale_ips {
            if !out.contains(ip) {
                out.push(ip.clone());
            }
        }
        if out.is_empty() {
            out.push("127.0.0.1".to_string());
        }
        out
    }
}

#[cfg(target_os = "macos")]
fn read_macos_scutil(key: &str) -> Option<String> {
    let out = std::process::Command::new("/usr/sbin/scutil")
        .args(["--get", key])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let val = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if val.is_empty() {
        None
    } else {
        Some(val)
    }
}

pub fn detect_hostname() -> String {
    #[cfg(target_os = "macos")]
    {
        if let Some(local_name) = read_macos_scutil("LocalHostName") {
            return local_name;
        }
    }
    let mut buf = [0u8; 256];
    // SAFETY: `buf` is a valid writable stack buffer of length `buf.len()`.
    let rc = unsafe { libc::gethostname(buf.as_mut_ptr() as *mut libc::c_char, buf.len()) };
    if rc == 0 {
        let nul_pos = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
        let raw = String::from_utf8_lossy(&buf[..nul_pos]).trim().to_string();
        if !raw.is_empty() {
            return raw;
        }
    }
    "herdall-host".to_string()
}

/// Human-friendly machine name for Bonjour advertisement, pairing URIs, and mobile UI headers
/// (e.g. `Alex’s MacBook Pro` via macOS `scutil --get ComputerName`), falling back to `detect_hostname()`.
pub fn detect_display_name() -> String {
    #[cfg(target_os = "macos")]
    {
        if let Some(computer_name) = read_macos_scutil("ComputerName") {
            return computer_name;
        }
    }
    let host = detect_hostname();
    host.strip_suffix(".local").unwrap_or(&host).to_string()
}

fn is_tailscale_ipv4(ip: Ipv4Addr) -> bool {
    let [a, b, _, _] = ip.octets();
    a == 100 && (b & 0b1100_0000) == 64
}

fn is_ignored_lan_iface(name: &str) -> bool {
    name.starts_with("lo")
        || name.starts_with("utun")
        || name.starts_with("awdl")
        || name.starts_with("llw")
        || name.starts_with("anpi")
        || name.starts_with("bridge")
        || name.starts_with("ap")
        || name.starts_with("docker")
        || name.starts_with("br-")
        || name.starts_with("veth")
        || name.starts_with("virbr")
        || name.starts_with("cni")
        || name.starts_with("flannel")
        || name.starts_with("cali")
        || name.starts_with("cilium")
        || name.starts_with("podman")
        || name.starts_with("kube-ipvs")
        || name.starts_with("wg")
}

/// Detects whether any UP non-loopback interface carries a non-private, non-Tailscale public IPv4.
/// Used on Linux to default cloud VPS hosts to Relay-only instead of binding `0.0.0.0:7338`.
pub fn has_public_ipv4() -> bool {
    let mut ifap: *mut libc::ifaddrs = std::ptr::null_mut();
    // SAFETY: `getifaddrs` populates `ifap` on success (rc == 0); freed via `freeifaddrs` below.
    let rc = unsafe { libc::getifaddrs(&mut ifap) };
    if rc != 0 || ifap.is_null() {
        return false;
    }
    let mut found = false;
    let mut cur = ifap;
    while !cur.is_null() {
        // SAFETY: `cur` is a valid node in the linked list returned by `getifaddrs`.
        let ifa = unsafe { &*cur };
        cur = ifa.ifa_next;
        let flags = ifa.ifa_flags as i32;
        if (flags & libc::IFF_UP) == 0 || (flags & libc::IFF_LOOPBACK) != 0 {
            continue;
        }
        if ifa.ifa_addr.is_null() {
            continue;
        }
        // SAFETY: `ifa_addr` is non-null and starts with `sockaddr`.
        let family = unsafe { (*ifa.ifa_addr).sa_family as i32 };
        if family != libc::AF_INET {
            continue;
        }
        // SAFETY: `family == AF_INET` guarantees `ifa_addr` points to `sockaddr_in`.
        let sin = unsafe { &*(ifa.ifa_addr as *const libc::sockaddr_in) };
        let ip = Ipv4Addr::from(u32::from_be(sin.sin_addr.s_addr));
        if !ip.is_private()
            && !ip.is_loopback()
            && !ip.is_link_local()
            && !ip.is_unspecified()
            && !is_tailscale_ipv4(ip)
        {
            found = true;
            break;
        }
    }
    // SAFETY: `ifap` was returned by a successful `getifaddrs` call.
    unsafe { libc::freeifaddrs(ifap) };
    found
}

/// Discovers active local hostname, `.local` mDNS name, Tailscale CGNAT IPv4s (`100.64.0.0/10`),
/// and RFC 1918 LAN IPv4s purely via `libc::getifaddrs` (zero subprocesses).
pub fn detect_host_endpoints() -> DetectedEndpoints {
    let hostname = detect_hostname();
    let short_host = hostname.strip_suffix(".local").unwrap_or(&hostname);
    let local_mdns_host = if !short_host.is_empty() && short_host != "localhost" {
        Some(format!("{short_host}.local"))
    } else {
        None
    };

    let mut tailscale_ips = Vec::new();
    let mut lan_ips = Vec::new();

    let mut ifap: *mut libc::ifaddrs = std::ptr::null_mut();
    // SAFETY: `getifaddrs` populates `ifap` on success (rc == 0); freed via `freeifaddrs` below.
    let rc = unsafe { libc::getifaddrs(&mut ifap) };
    if rc == 0 && !ifap.is_null() {
        let mut cur = ifap;
        while !cur.is_null() {
            // SAFETY: `cur` is a valid node in the linked list returned by `getifaddrs`.
            let ifa = unsafe { &*cur };
            cur = ifa.ifa_next;

            let flags = ifa.ifa_flags as i32;
            if (flags & libc::IFF_UP) == 0 || (flags & libc::IFF_LOOPBACK) != 0 {
                continue;
            }
            if ifa.ifa_addr.is_null() || ifa.ifa_name.is_null() {
                continue;
            }
            // SAFETY: `ifa_addr` is non-null and starts with `sockaddr`.
            let family = unsafe { (*ifa.ifa_addr).sa_family as i32 };
            if family != libc::AF_INET {
                continue;
            }
            // SAFETY: `ifa_name` is a NUL-terminated C string from `getifaddrs`.
            let ifname = unsafe { CStr::from_ptr(ifa.ifa_name) }
                .to_string_lossy()
                .into_owned();
            // SAFETY: `family == AF_INET` guarantees `ifa_addr` points to `sockaddr_in`.
            let sin = unsafe { &*(ifa.ifa_addr as *const libc::sockaddr_in) };
            let ip = Ipv4Addr::from(u32::from_be(sin.sin_addr.s_addr));
            if ip.is_loopback() || ip.is_link_local() || ip.is_unspecified() {
                continue;
            }
            let ip_str = ip.to_string();
            if is_tailscale_ipv4(ip) {
                if !tailscale_ips.contains(&ip_str) {
                    tailscale_ips.push(ip_str);
                }
            } else if ip.is_private() && !is_ignored_lan_iface(&ifname) && !lan_ips.contains(&ip_str)
            {
                lan_ips.push(ip_str);
            }
        }
        // SAFETY: `ifap` was returned by a successful `getifaddrs` call.
        unsafe { libc::freeifaddrs(ifap) };
    }

    DetectedEndpoints {
        hostname,
        local_mdns_host,
        tailscale_ips,
        lan_ips,
    }
}

/// Validates the HTTP `Host` header on the remote TLS listener against DNS-rebinding attacks.
/// Allows IPv4/IPv6 literals, `localhost`, `.local`, `.ts.net`, or the machine's own hostname.
pub fn is_allowed_remote_host(host: &str, local_hostname: &str) -> bool {
    let trimmed = host.trim().to_ascii_lowercase();
    if trimmed.is_empty() {
        return false;
    }

    // Handle bracketed IPv6 literal: `[::1]:7338` or `[::1]`
    if let Some(rest) = trimmed.strip_prefix('[') {
        let Some((ip_part, after)) = rest.split_once(']') else {
            return false;
        };
        if !after.is_empty() {
            let Some(port) = after.strip_prefix(':') else {
                return false;
            };
            if port.is_empty() || !port.chars().all(|c| c.is_ascii_digit()) {
                return false;
            }
        }
        return ip_part.parse::<IpAddr>().is_ok();
    }

    let bare = match trimmed.rsplit_once(':') {
        Some((name, port)) if !port.is_empty() && port.chars().all(|c| c.is_ascii_digit()) => name,
        None => trimmed.as_str(),
        _ => return false,
    };

    if bare.parse::<Ipv4Addr>().is_ok() {
        return true;
    }
    if bare == "localhost" {
        return true;
    }
    let valid_dns_chars = bare
        .bytes()
        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'.');
    if !valid_dns_chars || bare.starts_with('.') || bare.ends_with('.') || bare.contains("..") {
        return false;
    }
    if bare.ends_with(".local") || bare.ends_with(".ts.net") {
        return true;
    }
    let local_low = local_hostname.trim().to_ascii_lowercase();
    let local_short = local_low.strip_suffix(".local").unwrap_or(&local_low);
    !local_short.is_empty() && (bare == local_low || bare == local_short)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn bridge_config_roundtrip_and_remote_host_allowlist() {
        let tmp = TempDir::new().unwrap();
        let paths = HerdallPaths::from_root(tmp.path().join(".herdall"));
        assert!(!load_bridge_config(&paths).unwrap().enabled);

        let cfg = BridgeConfig {
            enabled: true,
            bind_addr: "0.0.0.0".into(),
            tls_port: 7443,
            advertise_mdns: false,
        };
        save_bridge_config(&paths, &cfg).unwrap();
        assert_eq!(load_bridge_config(&paths).unwrap(), cfg);

        assert!(is_allowed_remote_host("192.168.1.42:7338", "Alexs-MacBook.local"));
        assert!(is_allowed_remote_host("100.88.12.5:7338", "Alexs-MacBook.local"));
        assert!(is_allowed_remote_host("[::1]:7338", "Alexs-MacBook.local"));
        assert!(is_allowed_remote_host("alexs-macbook.local:7338", "Alexs-MacBook.local"));
        assert!(is_allowed_remote_host("mac.tail1234.ts.net:7338", "Alexs-MacBook.local"));
        assert!(is_allowed_remote_host("alexs-macbook:7338", "Alexs-MacBook.local"));
        assert!(!is_allowed_remote_host("evil.com:7338", "Alexs-MacBook.local"));
        assert!(!is_allowed_remote_host("evil.local.attacker.com:7338", "Alexs-MacBook.local"));
        assert!(!is_allowed_remote_host("", "Alexs-MacBook.local"));
    }

    #[test]
    fn detect_hostname_display_name_and_mdns_host_are_clean() {
        let host = detect_hostname();
        let display = detect_display_name();
        let endpoints = detect_host_endpoints();
        assert!(!host.trim().is_empty());
        assert!(!display.trim().is_empty());
        if let Some(mdns) = endpoints.local_mdns_host {
            assert!(mdns.ends_with(".local"));
            assert!(!mdns.ends_with(".local.local"));
        }
    }

    #[test]
    fn ignored_lan_ifaces_filter_linux_container_and_virtual_nics() {
        for iface in [
            "docker0",
            "br-a1b2c3",
            "veth99",
            "virbr0",
            "cni0",
            "flannel.1",
            "cali1234",
            "cilium_host",
            "podman0",
            "kube-ipvs0",
            "wg0",
            "utun3",
            "awdl0",
        ] {
            assert!(is_ignored_lan_iface(iface), "expected {iface} to be ignored");
        }
        for iface in ["en0", "eth0", "ens3", "enp0s3", "wlan0", "wlp2s0"] {
            assert!(!is_ignored_lan_iface(iface), "expected {iface} to be allowed");
        }
    }
}
