use std::net::IpAddr;

use ipnet::IpNet;
use laravel::config::Section;

#[derive(Debug, Clone, Section)]
pub struct Pulsamet {
    #[env("PULSAMET_REGISTRATION", default = false)]
    pub registration: bool,

    /// Retention in days, 0 keeps the data forever.
    #[env("PULSAMET_RETENTION_DAYS", default = 90)]
    pub retention_days: u32,

    #[env("CLICKHOUSE_URL", default = "http://127.0.0.1:8123")]
    pub clickhouse_url: String,

    #[env("CLICKHOUSE_USER", default = "default")]
    pub clickhouse_user: String,

    #[env("CLICKHOUSE_PASSWORD", default = "")]
    pub clickhouse_password: String,

    #[env("CLICKHOUSE_DATABASE", default = "pulsamet")]
    pub clickhouse_database: String,

    /// Interroge GitHub une fois par jour pour annoncer les nouvelles versions aux administrateurs.
    #[env("PULSAMET_UPDATE_CHECK", default = true)]
    pub update_check: bool,

    /// Dossier des sauvegardes, `storage/app/backups` par défaut.
    #[env("PULSAMET_BACKUP_PATH")]
    pub backup_path: Option<String>,

    #[env("DATABASE_URL", default = "")]
    pub database_url: String,

    #[env("GEOIP_DATABASE")]
    pub geoip_database: Option<String>,

    /// Base `.mmdb` des opérateurs réseau (DB-IP ASN Lite ou MaxMind GeoLite2 ASN).
    #[env("GEOIP_ASN_DATABASE")]
    pub geoip_asn_database: Option<String>,

    /// Comma-separated addresses or networks of the reverse proxies allowed to report the client IP.
    #[env("TRUSTED_PROXIES", default = "")]
    pub trusted_proxies: String,
}

impl Pulsamet {
    pub fn trusted_proxies(&self) -> Vec<&str> {
        self.trusted_proxies
            .split(',')
            .map(str::trim)
            .filter(|proxy| !proxy.is_empty())
            .collect()
    }

    /// Whether a direct peer is one of the reverse proxies listed in `TRUSTED_PROXIES`.
    pub fn trusts_proxy(&self, peer: IpAddr) -> bool {
        self.trusted_proxies().into_iter().any(|proxy| {
            proxy == "*"
                || proxy.parse::<IpNet>().is_ok_and(|network| network.contains(&peer))
                || proxy.parse::<IpAddr>().is_ok_and(|address| address == peer)
        })
    }
}
