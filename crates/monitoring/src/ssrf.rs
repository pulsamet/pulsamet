use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::time::Duration;

use ipnet::IpNet;

use crate::outcome::{CheckResult, ErrorCategory};

/// Destinations qu'une sonde a le droit de contacter.
///
/// Par défaut, seules les adresses publiques sont permises. L'administrateur d'une instance
/// Community peut autoriser explicitement des réseaux privés.
#[derive(Debug, Clone, Default)]
pub struct NetworkPolicy {
    pub allowed_networks: Vec<IpNet>,
    /// Ports TCP/HTTP permis ; vide = tous.
    pub allowed_ports: Vec<u16>,
}

impl NetworkPolicy {
    pub fn allowing(networks: impl IntoIterator<Item = IpNet>) -> Self {
        Self {
            allowed_networks: networks.into_iter().collect(),
            allowed_ports: Vec::new(),
        }
    }

    pub fn permits(&self, ip: IpAddr) -> bool {
        let ip = canonical(ip);

        is_public(ip) || self.allowed_networks.iter().any(|network| network.contains(&ip))
    }

    pub fn permits_port(&self, port: u16) -> bool {
        port != 0 && (self.allowed_ports.is_empty() || self.allowed_ports.contains(&port))
    }

    /// Résout `host` et refuse la cible si l'une de ses adresses est interdite : un nom qui pointe
    /// à la fois vers une adresse publique et une adresse privée est refusé entièrement.
    pub async fn resolve(&self, host: &str, port: u16, timeout: Duration) -> Result<Vec<SocketAddr>, CheckResult> {
        if !self.permits_port(port) {
            return Err(CheckResult::failed(
                ErrorCategory::ForbiddenTarget,
                format!("Port {port} non autorisé"),
            ));
        }

        let host = host.trim_start_matches('[').trim_end_matches(']');
        let addresses: Vec<SocketAddr> = match host.parse::<IpAddr>() {
            Ok(ip) => vec![SocketAddr::new(ip, port)],
            Err(_) => match tokio::time::timeout(timeout, tokio::net::lookup_host((host, port))).await {
                Err(_) => {
                    return Err(CheckResult::failed(
                        ErrorCategory::Timeout,
                        "Délai dépassé pendant la résolution DNS",
                    ));
                }
                Ok(Err(_)) => return Err(CheckResult::failed(ErrorCategory::Dns, "Résolution DNS impossible")),
                Ok(Ok(found)) => found.collect(),
            },
        };

        if addresses.is_empty() {
            return Err(CheckResult::failed(ErrorCategory::Dns, "Aucune adresse trouvée"));
        }
        if addresses.iter().any(|address| !self.permits(address.ip())) {
            return Err(CheckResult::failed(
                ErrorCategory::ForbiddenTarget,
                "La cible résout vers une adresse non publique",
            ));
        }

        Ok(addresses)
    }
}

fn canonical(ip: IpAddr) -> IpAddr {
    match ip {
        IpAddr::V6(v6) => v6.to_ipv4_mapped().map_or(ip, IpAddr::V4),
        IpAddr::V4(_) => ip,
    }
}

pub fn is_public(ip: IpAddr) -> bool {
    match canonical(ip) {
        IpAddr::V4(v4) => is_public_v4(v4),
        IpAddr::V6(v6) => is_public_v6(v6),
    }
}

fn is_public_v4(ip: Ipv4Addr) -> bool {
    let [a, b, c, _] = ip.octets();

    !(ip.is_unspecified()
        || ip.is_loopback()
        || ip.is_private()
        || ip.is_link_local()
        || ip.is_broadcast()
        || ip.is_documentation()
        || ip.is_multicast()
        || a == 0
        // Partage d'adresses des opérateurs (CGNAT).
        || (a == 100 && (64..=127).contains(&b))
        // Affectations IETF, dont les plages de NAT64 locales.
        || (a == 192 && b == 0 && c == 0)
        // Tests de performance.
        || (a == 198 && (b == 18 || b == 19))
        // Réservé, dont 255.255.255.255.
        || a >= 240)
}

fn is_public_v6(ip: Ipv6Addr) -> bool {
    let segments = ip.segments();

    !(ip.is_unspecified()
        || ip.is_loopback()
        || ip.is_multicast()
        // Adresses uniques locales fc00::/7.
        || (segments[0] & 0xfe00) == 0xfc00
        // Lien local fe80::/10.
        || (segments[0] & 0xffc0) == 0xfe80
        // Documentation 2001:db8::/32.
        || (segments[0] == 0x2001 && segments[1] == 0x0db8)
        // NAT64 64:ff9b::/96 et 64:ff9b:1::/48 : ils traduisent vers n'importe quelle IPv4.
        || (segments[0] == 0x0064 && segments[1] == 0xff9b)
        // IPv4 compatible (obsolète) ::/96.
        || segments[..6].iter().all(|segment| *segment == 0)
        // 6to4 2002::/16 et Teredo 2001::/32 embarquent une IPv4 arbitraire.
        || segments[0] == 0x2002
        || (segments[0] == 0x2001 && segments[1] == 0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn non_public_addresses_are_refused() {
        for ip in [
            "127.0.0.1",
            "10.1.2.3",
            "172.16.0.1",
            "192.168.1.1",
            "169.254.169.254",
            "100.64.0.1",
            "0.0.0.0",
            "::1",
            "fd00::1",
            "fe80::1",
            "::ffff:127.0.0.1",
            "64:ff9b::7f00:1",
            "2002:7f00:1::",
        ] {
            assert!(!is_public(ip.parse().unwrap()), "{ip} should be refused");
        }

        for ip in ["93.184.216.34", "1.1.1.1", "2606:4700:4700::1111"] {
            assert!(is_public(ip.parse().unwrap()), "{ip} should be allowed");
        }
    }

    #[test]
    fn allowed_networks_open_private_ranges() {
        let policy = NetworkPolicy::allowing(["10.0.0.0/8".parse().unwrap()]);

        assert!(policy.permits("10.2.3.4".parse().unwrap()));
        assert!(!policy.permits("192.168.0.1".parse().unwrap()));
    }

    #[tokio::test]
    async fn names_resolving_to_loopback_are_refused() {
        let refused = NetworkPolicy::default()
            .resolve("localhost", 80, Duration::from_secs(2))
            .await
            .unwrap_err();

        assert_eq!(refused.error, Some(ErrorCategory::ForbiddenTarget));
    }
}
