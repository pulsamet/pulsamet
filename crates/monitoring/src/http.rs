//! Sonde HTTP(S) : redirections manuelles, connexion épinglée sur les adresses validées par la politique réseau.
//!
//! Une redirection vers une destination que la politique refuse renvoie le résultat de
//! `NetworkPolicy::resolve` tel quel (`ForbiddenTarget`). Les autres redirections interdites
//! (https vers http, corps à renvoyer à une autre origine, trop de sauts, `Location` invalide)
//! donnent `ForbiddenRedirect`. Une redirection n'est suivie que si `max_redirects > 0` et que la
//! réponse porte un `Location` ; sinon la réponse 3xx est la réponse finale.

use std::error::Error as _;
use std::net::SocketAddr;
use std::time::Instant;

use futures_util::StreamExt;
use reqwest::header::{CONTENT_TYPE, HeaderMap, LOCATION, SERVER, USER_AGENT};
use reqwest::tls::TlsInfo;
use url::{Host, Url};

use crate::assertions;
use crate::config::{AssertionOperator, Auth, ContentMatch, ContentMode, HttpTarget, JsonAssertion, Method};
use crate::outcome::{CheckResult, EXPIRED_CERTIFICATE, ErrorCategory, Status};
use crate::{ProbeOptions, tls};

type Failure = (ErrorCategory, String);

struct Hop<'a> {
    url: Url,
    method: Method,
    body: Option<&'a str>,
    /// Faux dès qu'une redirection change d'origine : plus d'authentification ni d'en-têtes personnalisés.
    same_origin: bool,
}

struct Body {
    data: Vec<u8>,
    truncated: bool,
}

pub async fn check(target: &HttpTarget, options: &ProbeOptions) -> CheckResult {
    let started = Instant::now();

    match tokio::time::timeout(options.timeout, attempt(target, options, started)).await {
        Ok(result) => result,
        Err(_) => CheckResult::failed(ErrorCategory::Timeout, "Délai dépassé"),
    }
}

async fn attempt(target: &HttpTarget, options: &ProbeOptions, started: Instant) -> CheckResult {
    let deadline = started + options.timeout;
    let mut hop = match first_hop(target) {
        Ok(hop) => hop,
        Err(failure) => return failure,
    };
    let mut redirects = 0;

    let response = loop {
        let response = match send(&hop, target, options, deadline).await {
            Ok(response) => response,
            Err(failure) => return failure,
        };

        match next_hop(&response, &hop, redirects, target.max_redirects) {
            Ok(Some(next)) => {
                hop = next;
                redirects += 1;
            }
            Ok(None) => break response,
            Err(failure) => return failure,
        }
    };

    let mut observed = observe(&response, &hop.url, started);
    let outcome = judge(target, options, response, &mut observed).await;
    observed.total_duration_ms = Some(elapsed_ms(started));

    conclude(observed, outcome)
}

fn first_hop(target: &HttpTarget) -> Result<Hop<'_>, CheckResult> {
    let forbidden = |detail: &str| CheckResult::failed(ErrorCategory::ForbiddenTarget, detail);

    let url = Url::parse(&target.url).map_err(|_| forbidden("URL invalide"))?;
    if !matches!(url.scheme(), "http" | "https") || url.host_str().is_none() {
        return Err(forbidden("Seuls les schémas http et https sont autorisés"));
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err(forbidden("L'URL ne doit pas contenir d'identifiants"));
    }

    Ok(Hop {
        url,
        method: target.method,
        body: target.body.as_deref(),
        same_origin: true,
    })
}

async fn send(
    hop: &Hop<'_>,
    target: &HttpTarget,
    options: &ProbeOptions,
    deadline: Instant,
) -> Result<reqwest::Response, CheckResult> {
    let host = hop.url.host_str().unwrap_or_default();
    let port = hop.url.port_or_known_default().unwrap_or_default();
    let remaining = deadline.saturating_duration_since(Instant::now());

    let addresses = options.policy.resolve(host, port, remaining).await?;
    let client = build_client(&hop.url, &addresses)
        .map_err(|_| CheckResult::failed(ErrorCategory::Internal, "Client HTTP indisponible"))?;

    build_request(&client, hop, target).send().await.map_err(|error| {
        let (category, detail) = classify(&error);
        CheckResult::failed(category, detail)
    })
}

fn build_client(url: &Url, addresses: &[SocketAddr]) -> reqwest::Result<reqwest::Client> {
    let mut builder = tls::client_builder()
        .redirect(reqwest::redirect::Policy::none())
        .no_proxy()
        .tls_info(true);

    if let Some(Host::Domain(domain)) = url.host() {
        builder = builder.resolve_to_addrs(domain, addresses);
    }

    builder.build()
}

fn build_request(client: &reqwest::Client, hop: &Hop<'_>, target: &HttpTarget) -> reqwest::RequestBuilder {
    let mut request = client.request(http_method(hop.method), hop.url.clone());
    let mut has_user_agent = false;
    let mut has_content_type = false;

    if hop.same_origin {
        for (name, value) in &target.headers {
            has_user_agent |= name.eq_ignore_ascii_case("user-agent");
            has_content_type |= name.eq_ignore_ascii_case("content-type");
            request = request.header(name, value);
        }
        request = apply_auth(request, &target.auth);
    }

    if !has_user_agent {
        request = request.header(USER_AGENT, concat!("Pulsamet-Monitor/", env!("CARGO_PKG_VERSION")));
    }
    if let Some(body) = hop.body {
        if !has_content_type {
            request = request.header(CONTENT_TYPE, "application/json");
        }
        request = request.body(body.to_owned());
    }

    request
}

fn apply_auth(request: reqwest::RequestBuilder, auth: &Auth) -> reqwest::RequestBuilder {
    match auth {
        Auth::None => request,
        Auth::Basic { username, password } => request.basic_auth(username, Some(password)),
        Auth::Bearer { token } => request.bearer_auth(token),
        Auth::ApiKey { header, value } => request.header(header, value),
        Auth::Custom { value } => request.header(reqwest::header::AUTHORIZATION, value),
    }
}

fn http_method(method: Method) -> reqwest::Method {
    match method {
        Method::Get => reqwest::Method::GET,
        Method::Head => reqwest::Method::HEAD,
        Method::Post => reqwest::Method::POST,
        Method::Put => reqwest::Method::PUT,
        Method::Patch => reqwest::Method::PATCH,
        Method::Delete => reqwest::Method::DELETE,
    }
}

fn next_hop<'a>(
    response: &reqwest::Response,
    hop: &Hop<'a>,
    redirects: u8,
    max_redirects: u8,
) -> Result<Option<Hop<'a>>, CheckResult> {
    let status = response.status().as_u16();
    if max_redirects == 0 || !matches!(status, 301 | 302 | 303 | 307 | 308) {
        return Ok(None);
    }
    let Some(location) = response.headers().get(LOCATION) else {
        return Ok(None);
    };

    let forbidden = |detail: &str| CheckResult::failed(ErrorCategory::ForbiddenRedirect, detail);
    if redirects >= max_redirects {
        return Err(forbidden("Trop de redirections"));
    }

    let url = location
        .to_str()
        .ok()
        .and_then(|location| hop.url.join(location).ok())
        .ok_or_else(|| forbidden("Destination de redirection invalide"))?;
    if !matches!(url.scheme(), "http" | "https") || url.host_str().is_none() {
        return Err(forbidden("Schéma de redirection non autorisé"));
    }
    if hop.url.scheme() == "https" && url.scheme() == "http" {
        return Err(forbidden("Redirection de https vers http"));
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err(forbidden("La redirection contient des identifiants"));
    }

    let method = redirected_method(hop.method, status);
    let body = if method == hop.method { hop.body } else { None };
    let same_origin = hop.same_origin && url.origin() == hop.url.origin();
    if !same_origin && body.is_some() {
        return Err(forbidden("Redirection vers une autre origine avec un corps de requête"));
    }

    Ok(Some(Hop {
        url,
        method,
        body,
        same_origin,
    }))
}

fn redirected_method(method: Method, status: u16) -> Method {
    match (status, method) {
        (303, Method::Get | Method::Head) => method,
        (303, _) | (301 | 302, Method::Post) => Method::Get,
        _ => method,
    }
}

fn observe(response: &reqwest::Response, url: &Url, started: Instant) -> CheckResult {
    let tls_not_after = (url.scheme() == "https")
        .then(|| response.extensions().get::<TlsInfo>()?.peer_certificate())
        .flatten()
        .and_then(tls::not_after);

    CheckResult {
        latency_ms: Some(elapsed_ms(started)),
        status_code: Some(response.status().as_u16()),
        tls_not_after,
        behind_cloudflare: is_cloudflare(response.headers()),
        ..CheckResult::default()
    }
}

fn is_cloudflare(headers: &HeaderMap) -> bool {
    headers.contains_key("cf-ray")
        || headers
            .get(SERVER)
            .and_then(|value| value.to_str().ok())
            .is_some_and(|server| server.eq_ignore_ascii_case("cloudflare"))
}

async fn judge(
    target: &HttpTarget,
    options: &ProbeOptions,
    response: reqwest::Response,
    observed: &mut CheckResult,
) -> Result<(), Failure> {
    let code = response.status().as_u16();
    if !target
        .expected_status
        .iter()
        .any(|(start, end)| (*start..=*end).contains(&code))
    {
        return Err((ErrorCategory::UnexpectedStatus, format!("HTTP {code}")));
    }
    if target.content.is_none() && target.assertions.is_empty() {
        return Ok(());
    }
    if target.method == Method::Head {
        return Err((
            ErrorCategory::ContentUndetermined,
            "HEAD incompatible avec le contrôle du corps".into(),
        ));
    }

    let body = read_body(response, options.max_body_bytes)
        .await
        .map_err(|error| classify(&error))?;

    if let Some(content) = &target.content {
        check_content(content, &body, observed)?;
    }

    check_assertions(&target.assertions, &body, observed)
}

async fn read_body(response: reqwest::Response, limit: usize) -> reqwest::Result<Body> {
    let mut stream = response.bytes_stream();
    let mut data = Vec::new();

    while let Some(chunk) = stream.next().await {
        data.extend_from_slice(&chunk?);
        if data.len() > limit {
            data.truncate(limit);
            return Ok(Body { data, truncated: true });
        }
    }

    Ok(Body { data, truncated: false })
}

fn check_content(content: &ContentMatch, body: &Body, observed: &mut CheckResult) -> Result<(), Failure> {
    let found = contains(&body.data, content.text.as_bytes());
    let wanted = content.mode == ContentMode::Present;

    if !found && body.truncated {
        return Err((
            ErrorCategory::ContentUndetermined,
            "Réponse tronquée avant de pouvoir conclure sur le contenu".into(),
        ));
    }

    observed.content_match = Some(found == wanted);
    if found == wanted {
        return Ok(());
    }

    let detail = if wanted {
        "Texte attendu absent"
    } else {
        "Texte interdit présent"
    };
    Err((ErrorCategory::ContentMismatch, detail.into()))
}

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    needle.is_empty() || haystack.windows(needle.len()).any(|window| window == needle)
}

fn check_assertions(assertions: &[JsonAssertion], body: &Body, observed: &mut CheckResult) -> Result<(), Failure> {
    if assertions.is_empty() {
        return Ok(());
    }
    if body.truncated {
        return Err((
            ErrorCategory::AssertionUndetermined,
            "Réponse tronquée avant de pouvoir évaluer les assertions".into(),
        ));
    }
    let Ok(document) = serde_json::from_slice::<serde_json::Value>(&body.data) else {
        observed.assertion_passed = Some(false);
        return Err((ErrorCategory::AssertionFailed, "Réponse non JSON".into()));
    };

    for assertion in assertions {
        match assertions::evaluate(&document, assertion) {
            Ok(true) => {}
            Ok(false) => {
                observed.assertion_passed = Some(false);
                let detail = format!(
                    "Assertion échouée : {} {}",
                    assertion.path,
                    operator_label(assertion.operator)
                );
                return Err((ErrorCategory::AssertionFailed, detail));
            }
            Err(_) => {
                return Err((
                    ErrorCategory::AssertionUndetermined,
                    format!("Assertion non évaluable : {}", assertion.path),
                ));
            }
        }
    }

    observed.assertion_passed = Some(true);
    Ok(())
}

fn operator_label(operator: AssertionOperator) -> &'static str {
    match operator {
        AssertionOperator::Exists => "exists",
        AssertionOperator::NotExists => "not_exists",
        AssertionOperator::Equals => "equals",
        AssertionOperator::NotEquals => "not_equals",
        AssertionOperator::GreaterThan => "greater_than",
        AssertionOperator::GreaterOrEqual => "greater_or_equal",
        AssertionOperator::LessThan => "less_than",
        AssertionOperator::LessOrEqual => "less_or_equal",
    }
}

fn conclude(observed: CheckResult, outcome: Result<(), Failure>) -> CheckResult {
    match outcome {
        Ok(()) => CheckResult {
            status: Status::Up,
            ..observed
        },
        Err((category, detail)) => {
            let failed = CheckResult::failed(category, detail);
            CheckResult {
                status: failed.status,
                error: failed.error,
                detail: failed.detail,
                ..observed
            }
        }
    }
}

/// Catégorise une erreur reqwest sans jamais exposer son message (il contient l'URL).
fn classify(error: &reqwest::Error) -> Failure {
    if error.is_timeout() {
        return (ErrorCategory::Timeout, "Délai dépassé".into());
    }
    if error.is_builder() {
        return (ErrorCategory::Internal, "Requête HTTP invalide".into());
    }

    let mut causes: Vec<&(dyn std::error::Error + 'static)> = Vec::new();
    let mut next = error.source();
    while let Some(cause) = next {
        causes.push(cause);
        next = cause.source();
    }

    if causes.iter().any(|cause| is_connection_refused(*cause)) {
        return (ErrorCategory::ConnectionRefused, "Connexion refusée".into());
    }
    if causes.iter().any(|cause| is_tls_error(*cause)) {
        if causes.iter().any(|cause| is_expired_certificate(*cause)) {
            return (ErrorCategory::Tls, EXPIRED_CERTIFICATE.into());
        }
        return (ErrorCategory::Tls, "Certificat invalide ou non approuvé".into());
    }

    (ErrorCategory::Connection, "Erreur de connexion".into())
}

fn is_connection_refused(cause: &(dyn std::error::Error + 'static)) -> bool {
    cause
        .downcast_ref::<std::io::Error>()
        .is_some_and(|error| error.kind() == std::io::ErrorKind::ConnectionRefused)
}

fn is_tls_error(cause: &(dyn std::error::Error + 'static)) -> bool {
    let wrapped = cause
        .downcast_ref::<std::io::Error>()
        .and_then(std::io::Error::get_ref)
        .is_some_and(|inner| inner.is::<rustls::Error>());

    wrapped || cause.is::<rustls::Error>() || mentions_certificate(&cause.to_string())
}

fn is_expired_certificate(cause: &(dyn std::error::Error + 'static)) -> bool {
    let expired = |error: &rustls::Error| {
        matches!(
            error,
            rustls::Error::InvalidCertificate(
                rustls::CertificateError::Expired | rustls::CertificateError::ExpiredContext { .. }
            )
        )
    };

    cause.downcast_ref::<rustls::Error>().is_some_and(expired)
        || cause
            .downcast_ref::<std::io::Error>()
            .and_then(std::io::Error::get_ref)
            .and_then(|inner| inner.downcast_ref::<rustls::Error>())
            .is_some_and(expired)
}

fn mentions_certificate(message: &str) -> bool {
    let message = message.to_ascii_lowercase();

    message.contains("certificate") || message.contains("rustls") || message.contains("tls handshake")
}

fn elapsed_ms(started: Instant) -> u32 {
    u32::try_from(started.elapsed().as_millis()).unwrap_or(u32::MAX)
}

#[cfg(test)]
mod tests {
    use reqwest::header::{HeaderMap, HeaderValue};

    use super::is_cloudflare;

    fn headers(pairs: &[(&'static str, &'static str)]) -> HeaderMap {
        pairs
            .iter()
            .map(|(name, value)| (name.parse().unwrap(), HeaderValue::from_static(value)))
            .collect()
    }

    #[test]
    fn a_cf_ray_header_identifies_cloudflare() {
        assert!(is_cloudflare(&headers(&[("cf-ray", "8a1b2c3d4e5f-CDG")])));
    }

    #[test]
    fn the_server_header_identifies_cloudflare_whatever_its_case() {
        assert!(is_cloudflare(&headers(&[("server", "Cloudflare")])));
    }

    #[test]
    fn other_servers_are_not_cloudflare() {
        assert!(!is_cloudflare(&headers(&[("server", "nginx")])));
        assert!(!is_cloudflare(&HeaderMap::new()));
    }
}
