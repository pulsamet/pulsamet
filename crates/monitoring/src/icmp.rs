use std::io;
use std::net::{IpAddr, SocketAddr};
use std::time::{Duration, Instant};

use socket2::{Domain, Protocol, SockAddr, Socket, Type};
use tokio::net::UdpSocket;

use crate::ProbeOptions;
use crate::outcome::{CheckResult, ErrorCategory};
use crate::ssrf::NetworkPolicy;

const ECHO_REQUEST_V4: u8 = 8;
const ECHO_REPLY_V4: u8 = 0;
const UNREACHABLE_V4: u8 = 3;
const ECHO_REQUEST_V6: u8 = 128;
const ECHO_REPLY_V6: u8 = 129;
const UNREACHABLE_V6: u8 = 1;

const HEADER_LEN: usize = 8;

/// Envoie une requête Echo ICMP (IPv4 ou IPv6) et attend la réponse correspondante, sans commande shell.
///
/// La cible passe par la politique réseau avec un port fictif (7) : seul le contrôle des adresses
/// compte ici, la liste de ports autorisés (propre à TCP/HTTP) est donc ignorée.
///
/// Le socket est d'abord ouvert en mode datagramme non privilégié (Linux : `net.ipv4.ping_group_range`
/// doit inclure le groupe du processus, en Docker via `sysctls`), puis en mode RAW si `CAP_NET_RAW`
/// est disponible (`cap_add: NET_RAW`). Sans aucun des deux le résultat est `Unknown` /
/// `ProbeUnavailable`. Sous Linux le noyau réécrit l'identifiant en mode datagramme, et sous macOS la
/// réponse IPv4 inclut l'en-tête IP : la correspondance se fait donc sur la séquence et une charge
/// utile aléatoire, après avoir retiré l'en-tête IP s'il est présent.
pub async fn check(host: &str, options: &ProbeOptions) -> CheckResult {
    let started = Instant::now();
    let policy = NetworkPolicy {
        allowed_ports: Vec::new(),
        ..options.policy.clone()
    };
    let address = match policy.resolve(host, 7, options.timeout).await {
        Ok(addresses) => addresses[0].ip(),
        Err(refused) => return refused,
    };

    let socket = match open_socket(address) {
        Ok(socket) => socket,
        Err(error) => return socket_unavailable(&error),
    };
    let Some(remaining) = options.timeout.checked_sub(started.elapsed()) else {
        return timed_out();
    };

    match tokio::time::timeout(remaining, ping(&socket, address)).await {
        Err(_) => timed_out(),
        Ok(result) => result,
    }
}

fn open_socket(address: IpAddr) -> io::Result<UdpSocket> {
    let (domain, protocol) = match address {
        IpAddr::V4(_) => (Domain::IPV4, Protocol::ICMPV4),
        IpAddr::V6(_) => (Domain::IPV6, Protocol::ICMPV6),
    };

    let socket = Socket::new(domain, Type::DGRAM, Some(protocol))
        .or_else(|dgram_error| Socket::new(domain, Type::RAW, Some(protocol)).map_err(|_| dgram_error))?;
    socket.set_nonblocking(true)?;
    socket.connect(&SockAddr::from(SocketAddr::new(address, 0)))?;

    UdpSocket::from_std(std::net::UdpSocket::from(socket))
}

/// Les erreurs d'ouverture du socket ne disent rien de la cible : le résultat reste inconnu.
fn socket_unavailable(error: &io::Error) -> CheckResult {
    let detail = if error.kind() == io::ErrorKind::PermissionDenied {
        "Socket ICMP refusé : autoriser le groupe du processus dans net.ipv4.ping_group_range ou accorder CAP_NET_RAW"
            .to_string()
    } else {
        format!("Socket ICMP indisponible ({:?})", error.kind())
    };

    CheckResult::failed(ErrorCategory::ProbeUnavailable, detail)
}

async fn ping(socket: &UdpSocket, address: IpAddr) -> CheckResult {
    let request = EchoRequest::new(address.is_ipv6());
    let started = Instant::now();

    if let Err(error) = socket.send(&request.packet).await {
        return unreachable_or_connection(&error);
    }

    let mut buffer = [0u8; 1500];
    loop {
        let length = match socket.recv(&mut buffer).await {
            Ok(length) => length,
            Err(error) => return unreachable_or_connection(&error),
        };

        match request.classify(&buffer[..length]) {
            Some(Reply::Echo) => return CheckResult::up(millis(started.elapsed())),
            Some(Reply::Unreachable) => {
                return CheckResult::failed(ErrorCategory::IcmpUnreachable, "Destination injoignable");
            }
            None => {}
        }
    }
}

fn unreachable_or_connection(error: &io::Error) -> CheckResult {
    match error.kind() {
        io::ErrorKind::HostUnreachable | io::ErrorKind::NetworkUnreachable => {
            CheckResult::failed(ErrorCategory::IcmpUnreachable, "Destination injoignable")
        }
        _ => CheckResult::failed(ErrorCategory::Connection, "Échange ICMP impossible"),
    }
}

fn timed_out() -> CheckResult {
    CheckResult::failed(ErrorCategory::Timeout, "Aucune réponse ICMP")
}

fn millis(duration: Duration) -> u32 {
    u32::try_from(duration.as_millis()).unwrap_or(u32::MAX)
}

#[derive(Debug, PartialEq, Eq)]
enum Reply {
    Echo,
    Unreachable,
}

struct EchoRequest {
    packet: Vec<u8>,
    sequence: u16,
    ipv6: bool,
}

impl EchoRequest {
    fn new(ipv6: bool) -> Self {
        let random = *uuid::Uuid::new_v4().as_bytes();
        let identifier = [random[0], random[1]];
        let sequence = u16::from_be_bytes([random[2], random[3]]);
        let token = &random[4..];

        let mut packet = vec![if ipv6 { ECHO_REQUEST_V6 } else { ECHO_REQUEST_V4 }, 0, 0, 0];
        packet.extend_from_slice(&identifier);
        packet.extend_from_slice(&sequence.to_be_bytes());
        packet.extend_from_slice(token);
        if !ipv6 {
            let checksum = checksum(&packet);
            packet[2..4].copy_from_slice(&checksum.to_be_bytes());
        }

        Self { packet, sequence, ipv6 }
    }

    fn payload(&self) -> &[u8] {
        &self.packet[HEADER_LEN..]
    }

    /// `None` pour tout paquet qui ne répond pas à cette requête (autre séquence, autre charge, autre type).
    fn classify(&self, received: &[u8]) -> Option<Reply> {
        let message = if self.ipv6 {
            received
        } else {
            strip_ipv4_header(received)
        };
        let kind = *message.first()?;
        let (reply, unreachable) = if self.ipv6 {
            (ECHO_REPLY_V6, UNREACHABLE_V6)
        } else {
            (ECHO_REPLY_V4, UNREACHABLE_V4)
        };

        if kind == reply {
            let matches =
                message.get(6..8)? == self.sequence.to_be_bytes() && message.get(HEADER_LEN..)? == self.payload();
            return matches.then_some(Reply::Echo);
        }
        if kind == unreachable {
            return (self.embedded_sequence(message)? == self.sequence).then_some(Reply::Unreachable);
        }

        None
    }

    /// Séquence de la requête d'origine, citée dans le corps d'un message d'erreur.
    fn embedded_sequence(&self, message: &[u8]) -> Option<u16> {
        let quoted = message.get(HEADER_LEN..)?;
        let inner = if self.ipv6 {
            quoted.get(40..)?
        } else {
            strip_ipv4_header(quoted)
        };

        Some(u16::from_be_bytes([*inner.get(6)?, *inner.get(7)?]))
    }
}

/// macOS (et le mode RAW) livrent l'en-tête IP devant le message ICMPv4 ; un message ICMP ne peut pas
/// commencer par la version 4 dans son premier octet (types 0, 3, 8, 11...).
fn strip_ipv4_header(packet: &[u8]) -> &[u8] {
    match packet.first() {
        Some(first) if first >> 4 == 4 => {
            let header_len = usize::from(first & 0x0f) * 4;
            packet.get(header_len..).unwrap_or(&[])
        }
        _ => packet,
    }
}

fn checksum(data: &[u8]) -> u16 {
    let mut sum: u32 = data
        .chunks(2)
        .map(|pair| u32::from(u16::from_be_bytes([pair[0], *pair.get(1).unwrap_or(&0)])))
        .sum();

    while sum > 0xffff {
        sum = (sum & 0xffff) + (sum >> 16);
    }

    !(sum as u16)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::outcome::Status;

    fn options(timeout: Duration, network: &str) -> ProbeOptions {
        ProbeOptions::new(timeout, NetworkPolicy::allowing([network.parse().unwrap()]))
    }

    fn reply_to(request: &EchoRequest, kind: u8) -> Vec<u8> {
        let mut reply = request.packet.clone();
        reply[0] = kind;
        reply
    }

    #[test]
    fn checksum_of_a_valid_packet_is_zero() {
        let request = EchoRequest::new(false);

        assert_eq!(checksum(&request.packet), 0);
    }

    #[test]
    fn matching_echo_reply_is_recognised_with_or_without_ip_header() {
        let request = EchoRequest::new(false);
        let reply = reply_to(&request, ECHO_REPLY_V4);
        let mut with_header = vec![0x45, 0, 0, 0, 0, 0, 0, 0, 64, 1, 0, 0, 127, 0, 0, 1, 127, 0, 0, 1];
        with_header.extend_from_slice(&reply);

        assert_eq!(request.classify(&reply), Some(Reply::Echo));
        assert_eq!(request.classify(&with_header), Some(Reply::Echo));
    }

    #[test]
    fn foreign_replies_are_ignored() {
        let request = EchoRequest::new(true);
        let mut other_payload = reply_to(&request, ECHO_REPLY_V6);
        *other_payload.last_mut().unwrap() ^= 0xff;
        let mut other_sequence = reply_to(&request, ECHO_REPLY_V6);
        other_sequence[7] ^= 0xff;

        assert_eq!(request.classify(&other_payload), None);
        assert_eq!(request.classify(&other_sequence), None);
        assert_eq!(request.classify(&request.packet), None);
    }

    #[test]
    fn unreachable_must_quote_our_request() {
        let request = EchoRequest::new(false);
        let mut quoted = vec![0x45, 0, 0, 0, 0, 0, 0, 0, 64, 1, 0, 0, 10, 0, 0, 1, 10, 0, 0, 2];
        quoted.extend_from_slice(&request.packet[..HEADER_LEN]);
        let mut unreachable = vec![UNREACHABLE_V4, 1, 0, 0, 0, 0, 0, 0];
        unreachable.extend_from_slice(&quoted);

        assert_eq!(request.classify(&unreachable), Some(Reply::Unreachable));

        let other = EchoRequest::new(false);
        assert_eq!(other.classify(&unreachable), None);
    }

    #[test]
    fn missing_permission_makes_the_probe_unavailable() {
        let result = socket_unavailable(&io::Error::from(io::ErrorKind::PermissionDenied));

        assert_eq!(result.status, Status::Unknown);
        assert_eq!(result.error, Some(ErrorCategory::ProbeUnavailable));
        assert!(result.detail.unwrap().contains("ping_group_range"));
    }

    #[tokio::test]
    async fn loopback_answers_or_probe_is_unavailable() {
        let result = check("127.0.0.1", &options(Duration::from_secs(2), "127.0.0.0/8")).await;

        match result.status {
            Status::Up => assert!(result.latency_ms.is_some()),
            _ => assert_eq!(result.error, Some(ErrorCategory::ProbeUnavailable), "{result:?}"),
        }
    }

    #[tokio::test]
    async fn silent_target_times_out() {
        let result = check("192.0.2.1", &options(Duration::from_millis(300), "192.0.2.0/24")).await;

        assert!(
            matches!(
                result.error,
                Some(ErrorCategory::Timeout | ErrorCategory::IcmpUnreachable | ErrorCategory::ProbeUnavailable)
            ),
            "{result:?}"
        );
    }

    #[tokio::test]
    async fn private_target_is_forbidden_by_default() {
        let options = ProbeOptions::new(Duration::from_secs(2), NetworkPolicy::default());

        let result = check("127.0.0.1", &options).await;

        assert_eq!(result.error, Some(ErrorCategory::ForbiddenTarget));
    }
}
