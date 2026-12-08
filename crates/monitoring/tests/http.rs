use std::collections::HashMap;
use std::io::Write;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use pulsamet_monitoring::http::check;
use pulsamet_monitoring::{
    AssertionOperator, Auth, CheckResult, ContentMatch, ContentMode, ErrorCategory, HttpTarget, JsonAssertion, Method,
    NetworkPolicy, ProbeOptions, Status,
};
use rustls_pki_types::pem::PemObject;
use rustls_pki_types::{CertificateDer, PrivateKeyDer};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

#[derive(Debug, Clone)]
struct Received {
    request_line: String,
    headers: HashMap<String, String>,
    body: String,
}

struct Server {
    addr: SocketAddr,
    received: Arc<Mutex<Vec<Received>>>,
}

impl Server {
    fn url(&self, path: &str) -> String {
        format!("http://{}{path}", self.addr)
    }

    fn requests(&self) -> Vec<Received> {
        self.received.lock().unwrap().clone()
    }
}

fn response(status: &str, headers: &[&str], body: &[u8]) -> Vec<u8> {
    let mut head = format!(
        "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n",
        body.len()
    );
    for header in headers {
        head.push_str(header);
        head.push_str("\r\n");
    }
    head.push_str("\r\n");

    [head.as_bytes(), body].concat()
}

async fn read_request<S: AsyncReadExt + Unpin>(stream: &mut S) -> Option<Received> {
    let mut buffer = Vec::new();
    let head_end = loop {
        if let Some(position) = buffer.windows(4).position(|window| window == b"\r\n\r\n") {
            break position + 4;
        }
        let mut chunk = [0u8; 1024];
        let read = stream.read(&mut chunk).await.ok().filter(|read| *read > 0)?;
        buffer.extend_from_slice(&chunk[..read]);
    };

    let head = String::from_utf8_lossy(&buffer[..head_end]).into_owned();
    let mut lines = head.lines();
    let request_line = lines.next()?.to_string();
    let headers: HashMap<String, String> = lines
        .filter_map(|line| line.split_once(':'))
        .map(|(name, value)| (name.trim().to_ascii_lowercase(), value.trim().to_string()))
        .collect();

    let length: usize = headers
        .get("content-length")
        .and_then(|value| value.parse().ok())
        .unwrap_or(0);
    while buffer.len() < head_end + length {
        let mut chunk = [0u8; 1024];
        let read = stream.read(&mut chunk).await.ok().filter(|read| *read > 0)?;
        buffer.extend_from_slice(&chunk[..read]);
    }

    Some(Received {
        request_line,
        headers,
        body: String::from_utf8_lossy(&buffer[head_end..head_end + length]).into_owned(),
    })
}

async fn serve(handler: impl Fn(&Received) -> Vec<u8> + Send + Sync + 'static) -> Server {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let received = Arc::new(Mutex::new(Vec::new()));
    let handler = Arc::new(handler);

    let log = received.clone();
    tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            let (log, handler) = (log.clone(), handler.clone());
            tokio::spawn(async move {
                if let Some(request) = read_request(&mut stream).await {
                    let reply = handler(&request);
                    log.lock().unwrap().push(request);
                    let _ = stream.write_all(&reply).await;
                    let _ = stream.shutdown().await;
                }
            });
        }
    });

    Server { addr, received }
}

async fn serve_body(body: &'static str) -> Server {
    serve(move |_| response("200 OK", &[], body.as_bytes())).await
}

fn loopback() -> NetworkPolicy {
    NetworkPolicy::allowing(["127.0.0.0/8".parse().unwrap()])
}

fn options() -> ProbeOptions {
    ProbeOptions::new(Duration::from_secs(5), loopback())
}

fn get(url: &str) -> HttpTarget {
    HttpTarget {
        url: url.into(),
        method: Method::Get,
        headers: vec![],
        body: None,
        auth: Auth::None,
        expected_status: vec![(200, 299)],
        content: None,
        assertions: vec![],
        max_redirects: 5,
    }
}

fn content(mode: ContentMode, text: &str) -> Option<ContentMatch> {
    Some(ContentMatch {
        mode,
        text: text.into(),
    })
}

fn assertion(path: &str, operator: AssertionOperator, value: Option<serde_json::Value>) -> JsonAssertion {
    JsonAssertion {
        path: path.into(),
        operator,
        value,
    }
}

#[tokio::test]
async fn successful_response_is_up() {
    let server = serve_body("ok").await;

    let result = check(&get(&server.url("/")), &options()).await;

    assert_eq!(result.status, Status::Up);
    assert_eq!(result.status_code, Some(200));
    assert!(result.latency_ms.is_some() && result.total_duration_ms.is_some());
    assert_eq!(result.error, None);
    let user_agent = &server.requests()[0].headers["user-agent"];
    assert!(user_agent.starts_with("Pulsamet-Monitor/"));
}

#[tokio::test]
async fn unexpected_status_is_down_with_the_code() {
    let server = serve(|_| response("503 Service Unavailable", &[], b"")).await;

    let result = check(&get(&server.url("/")), &options()).await;

    assert_eq!(result.status, Status::Down);
    assert_eq!(result.error, Some(ErrorCategory::UnexpectedStatus));
    assert_eq!(result.status_code, Some(503));
    assert_eq!(result.detail.as_deref(), Some("HTTP 503"));
}

#[tokio::test]
async fn silent_server_times_out() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/", listener.local_addr().unwrap());
    let options = ProbeOptions::new(Duration::from_millis(300), loopback());

    let result = check(&get(&url), &options).await;

    assert_eq!(result.status, Status::Down);
    assert_eq!(result.error, Some(ErrorCategory::Timeout));
}

#[tokio::test]
async fn closed_port_is_connection_refused() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/", listener.local_addr().unwrap());
    drop(listener);

    let result = check(&get(&url), &options()).await;

    assert_eq!(result.error, Some(ErrorCategory::ConnectionRefused));
}

#[tokio::test]
async fn unknown_domain_is_a_dns_error() {
    let result = check(&get("http://nonexistent.invalid/"), &options()).await;

    assert_eq!(result.error, Some(ErrorCategory::Dns));
}

#[tokio::test]
async fn default_policy_refuses_loopback() {
    let server = serve_body("ok").await;
    let options = ProbeOptions::new(Duration::from_secs(5), NetworkPolicy::default());

    let result = check(&get(&server.url("/")), &options).await;

    assert_eq!(result.error, Some(ErrorCategory::ForbiddenTarget));
    assert!(server.requests().is_empty());
}

#[tokio::test]
async fn non_http_schemes_and_credentials_are_refused() {
    for url in ["ftp://127.0.0.1/", "http://user:pass@127.0.0.1/"] {
        let result = check(&get(url), &options()).await;

        assert_eq!(result.error, Some(ErrorCategory::ForbiddenTarget), "{url}");
    }
}

#[tokio::test]
async fn content_checks_cover_complete_and_truncated_bodies() {
    let padded_end = Box::leak(format!("{}needle", "a".repeat(100)).into_boxed_str());
    let padded_start = Box::leak(format!("needle{}", "a".repeat(100)).into_boxed_str());

    // (corps, mode, limite, statut, catégorie, content_match)
    let cases = [
        ("a needle b", ContentMode::Present, 1024, Status::Up, None, Some(true)),
        (
            "nothing",
            ContentMode::Present,
            1024,
            Status::Down,
            Some(ErrorCategory::ContentMismatch),
            Some(false),
        ),
        ("nothing", ContentMode::Absent, 1024, Status::Up, None, Some(true)),
        (
            "a needle b",
            ContentMode::Absent,
            1024,
            Status::Down,
            Some(ErrorCategory::ContentMismatch),
            Some(false),
        ),
        (
            padded_end,
            ContentMode::Present,
            16,
            Status::Unknown,
            Some(ErrorCategory::ContentUndetermined),
            None,
        ),
        (padded_start, ContentMode::Present, 16, Status::Up, None, Some(true)),
        (
            padded_end,
            ContentMode::Absent,
            16,
            Status::Unknown,
            Some(ErrorCategory::ContentUndetermined),
            None,
        ),
    ];

    for (body, mode, limit, status, error, content_match) in cases {
        let server = serve_body(body).await;
        let mut options = options();
        options.max_body_bytes = limit;
        let target = HttpTarget {
            content: content(mode, "needle"),
            ..get(&server.url("/"))
        };

        let result = check(&target, &options).await;

        assert_eq!(
            (result.status, result.error, result.content_match),
            (status, error, content_match),
            "{body:.20} {mode:?}"
        );
    }
}

#[tokio::test]
async fn decompressed_size_is_limited() {
    let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::best());
    encoder.write_all(&vec![b'a'; 4 * 1024 * 1024]).unwrap();
    let compressed = encoder.finish().unwrap();
    let server = serve(move |_| response("200 OK", &["Content-Encoding: gzip"], &compressed)).await;
    let mut options = options();
    options.max_body_bytes = 1024;
    let target = HttpTarget {
        content: content(ContentMode::Present, "needle"),
        ..get(&server.url("/"))
    };

    let result = check(&target, &options).await;

    assert_eq!(result.error, Some(ErrorCategory::ContentUndetermined));
    assert_eq!(result.status, Status::Unknown);
}

#[tokio::test]
async fn body_is_not_read_without_content_or_assertions() {
    let server = serve(|_| response("200 OK", &[], &vec![b'a'; 64 * 1024])).await;
    let mut options = options();
    options.max_body_bytes = 1;

    let result = check(&get(&server.url("/")), &options).await;

    assert_eq!(result.status, Status::Up);
}

#[tokio::test]
async fn head_cannot_check_the_body() {
    let server = serve_body("needle").await;
    let target = HttpTarget {
        method: Method::Head,
        content: content(ContentMode::Present, "needle"),
        ..get(&server.url("/"))
    };

    let result = check(&target, &options()).await;

    assert_eq!(result.status, Status::Unknown);
    assert_eq!(result.error, Some(ErrorCategory::ContentUndetermined));
    assert_eq!(result.status_code, Some(200));
}

#[tokio::test]
async fn redirect_to_a_forbidden_address_is_blocked() {
    let server = serve(|request| {
        let port = request.headers["host"].rsplit(':').next().unwrap().to_string();
        response("302 Found", &[&format!("Location: http://127.0.0.2:{port}/")], b"")
    })
    .await;
    let options = ProbeOptions::new(
        Duration::from_secs(5),
        NetworkPolicy::allowing(["127.0.0.1/32".parse().unwrap()]),
    );

    let result = check(&get(&server.url("/")), &options).await;

    assert_eq!(result.error, Some(ErrorCategory::ForbiddenTarget));
    assert_eq!(server.requests().len(), 1);
}

#[tokio::test]
async fn cross_origin_redirect_drops_credentials_and_custom_headers() {
    let destination = serve_body("ok").await;
    let location = format!("Location: {}", destination.url("/landing"));
    let origin = serve(move |_| response("302 Found", &[&location], b"")).await;
    let target = HttpTarget {
        headers: vec![("X-Custom".into(), "1".into())],
        auth: Auth::Bearer { token: "secret".into() },
        ..get(&origin.url("/"))
    };

    let result = check(&target, &options()).await;

    assert_eq!(result.status, Status::Up);
    let first = &origin.requests()[0];
    assert_eq!(first.headers["authorization"], "Bearer secret");
    assert_eq!(first.headers["x-custom"], "1");
    let second = &destination.requests()[0];
    assert!(!second.headers.contains_key("authorization"));
    assert!(!second.headers.contains_key("x-custom"));
    assert!(second.request_line.starts_with("GET /landing"));
}

#[tokio::test]
async fn same_origin_redirect_keeps_credentials() {
    let server = serve(|request| {
        if request.request_line.contains("/start") {
            response("301 Moved Permanently", &["Location: /final"], b"")
        } else {
            response("200 OK", &[], b"")
        }
    })
    .await;
    let target = HttpTarget {
        auth: Auth::Bearer { token: "secret".into() },
        ..get(&server.url("/start"))
    };

    let result = check(&target, &options()).await;

    assert_eq!(result.status, Status::Up);
    assert_eq!(server.requests()[1].headers["authorization"], "Bearer secret");
}

#[tokio::test]
async fn too_many_redirects_are_forbidden() {
    let server = serve(|_| response("302 Found", &["Location: /again"], b"")).await;
    let target = HttpTarget {
        max_redirects: 3,
        ..get(&server.url("/"))
    };

    let result = check(&target, &options()).await;

    assert_eq!(result.error, Some(ErrorCategory::ForbiddenRedirect));
    assert_eq!(server.requests().len(), 4);
}

#[tokio::test]
async fn redirect_status_is_final_without_a_redirect_budget() {
    let server = serve(|_| response("302 Found", &["Location: /elsewhere"], b"")).await;
    let target = HttpTarget {
        max_redirects: 0,
        expected_status: vec![(302, 302)],
        ..get(&server.url("/"))
    };

    let result = check(&target, &options()).await;

    assert_eq!(result.status, Status::Up);
    assert_eq!(server.requests().len(), 1);
}

#[tokio::test]
async fn redirect_methods_follow_the_status() {
    for (status, method, keeps_body) in [
        ("302 Found", "GET", false),
        ("303 See Other", "GET", false),
        ("307 Temporary Redirect", "POST", true),
    ] {
        let server = serve(move |request| {
            if request.request_line.contains("/next") {
                response("200 OK", &[], b"")
            } else {
                response(status, &["Location: /next"], b"")
            }
        })
        .await;
        let target = HttpTarget {
            method: Method::Post,
            body: Some(r#"{"a":1}"#.into()),
            ..get(&server.url("/"))
        };

        let result = check(&target, &options()).await;

        let requests = server.requests();
        assert_eq!(result.status, Status::Up, "{status}");
        assert!(requests[1].request_line.starts_with(method), "{status}");
        assert_eq!(!requests[1].body.is_empty(), keeps_body, "{status}");
    }
}

#[tokio::test]
async fn cross_origin_redirect_with_a_body_is_forbidden() {
    let destination = serve_body("ok").await;
    let location = format!("Location: {}", destination.url("/"));
    let origin = serve(move |_| response("307 Temporary Redirect", &[&location], b"")).await;
    let target = HttpTarget {
        method: Method::Post,
        body: Some("{}".into()),
        ..get(&origin.url("/"))
    };

    let result = check(&target, &options()).await;

    assert_eq!(result.error, Some(ErrorCategory::ForbiddenRedirect));
    assert!(destination.requests().is_empty());
}

#[tokio::test]
async fn authentication_modes_reach_the_server() {
    let cases = [
        (
            Auth::Basic {
                username: "user".into(),
                password: "pass".into(),
            },
            "authorization",
            "Basic dXNlcjpwYXNz",
        ),
        (Auth::Bearer { token: "tok".into() }, "authorization", "Bearer tok"),
        (
            Auth::ApiKey {
                header: "X-Api-Key".into(),
                value: "k".into(),
            },
            "x-api-key",
            "k",
        ),
        (
            Auth::Custom {
                value: "Token abc".into(),
            },
            "authorization",
            "Token abc",
        ),
    ];

    for (auth, header, expected) in cases {
        let server = serve_body("ok").await;
        let target = HttpTarget {
            auth,
            ..get(&server.url("/"))
        };

        check(&target, &options()).await;

        assert_eq!(server.requests()[0].headers[header], expected);
    }
}

#[tokio::test]
async fn json_body_is_sent_with_its_content_type() {
    let server = serve_body("ok").await;
    let target = HttpTarget {
        method: Method::Post,
        body: Some(r#"{"ping":true}"#.into()),
        ..get(&server.url("/"))
    };

    check(&target, &options()).await;

    let request = &server.requests()[0];
    assert!(request.request_line.starts_with("POST"));
    assert_eq!(request.headers["content-type"], "application/json");
    assert_eq!(request.body, r#"{"ping":true}"#);
}

#[tokio::test]
async fn json_assertions_are_evaluated() {
    use AssertionOperator::*;
    let body = r#"{"data":{"status":"super-secret","count":5}}"#;

    let cases = [
        (
            vec![
                assertion("$.data.count", GreaterThan, Some(3.into())),
                assertion("/data/status", Exists, None),
            ],
            Status::Up,
            None,
            Some(true),
        ),
        (
            vec![assertion("$.data.status", Equals, Some("other".into()))],
            Status::Down,
            Some(ErrorCategory::AssertionFailed),
            Some(false),
        ),
        (
            vec![assertion("$.data.status", Equals, None)],
            Status::Unknown,
            Some(ErrorCategory::AssertionUndetermined),
            None,
        ),
        (
            vec![assertion("$..status", Exists, None)],
            Status::Unknown,
            Some(ErrorCategory::AssertionUndetermined),
            None,
        ),
    ];

    for (assertions, status, error, passed) in cases {
        let server = serve_body(body).await;
        let target = HttpTarget {
            assertions,
            ..get(&server.url("/"))
        };

        let result = check(&target, &options()).await;

        assert_eq!(
            (result.status, result.error, result.assertion_passed),
            (status, error, passed)
        );
        assert!(!result.detail.unwrap_or_default().contains("super-secret"));
    }
}

#[tokio::test]
async fn non_json_and_truncated_bodies_fail_assertions() {
    let exists = || vec![assertion("$.a", AssertionOperator::Exists, None)];

    let server = serve_body("<html>").await;
    let target = HttpTarget {
        assertions: exists(),
        ..get(&server.url("/"))
    };
    let result = check(&target, &options()).await;
    assert_eq!(result.error, Some(ErrorCategory::AssertionFailed));
    assert_eq!(result.detail.as_deref(), Some("Réponse non JSON"));

    let server = serve_body(r#"{"a":1,"padding":"xxxxxxxxxxxxxxxxxxxxxxxx"}"#).await;
    let mut limited = options();
    limited.max_body_bytes = 10;
    let target = HttpTarget {
        assertions: exists(),
        ..get(&server.url("/"))
    };
    let result = check(&target, &limited).await;
    assert_eq!(result.status, Status::Unknown);
    assert_eq!(result.error, Some(ErrorCategory::AssertionUndetermined));
}

#[tokio::test]
async fn status_is_checked_before_content() {
    let server = serve(|_| response("500 Internal Server Error", &[], b"needle")).await;
    let target = HttpTarget {
        content: content(ContentMode::Present, "needle"),
        ..get(&server.url("/"))
    };

    let result = check(&target, &options()).await;

    assert_eq!(result.error, Some(ErrorCategory::UnexpectedStatus));
}

#[tokio::test]
async fn untrusted_certificate_is_a_tls_error() {
    let _ = rustls::crypto::ring::default_provider().install_default();
    let certificate = vec![CertificateDer::from_pem_slice(include_bytes!("fixtures/cert.pem")).unwrap()];
    let key = PrivateKeyDer::from_pem_slice(include_bytes!("fixtures/key.pem")).unwrap();
    let config = rustls::ServerConfig::builder()
        .with_no_client_auth()
        .with_single_cert(certificate, key)
        .unwrap();
    let acceptor = tokio_rustls::TlsAcceptor::from(Arc::new(config));

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("https://{}/", listener.local_addr().unwrap());
    tokio::spawn(async move {
        while let Ok((stream, _)) = listener.accept().await {
            let acceptor = acceptor.clone();
            tokio::spawn(async move {
                if let Ok(mut tls) = acceptor.accept(stream).await {
                    let _ = read_request(&mut tls).await;
                    let _ = tls.write_all(&response("200 OK", &[], b"ok")).await;
                    let _ = tls.shutdown().await;
                }
            });
        }
    });

    let result: CheckResult = check(&get(&url), &options()).await;

    assert_eq!(result.status, Status::Down);
    assert_eq!(result.error, Some(ErrorCategory::Tls));
    assert!(!result.detail.unwrap_or_default().contains("127.0.0.1"));
}
