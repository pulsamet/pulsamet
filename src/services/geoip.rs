use std::net::{IpAddr, SocketAddr};

use laravel::axum::extract::ConnectInfo;
use laravel::config::Section;
use laravel::container::singleton;
use laravel::http::Request;
use maxminddb::{Reader, path};

use crate::config::pulsamet::Pulsamet;

/// Resolves a visitor's country from a local MaxMind-format database (MaxMind GeoLite2 or DB-IP Lite).
pub struct GeoIp {
    reader: Option<Reader<Vec<u8>>>,
}

impl GeoIp {
    pub fn disabled() -> Self {
        Self { reader: None }
    }

    pub fn open(path: &str) -> laravel::Result<Self> {
        let reader = Reader::open_readfile(path)
            .map_err(|error| laravel::Error::msg(format!("Unable to open GeoIP database {path}: {error}")))?;

        Ok(Self { reader: Some(reader) })
    }

    /// DB-IP's free databases are licensed CC BY 4.0, which requires crediting them where the data is shown.
    pub fn requires_attribution(&self) -> bool {
        self.reader
            .as_ref()
            .is_some_and(|reader| reader.metadata().database_type.starts_with("DBIP"))
    }

    pub fn country(&self, ip: IpAddr) -> String {
        let Some(reader) = &self.reader else {
            return String::new();
        };

        reader
            .lookup(ip)
            .ok()
            .and_then(|result| result.decode_path::<&str>(&path!["country", "iso_code"]).ok().flatten())
            .filter(|code| code.len() == 2)
            .map(str::to_owned)
            .unwrap_or_default()
    }
}

/// Country headers set by CDNs that already geolocate the visitor, checked in this order.
const COUNTRY_HEADERS: [&str; 3] = ["cf-ipcountry", "x-vercel-ip-country", "cloudfront-viewer-country"];

/// The country a CDN in front of the instance already resolved.
///
/// Anyone can send these headers, so they only count when the direct peer is a trusted proxy.
/// Cloudflare reports `XX` for an unknown country and `T1` for Tor: both mean no country.
pub fn forwarded_country(request: &Request, settings: &Pulsamet) -> Option<String> {
    let peer = request.extension::<ConnectInfo<SocketAddr>>()?.0.ip().to_canonical();
    if !settings.trusts_proxy(peer) {
        return None;
    }

    COUNTRY_HEADERS
        .iter()
        .filter_map(|name| request.header(*name))
        .map(str::to_ascii_uppercase)
        .find(|code| {
            code.len() == 2 && code.bytes().all(|byte| byte.is_ascii_uppercase()) && code != "XX" && code != "T1"
        })
}

#[singleton]
async fn geoip(settings: Section<Pulsamet>) -> laravel::Result<GeoIp> {
    match &settings.geoip_database {
        Some(path) if !path.is_empty() => GeoIp::open(path),
        _ => Ok(GeoIp::disabled()),
    }
}
