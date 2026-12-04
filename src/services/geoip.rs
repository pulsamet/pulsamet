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

/// Réseaux d'hébergeurs et de clouds : une visite qui en vient est un robot ou un outil, pas une
/// personne. Les VPN grand public ne sont pas dans la liste, faute de pouvoir les distinguer.
const HOSTING_NETWORKS: [u32; 32] = [
    16509, 14618, // Amazon
    15169, 396982, // Google
    8075,   // Microsoft
    31898,  // Oracle
    45102, 37963,  // Alibaba
    132203, // Tencent
    136907, // Huawei Cloud
    16276,  // OVH
    24940, 213230, // Hetzner
    12876,  // Scaleway
    8560,   // IONOS
    14061,  // DigitalOcean
    63949,  // Akamai Linode
    20473,  // Vultr
    51167,  // Contabo
    60781, 28753,  // Leaseweb
    9009,   // M247
    60068,  // Datacamp
    47583,  // Hostinger
    36352,  // ColoCrossing
    53667,  // FranTech
    62240,  // Clouvider
    49981,  // WorldStream
    202425, // IP Volume
    210644, // Aeza
    50673,  // Serverius
    44477,  // Stark Industries
];

/// Repère les visites venant d'un hébergeur à partir d'une base des opérateurs réseau.
pub struct HostingNetworks {
    reader: Option<Reader<Vec<u8>>>,
}

impl HostingNetworks {
    pub fn disabled() -> Self {
        Self { reader: None }
    }

    pub fn open(path: &str) -> laravel::Result<Self> {
        let reader = Reader::open_readfile(path)
            .map_err(|error| laravel::Error::msg(format!("Unable to open ASN database {path}: {error}")))?;

        Ok(Self { reader: Some(reader) })
    }

    /// Le nom de l'hébergeur d'où vient l'adresse, s'il en est un.
    pub fn provider(&self, ip: IpAddr) -> Option<String> {
        let result = self.reader.as_ref()?.lookup(ip).ok()?;
        let number = result
            .decode_path::<u32>(&path!["autonomous_system_number"])
            .ok()
            .flatten()?;
        if !HOSTING_NETWORKS.contains(&number) {
            return None;
        }
        let organization = result
            .decode_path::<&str>(&path!["autonomous_system_organization"])
            .ok()
            .flatten()
            .unwrap_or_default();

        Some(if organization.is_empty() {
            format!("AS{number}")
        } else {
            organization.to_owned()
        })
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

#[singleton]
async fn hosting_networks(settings: Section<Pulsamet>) -> laravel::Result<HostingNetworks> {
    match &settings.geoip_asn_database {
        Some(path) if !path.is_empty() => HostingNetworks::open(path),
        _ => Ok(HostingNetworks::disabled()),
    }
}
