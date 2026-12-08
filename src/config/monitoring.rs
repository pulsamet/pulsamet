use ipnet::IpNet;
use laravel::config::Section;
use pulsamet_monitoring::NetworkPolicy;

#[derive(Debug, Clone, Section)]
pub struct Monitoring {
    /// Réseaux privés que les sondes peuvent joindre, séparés par des virgules (ex. `10.0.0.0/8`).
    /// Aucune cible privée n'est permise par défaut.
    #[env("PULSAMET_MONITOR_ALLOWED_NETWORKS", default = "")]
    pub allowed_networks: String,

    /// Ports permis pour les moniteurs TCP et HTTP, séparés par des virgules ; vide = tous.
    #[env("PULSAMET_MONITOR_ALLOWED_PORTS", default = "")]
    pub allowed_ports: String,

    /// Résolveur DNS personnalisé permis par moniteur.
    #[env("PULSAMET_MONITOR_CUSTOM_RESOLVERS", default = false)]
    pub custom_resolvers: bool,

    /// Vérifications simultanées au plus dans un worker.
    #[env("PULSAMET_MONITOR_CONCURRENCY", default = 50)]
    pub concurrency: usize,

    /// Conservation de l'historique des vérifications en jours, 0 = illimitée.
    #[env("PULSAMET_MONITOR_RETENTION_DAYS", default = 90)]
    pub retention_days: u32,

    /// Identifiant de la sonde enregistré avec chaque résultat.
    #[env("PULSAMET_MONITOR_PROBE_ID", default = "local")]
    pub probe_id: String,
}

impl Monitoring {
    pub fn network_policy(&self) -> NetworkPolicy {
        NetworkPolicy {
            allowed_networks: list(&self.allowed_networks)
                .filter_map(parse_network)
                .collect(),
            allowed_ports: list(&self.allowed_ports).filter_map(|port| port.parse().ok()).collect(),
        }
    }
}

fn list(value: &str) -> impl Iterator<Item = &str> {
    value.split(',').map(str::trim).filter(|item| !item.is_empty())
}

fn parse_network(value: &str) -> Option<IpNet> {
    value
        .parse()
        .ok()
        .or_else(|| value.parse::<std::net::IpAddr>().ok().map(IpNet::from))
}
