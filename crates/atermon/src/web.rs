//! WebSocket transport + the minimal browser client. Same protocol as the local socket, one JSON
//! message per text frame. Secure by default: loopback only, Host/Origin checked (DNS rebinding,
//! cross-site pages), token required in the first message (never in the URL query).
// SPDX-License-Identifier: AGPL-3.0-only

use crate::server::{Daemon, Trust, serve};
use crate::session::err;
use atermon_protocol::{ErrorBody, code};
use axum::{
    Router,
    extract::{State, WebSocketUpgrade, ws::Message},
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
    routing::get,
};
use std::net::SocketAddr;
use std::sync::Arc;
use tokio::sync::mpsc;

const INDEX: &str = include_str!("../web/index.html");
const XTERM_JS: &str = include_str!("../web/vendor/xterm.js");
const XTERM_CSS: &str = include_str!("../web/vendor/xterm.css");
const APP_JS: &str = include_str!("../web/app.js");

/// Boxed (not `async fn`): the WebSocket handler can call `web.start` itself, a recursive future type.
pub fn start(
    daemon: Arc<Daemon>,
    addr: String,
) -> std::pin::Pin<Box<dyn Future<Output = Result<String, ErrorBody>> + Send>> {
    Box::pin(start_inner(daemon, addr))
}

async fn start_inner(daemon: Arc<Daemon>, addr: String) -> Result<String, ErrorBody> {
    let addr = addr.as_str();
    if let Some(url) = daemon.web_url.lock().unwrap().clone() {
        return Ok(url);
    }
    let sa: SocketAddr = addr
        .parse()
        .map_err(|e| err(code::BAD_REQUEST, format!("address {addr}: {e}")))?;
    if !sa.ip().is_loopback() && !daemon.allow_remote {
        return Err(err(
            code::UNAUTHORIZED,
            "refusing a non-loopback listener: there is no TLS yet. Use an SSH tunnel (ssh -L 7681:127.0.0.1:7681 host), or start the daemon with --allow-remote behind a TLS proxy",
        ));
    }
    let listener = tokio::net::TcpListener::bind(sa)
        .await
        .map_err(|e| err(code::INTERNAL, format!("bind {sa}: {e}")))?;
    let bound = listener
        .local_addr()
        .map_err(|e| err(code::INTERNAL, e.to_string()))?;
    let app = Router::new()
        .route(
            "/",
            get(|| async { page(INDEX, "text/html; charset=utf-8") }),
        )
        .route(
            "/xterm.js",
            get(|| async { page(XTERM_JS, "text/javascript") }),
        )
        .route("/xterm.css", get(|| async { page(XTERM_CSS, "text/css") }))
        .route("/app.js", get(|| async { page(APP_JS, "text/javascript") }))
        .route("/ws", get(ws))
        .with_state(daemon.clone());
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    let url = format!("http://{bound}/#token={}", daemon.token);
    *daemon.web_url.lock().unwrap() = Some(url.clone());
    Ok(url)
}

fn page(body: &'static str, ctype: &'static str) -> Response {
    (
        [
            (header::CONTENT_TYPE, ctype),
            (header::CONTENT_SECURITY_POLICY, "default-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; frame-ancestors 'none'"),
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
            (header::REFERRER_POLICY, "no-referrer"),
            (header::CACHE_CONTROL, "no-store"),
        ],
        body,
    )
        .into_response()
}

fn loopback_host(host: &str) -> bool {
    let h = host.rsplit_once(':').map_or(host, |(h, port)| {
        if port.chars().all(|c| c.is_ascii_digit()) {
            h
        } else {
            host
        }
    });
    matches!(h, "localhost" | "127.0.0.1" | "[::1]")
        || h.parse::<std::net::Ipv4Addr>()
            .is_ok_and(|ip| ip.is_loopback())
}

/// Same-origin and (unless remote is allowed) loopback Host: blocks other web pages and DNS rebinding.
pub fn origin_ok(headers: &HeaderMap, allow_remote: bool) -> bool {
    let host = headers
        .get(header::HOST)
        .and_then(|h| h.to_str().ok())
        .unwrap_or("");
    let origin = headers.get(header::ORIGIN).and_then(|h| h.to_str().ok());
    if host.is_empty() || (!allow_remote && !loopback_host(host)) {
        return false;
    }
    match origin {
        Some(o) => o == format!("http://{host}") || o == format!("https://{host}"),
        None => true, // non-browser clients send no Origin; they still need the token
    }
}

async fn ws(
    State(daemon): State<Arc<Daemon>>,
    headers: HeaderMap,
    up: WebSocketUpgrade,
) -> Response {
    if !origin_ok(&headers, daemon.allow_remote) {
        return (StatusCode::FORBIDDEN, "bad Host or Origin").into_response();
    }
    up.max_message_size(1 << 20)
        .on_upgrade(move |socket| async move {
            use futures_util::{SinkExt, StreamExt};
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
    assert!(origin_ok(
        &h("127.0.0.1:7681", Some("http://127.0.0.1:7681")),
        false
    ));
    assert!(origin_ok(&h("localhost:7681", None), false));
    assert!(!origin_ok(
        &h("127.0.0.1:7681", Some("http://evil.example")),
        false
    ));
    assert!(
        !origin_ok(
            &h("evil.example:7681", Some("http://evil.example:7681")),
            false
        ),
        "DNS rebinding"
    );
    assert!(origin_ok(
        &h("box.lan:7681", Some("https://box.lan:7681")),
        true
    ));
}
