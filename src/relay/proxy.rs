//! Dials the relay WebSocket, through an HTTP CONNECT proxy when the environment names one.
//!
//! `tokio_tungstenite::connect_async` ignores `HTTPS_PROXY`, so a host whose only way out is a
//! proxy (cloud agent VMs, corporate networks) could never reach the relay. TLS runs inside the
//! tunnel and is still checked against the built-in public roots only: a proxy that decrypts the
//! traffic is refused, so it never sees the host secret.

use anyhow::{anyhow, Context, Result};
use hyper_util::client::legacy::connect::proxy::Tunnel;
use hyper_util::client::legacy::connect::HttpConnector;
use hyper_util::client::proxy::matcher::{Intercept, Matcher};
use std::net::IpAddr;
use tokio::net::TcpStream;
use tokio_tungstenite::tungstenite::handshake::client::{Request, Response};
use tokio_tungstenite::tungstenite::http::Uri;
use tokio_tungstenite::{client_async_tls_with_config, connect_async, MaybeTlsStream, WebSocketStream};
use tower::{Service, ServiceExt};
use tracing::warn;

pub(super) type WsStream = WebSocketStream<MaybeTlsStream<TcpStream>>;

/// Reads `HTTPS_PROXY`, `HTTP_PROXY`, `ALL_PROXY` and `NO_PROXY` (either case) on every dial.
pub(super) async fn connect_relay(req: Request) -> Result<(WsStream, Response)> {
    connect_with(req, &Matcher::from_env()).await
}

async fn connect_with(req: Request, matcher: &Matcher) -> Result<(WsStream, Response)> {
    let target = proxy_lookup_uri(req.uri())?;
    let Some(proxy) = proxy_for(&target, matcher) else {
        return Ok(connect_async(req).await?);
    };
    // Errors here end up in the log and never quote the proxy address: when a password holds an
    // unescaped `@` or `/`, the matcher leaves part of it in the parsed host.
    let mut tunnel = Tunnel::new(proxy.uri().clone(), HttpConnector::new());
    if let Some(auth) = proxy.basic_auth() {
        tunnel = tunnel.with_auth(auth.clone());
    }
    let tcp = tunnel
        .ready()
        .await
        .map_err(anyhow::Error::from)?
        .call(target)
        .await
        .context("the HTTP proxy from the environment did not open a tunnel to the relay")?
        .into_inner();
    client_async_tls_with_config(req, tcp, None, None)
        .await
        .context("relay handshake through the HTTP proxy failed")
}

/// The relay address as `http(s)://host:port`: the matcher knows only those two schemes, and the
/// tunnel would assume 443 for a `ws://` relay without a port.
fn proxy_lookup_uri(ws: &Uri) -> Result<Uri> {
    let (scheme, default_port) = match ws.scheme_str() {
        Some("wss") => ("https", 443),
        Some("ws") => ("http", 80),
        other => return Err(anyhow!("unsupported relay WebSocket scheme: {other:?}")),
    };
    let host = ws.host().context("relay URL has no host")?;
    let port = ws.port_u16().unwrap_or(default_port);
    Ok(format!("{scheme}://{host}:{port}/").parse()?)
}

fn proxy_for(target: &Uri, matcher: &Matcher) -> Option<Intercept> {
    if target.host().is_some_and(is_loopback_host) {
        return None;
    }
    let proxy = matcher.intercept(target)?;
    match proxy.uri().scheme_str() {
        Some("http") => Some(proxy),
        other => {
            warn!(
                "relay: {} proxies are not supported, connecting directly",
                other.unwrap_or("unknown")
            );
            None
        }
    }
}

fn is_loopback_host(host: &str) -> bool {
    host.eq_ignore_ascii_case("localhost")
        || host
            .trim_start_matches('[')
            .trim_end_matches(']')
            .parse::<IpAddr>()
            .is_ok_and(|ip| ip.is_loopback())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bridge::tls::ensure_rustls_provider;
    use futures_util::{SinkExt, StreamExt};
    use std::sync::Arc;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;
    use tokio::task::JoinHandle;
    use tokio_tungstenite::tungstenite::client::IntoClientRequest;
    use tokio_tungstenite::tungstenite::Message;

    /// Accepts one CONNECT, answers `status`, and on 200 pipes to `upstream` whatever host was
    /// asked for. Returns the request head it received.
    async fn mock_proxy(status: &'static str, upstream: Option<u16>) -> (u16, JoinHandle<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let task = tokio::spawn(async move {
            let (mut client, _) = listener.accept().await.unwrap();
            let mut head = Vec::new();
            while !head.ends_with(b"\r\n\r\n") {
                head.push(client.read_u8().await.unwrap());
            }
            client
                .write_all(format!("HTTP/1.1 {status}\r\n\r\n").as_bytes())
                .await
                .unwrap();
            if let Some(port) = upstream {
                let mut server = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
                let _ = tokio::io::copy_bidirectional(&mut client, &mut server).await;
            }
            String::from_utf8(head).unwrap()
        });
        (port, task)
    }

    fn matcher(proxy: &str, no: &str) -> Matcher {
        Matcher::builder().all(proxy.to_string()).no(no.to_string()).build()
    }

    fn uses_proxy(ws_url: &str, m: &Matcher) -> bool {
        proxy_for(&proxy_lookup_uri(&ws_url.parse().unwrap()).unwrap(), m).is_some()
    }

    #[test]
    fn lookup_uri_maps_schemes_and_default_ports() {
        let lookup = |s: &str| proxy_lookup_uri(&s.parse().unwrap()).map(|u| u.to_string());
        assert_eq!(lookup("wss://relay.test/v1/rooms/r/host").unwrap(), "https://relay.test:443/");
        assert_eq!(lookup("ws://relay.test/x").unwrap(), "http://relay.test:80/");
        assert_eq!(lookup("wss://relay.test:8443/x").unwrap(), "https://relay.test:8443/");
        assert_eq!(lookup("ws://[2001:db8::1]:9/x").unwrap(), "http://[2001:db8::1]:9/");
        assert!(lookup("https://relay.test/x").is_err());
    }

    #[test]
    fn proxy_selection_honors_no_proxy_loopback_and_scheme() {
        let m = matcher("http://proxy.test:3128", "internal.test");
        assert!(uses_proxy("wss://relay.test/x", &m));
        assert!(uses_proxy("ws://relay.test/x", &m));
        assert!(!uses_proxy("wss://relay.internal.test/x", &m));
        for local in ["ws://localhost:1/x", "ws://127.0.0.1:1/x", "ws://[::1]:1/x"] {
            assert!(!uses_proxy(local, &m), "{local} must skip the proxy");
        }
        assert!(!uses_proxy("wss://relay.test/x", &matcher("socks5://proxy.test:1080", "")));
        assert!(!uses_proxy("wss://relay.test/x", &matcher("https://proxy.test:3129", "")));
        assert!(!uses_proxy("wss://relay.test/x", &Matcher::builder().build()));
    }

    #[tokio::test]
    async fn websocket_works_through_connect_proxy_with_credentials() {
        let relay = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let relay_port = relay.local_addr().unwrap().port();
        tokio::spawn(async move {
            let (tcp, _) = relay.accept().await.unwrap();
            let mut ws = tokio_tungstenite::accept_async(tcp).await.unwrap();
            while let Some(Ok(msg)) = ws.next().await {
                if msg.is_text() {
                    ws.send(msg).await.unwrap();
                }
            }
        });
        let (proxy_port, proxy) = mock_proxy("200 Connection established", Some(relay_port)).await;

        let mut req = "ws://relay.test/v1/rooms/r/host".into_client_request().unwrap();
        req.headers_mut()
            .insert("Authorization", "Bearer host-secret".parse().unwrap());
        let m = matcher(&format!("http://user:pass@127.0.0.1:{proxy_port}"), "");
        let (mut ws, resp) = connect_with(req, &m).await.unwrap();
        assert_eq!(resp.status(), 101);
        ws.send(Message::Text("ping".into())).await.unwrap();
        assert_eq!(ws.next().await.unwrap().unwrap(), Message::Text("ping".into()));
        ws.close(None).await.unwrap();
        drop(ws);

        let head = proxy.await.unwrap();
        assert!(head.starts_with("CONNECT relay.test:80 HTTP/1.1\r\n"), "{head}");
        assert!(head.contains("Proxy-Authorization: Basic dXNlcjpwYXNz\r\n"), "{head}");
        assert!(!head.contains("host-secret"), "relay secret leaked to the proxy: {head}");
    }

    #[tokio::test]
    async fn refused_tunnel_is_an_error_without_credentials_or_direct_fallback() {
        // The second password is not percent-encoded, so the matcher splits it at the first `@`.
        for userinfo in ["user:hunter2", "user:p@hunter2"] {
            let (proxy_port, proxy) = mock_proxy("403 Forbidden", None).await;
            let m = matcher(&format!("http://{userinfo}@127.0.0.1:{proxy_port}"), "");
            let req = "wss://relay.test/x".into_client_request().unwrap();
            let err = format!("{:#}", connect_with(req, &m).await.unwrap_err());
            assert!(err.contains("did not open a tunnel"), "{err}");
            assert!(!err.contains("hunter2") && !err.contains("user"), "{err}");
            assert!(proxy.await.unwrap().starts_with("CONNECT relay.test:443 "));
        }
        // An unescaped `/` ends the authority, so the "proxy host" becomes the user name.
        let m = matcher("http://user:hunter2/x@127.0.0.1:1", "");
        let req = "wss://relay.test/x".into_client_request().unwrap();
        let err = format!("{:#}", connect_with(req, &m).await.unwrap_err());
        assert!(!err.contains("hunter2") && !err.contains("user"), "{err}");
    }

    /// The security property of this module: an intercepting proxy gets a failed handshake, not
    /// the `Authorization: Bearer <host secret>` header.
    #[tokio::test]
    async fn intercepting_proxy_certificate_is_rejected() {
        ensure_rustls_provider();
        let cert = rcgen::generate_simple_self_signed(vec!["relay.test".to_string()]).unwrap();
        let key = rustls::pki_types::PrivateKeyDer::Pkcs8(cert.key_pair.serialize_der().into());
        let cfg = rustls::ServerConfig::builder()
            .with_no_client_auth()
            .with_single_cert(vec![cert.cert.der().clone()], key)
            .unwrap();
        let mitm = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let mitm_port = mitm.local_addr().unwrap().port();
        let intercepted = tokio::spawn(async move {
            let (tcp, _) = mitm.accept().await.unwrap();
            tokio_rustls::TlsAcceptor::from(Arc::new(cfg)).accept(tcp).await.is_ok()
        });
        let (proxy_port, _proxy) = mock_proxy("200 OK", Some(mitm_port)).await;

        let req = "wss://relay.test/x".into_client_request().unwrap();
        let m = matcher(&format!("http://127.0.0.1:{proxy_port}"), "");
        let err = format!("{:#}", connect_with(req, &m).await.unwrap_err());
        assert!(err.contains("UnknownIssuer"), "{err}");
        assert!(!intercepted.await.unwrap(), "TLS with the interceptor must not complete");
    }
}
