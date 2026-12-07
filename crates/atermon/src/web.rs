// SPDX-License-Identifier: AGPL-3.0-only
//! WebSocket transport + the browser client. Same protocol as the local socket, one JSON message per
//! text frame. Secure by default: loopback only, Host/Origin checked (DNS rebinding, cross-site pages),
//! token required in the first message (never in the URL query, never in Referer).
// SPDX-License-Identifier: AGPL-3.0-only

use crate::server::{Daemon, Trust, WebConfig, serve};
use crate::session::err;
use atermon_protocol::{self as p, ErrorBody, code};
use axum::{
    Router,
    extract::{State, WebSocketUpgrade, ws::Message},
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
    routing::get,
};
use std::net::SocketAddr;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use tokio::sync::mpsc;

const INDEX: &str = include_str!("../web/index.html");
const XTERM_JS: &str = include_str!("../web/vendor/xterm.js");
const XTERM_CSS: &str = include_str!("../web/vendor/xterm.css");
const APP_JS: &str = include_str!("../web/app.js");

type BoxFut<T> = std::pin::Pin<Box<dyn Future<Output = T> + Send>>;

/// Boxed (not `async fn`): the WebSocket handler can reach `web.start` itself, a recursive future type.
pub fn start(daemon: Arc<Daemon>, w: p::WebParams) -> BoxFut<Result<p::WebResult, ErrorBody>> {
    Box::pin(start_inner(daemon, w))
}

fn result(d: &Daemon, base: &str) -> p::WebResult {
    p::WebResult { url: format!("{base}/#token={}", d.token), base: base.to_string() }
}

/// Host part of a `host[:port]` or URL authority.
fn host_only(h: &str) -> &str {
    let h = h.split_once("://").map_or(h, |x| x.1).split('/').next().unwrap_or("");
    if h.starts_with('[') {
        return h.split_once(']').map_or(h, |x| &h[..=x.0.len()]);
    }
    h.rsplit_once(':').filter(|(_, port)| port.chars().all(|c| c.is_ascii_digit())).map_or(h, |x| x.0)
}

async fn start_inner(daemon: Arc<Daemon>, w: p::WebParams) -> Result<p::WebResult, ErrorBody> {
    if let Some(cfg) = daemon.web.lock().unwrap().clone() {
        return Ok(result(&daemon, &cfg.base)); // already running: one listener per daemon
    }
    let addr = w.addr.as_deref().unwrap_or("127.0.0.1:7681");
    let sa: SocketAddr = addr.parse().map_err(|e| err(code::BAD_REQUEST, format!("address {addr}: {e}")))?;
    if !sa.ip().is_loopback() && !w.allow_remote {
        return Err(err(
            code::UNAUTHORIZED,
            "refusing a non-loopback listener without allow_remote (plain HTTP). Prefer a loopback listener behind \
             `tailscale serve`, an SSH tunnel or a TLS proxy (see docs/guide.md)",
        ));
    }
    let listener =
        tokio::net::TcpListener::bind(sa).await.map_err(|e| err(code::INTERNAL, format!("bind {sa}: {e}")))?;
    let bound = listener.local_addr().map_err(|e| err(code::INTERNAL, e.to_string()))?;
    let mut allow_hosts = w.allow_hosts.clone();
    let base = match &w.public_url {
        Some(u) => {
            allow_hosts.push(host_only(u).to_string());
            u.trim_end_matches('/').to_string()
        }
        None => format!("http://{bound}"),
    };
    let cfg = WebConfig { base: base.clone(), allow_remote: w.allow_remote, allow_hosts };
    *daemon.web.lock().unwrap() = Some(cfg);
    let app = Router::new()
        .route("/", get(|| async { page(INDEX, "text/html; charset=utf-8") }))
        .route("/xterm.js", get(|| async { page(XTERM_JS, "text/javascript") }))
        .route("/xterm.css", get(|| async { page(XTERM_CSS, "text/css") }))
        .route("/app.js", get(|| async { page(APP_JS, "text/javascript") }))
        .route("/ws", get(ws))
        .with_state(daemon.clone());
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    Ok(result(&daemon, &base))
}

fn page(body: &'static str, ctype: &'static str) -> Response {
    (
        [
            (header::CONTENT_TYPE, ctype),
            (
                header::CONTENT_SECURITY_POLICY,
                "default-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; frame-ancestors 'none'",
            ),
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
            (header::REFERRER_POLICY, "no-referrer"),
            (header::CACHE_CONTROL, "no-store"),
        ],
        body,
    )
        .into_response()
}

fn loopback_host(h: &str) -> bool {
    matches!(h, "localhost" | "[::1]") || h.parse::<std::net::Ipv4Addr>().is_ok_and(|ip| ip.is_loopback())
}

/// Same-origin, and a Host that is loopback or explicitly allowed (proxy name) unless remote is allowed:
/// blocks other web pages and DNS rebinding.
pub fn origin_ok(headers: &HeaderMap, cfg: &WebConfig) -> bool {
    let host = headers.get(header::HOST).and_then(|h| h.to_str().ok()).unwrap_or("");
    let origin = headers.get(header::ORIGIN).and_then(|h| h.to_str().ok());
    let name = host_only(host);
    if host.is_empty() || !(cfg.allow_remote || loopback_host(name) || cfg.allow_hosts.iter().any(|a| a == name)) {
        return false;
    }
    match origin {
        Some(o) => o == format!("http://{host}") || o == format!("https://{host}"),
        None => true, // non-browser clients send no Origin; they still need a token
    }
}

struct NetSlot(Arc<Daemon>);
impl Drop for NetSlot {
    fn drop(&mut self) {
        self.0.network_clients.fetch_sub(1, Ordering::Relaxed);
    }
}

async fn ws(State(daemon): State<Arc<Daemon>>, headers: HeaderMap, up: WebSocketUpgrade) -> Response {
    let cfg = daemon.web.lock().unwrap().clone().unwrap_or_default();
    if !origin_ok(&headers, &cfg) {
        return (StatusCode::FORBIDDEN, "bad Host or Origin").into_response();
    }
    if daemon.network_clients.fetch_add(1, Ordering::Relaxed) >= daemon.limits.network_connections {
        daemon.network_clients.fetch_sub(1, Ordering::Relaxed);
        return (StatusCode::SERVICE_UNAVAILABLE, "too many network clients").into_response();
    }
    let slot = NetSlot(daemon.clone());
    up.max_message_size(1 << 20).on_upgrade(move |socket| async move {
        use futures_util::{SinkExt, StreamExt};
        let _slot = slot;
        let (mut tx, mut rx) = socket.split();
        let (in_tx, in_rx) = mpsc::channel(64);
        let (out_tx, mut out_rx) = mpsc::channel::<String>(1024);
        tokio::spawn(async move {
            while let Some(Ok(msg)) = rx.next().await {
                match msg {
                    Message::Text(t) => {
                        if in_tx.send(t.to_string()).await.is_err() {
                            break;
                        }
                    }
                    Message::Close(_) => break,
                    _ => {}
                }
            }
        });
        let writer = tokio::spawn(async move {
            while let Some(m) = out_rx.recv().await {
                if tx.send(Message::Text(m.into())).await.is_err() {
                    break;
                }
            }
            let _ = tx.close().await;
        });
        serve(daemon, Trust::Network, in_rx, out_tx).await;
        let _ = writer.await;
    })
}

#[test]
fn host_and_origin_checks() {
    let h = |host: &str, origin: Option<&str>| {
        let mut m = HeaderMap::new();
        m.insert(header::HOST, host.parse().unwrap());
        if let Some(o) = origin {
            m.insert(header::ORIGIN, o.parse().unwrap());
        }
        m
    };
    let local = WebConfig::default();
    assert!(origin_ok(&h("127.0.0.1:7681", Some("http://127.0.0.1:7681")), &local));
    assert!(origin_ok(&h("localhost:7681", None), &local));
    assert!(origin_ok(&h("[::1]:7681", None), &local));
    assert!(!origin_ok(&h("127.0.0.1:7681", Some("http://evil.example")), &local));
    assert!(!origin_ok(&h("evil.example:7681", Some("http://evil.example:7681")), &local), "DNS rebinding");
    let proxied = WebConfig { allow_hosts: vec!["box.tail1.ts.net".into()], ..Default::default() };
    assert!(origin_ok(&h("box.tail1.ts.net", Some("https://box.tail1.ts.net")), &proxied));
    assert!(!origin_ok(&h("other.ts.net", Some("https://other.ts.net")), &proxied));
    let remote = WebConfig { allow_remote: true, ..Default::default() };
    assert!(origin_ok(&h("box.lan:7681", Some("https://box.lan:7681")), &remote));
    assert_eq!(host_only("https://box.tail1.ts.net/"), "box.tail1.ts.net");
    assert_eq!(host_only("[::1]:7681"), "[::1]");
}
