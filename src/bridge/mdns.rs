use std::process::{Child, Command, Stdio};
use tracing::{info, warn};

/// Lightweight macOS Bonjour advertiser backed by `/usr/bin/dns-sd` so mobile clients on the
/// same Wi-Fi LAN can rediscover the host across DHCP IP changes without UDP 5353 conflicts.
pub struct BonjourAdvertiser {
    child: Option<Child>,
}

impl BonjourAdvertiser {
    pub fn start(display_name: &str, tls_port: u16, fp_prefix: &str) -> Self {
        #[cfg(not(any(target_os = "macos", target_os = "linux")))]
        {
            let _ = (display_name, tls_port, fp_prefix);
            return Self { child: None };
        }
        #[cfg(any(target_os = "macos", target_os = "linux"))]
        {
            let clean_name: String = display_name
                .trim()
                .strip_suffix(".local")
                .unwrap_or(display_name.trim())
                .chars()
                .filter(|c| !c.is_control())
                .take(48)
                .collect();
            let instance_name = if clean_name.is_empty() {
                "Herdall".to_string()
            } else {
                format!("Herdall ({clean_name})")
            };
            let port_str = tls_port.to_string();
            let fp_txt = format!("fp={fp_prefix}");

            #[cfg(target_os = "macos")]
            let spawn_res = Command::new("/usr/bin/dns-sd")
                .args([
                    "-R",
                    &instance_name,
                    "_herdall._tcp",
                    "local",
                    &port_str,
                    "v=1",
                    &fp_txt,
                ])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn();

            #[cfg(target_os = "linux")]
            let spawn_res = Command::new("avahi-publish-service")
                .args([
                    &instance_name,
                    "_herdall._tcp",
                    &port_str,
                    "v=1",
                    &fp_txt,
                ])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn();

            match spawn_res {
                Ok(child) => {
                    info!(
                        "advertising mDNS _herdall._tcp on port {} (pid={})",
                        tls_port,
                        child.id()
                    );
                    Self { child: Some(child) }
                }
                Err(e) => {
                    warn!("mDNS advertisement skipped (advertiser unavailable): {e}");
                    Self { child: None }
                }
            }
        }
    }

    pub fn is_active(&self) -> bool {
        self.child.is_some()
    }
}

impl Drop for BonjourAdvertiser {
    fn drop(&mut self) {
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}
