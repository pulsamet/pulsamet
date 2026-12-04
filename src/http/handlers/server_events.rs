use std::net::IpAddr;

use laravel::prelude::*;
use pulsamet_collector::{Context, EventKind, RawEvent, Rejection};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::ingestion;
use crate::models::Site;
use crate::services::geoip::GeoIp;

#[laravel::input]
#[validate(anyone)]
pub struct ServerEvent {
    #[validate(uuid)]
    id: Option<String>,
    #[serde(rename = "type")]
    kind: Option<EventType>,
    #[validate(max_length(120))]
    name: Option<String>,
    #[validate(required, url, max_length(2048))]
    url: String,
    #[validate(required, ip)]
    ip: String,
    #[validate(required, max_length(1000))]
    user_agent: String,
    #[validate(max_length(2048))]
    referrer: Option<String>,
    #[validate(max_length(35))]
    language: Option<String>,
    props: Option<serde_json::Map<String, serde_json::Value>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "lowercase")]
pub enum EventType {
    Pageview,
    Custom,
}

/// Receives an event sent by a site's own backend, authenticated by the site's server key.
///
/// The visitor's IP and user-agent come from the body, so the event joins the visit the
/// browser started; unlike the public endpoint, a refused event says why.
pub async fn store(geoip: Inject<GeoIp>, request: Request) -> laravel::Result<Response> {
    let site = match request.bearer_token() {
        Some(key) => Site::find_by_server_key(key).await?,
        None => None,
    };
    let Some(site) = site else {
        return Ok(error(
            StatusCode::UNAUTHORIZED,
            "Clé d'API serveur absente ou invalide.",
        ));
    };

    let input: ServerEvent = request.validate().await?;
    let ip: IpAddr = input
        .ip
        .parse()
        .map_err(|_| laravel::Error::msg("validated IP address"))?;
    let kind = match input.kind {
        Some(EventType::Pageview) => EventKind::Pageview,
        _ => EventKind::Custom,
    };
    let raw = RawEvent {
        site: site.public_id.clone(),
        id: input.id.unwrap_or_else(|| laravel::str::uuid().to_string()),
        kind,
        name: input.name,
        url: input.url,
        referrer: input.referrer,
        lang: input.language,
        screen_width: None,
        props: input.props,
        bot: None,
    };

    let allowed_hosts = site.allowed_hosts().await?;
    let context = Context {
        user_agent: &input.user_agent,
        allowed_hosts: &allowed_hosts,
        excluded_paths: &site.excluded_paths,
    };
    let mut event = match pulsamet_collector::normalize(raw, &context) {
        Ok(event) => event,
        Err(Rejection::Bot(hit)) => {
            ingestion::record_bot(site.id, &hit, ip, &input.user_agent).await?;
            return Ok(StatusCode::ACCEPTED.into_response());
        }
        Err(Rejection::ExcludedPath) => return Ok(StatusCode::ACCEPTED.into_response()),
        Err(Rejection::DomainNotAllowed) => {
            return Ok(error(
                StatusCode::UNPROCESSABLE_ENTITY,
                "Le domaine de l'URL n'est pas autorisé pour ce site.",
            ));
        }
        Err(rejection) => return Ok(error(StatusCode::UNPROCESSABLE_ENTITY, &rejection.to_string())),
    };

    event.from_server = true;

    let salt = ingestion::current_salt().await?;
    let visitor_key = pulsamet_collector::visitor_key(&salt, site.id as u64, &ip.to_string(), &input.user_agent);
    ingestion::record(site.id, &event, visitor_key, &geoip.country(ip)).await?;

    Ok(StatusCode::ACCEPTED.into_response())
}

fn error(status: StatusCode, message: &str) -> Response {
    (status, Json(json!({ "message": message }))).into_response()
}
