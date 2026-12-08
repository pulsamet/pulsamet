use std::io;
use std::net::SocketAddr;
use std::time::{Duration, Instant};

use tokio::net::TcpStream;

use crate::ProbeOptions;
use crate::outcome::{CheckResult, ErrorCategory};

/// Ouvre puis ferme une connexion TCP, sans envoyer de données.
///
/// Les adresses validées par la politique réseau sont utilisées telles quelles : le nom n'est jamais
/// résolu une seconde fois. Le délai total couvre la résolution et les tentatives de connexion.
pub async fn check(host: &str, port: u16, options: &ProbeOptions) -> CheckResult {
    let started = Instant::now();
    let addresses = match options.policy.resolve(host, port, options.timeout).await {
        Ok(addresses) => addresses,
        Err(refused) => return refused,
    };

    let Some(remaining) = options.timeout.checked_sub(started.elapsed()) else {
        return timed_out();
    };

    match tokio::time::timeout(remaining, connect_any(&addresses)).await {
        Err(_) => timed_out(),
        Ok(Ok(latency)) => CheckResult::up(millis(latency)),
        Ok(Err(error)) => failure(&error),
    }
}

/// Essaie chaque adresse dans l'ordre et garde la dernière erreur si aucune ne répond.
async fn connect_any(addresses: &[SocketAddr]) -> io::Result<Duration> {
    let mut last_error = io::Error::from(io::ErrorKind::AddrNotAvailable);

    for address in addresses {
        let started = Instant::now();
        match TcpStream::connect(address).await {
            Ok(_) => return Ok(started.elapsed()),
            Err(error) => last_error = error,
        }
    }

    Err(last_error)
}

fn failure(error: &io::Error) -> CheckResult {
    match error.kind() {
        io::ErrorKind::ConnectionRefused => CheckResult::failed(ErrorCategory::ConnectionRefused, "Connexion refusée"),
        io::ErrorKind::TimedOut => timed_out(),
        _ => CheckResult::failed(ErrorCategory::Connection, "Connexion impossible"),
    }
}

fn timed_out() -> CheckResult {
    CheckResult::failed(ErrorCategory::Timeout, "Délai de connexion dépassé")
}

fn millis(duration: Duration) -> u32 {
    u32::try_from(duration.as_millis()).unwrap_or(u32::MAX)
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use tokio::net::TcpListener;

    use super::*;
    use crate::outcome::Status;
    use crate::ssrf::NetworkPolicy;

    fn options(timeout: Duration, network: &str) -> ProbeOptions {
        ProbeOptions::new(timeout, NetworkPolicy::allowing([network.parse().unwrap()]))
    }

    #[tokio::test]
    async fn open_port_is_up() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();

        let result = check("127.0.0.1", port, &options(Duration::from_secs(2), "127.0.0.0/8")).await;

        assert_eq!(result.status, Status::Up);
        assert!(result.latency_ms.is_some());
    }

    #[tokio::test]
    async fn closed_port_is_refused() {
        let port = {
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            listener.local_addr().unwrap().port()
        };

        let result = check("127.0.0.1", port, &options(Duration::from_secs(2), "127.0.0.0/8")).await;

        assert_eq!(result.status, Status::Down);
        assert_eq!(result.error, Some(ErrorCategory::ConnectionRefused));
    }

    #[tokio::test]
    async fn unroutable_target_times_out() {
        let result = check("192.0.2.1", 80, &options(Duration::from_millis(300), "192.0.2.0/24")).await;

        assert_eq!(result.status, Status::Down);
        assert!(
            matches!(result.error, Some(ErrorCategory::Timeout | ErrorCategory::Connection)),
            "{result:?}"
        );
    }

    #[tokio::test]
    async fn private_target_is_forbidden_by_default() {
        let options = ProbeOptions::new(Duration::from_secs(2), NetworkPolicy::default());

        let result = check("127.0.0.1", 80, &options).await;

        assert_eq!(result.error, Some(ErrorCategory::ForbiddenTarget));
    }
}
