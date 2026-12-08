//! Validation des réglages HTTP, côté serveur, et expurgation des valeurs sensibles.

use url::Url;

use crate::assertions;
use crate::config::{Auth, HttpTarget, Method};

const MAX_HEADERS: usize = 50;
const MAX_NAME_LENGTH: usize = 256;
const MAX_VALUE_LENGTH: usize = 8192;
const MAX_BODY_BYTES: usize = 64 * 1024;
const MAX_REDIRECTS: u8 = 10;

const FORBIDDEN_HEADERS: [&str; 7] = [
    "host",
    "content-length",
    "transfer-encoding",
    "connection",
    "keep-alive",
    "upgrade",
    "te",
];
const SENSITIVE_NAMES: [&str; 5] = [
    "authorization",
    "proxy-authorization",
    "cookie",
    "set-cookie",
    "x-api-key",
];
const SENSITIVE_FRAGMENTS: [&str; 6] = ["token", "secret", "key", "auth", "password", "session"];

pub fn validate_headers(headers: &[(String, String)], auth: &Auth) -> Result<(), String> {
    if headers.len() > MAX_HEADERS {
        return Err(format!("Au plus {MAX_HEADERS} en-têtes sont autorisés"));
    }

    let mut seen: Vec<String> = Vec::with_capacity(headers.len());
    for (name, value) in headers {
        validate_name(name)?;
        validate_value(name, value)?;

        let lowercase = name.to_ascii_lowercase();
        if seen.contains(&lowercase) {
            return Err(format!("En-tête en double : {name}"));
        }
        if *auth != Auth::None && lowercase == "authorization" {
            return Err("L'en-tête Authorization est géré par l'authentification choisie".into());
        }
        seen.push(lowercase);
    }

    validate_auth(auth, &seen)
}

fn validate_auth(auth: &Auth, manual_headers: &[String]) -> Result<(), String> {
    match auth {
        Auth::None => Ok(()),
        Auth::Basic { username, password } => {
            if username.contains(':') {
                return Err("Le nom d'utilisateur ne peut pas contenir de deux-points".into());
            }
            validate_value("Authorization", username)?;
            validate_value("Authorization", password)
        }
        Auth::Bearer { token } => validate_value("Authorization", token),
        Auth::Custom { value } => validate_value("Authorization", value),
        Auth::ApiKey { header, value } => {
            validate_name(header)?;
            validate_value(header, value)?;
            if manual_headers.contains(&header.to_ascii_lowercase()) {
                return Err(format!("L'en-tête {header} est déjà défini manuellement"));
            }
            Ok(())
        }
    }
}

fn validate_name(name: &str) -> Result<(), String> {
    if name.is_empty() || name.len() > MAX_NAME_LENGTH {
        return Err(format!(
            "Le nom d'en-tête doit faire entre 1 et {MAX_NAME_LENGTH} caractères"
        ));
    }
    if !name.bytes().all(is_token_char) {
        return Err(format!("Nom d'en-tête invalide : {name}"));
    }

    let lowercase = name.to_ascii_lowercase();
    if FORBIDDEN_HEADERS.contains(&lowercase.as_str()) || lowercase.starts_with("proxy-") || lowercase == "trailer" {
        return Err(format!("L'en-tête {name} n'est pas autorisé"));
    }

    Ok(())
}

fn is_token_char(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&byte)
}

fn validate_value(name: &str, value: &str) -> Result<(), String> {
    if value.len() > MAX_VALUE_LENGTH {
        return Err(format!("La valeur de {name} dépasse {MAX_VALUE_LENGTH} caractères"));
    }
    if value.bytes().any(|byte| matches!(byte, b'\r' | b'\n' | 0)) {
        return Err(format!("La valeur de {name} contient un caractère interdit"));
    }

    Ok(())
}

pub fn validate_body(body: &str) -> Result<(), String> {
    if body.len() > MAX_BODY_BYTES {
        return Err(format!("Le corps dépasse {} Kio", MAX_BODY_BYTES / 1024));
    }
    serde_json::from_str::<serde_json::Value>(body).map_err(|_| "Le corps n'est pas un JSON valide".to_string())?;

    Ok(())
}

pub fn is_sensitive(name: &str) -> bool {
    let name = name.to_ascii_lowercase();

    SENSITIVE_NAMES.contains(&name.as_str()) || SENSITIVE_FRAGMENTS.iter().any(|fragment| name.contains(fragment))
}

/// URL sans identifiants, sans valeurs de paramètres et sans fragment, sûre à journaliser.
pub fn redact_url(url: &str) -> String {
    let Ok(mut url) = Url::parse(url) else {
        return "URL invalide".into();
    };

    let _ = url.set_username("");
    let _ = url.set_password(None);
    url.set_fragment(None);

    let names: Vec<String> = url.query_pairs().map(|(name, _)| name.into_owned()).collect();
    if names.is_empty() {
        url.set_query(None);
    } else {
        url.query_pairs_mut()
            .clear()
            .extend_pairs(names.iter().map(|name| (name.as_str(), "***")));
    }

    url.into()
}

pub fn validate_target(target: &HttpTarget) -> Result<(), String> {
    validate_url(&target.url)?;

    if target.method == Method::Head && (target.content.is_some() || !target.assertions.is_empty()) {
        return Err("HEAD est incompatible avec le contrôle du corps".into());
    }
    if let Some(body) = &target.body {
        if matches!(target.method, Method::Get | Method::Head) {
            return Err("GET et HEAD n'acceptent pas de corps".into());
        }
        validate_body(body)?;
    }
    for assertion in &target.assertions {
        assertions::validate_path(&assertion.path)?;
    }

    validate_status_ranges(&target.expected_status)?;
    if target.max_redirects > MAX_REDIRECTS {
        return Err(format!("Au plus {MAX_REDIRECTS} redirections sont autorisées"));
    }

    validate_headers(&target.headers, &target.auth)
}

fn validate_url(url: &str) -> Result<(), String> {
    let url = Url::parse(url).map_err(|_| "URL invalide".to_string())?;

    if !matches!(url.scheme(), "http" | "https") {
        return Err("Seuls les schémas http et https sont autorisés".into());
    }
    if url.host_str().is_none_or(str::is_empty) {
        return Err("L'URL doit contenir un hôte".into());
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err("L'URL ne doit pas contenir d'identifiants".into());
    }

    Ok(())
}

fn validate_status_ranges(ranges: &[(u16, u16)]) -> Result<(), String> {
    if ranges.is_empty() {
        return Err("Au moins un code HTTP attendu est requis".into());
    }
    if ranges
        .iter()
        .any(|(start, end)| !(100..=599).contains(start) || !(100..=599).contains(end) || start > end)
    {
        return Err("Les plages de codes HTTP doivent être comprises entre 100 et 599, dans l'ordre".into());
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{ContentMatch, ContentMode};

    fn headers(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
        pairs
            .iter()
            .map(|(name, value)| (name.to_string(), value.to_string()))
            .collect()
    }

    fn target() -> HttpTarget {
        HttpTarget {
            url: "https://example.com/health".into(),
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

    #[test]
    fn valid_headers_pass() {
        assert!(validate_headers(&headers(&[("X-Trace-Id", "abc"), ("Accept", "*/*")]), &Auth::None).is_ok());
    }

    #[test]
    fn invalid_headers_are_rejected() {
        let long_name = "a".repeat(257);
        let long_value = "a".repeat(8193);
        let many: Vec<(String, String)> = (0..51).map(|i| (format!("x-{i}"), "v".into())).collect();

        for invalid in [
            headers(&[("Bad Name", "v")]),
            headers(&[("", "v")]),
            headers(&[(&long_name, "v")]),
            headers(&[("X-A", "line\r\nInjected: 1")]),
            headers(&[("X-A", "nul\0")]),
            headers(&[("X-A", &long_value)]),
            headers(&[("Host", "evil")]),
            headers(&[("content-length", "1")]),
            headers(&[("Proxy-Foo", "1")]),
            headers(&[("Trailer", "x")]),
            headers(&[("X-A", "1"), ("x-a", "2")]),
            many,
        ] {
            assert!(validate_headers(&invalid, &Auth::None).is_err(), "{invalid:?}");
        }
    }

    #[test]
    fn auth_conflicts_with_manual_headers() {
        let manual = headers(&[("authorization", "x")]);
        let bearer = Auth::Bearer { token: "t".into() };

        assert!(validate_headers(&manual, &Auth::None).is_ok());
        assert!(validate_headers(&manual, &bearer).is_err());

        let api_key = Auth::ApiKey {
            header: "X-Api-Key".into(),
            value: "v".into(),
        };
        assert!(validate_headers(&headers(&[("x-api-key", "other")]), &api_key).is_err());
        assert!(validate_headers(&[], &api_key).is_ok());

        let bad_header = Auth::ApiKey {
            header: "Bad Header".into(),
            value: "v".into(),
        };
        assert!(validate_headers(&[], &bad_header).is_err());
    }

    #[test]
    fn body_must_be_small_valid_json() {
        assert!(validate_body(r#"{"a": 1}"#).is_ok());
        assert!(validate_body("{nope").is_err());
        assert!(validate_body(&format!("\"{}\"", "a".repeat(64 * 1024))).is_err());
    }

    #[test]
    fn sensitive_names_are_detected_case_insensitively() {
        for name in [
            "Authorization",
            "COOKIE",
            "X-Api-Key",
            "X-Auth-Token",
            "x-client-secret",
            "Session-Id",
        ] {
            assert!(is_sensitive(name), "{name}");
        }
        for name in ["Accept", "Content-Type", "X-Trace-Id"] {
            assert!(!is_sensitive(name), "{name}");
        }
    }

    #[test]
    fn urls_are_redacted() {
        assert_eq!(
            redact_url("https://user:pass@example.com/path?token=abc&x=1#frag"),
            "https://example.com/path?token=***&x=***"
        );
        assert_eq!(redact_url("https://example.com/path"), "https://example.com/path");
        assert_eq!(redact_url("pas une url"), "URL invalide");
    }

    #[test]
    fn target_url_rules() {
        assert!(validate_target(&target()).is_ok());

        for url in [
            "ftp://example.com",
            "/relative",
            "https://user:pw@example.com",
            "https://",
            "not a url",
        ] {
            let invalid = HttpTarget {
                url: url.into(),
                ..target()
            };
            assert!(validate_target(&invalid).is_err(), "{url}");
        }
    }

    #[test]
    fn target_method_and_body_rules() {
        let content = Some(ContentMatch {
            mode: ContentMode::Present,
            text: "ok".into(),
        });

        let head_with_content = HttpTarget {
            method: Method::Head,
            content,
            ..target()
        };
        assert!(validate_target(&head_with_content).is_err());

        let get_with_body = HttpTarget {
            body: Some("{}".into()),
            ..target()
        };
        assert!(validate_target(&get_with_body).is_err());

        let post_with_body = HttpTarget {
            method: Method::Post,
            body: Some("{}".into()),
            ..target()
        };
        assert!(validate_target(&post_with_body).is_ok());

        let post_with_invalid_body = HttpTarget {
            body: Some("{".into()),
            ..post_with_body
        };
        assert!(validate_target(&post_with_invalid_body).is_err());
    }

    #[test]
    fn target_status_and_redirect_rules() {
        for ranges in [vec![], vec![(99, 200)], vec![(200, 600)], vec![(300, 200)]] {
            let invalid = HttpTarget {
                expected_status: ranges,
                ..target()
            };
            assert!(validate_target(&invalid).is_err());
        }

        let too_many_redirects = HttpTarget {
            max_redirects: 11,
            ..target()
        };
        assert!(validate_target(&too_many_redirects).is_err());
    }

    #[test]
    fn target_assertion_paths_are_validated() {
        let invalid = HttpTarget {
            assertions: vec![crate::config::JsonAssertion {
                path: "$..a".into(),
                operator: crate::config::AssertionOperator::Exists,
                value: None,
            }],
            ..target()
        };

        assert!(validate_target(&invalid).is_err());
    }
}
