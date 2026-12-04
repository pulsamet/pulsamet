use laravel::config::Section;
use laravel::prelude::*;
use pulsamet_collector::{BotHit, Context, Rejection};

use crate::config::pulsamet::Pulsamet;
use crate::ingestion;
use crate::models::Site;
use crate::services::geoip::{self, GeoIp, HostingNetworks};

/// Accepts one event from `pulsamet.js` and answers only once it is durably buffered.
///
/// Events that are well formed but not wanted (bots, foreign domains, excluded paths, unknown sites)
/// get the same `202` so the public endpoint does not reveal a site's configuration.
/// Bot hits are still kept, apart from the statistics.
pub async fn store(
    geoip: Inject<GeoIp>,
    hosting: Inject<HostingNetworks>,
    settings: Section<Pulsamet>,
    request: Request,
) -> laravel::Result<StatusCode> {
    let body = request.content().map(|bytes| bytes.as_ref()).unwrap_or_default();
    let raw = match pulsamet_collector::parse(body) {
        Ok(raw) => raw,
        Err(rejection) => return Ok(status_for(&rejection)),
    };

    let Some(site) = Site::first_where(Site::public_id.eq(&raw.site)).await? else {
        return Ok(StatusCode::ACCEPTED);
    };

    let user_agent = request.header("user-agent").unwrap_or_default();
    let allowed_hosts = site.allowed_hosts().await?;
    let context = Context {
        user_agent,
        allowed_hosts: &allowed_hosts,
        excluded_paths: &site.excluded_paths,
    };
    let event = match pulsamet_collector::normalize(raw, &context) {
        Ok(event) => event,
        Err(Rejection::Bot(hit)) => {
            ingestion::record_bot(site.id, &hit, request.ip(), user_agent).await?;
            return Ok(StatusCode::ACCEPTED);
        }
        Err(rejection) => return Ok(status_for(&rejection)),
    };

    let ip = request.ip();
    if let Some(provider) = hosting.provider(ip) {
        let hit = BotHit {
            name: format!("Hébergeur : {provider}"),
            path: event.path,
        };
        ingestion::record_bot(site.id, &hit, ip, user_agent).await?;
        return Ok(StatusCode::ACCEPTED);
    }

    let salt = ingestion::current_salt().await?;
    let visitor_key = pulsamet_collector::visitor_key(&salt, site.id as u64, &ip.to_string(), user_agent);

    let country = geoip::forwarded_country(&request, &settings).unwrap_or_else(|| geoip.country(ip));

    ingestion::record(site.id, &event, visitor_key, &country).await?;

    Ok(StatusCode::ACCEPTED)
}

fn status_for(rejection: &Rejection) -> StatusCode {
    match rejection {
        Rejection::Invalid(_) => StatusCode::BAD_REQUEST,
        Rejection::TooLarge => StatusCode::PAYLOAD_TOO_LARGE,
        Rejection::Bot(_) | Rejection::DomainNotAllowed | Rejection::ExcludedPath => StatusCode::ACCEPTED,
    }
}
