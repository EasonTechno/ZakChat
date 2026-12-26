//! Minimal whitelist forward proxy for sandboxes (`sandbox-gateway:3128`).
//!
//! Supports:
//! - `CONNECT host:port` (HTTPS tunneling; only ports 80/443 unless test override)
//! - absolute-form plain HTTP requests (`GET http://host/path HTTP/1.1`)
//!
//! Every connection must carry the per-run `SANDBOX_TOKEN` in
//! `Proxy-Authorization` (`Bearer <jwt>` or `Basic base64("<jwt>:")`, the
//! latter is what `curl` sends for `http://<jwt>@sandbox-gateway:3128`).
//! Target hosts are checked against the global allowlist + token `net_allow`,
//! resolved IPs must be public (SSRF guard), and every attempt is audited
//! (host/contact_id/run_id/bytes, never the token).

use std::time::{Duration, Instant};

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

use super::{normalize_host, parse_proxy_token, GatewayState, SandboxClaims};

const MAX_HEAD_BYTES: usize = 64 * 1024;
const HEAD_TIMEOUT: Duration = Duration::from_secs(10);

pub async fn serve_proxy(
    listener: TcpListener,
    state: std::sync::Arc<GatewayState>,
) -> std::io::Result<()> {
    loop {
        let (client, _peer) = listener.accept().await?;
        let state = state.clone();
        tokio::spawn(async move {
            if let Err(err) = handle_connection(client, state).await {
                tracing::debug!(error = %err, "sandbox gateway proxy connection ended with error");
            }
        });
    }
}

struct ProxyHead {
    method: String,
    target: String,
    headers: Vec<(String, String)>,
    leftover: Vec<u8>,
}

async fn read_head(client: &mut TcpStream) -> std::io::Result<Option<ProxyHead>> {
    let mut buf = Vec::with_capacity(1024);
    let mut chunk = [0u8; 1024];
    let deadline = tokio::time::Instant::now() + HEAD_TIMEOUT;
    loop {
        if let Some(pos) = find_head_end(&buf) {
            let head_text = String::from_utf8_lossy(&buf[..pos]).to_string();
            let leftover = buf[pos + 4..].to_vec();
            let mut lines = head_text.split("\r\n");
            let Some(first) = lines.next() else {
                return Ok(None);
            };
            let mut parts = first.split_whitespace();
            let method = parts.next().unwrap_or_default().to_string();
            let target = parts.next().unwrap_or_default().to_string();
            if method.is_empty() || target.is_empty() {
                return Ok(None);
            }
            let mut headers = Vec::new();
            for line in lines {
                if let Some((name, value)) = line.split_once(':') {
                    headers.push((name.trim().to_ascii_lowercase(), value.trim().to_string()));
                }
            }
            return Ok(Some(ProxyHead {
                method,
                target,
                headers,
                leftover,
            }));
        }
        if buf.len() > MAX_HEAD_BYTES {
            return Ok(None);
        }
        let n = match tokio::time::timeout_at(deadline, client.read(&mut chunk)).await {
            Err(_) => return Ok(None),
            Ok(Ok(0)) => return Ok(None),
            Ok(Ok(n)) => n,
            Ok(Err(_)) => return Ok(None),
        };
        buf.extend_from_slice(&chunk[..n]);
    }
}

fn find_head_end(buf: &[u8]) -> Option<usize> {
    buf.windows(4).position(|w| w == b"\r\n\r\n")
}

async fn write_error(
    stream: &mut TcpStream,
    status: u16,
    reason: &str,
    code: &str,
    message: &str,
    extra: &str,
) {
    let body = serde_json::json!({"error": {"code": code, "message": message}}).to_string();
    let response = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n{extra}\r\n{body}",
        body.len()
    );
    // Best-effort write+shutdown; callers ignore network errors.
    let _ = stream.write_all(response.as_bytes()).await;
    let _ = stream.shutdown().await;
}

fn header_value<'a>(headers: &'a [(String, String)], name: &str) -> Option<&'a str> {
    headers
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(name))
        .map(|(_, v)| v.as_str())
}

fn authenticate(
    state: &GatewayState,
    headers: &[(String, String)],
) -> Result<SandboxClaims, String> {
    let header = header_value(headers, "proxy-authorization")
        .ok_or_else(|| "missing Proxy-Authorization".to_string())?;
    let token =
        parse_proxy_token(header).ok_or_else(|| "malformed Proxy-Authorization".to_string())?;
    state
        .sandbox_jwt
        .verify(&token)
        .map_err(|err| err.body(String::new()).error.message)
}

fn proxy_port_allowed(state: &GatewayState, port: u16) -> bool {
    state.config.allow_any_proxy_port || matches!(port, 80 | 443)
}

fn parse_connect_target(target: &str) -> Option<(String, u16)> {
    if let Some(rest) = target.strip_prefix('[') {
        let (host, tail) = rest.split_once(']')?;
        let port = tail.strip_prefix(':')?.parse::<u16>().ok()?;
        return Some((host.to_ascii_lowercase(), port));
    }
    let (host, port) = target.rsplit_once(':')?;
    let port = port.parse::<u16>().ok()?;
    if host.is_empty() {
        return None;
    }
    Some((host.to_ascii_lowercase(), port))
}

fn host_for_allowlist(raw: &str) -> String {
    // IPv6 literals contain ':' and are handled as-is; DNS names are normalised.
    if raw.contains(':') {
        raw.to_ascii_lowercase()
    } else {
        normalize_host(raw)
    }
}

async fn handle_connection(
    mut client: TcpStream,
    state: std::sync::Arc<GatewayState>,
) -> std::io::Result<()> {
    let Some(head) = read_head(&mut client).await? else {
        write_error(
            &mut client,
            400,
            "Bad Request",
            "bad_request",
            "malformed proxy request",
            "",
        )
        .await;
        return Ok(());
    };
    let claims = match authenticate(&state, &head.headers) {
        Ok(claims) => claims,
        Err(reason) => {
            state.audit.record(
                "proxy_auth",
                None,
                None,
                head.target.clone(),
                "denied",
                serde_json::json!({"reason": reason}),
            );
            write_error(
                &mut client,
                407,
                "Proxy Authentication Required",
                "invalid_token",
                &reason,
                "Proxy-Authenticate: Basic realm=\"zakchat\"\r\n",
            )
            .await;
            return Ok(());
        }
    };

    if head.method.eq_ignore_ascii_case("CONNECT") {
        handle_connect(client, &state, &claims, head).await
    } else {
        handle_plain_http(client, &state, &claims, head).await
    }
}

async fn resolve_allowed(
    state: &GatewayState,
    claims: &SandboxClaims,
    host: &str,
    port: u16,
    action: &str,
    method: &str,
) -> Result<Vec<std::net::SocketAddr>, (u16, &'static str, &'static str, String)> {
    let host_norm = host_for_allowlist(host);
    if !state.config.is_host_allowed(&host_norm, claims) {
        state.audit.record(
            action,
            Some(claims.sub),
            Some(claims.run_id),
            &host_norm,
            "denied",
            serde_json::json!({"reason": "domain_not_allowed", "method": method, "port": port}),
        );
        return Err((
            403,
            "Forbidden",
            "domain_not_allowed",
            format!("domain `{host_norm}` is not in the sandbox allowlist"),
        ));
    }
    let ips = state
        .resolver
        .resolve(&host_norm, port)
        .await
        .map_err(|err| {
            state.audit.record(
                action,
                Some(claims.sub),
                Some(claims.run_id),
                &host_norm,
                "dns_error",
                serde_json::json!({"method": method, "port": port, "error": err}),
            );
            (
                502,
                "Bad Gateway",
                "dns_error",
                format!("dns resolution failed for {host_norm}: {err}"),
            )
        })?;
    if ips.is_empty() || ips.iter().any(|ip| !state.config.is_ip_allowed(*ip)) {
        state.audit.record(
            action,
            Some(claims.sub),
            Some(claims.run_id),
            &host_norm,
            "denied",
            serde_json::json!({"reason": "ssrf_blocked", "method": method, "port": port}),
        );
        return Err((
            403,
            "Forbidden",
            "ssrf_blocked",
            format!("resolved address for `{host_norm}` is not a public IP"),
        ));
    }
    Ok(ips
        .into_iter()
        .map(|ip| std::net::SocketAddr::new(ip, port))
        .collect())
}

async fn handle_connect(
    mut client: TcpStream,
    state: &GatewayState,
    claims: &SandboxClaims,
    head: ProxyHead,
) -> std::io::Result<()> {
    let Some((host, port)) = parse_connect_target(&head.target) else {
        write_error(
            &mut client,
            400,
            "Bad Request",
            "bad_request",
            "CONNECT target must be host:port",
            "",
        )
        .await;
        return Ok(());
    };
    if !proxy_port_allowed(state, port) {
        state.audit.record(
            "proxy_connect",
            Some(claims.sub),
            Some(claims.run_id),
            &host,
            "denied",
            serde_json::json!({"reason": "port_not_allowed", "port": port}),
        );
        write_error(
            &mut client,
            403,
            "Forbidden",
            "port_not_allowed",
            "proxy only allows ports 80 and 443",
            "",
        )
        .await;
        return Ok(());
    }
    let addrs = match resolve_allowed(state, claims, &host, port, "proxy_connect", "CONNECT").await
    {
        Ok(addrs) => addrs,
        Err((status, reason, code, message)) => {
            write_error(&mut client, status, reason, code, &message, "").await;
            return Ok(());
        }
    };
    let started = Instant::now();
    let upstream =
        match tokio::time::timeout(Duration::from_secs(10), TcpStream::connect(&addrs[..])).await {
            Ok(Ok(stream)) => stream,
            Ok(Err(err)) => {
                state.audit.record(
                    "proxy_connect",
                    Some(claims.sub),
                    Some(claims.run_id),
                    &host,
                    "connect_error",
                    serde_json::json!({"port": port, "error": err.to_string()}),
                );
                write_error(
                    &mut client,
                    502,
                    "Bad Gateway",
                    "connect_error",
                    &format!("upstream connect failed: {err}"),
                    "",
                )
                .await;
                return Ok(());
            }
            Err(_) => {
                state.audit.record(
                    "proxy_connect",
                    Some(claims.sub),
                    Some(claims.run_id),
                    &host,
                    "connect_timeout",
                    serde_json::json!({"port": port}),
                );
                write_error(
                    &mut client,
                    504,
                    "Gateway Timeout",
                    "connect_timeout",
                    "upstream connect timed out",
                    "",
                )
                .await;
                return Ok(());
            }
        };
    client
        .write_all(b"HTTP/1.1 200 Connection Established\r\n\r\n")
        .await?;
    let mut upstream = upstream;
    let (to_upstream, to_client) = tokio::io::copy_bidirectional(&mut client, &mut upstream)
        .await
        .unwrap_or((0, 0));
    state.audit.record(
        "proxy_connect",
        Some(claims.sub),
        Some(claims.run_id),
        &host,
        "ok",
        serde_json::json!({
            "port": port,
            "bytes_client_to_upstream": to_upstream,
            "bytes_upstream_to_client": to_client,
            "duration_ms": started.elapsed().as_millis() as u64,
        }),
    );
    Ok(())
}

async fn handle_plain_http(
    mut client: TcpStream,
    state: &GatewayState,
    claims: &SandboxClaims,
    head: ProxyHead,
) -> std::io::Result<()> {
    let Ok(url) = url::Url::parse(&head.target) else {
        write_error(
            &mut client,
            400,
            "Bad Request",
            "bad_request",
            "proxy requests must use absolute-form http:// URLs (use CONNECT for https)",
            "",
        )
        .await;
        return Ok(());
    };
    if url.scheme() != "http" {
        write_error(
            &mut client,
            400,
            "Bad Request",
            "bad_request",
            "only http:// absolute-form URLs are supported (use CONNECT for https)",
            "",
        )
        .await;
        return Ok(());
    }
    let Some(host) = url.host_str().map(str::to_string) else {
        write_error(
            &mut client,
            400,
            "Bad Request",
            "bad_request",
            "url missing host",
            "",
        )
        .await;
        return Ok(());
    };
    let port = url.port_or_known_default().unwrap_or(80);
    if !proxy_port_allowed(state, port) {
        state.audit.record(
            "proxy_http",
            Some(claims.sub),
            Some(claims.run_id),
            &host,
            "denied",
            serde_json::json!({"reason": "port_not_allowed", "port": port}),
        );
        write_error(
            &mut client,
            403,
            "Forbidden",
            "port_not_allowed",
            "proxy only allows ports 80 and 443",
            "",
        )
        .await;
        return Ok(());
    }
    let addrs = match resolve_allowed(
        state,
        claims,
        &host,
        port,
        "proxy_http",
        &head.method.to_ascii_uppercase(),
    )
    .await
    {
        Ok(addrs) => addrs,
        Err((status, reason, code, message)) => {
            write_error(&mut client, status, reason, code, &message, "").await;
            return Ok(());
        }
    };
    let started = Instant::now();
    let mut upstream =
        match tokio::time::timeout(Duration::from_secs(10), TcpStream::connect(&addrs[..])).await {
            Ok(Ok(stream)) => stream,
            Ok(Err(err)) => {
                state.audit.record(
                    "proxy_http",
                    Some(claims.sub),
                    Some(claims.run_id),
                    &host,
                    "connect_error",
                    serde_json::json!({"port": port, "error": err.to_string()}),
                );
                write_error(
                    &mut client,
                    502,
                    "Bad Gateway",
                    "connect_error",
                    &format!("upstream connect failed: {err}"),
                    "",
                )
                .await;
                return Ok(());
            }
            Err(_) => {
                write_error(
                    &mut client,
                    504,
                    "Gateway Timeout",
                    "connect_timeout",
                    "upstream connect timed out",
                    "",
                )
                .await;
                return Ok(());
            }
        };
    let mut path_query = url.path().to_string();
    if path_query.is_empty() {
        path_query.push('/');
    }
    if let Some(query) = url.query() {
        path_query.push('?');
        path_query.push_str(query);
    }
    let mut request = format!("{} {} HTTP/1.1\r\n", head.method, path_query);
    let mut host_header_written = false;
    for (name, value) in &head.headers {
        if matches!(
            name.as_str(),
            "proxy-authorization" | "proxy-connection" | "connection" | "keep-alive"
        ) {
            continue;
        }
        if name.eq_ignore_ascii_case("host") {
            host_header_written = true;
        }
        request.push_str(&format!("{name}: {value}\r\n"));
    }
    if !host_header_written {
        let authority = match url.port() {
            Some(p) => format!("{host}:{p}"),
            None => host.clone(),
        };
        request.push_str(&format!("host: {authority}\r\n"));
    }
    request.push_str("connection: close\r\n\r\n");
    upstream.write_all(request.as_bytes()).await?;
    if !head.leftover.is_empty() {
        upstream.write_all(&head.leftover).await?;
    }
    let (to_upstream, to_client) = tokio::io::copy_bidirectional(&mut client, &mut upstream)
        .await
        .unwrap_or((0, 0));
    state.audit.record(
        "proxy_http",
        Some(claims.sub),
        Some(claims.run_id),
        &host,
        "ok",
        serde_json::json!({
            "method": head.method,
            "port": port,
            "path": url.path(),
            "bytes_client_to_upstream": to_upstream,
            "bytes_upstream_to_client": to_client,
            "duration_ms": started.elapsed().as_millis() as u64,
        }),
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gateway::{is_forbidden_ip, GatewayConfig, MemoryQuotaTracker};
    use crate::services::sandbox_token::SandboxJwtService;
    use base64::Engine as _;
    use chrono::Utc;
    use uuid::Uuid;

    fn proxy_test_state(
        allow_private: bool,
        allow_any_port: bool,
        allowlist: &[&str],
    ) -> std::sync::Arc<GatewayState> {
        let mut config = GatewayConfig::for_tests();
        config.allow_private_targets = allow_private;
        config.allow_any_proxy_port = allow_any_port;
        config.sandbox_net_allow = allowlist.iter().map(|s| s.to_string()).collect();
        let quota = std::sync::Arc::new(MemoryQuotaTracker::new(0, 0));
        GatewayState::with_parts(
            config,
            std::sync::Arc::new(crate::gateway::ReqwestFetcher),
            std::sync::Arc::new(crate::gateway::SystemResolver),
            std::sync::Arc::new(crate::gateway::NotConfiguredUpstream),
            quota,
        )
        .unwrap()
    }

    fn token_for(state: &GatewayState) -> String {
        let jwt = SandboxJwtService::new(&state.config.sandbox_jwt_secret, 900);
        let (token, _) = jwt
            .issue(
                Uuid::new_v4(),
                Uuid::new_v4(),
                true,
                vec![],
                vec![],
                Utc::now(),
            )
            .unwrap();
        token
    }

    async fn read_all(stream: &mut TcpStream) -> String {
        let mut buf = Vec::new();
        let _ = tokio::time::timeout(Duration::from_secs(3), stream.read_to_end(&mut buf)).await;
        String::from_utf8_lossy(&buf).to_string()
    }

    async fn start_proxy(state: std::sync::Arc<GatewayState>) -> std::net::SocketAddr {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            let _ = serve_proxy(listener, state).await;
        });
        addr
    }

    #[tokio::test]
    async fn proxy_requires_token_and_checks_allowlist_and_ports() {
        let state = proxy_test_state(false, false, &["api.example.com"]);
        let addr = start_proxy(state.clone()).await;

        // missing auth -> 407
        let mut client = TcpStream::connect(addr).await.unwrap();
        client
            .write_all(b"CONNECT api.example.com:443 HTTP/1.1\r\nHost: api.example.com\r\n\r\n")
            .await
            .unwrap();
        let resp = read_all(&mut client).await;
        assert!(resp.starts_with("HTTP/1.1 407"), "{resp}");
        assert!(resp.contains("Proxy-Authenticate"));

        // invalid token -> 407
        let mut client = TcpStream::connect(addr).await.unwrap();
        client
            .write_all(b"CONNECT api.example.com:443 HTTP/1.1\r\nProxy-Authorization: Bearer bogus\r\n\r\n")
            .await
            .unwrap();
        let resp = read_all(&mut client).await;
        assert!(resp.starts_with("HTTP/1.1 407"), "{resp}");

        // valid token, disallowed host -> 403 domain_not_allowed
        let token = token_for(&state);
        let mut client = TcpStream::connect(addr).await.unwrap();
        let req = format!(
            "CONNECT evil.example:443 HTTP/1.1\r\nProxy-Authorization: Bearer {token}\r\n\r\n"
        );
        client.write_all(req.as_bytes()).await.unwrap();
        let resp = read_all(&mut client).await;
        assert!(resp.starts_with("HTTP/1.1 403"), "{resp}");
        assert!(resp.contains("domain_not_allowed"), "{resp}");

        // port restriction
        let mut client = TcpStream::connect(addr).await.unwrap();
        let req = format!(
            "CONNECT api.example.com:8443 HTTP/1.1\r\nProxy-Authorization: Basic {}\r\n\r\n",
            base64::engine::general_purpose::STANDARD.encode(format!("{token}:"))
        );
        client.write_all(req.as_bytes()).await.unwrap();
        let resp = read_all(&mut client).await;
        assert!(resp.starts_with("HTTP/1.1 403"), "{resp}");
        assert!(resp.contains("port_not_allowed"), "{resp}");

        let audit = state.audit.entries();
        assert!(audit
            .iter()
            .any(|e| e.action == "proxy_auth" && e.outcome == "denied"));
        assert!(audit
            .iter()
            .any(|e| e.action == "proxy_connect" && e.outcome == "denied"));
    }

    #[tokio::test]
    async fn proxy_connect_tunnels_bytes_and_audits() {
        // Local echo upstream.
        let echo = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let echo_addr = echo.local_addr().unwrap();
        tokio::spawn(async move {
            while let Ok((mut sock, _)) = echo.accept().await {
                tokio::spawn(async move {
                    let mut buf = [0u8; 64];
                    if let Ok(n) = sock.read(&mut buf).await {
                        let _ = sock.write_all(&buf[..n]).await;
                    }
                });
            }
        });

        let state = proxy_test_state(true, true, &["127.0.0.1"]);
        let token = token_for(&state);
        let addr = start_proxy(state.clone()).await;
        let mut client = TcpStream::connect(addr).await.unwrap();
        let req = format!(
            "CONNECT 127.0.0.1:{} HTTP/1.1\r\nProxy-Authorization: Basic {}\r\n\r\n",
            echo_addr.port(),
            base64::engine::general_purpose::STANDARD.encode(format!("{token}:"))
        );
        client.write_all(req.as_bytes()).await.unwrap();
        let mut head = [0u8; 128];
        let n = client.read(&mut head).await.unwrap();
        let head_text = String::from_utf8_lossy(&head[..n]);
        assert!(head_text.starts_with("HTTP/1.1 200"), "{head_text}");
        client.write_all(b"ping-proxy").await.unwrap();
        let mut reply = [0u8; 32];
        let n = tokio::time::timeout(Duration::from_secs(3), client.read(&mut reply))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(&reply[..n], b"ping-proxy");
        drop(client);
        tokio::time::sleep(Duration::from_millis(50)).await;
        let audit = state.audit.entries();
        let ok = audit
            .iter()
            .find(|e| e.action == "proxy_connect" && e.outcome == "ok")
            .expect("proxy_connect audit entry");
        assert_eq!(ok.detail["port"], echo_addr.port());
        assert!(ok.detail["bytes_client_to_upstream"].as_u64().unwrap() >= 10);
    }

    #[tokio::test]
    async fn proxy_plain_http_rewrites_request_and_relays() {
        let upstream = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let upstream_addr = upstream.local_addr().unwrap();
        tokio::spawn(async move {
            let (mut sock, _) = upstream.accept().await.unwrap();
            let mut buf = [0u8; 4096];
            let n = sock.read(&mut buf).await.unwrap();
            let text = String::from_utf8_lossy(&buf[..n]).to_string();
            assert!(
                text.starts_with("GET /hello?x=1 HTTP/1.1\r\n"),
                "unexpected rewritten request: {text}"
            );
            assert!(text.to_ascii_lowercase().contains("host: 127.0.0.1"));
            assert!(!text.to_ascii_lowercase().contains("proxy-authorization"));
            sock.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok")
                .await
                .unwrap();
        });

        let state = proxy_test_state(true, true, &["127.0.0.1"]);
        let token = token_for(&state);
        let addr = start_proxy(state.clone()).await;
        let mut client = TcpStream::connect(addr).await.unwrap();
        let req = format!(
            "GET http://127.0.0.1:{}/hello?x=1 HTTP/1.1\r\nHost: 127.0.0.1\r\nProxy-Authorization: Bearer {token}\r\n\r\n",
            upstream_addr.port()
        );
        client.write_all(req.as_bytes()).await.unwrap();
        let resp = read_all(&mut client).await;
        assert!(resp.contains("200 OK"), "{resp}");
        assert!(resp.ends_with("ok"), "{resp}");
        drop(client);
        tokio::time::sleep(Duration::from_millis(100)).await;
        let audit = state.audit.entries();
        assert!(audit.iter().any(|e| e.action == "proxy_http"
            && e.outcome == "ok"
            && e.detail["path"] == "/hello"));
    }

    #[tokio::test]
    async fn proxy_blocks_private_resolved_ip_by_default() {
        let state = proxy_test_state(false, true, &["127.0.0.1"]);
        let token = token_for(&state);
        let addr = start_proxy(state.clone()).await;
        let mut client = TcpStream::connect(addr).await.unwrap();
        let req =
            format!("CONNECT 127.0.0.1:80 HTTP/1.1\r\nProxy-Authorization: Bearer {token}\r\n\r\n");
        client.write_all(req.as_bytes()).await.unwrap();
        let resp = read_all(&mut client).await;
        assert!(resp.starts_with("HTTP/1.1 403"), "{resp}");
        assert!(resp.contains("ssrf_blocked"), "{resp}");
    }

    #[test]
    fn forbidden_ip_helper_matches_ssrf_guard() {
        assert!(is_forbidden_ip("127.0.0.1".parse().unwrap()));
        assert!(is_forbidden_ip("::ffff:127.0.0.1".parse().unwrap()));
        assert!(!is_forbidden_ip("93.184.216.34".parse().unwrap()));
    }
}
