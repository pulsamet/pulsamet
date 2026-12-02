use std::net::IpAddr;

use laravel::config::Section;
use laravel::container::singleton;
use maxminddb::{Reader, path};

use crate::config::pulsamet::Pulsamet;

/// Resolves a visitor's country from a local MaxMind database, when the administrator configured one.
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

#[singleton]
async fn geoip(settings: Section<Pulsamet>) -> laravel::Result<GeoIp> {
    match &settings.geoip_database {
        Some(path) if !path.is_empty() => GeoIp::open(path),
        _ => Ok(GeoIp::disabled()),
    }
}
