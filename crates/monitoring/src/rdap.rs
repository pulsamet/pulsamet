use std::collections::HashMap;
use std::net::IpAddr;
use std::time::Duration;

use reqwest::StatusCode;
use reqwest::header::{ACCEPT, RETRY_AFTER};
use serde_json::Value;
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;
use url::Url;

/// Registre IANA qui associe chaque TLD au serveur RDAP qui fait foi.
pub const BOOTSTRAP_URL: &str = "https://data.iana.org/rdap/dns.json";

const MAX_BODY_BYTES: usize = 1024 * 1024;
const USER_AGENT: &str = concat!("Pulsamet/", env!("CARGO_PKG_VERSION"), " (domain expiry check)");

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum RdapError {
    #[error("Le serveur RDAP limite le débit des requêtes")]
    RateLimited { retry_after_seconds: Option<u64> },
    #[error("Domaine inconnu du serveur RDAP")]
    NotFound,
    #[error("Aucun serveur RDAP pour ce domaine")]
    Unsupported,
    #[error("Erreur réseau RDAP : {0}")]
    Network(String),
    #[error("Réponse RDAP invalide : {0}")]
    Invalid(String),
}

/// Date d'expiration d'un domaine telle que publiée par son registre.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DomainExpiry {
    /// Secondes Unix ; `None` si le registre ne publie aucune date d'expiration explicite.
    pub expires_at: Option<i64>,
    /// URL de base du serveur RDAP interrogé.
    pub source: String,
}

/// Serveurs RDAP par TLD, d'après le fichier `dns.json` de l'IANA.
#[derive(Debug, Clone, Default)]
pub struct Bootstrap {
    servers: HashMap<String, Vec<String>>,
}

impl Bootstrap {
    pub fn parse(json: &[u8]) -> Result<Self, RdapError> {
        let document: Value = serde_json::from_slice(json).map_err(|_| invalid("JSON du bootstrap illisible"))?;
        let services = document
            .get("services")
            .and_then(Value::as_array)
            .ok_or_else(|| invalid("liste de services absente"))?;

        let mut servers = HashMap::new();
        for service in services {
            let (Some(tlds), Some(urls)) = (string_list(service, 0), string_list(service, 1)) else {
                continue;
            };
            for tld in tlds {
                servers.insert(tld.to_lowercase(), urls.clone());
            }
        }

        Ok(Self { servers })
    }

    /// URL de base du serveur RDAP du TLD de `domain`, en préférant HTTPS.
    pub fn base_url(&self, domain: &str) -> Option<&str> {
        let tld = domain.trim_end_matches('.').rsplit('.').next()?.to_lowercase();
        let urls = self.servers.get(&tld)?;

        urls.iter()
            .find(|url| url.starts_with("https://"))
            .or_else(|| urls.first())
            .map(String::as_str)
    }
}

fn string_list(service: &Value, index: usize) -> Option<Vec<String>> {
    let items = service.get(index)?.as_array()?;

    Some(
        items
            .iter()
            .filter_map(|item| item.as_str().map(str::to_string))
            .collect(),
    )
}

/// Domaine enregistrable (suffixe public compris), par exemple `example.co.uk` pour `www.example.co.uk`.
/// `None` pour une adresse IP ou un nom sans suffixe public connu.
pub fn registered_domain(host: &str) -> Option<String> {
    let host = host
        .trim()
        .trim_matches(['[', ']'])
        .trim_end_matches('.')
        .to_lowercase();
    if host.parse::<IpAddr>().is_ok() {
        return None;
    }

    psl::domain_str(&host).map(str::to_string)
}

/// Client dédié : pas de proxy, trois redirections au plus, délai de 15 secondes.
pub fn client() -> reqwest::Client {
    let _ = rustls::crypto::ring::default_provider().install_default();

    reqwest::Client::builder()
        .user_agent(USER_AGENT)
        .timeout(Duration::from_secs(15))
        .redirect(reqwest::redirect::Policy::limited(3))
        .no_proxy()
        .build()
        .unwrap_or_default()
}

pub async fn fetch_bootstrap(client: &reqwest::Client) -> Result<Bootstrap, RdapError> {
    let body = get(client, BOOTSTRAP_URL, "application/json").await?;

    Bootstrap::parse(&body)
}

/// Interroge `{base_url}/domain/{domain}` et en extrait la date d'expiration, sans rien garder des
/// contacts ni du titulaire.
pub async fn lookup(client: &reqwest::Client, base_url: &str, domain: &str) -> Result<DomainExpiry, RdapError> {
    let mut url = Url::parse(base_url).map_err(|_| invalid("URL de base RDAP invalide"))?;
    url.path_segments_mut()
        .map_err(|_| invalid("URL de base RDAP invalide"))?
        .pop_if_empty()
        .push("domain")
        .push(domain);

    let body = get(client, url.as_str(), "application/rdap+json").await?;

    Ok(DomainExpiry {
        expires_at: expiration(&body)?,
        source: base_url.to_string(),
    })
}

async fn get(client: &reqwest::Client, url: &str, accept: &str) -> Result<Vec<u8>, RdapError> {
    let mut response = client
        .get(url)
        .header(ACCEPT, accept)
        .send()
        .await
        .map_err(|error| RdapError::Network(error.without_url().to_string()))?;

    match response.status() {
        status if status.is_success() => {}
        StatusCode::NOT_FOUND => return Err(RdapError::NotFound),
        StatusCode::TOO_MANY_REQUESTS => {
            let retry_after_seconds = response
                .headers()
                .get(RETRY_AFTER)
                .and_then(|value| value.to_str().ok())
                .and_then(|value| value.trim().parse().ok());
            return Err(RdapError::RateLimited { retry_after_seconds });
        }
        status => return Err(RdapError::Network(format!("statut HTTP {status}"))),
    }

    let mut body = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|error| RdapError::Network(error.without_url().to_string()))?
    {
        if body.len() + chunk.len() > MAX_BODY_BYTES {
            return Err(invalid("réponse trop volumineuse"));
        }
        body.extend_from_slice(&chunk);
    }

    Ok(body)
}

/// Seul un évènement `expiration` explicite compte : aucune date n'est jamais déduite.
fn expiration(body: &[u8]) -> Result<Option<i64>, RdapError> {
    let document: Value = serde_json::from_slice(body).map_err(|_| invalid("JSON illisible"))?;
    let events = document.get("events").and_then(Value::as_array);

    Ok(events.into_iter().flatten().find_map(|event| {
        if event.get("eventAction")?.as_str()? != "expiration" {
            return None;
        }
        let date = OffsetDateTime::parse(event.get("eventDate")?.as_str()?, &Rfc3339).ok()?;

        Some(date.unix_timestamp())
    }))
}

fn invalid(reason: &str) -> RdapError {
    RdapError::Invalid(reason.to_string())
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    use super::*;

    const BOOTSTRAP: &str = r#"{"version":"1.0","services":[
        [["com","net"],["http://rdap.example/com/","https://rdap.example/com/"]],
        [["uk"],["https://rdap.nominet.example/"]]
    ]}"#;

    fn http(status: &str, headers: &str, body: &str) -> String {
        format!(
            "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n{headers}\r\n{body}",
            body.len()
        )
    }

    fn rdap(body: &str) -> String {
        http("200 OK", "Content-Type: application/rdap+json\r\n", body)
    }

    /// Sert les réponses dans l'ordre, une par connexion, et garde les requêtes reçues.
    async fn serve(responses: Vec<String>) -> (String, Arc<Mutex<Vec<String>>>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}/rdap/", listener.local_addr().unwrap());
        let requests = Arc::new(Mutex::new(Vec::new()));
        let seen = requests.clone();

        tokio::spawn(async move {
            for response in responses {
                let (mut stream, _) = listener.accept().await.unwrap();
                let mut buffer = vec![0u8; 4096];
                let length = stream.read(&mut buffer).await.unwrap();
                seen.lock()
                    .unwrap()
                    .push(String::from_utf8_lossy(&buffer[..length]).to_lowercase());
                stream.write_all(response.as_bytes()).await.unwrap();
            }
        });

        (base, requests)
    }

    #[tokio::test]
    async fn explicit_expiration_event_is_read() {
        let body = r#"{"events":[
            {"eventAction":"registration","eventDate":"2010-01-01T00:00:00Z"},
            {"eventAction":"expiration","eventDate":"2027-03-04T12:00:00Z"}
        ],"entities":[{"vcardArray":["vcard",[["fn",{},"text","Jane Doe"]]]}]}"#;
        let (base, requests) = serve(vec![rdap(body)]).await;

        let expiry = lookup(&client(), &base, "example.com").await.unwrap();

        assert_eq!(
            expiry,
            DomainExpiry {
                expires_at: Some(1_804_161_600),
                source: base
            }
        );
        let request = requests.lock().unwrap()[0].clone();
        assert!(request.starts_with("get /rdap/domain/example.com "), "{request}");
        assert!(request.contains("accept: application/rdap+json"));
    }

    #[tokio::test]
    async fn missing_expiration_is_unknown_not_invented() {
        let (base, _) = serve(vec![
            rdap(r#"{"events":[{"eventAction":"registration","eventDate":"2010-01-01T00:00:00Z"}]}"#),
            rdap(r#"{"events":[{"eventAction":"expiration","eventDate":"bientôt"}]}"#),
        ])
        .await;

        assert_eq!(lookup(&client(), &base, "example.com").await.unwrap().expires_at, None);
        assert_eq!(lookup(&client(), &base, "example.com").await.unwrap().expires_at, None);
    }

    #[tokio::test]
    async fn renewal_moves_the_expiration_date() {
        let (base, _) = serve(vec![
            rdap(r#"{"events":[{"eventAction":"expiration","eventDate":"2027-01-01T00:00:00Z"}]}"#),
            rdap(r#"{"events":[{"eventAction":"expiration","eventDate":"2028-01-01T00:00:00Z"}]}"#),
        ])
        .await;

        let before = lookup(&client(), &base, "example.com")
            .await
            .unwrap()
            .expires_at
            .unwrap();
        let after = lookup(&client(), &base, "example.com")
            .await
            .unwrap()
            .expires_at
            .unwrap();

        assert_eq!(after - before, 365 * 86_400);
    }

    #[tokio::test]
    async fn rate_limit_exposes_retry_after() {
        let (base, _) = serve(vec![
            http("429 Too Many Requests", "Retry-After: 120\r\n", ""),
            http("429 Too Many Requests", "", ""),
        ])
        .await;

        assert_eq!(
            lookup(&client(), &base, "example.com").await.unwrap_err(),
            RdapError::RateLimited {
                retry_after_seconds: Some(120)
            }
        );
        assert_eq!(
            lookup(&client(), &base, "example.com").await.unwrap_err(),
            RdapError::RateLimited {
                retry_after_seconds: None
            }
        );
    }

    #[tokio::test]
    async fn unknown_domain_is_not_found() {
        let (base, _) = serve(vec![http("404 Not Found", "", "")]).await;

        assert_eq!(
            lookup(&client(), &base, "example.com").await.unwrap_err(),
            RdapError::NotFound
        );
    }

    #[tokio::test]
    async fn oversized_body_is_rejected() {
        let (base, _) = serve(vec![rdap(&" ".repeat(MAX_BODY_BYTES + 1))]).await;

        assert!(matches!(
            lookup(&client(), &base, "example.com").await,
            Err(RdapError::Invalid(_))
        ));
    }

    #[tokio::test]
    async fn closed_port_is_a_network_error() {
        let base = {
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            format!("http://{}", listener.local_addr().unwrap())
        };

        assert!(matches!(
            lookup(&client(), &base, "example.com").await,
            Err(RdapError::Network(_))
        ));
    }

    #[test]
    fn registered_domain_handles_compound_suffixes() {
        assert_eq!(registered_domain("www.Example.co.uk."), Some("example.co.uk".into()));
        assert_eq!(registered_domain("a.b.example.com"), Some("example.com".into()));
        assert_eq!(registered_domain("192.168.0.1"), None);
        assert_eq!(registered_domain("[::1]"), None);
    }

    #[test]
    fn bootstrap_picks_https_server_by_tld() {
        let bootstrap = Bootstrap::parse(BOOTSTRAP.as_bytes()).unwrap();

        assert_eq!(bootstrap.base_url("example.com"), Some("https://rdap.example/com/"));
        assert_eq!(
            bootstrap.base_url("example.co.UK"),
            Some("https://rdap.nominet.example/")
        );
        assert_eq!(bootstrap.base_url("example.invalid"), None);
        assert!(matches!(Bootstrap::parse(b"{}"), Err(RdapError::Invalid(_))));
    }
}
