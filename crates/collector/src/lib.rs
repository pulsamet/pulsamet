mod agent;
mod matching;
mod props;

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use url::Url;
use uuid::Uuid;

pub use matching::{host_allowed, path_excluded, visitor_key};

const MAX_BODY_BYTES: usize = 8192;
const MAX_URL_LEN: usize = 2048;
const MAX_PATH_LEN: usize = 1024;
const MAX_UTM_LEN: usize = 100;
const MAX_NAME_LEN: usize = 120;
const MOBILE_MAX_WIDTH: u32 = 576;
const TABLET_MAX_WIDTH: u32 = 992;

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum Rejection {
    #[error("invalid payload: {0}")]
    Invalid(String),
    #[error("payload too large")]
    TooLarge,
    #[error("bot traffic")]
    Bot(BotHit),
    #[error("domain not allowed")]
    DomainNotAllowed,
    #[error("path excluded")]
    ExcludedPath,
}

fn invalid(reason: impl Into<String>) -> Rejection {
    Rejection::Invalid(reason.into())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EventKind {
    Pageview,
    Custom,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Device {
    Desktop,
    Mobile,
    Tablet,
    Unknown,
}

#[derive(Debug, Deserialize)]
pub struct RawEvent {
    pub site: String,
    pub id: String,
    #[serde(rename = "type")]
    pub kind: EventKind,
    pub name: Option<String>,
    pub url: String,
    #[serde(rename = "ref")]
    pub referrer: Option<String>,
    pub lang: Option<String>,
    #[serde(rename = "w")]
    pub screen_width: Option<u32>,
    pub props: Option<serde_json::Map<String, serde_json::Value>>,
    pub bot: Option<Signal>,
}

/// Indice transmis par le script de suivi quand le navigateur semble piloté par un programme.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Signal {
    Webdriver,
    Phantom,
    Nightmare,
    Selenium,
    Headless,
    Idle,
    #[serde(other)]
    Other,
}

impl Signal {
    fn bot_name(self) -> &'static str {
        match self {
            Self::Webdriver => "WebDriver",
            Self::Phantom => "PhantomJS",
            Self::Nightmare => "Nightmare",
            Self::Selenium => "Selenium",
            Self::Headless => "Navigateur headless",
            Self::Idle => "Sans interaction",
            Self::Other => "Navigateur automatisé",
        }
    }
}

/// Passage d'un robot sur une page autorisée, gardé à part des statistiques.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BotHit {
    pub name: String,
    pub path: String,
    /// Seule l'absence de geste l'a désigné : ce peut être une vraie personne partie sans rien toucher.
    pub possibly_human: bool,
}

pub struct Context<'a> {
    pub user_agent: &'a str,
    pub allowed_hosts: &'a [String],
    pub excluded_paths: &'a [String],
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NormalizedEvent {
    pub event_id: Uuid,
    pub kind: EventKind,
    pub name: String,
    pub hostname: String,
    pub path: String,
    pub referrer_domain: String,
    pub utm_source: String,
    pub utm_medium: String,
    pub utm_campaign: String,
    pub utm_term: String,
    pub utm_content: String,
    pub device: Device,
    pub browser: String,
    // Absent des événements mis en tampon avant l'ajout du champ.
    #[serde(default)]
    pub browser_version: String,
    pub os: String,
    pub language: String,
    pub props: BTreeMap<String, String>,
    #[serde(default)]
    pub from_server: bool,
}

pub fn parse(body: &[u8]) -> Result<RawEvent, Rejection> {
    if body.len() > MAX_BODY_BYTES {
        return Err(Rejection::TooLarge);
    }
    serde_json::from_slice(body).map_err(|error| invalid(error.to_string()))
}

pub fn normalize(raw: RawEvent, ctx: &Context) -> Result<NormalizedEvent, Rejection> {
    let event_id = Uuid::parse_str(raw.id.trim()).map_err(|_| invalid("id must be a UUID"))?;
    let name = event_name(raw.kind, raw.name.as_deref())?;
    let page = parse_page_url(&raw.url)?;

    let hostname = page.host_str().unwrap_or_default().to_lowercase();
    if !host_allowed(&hostname, ctx.allowed_hosts) {
        return Err(Rejection::DomainNotAllowed);
    }
    let path = page_path(&page);
    if path_excluded(&path, ctx.excluded_paths) {
        return Err(Rejection::ExcludedPath);
    }
    let hit = match (agent::bot_name(ctx.user_agent), raw.bot) {
        (Some(name), _) => Some((name, false)),
        (None, Some(signal)) => Some((signal.bot_name().to_string(), signal == Signal::Idle)),
        (None, None) => None,
    };
    if let Some((name, possibly_human)) = hit {
        return Err(Rejection::Bot(BotHit {
            name,
            path,
            possibly_human,
        }));
    }

    let client = agent::client(ctx.user_agent);
    let utm = UtmParams::from_url(&page);
    let props = match raw.kind {
        EventKind::Custom => raw.props.map(props::sanitize).unwrap_or_default(),
        EventKind::Pageview => BTreeMap::new(),
    };

    Ok(NormalizedEvent {
        event_id,
        kind: raw.kind,
        name,
        referrer_domain: referrer_domain(raw.referrer.as_deref(), &hostname),
        hostname,
        path,
        utm_source: utm.source,
        utm_medium: utm.medium,
        utm_campaign: utm.campaign,
        utm_term: utm.term,
        utm_content: utm.content,
        device: raw.screen_width.map_or(client.device, device_from_width),
        browser: client.browser,
        browser_version: client.browser_version,
        os: client.os,
        language: raw.lang.as_deref().map(normalize_language).unwrap_or_default(),
        props,
        from_server: false,
    })
}

fn event_name(kind: EventKind, name: Option<&str>) -> Result<String, Rejection> {
    if kind == EventKind::Pageview {
        return Ok("pageview".to_string());
    }
    let name = name.map(str::trim).unwrap_or_default();
    let length = name.chars().count();
    if !(1..=MAX_NAME_LEN).contains(&length) || name.chars().any(char::is_control) {
        return Err(invalid(
            "custom event name must be 1 to 120 characters without control characters",
        ));
    }
    Ok(name.to_string())
}

fn parse_page_url(raw: &str) -> Result<Url, Rejection> {
    if raw.len() > MAX_URL_LEN {
        return Err(invalid("url too long"));
    }
    let url = Url::parse(raw).map_err(|_| invalid("url is not valid"))?;
    if !matches!(url.scheme(), "http" | "https") || url.host_str().is_none() {
        return Err(invalid("url must be http or https"));
    }
    Ok(url)
}

fn page_path(url: &Url) -> String {
    let path = match url.path() {
        "" => "/",
        path => path,
    };
    path.chars().take(MAX_PATH_LEN).collect()
}

#[derive(Default)]
struct UtmParams {
    source: String,
    medium: String,
    campaign: String,
    term: String,
    content: String,
}

impl UtmParams {
    fn from_url(url: &Url) -> Self {
        let mut utm = Self::default();
        for (key, value) in url.query_pairs() {
            let value = value.trim();
            let slot = match key.as_ref() {
                "utm_source" => &mut utm.source,
                "utm_medium" => &mut utm.medium,
                "utm_campaign" => &mut utm.campaign,
                "utm_term" => &mut utm.term,
                "utm_content" => &mut utm.content,
                _ => continue,
            };
            if slot.is_empty() {
                *slot = value.chars().take(MAX_UTM_LEN).collect();
            }
        }
        utm.source = utm.source.to_lowercase();
        utm.medium = utm.medium.to_lowercase();
        utm
    }
}

fn referrer_domain(referrer: Option<&str>, page_hostname: &str) -> String {
    let Some(url) = referrer.and_then(|raw| Url::parse(raw.trim()).ok()) else {
        return String::new();
    };
    if !matches!(url.scheme(), "http" | "https") {
        return String::new();
    }
    let host = url.host_str().unwrap_or_default().to_lowercase();
    let host = matching::strip_www(&host);
    if host == matching::strip_www(page_hostname) {
        return String::new();
    }
    host.to_string()
}

fn normalize_language(raw: &str) -> String {
    let raw = raw.trim();
    let (language, region) = match raw.split_once('-') {
        Some((language, region)) => (language, Some(region)),
        None => (raw, None),
    };
    let is_alpha = |part: &str| part.len() == 2 && part.bytes().all(|byte| byte.is_ascii_alphabetic());
    match region {
        None if is_alpha(language) => language.to_lowercase(),
        Some(region) if is_alpha(language) && is_alpha(region) => {
            format!("{}-{}", language.to_lowercase(), region.to_uppercase())
        }
        _ => String::new(),
    }
}

fn device_from_width(width: u32) -> Device {
    match width {
        0..MOBILE_MAX_WIDTH => Device::Mobile,
        MOBILE_MAX_WIDTH..TABLET_MAX_WIDTH => Device::Tablet,
        _ => Device::Desktop,
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    const CHROME: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0.0.0 Safari/537.36";
    const EVENT_ID: &str = "7d9c1c3e-5b1a-4a53-9f0e-2b6f6f3f1a10";

    fn hosts() -> Vec<String> {
        vec!["*.example.com".to_string()]
    }

    fn run(payload: serde_json::Value, user_agent: &str, excluded: &[String]) -> Result<NormalizedEvent, Rejection> {
        let raw = parse(payload.to_string().as_bytes())?;
        let hosts = hosts();
        normalize(
            raw,
            &Context {
                user_agent,
                allowed_hosts: &hosts,
                excluded_paths: excluded,
            },
        )
    }

    fn pageview(url: &str) -> serde_json::Value {
        json!({"site": "abc", "id": EVENT_ID, "type": "pageview", "url": url})
    }

    #[test]
    fn rejects_oversized_and_malformed_bodies() {
        assert_eq!(parse(&vec![b' '; 8193]).unwrap_err(), Rejection::TooLarge);
        assert!(matches!(parse(b"{nope"), Err(Rejection::Invalid(_))));
        assert!(matches!(
            parse(br#"{"site":"a","id":"x","type":"other","url":"u"}"#),
            Err(Rejection::Invalid(_))
        ));
    }

    #[test]
    fn sets_bots_aside_with_their_name_and_page() {
        let bot = "Mozilla/5.0 (compatible; Googlebot/2.1)";
        let hit = |name: &str| {
            Rejection::Bot(BotHit {
                name: name.to_string(),
                path: "/docs".to_string(),
                possibly_human: name == "Sans interaction",
            })
        };
        assert_eq!(
            run(pageview("https://example.com/docs?q=1"), bot, &[]).unwrap_err(),
            hit("Googlebot")
        );
        assert_eq!(run(pageview("https://example.com/docs"), "", &[]).unwrap_err(), hit(""));

        let flagged = |signal: &str| {
            let mut payload = pageview("https://example.com/docs");
            payload["bot"] = json!(signal);
            run(payload, CHROME, &[]).unwrap_err()
        };
        assert_eq!(flagged("webdriver"), hit("WebDriver"));
        assert_eq!(flagged("idle"), hit("Sans interaction"));
        assert_eq!(flagged("future-signal"), hit("Navigateur automatisé"));

        assert_eq!(
            run(pageview("https://evil.io/"), bot, &[]).unwrap_err(),
            Rejection::DomainNotAllowed
        );
    }

    #[test]
    fn enforces_allowed_hosts_including_wildcards() {
        assert!(run(pageview("https://shop.example.com/"), CHROME, &[]).is_ok());
        assert!(run(pageview("https://EXAMPLE.com/"), CHROME, &[]).is_ok());
        assert_eq!(
            run(pageview("https://evil.io/"), CHROME, &[]).unwrap_err(),
            Rejection::DomainNotAllowed
        );
    }

    #[test]
    fn rejects_excluded_paths_and_non_http_urls() {
        let excluded = vec!["/admin*".to_string()];
        assert_eq!(
            run(pageview("https://example.com/admin/users?x=1"), CHROME, &excluded).unwrap_err(),
            Rejection::ExcludedPath
        );
        assert!(matches!(
            run(pageview("ftp://example.com/"), CHROME, &[]),
            Err(Rejection::Invalid(_))
        ));
        assert!(matches!(
            run(pageview("not a url"), CHROME, &[]),
            Err(Rejection::Invalid(_))
        ));
    }

    #[test]
    fn keeps_only_utm_parameters_and_drops_fragment() {
        let event = run(
            pageview("https://Example.com/pricing?token=secret&utm_source=%20Newsletter%20&utm_medium=EMAIL&utm_campaign=Spring&utm_term=a+b&utm_content=hero&email=a%40b.c#section"),
            CHROME,
            &[],
        )
        .unwrap();
        assert_eq!(event.hostname, "example.com");
        assert_eq!(event.path, "/pricing");
        assert_eq!(event.utm_source, "newsletter");
        assert_eq!(event.utm_medium, "email");
        assert_eq!(event.utm_campaign, "Spring");
        assert_eq!(event.utm_term, "a b");
        assert_eq!(event.utm_content, "hero");
        assert_eq!(event.name, "pageview");
        assert!(!serde_json::to_string(&event).unwrap().contains("secret"));
    }

    #[test]
    fn truncates_long_path_and_utm_values() {
        let url = format!(
            "https://example.com/{}?utm_source={}",
            "a".repeat(2000),
            "b".repeat(300)
        );
        let event = run(pageview(&url[..url.len().min(2048)]), CHROME, &[]).unwrap();
        assert_eq!(event.path.chars().count(), 1024);

        let url = format!("https://example.com/?utm_campaign={}", "c".repeat(300));
        assert_eq!(run(pageview(&url), CHROME, &[]).unwrap().utm_campaign.len(), 100);
    }

    #[test]
    fn rejects_urls_over_2048_characters() {
        let url = format!("https://example.com/{}", "a".repeat(2100));
        assert!(matches!(run(pageview(&url), CHROME, &[]), Err(Rejection::Invalid(_))));
    }

    #[test]
    fn empties_internal_and_invalid_referrers() {
        let with_ref = |referrer: &str| {
            let mut payload = pageview("https://www.example.com/");
            payload["ref"] = json!(referrer);
            run(payload, CHROME, &[]).unwrap().referrer_domain
        };
        assert_eq!(with_ref("https://example.com/other"), "");
        assert_eq!(with_ref("https://WWW.Google.com/search?q=x"), "google.com");
        assert_eq!(with_ref("android-app://com.google.android.gm"), "");
        assert_eq!(with_ref("garbage"), "");
    }

    #[test]
    fn normalizes_language() {
        assert_eq!(normalize_language("fr-fr"), "fr-FR");
        assert_eq!(normalize_language("EN"), "en");
        assert_eq!(normalize_language("fr-FR-x"), "");
        assert_eq!(normalize_language("english"), "");
        assert_eq!(normalize_language("f1"), "");
    }

    #[test]
    fn screen_width_overrides_user_agent_device() {
        let with_width = |width: u32| {
            let mut payload = pageview("https://example.com/");
            payload["w"] = json!(width);
            run(payload, CHROME, &[]).unwrap().device
        };
        assert_eq!(with_width(375), Device::Mobile);
        assert_eq!(with_width(768), Device::Tablet);
        assert_eq!(with_width(1440), Device::Desktop);
        assert_eq!(
            run(pageview("https://example.com/"), CHROME, &[]).unwrap().device,
            Device::Desktop
        );
    }

    #[test]
    fn custom_events_require_a_valid_name() {
        let custom = |name: serde_json::Value| {
            let mut payload = pageview("https://example.com/");
            payload["type"] = json!("custom");
            payload["name"] = name;
            run(payload, CHROME, &[])
        };
        assert_eq!(custom(json!("  signup ")).unwrap().name, "signup");
        assert!(matches!(custom(json!("   ")), Err(Rejection::Invalid(_))));
        assert!(matches!(custom(json!("a".repeat(121))), Err(Rejection::Invalid(_))));
        assert!(matches!(custom(json!("bad\nname")), Err(Rejection::Invalid(_))));
        assert!(matches!(custom(json!(null)), Err(Rejection::Invalid(_))));
    }

    #[test]
    fn props_apply_to_custom_events_only() {
        let mut payload = json!({
            "site": "abc", "id": EVENT_ID, "type": "custom", "name": "signup",
            "url": "https://example.com/", "props": {"plan": "pro", "email": "a@b.com"},
        });
        let event = run(payload.clone(), CHROME, &[]).unwrap();
        assert_eq!(event.props.get("plan").map(String::as_str), Some("pro"));
        assert_eq!(event.props.len(), 1);

        payload["type"] = json!("pageview");
        assert!(run(payload, CHROME, &[]).unwrap().props.is_empty());
    }

    #[test]
    fn requires_a_valid_uuid() {
        let mut payload = pageview("https://example.com/");
        payload["id"] = json!("not-a-uuid");
        assert!(matches!(run(payload, CHROME, &[]), Err(Rejection::Invalid(_))));
    }

    #[test]
    fn normalized_event_round_trips_through_json() {
        let event = run(pageview("https://example.com/a?utm_source=x"), CHROME, &[]).unwrap();
        let json = serde_json::to_value(&event).unwrap();
        assert_eq!(json["kind"], "pageview");
        assert_eq!(json["device"], "desktop");
        assert_eq!(serde_json::from_value::<NormalizedEvent>(json).unwrap(), event);
    }
}
