use std::net::SocketAddr;
use std::time::Instant;

use hickory_resolver::config::{NameServerConfig, ResolveHosts, ResolverConfig, ResolverOpts};
use hickory_resolver::net::{DnsError, NetError, runtime::TokioRuntimeProvider};
use hickory_resolver::proto::op::ResponseCode;
use hickory_resolver::proto::rr::{Name, RData, RecordType as WireType};
use hickory_resolver::{Resolver, TokioResolver};

use crate::ProbeOptions;
use crate::config::{DnsTarget, RecordType};
use crate::outcome::{CheckResult, ErrorCategory};

/// Interroge un enregistrement DNS et le compare à la valeur attendue.
///
/// Le résolveur explicite (`target.resolver`) doit être permis par la politique réseau, sinon la cible
/// est refusée : sans cela, un résolveur arbitraire contournerait les restrictions. Sans résolveur
/// explicite, la configuration du système est utilisée.
///
/// Aucun cache local n'est gardé (taille 0, fichier hosts ignoré, une seule tentative) : chaque
/// vérification envoie une vraie requête. Le résolveur amont, lui, peut répondre depuis son propre
/// cache : une modification récente peut donc n'apparaître qu'après l'expiration du TTL.
pub async fn check(target: &DnsTarget, options: &ProbeOptions) -> CheckResult {
    let resolver = match build_resolver(target.resolver, options) {
        Ok(resolver) => resolver,
        Err(failure) => return failure,
    };
    let name = match query_name(&target.name) {
        Ok(name) => name,
        Err(failure) => return failure,
    };

    let started = Instant::now();
    let lookup = tokio::time::timeout(options.timeout, resolver.lookup(name, wire_type(target.record_type))).await;
    let elapsed = started.elapsed();

    let records = match lookup {
        Err(_) => return CheckResult::failed(ErrorCategory::Timeout, "Délai dépassé pendant la requête DNS"),
        Ok(Err(error)) => return failure(&error),
        Ok(Ok(lookup)) => lookup
            .answers()
            .iter()
            .filter_map(|record| render(&record.data))
            .collect::<Vec<_>>(),
    };

    if records.is_empty() {
        return CheckResult::failed(ErrorCategory::DnsMismatch, "Aucun enregistrement");
    }

    let mut result = match &target.expected {
        Some(expected)
            if !records
                .iter()
                .any(|record| matches_expected(record, expected, target.record_type)) =>
        {
            CheckResult::failed(
                ErrorCategory::DnsMismatch,
                "Valeur attendue absente des enregistrements",
            )
        }
        _ => CheckResult::up(u32::try_from(elapsed.as_millis()).unwrap_or(u32::MAX)),
    };
    result.dns_records = records;

    result
}

fn build_resolver(explicit: Option<SocketAddr>, options: &ProbeOptions) -> Result<TokioResolver, CheckResult> {
    let mut builder = match explicit {
        Some(address) => {
            if !options.policy.permits(address.ip()) {
                return Err(CheckResult::failed(
                    ErrorCategory::ForbiddenTarget,
                    "Le résolveur DNS est une adresse non publique",
                ));
            }
            Resolver::builder_with_config(
                ResolverConfig::from_name_servers(vec![name_server(address)]),
                TokioRuntimeProvider::default(),
            )
        }
        None => TokioResolver::builder_tokio()
            .map_err(|_| CheckResult::failed(ErrorCategory::Dns, "Configuration DNS du système illisible"))?,
    };

    let resolver_options: &mut ResolverOpts = builder.options_mut();
    resolver_options.cache_size = 0;
    resolver_options.attempts = 1;
    resolver_options.timeout = options.timeout;
    resolver_options.use_hosts_file = ResolveHosts::Never;

    builder
        .build()
        .map_err(|_| CheckResult::failed(ErrorCategory::Internal, "Résolveur DNS impossible à construire"))
}

fn name_server(address: SocketAddr) -> NameServerConfig {
    let mut server = NameServerConfig::udp_and_tcp(address.ip());
    for connection in &mut server.connections {
        connection.port = address.port();
    }

    server
}

/// Nom absolu : les domaines de recherche du système ne doivent pas s'appliquer.
fn query_name(name: &str) -> Result<Name, CheckResult> {
    let mut name =
        Name::from_utf8(name.trim()).map_err(|_| CheckResult::failed(ErrorCategory::Dns, "Nom de domaine invalide"))?;
    name.set_fqdn(true);

    Ok(name)
}

fn wire_type(record_type: RecordType) -> WireType {
    match record_type {
        RecordType::A => WireType::A,
        RecordType::Aaaa => WireType::AAAA,
        RecordType::Cname => WireType::CNAME,
        RecordType::Mx => WireType::MX,
        RecordType::Txt => WireType::TXT,
        RecordType::Ns => WireType::NS,
    }
}

fn failure(error: &NetError) -> CheckResult {
    match error {
        NetError::Timeout => CheckResult::failed(ErrorCategory::Timeout, "Délai dépassé pendant la requête DNS"),
        NetError::Dns(DnsError::NoRecordsFound(none)) => match none.response_code {
            ResponseCode::NXDomain => CheckResult::failed(ErrorCategory::DnsNxDomain, "Domaine inexistant"),
            ResponseCode::NoError => CheckResult::failed(ErrorCategory::DnsMismatch, "Aucun enregistrement"),
            code => CheckResult::failed(ErrorCategory::Dns, format!("Réponse DNS négative ({code})")),
        },
        NetError::Dns(DnsError::ResponseCode(ResponseCode::ServFail)) => {
            CheckResult::failed(ErrorCategory::DnsServFail, "Le serveur DNS a répondu SERVFAIL")
        }
        NetError::Dns(DnsError::ResponseCode(code)) => {
            CheckResult::failed(ErrorCategory::Dns, format!("Réponse DNS en erreur ({code})"))
        }
        _ => CheckResult::failed(ErrorCategory::Dns, "Requête DNS impossible"),
    }
}

fn render(data: &RData) -> Option<String> {
    match data {
        RData::A(address) => Some(address.0.to_string()),
        RData::AAAA(address) => Some(address.0.to_string()),
        RData::CNAME(name) => Some(host(&name.0)),
        RData::NS(name) => Some(host(&name.0)),
        RData::MX(mx) => Some(format!("{} {}", mx.preference, host(&mx.exchange))),
        RData::TXT(txt) => Some(txt.txt_data.iter().map(|part| String::from_utf8_lossy(part)).collect()),
        _ => None,
    }
}

fn host(name: &Name) -> String {
    name.to_utf8().trim_end_matches('.').to_lowercase()
}

fn normalize(value: &str) -> String {
    value.trim().trim_end_matches('.').to_lowercase()
}

/// Pour un MX, la valeur attendue peut être l'échange seul (`mail.example.com`) ou la forme complète
/// (`10 mail.example.com`).
fn matches_expected(record: &str, expected: &str, record_type: RecordType) -> bool {
    let expected = normalize(expected);
    if normalize(record) == expected {
        return true;
    }

    record_type == RecordType::Mx
        && record
            .split_once(' ')
            .is_some_and(|(_, exchange)| normalize(exchange) == expected)
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use hickory_proto::op::{Message, MessageType, OpCode};
    use hickory_proto::rr::Record;
    use hickory_proto::rr::rdata::{A, MX, TXT};
    use tokio::net::UdpSocket;

    use super::*;
    use crate::outcome::Status;
    use crate::ssrf::NetworkPolicy;

    enum Behavior {
        Answer(Vec<RData>),
        Code(ResponseCode),
        Silent,
    }

    async fn fake_server(behavior: Behavior) -> SocketAddr {
        let socket = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let address = socket.local_addr().unwrap();

        tokio::spawn(async move {
            let mut buffer = [0u8; 512];
            while let Ok((length, client)) = socket.recv_from(&mut buffer).await {
                if matches!(behavior, Behavior::Silent) {
                    continue;
                }
                let query = Message::from_vec(&buffer[..length]).unwrap();
                let mut response = Message::response(query.metadata.id, OpCode::Query);
                response.metadata.message_type = MessageType::Response;
                response.metadata.recursion_available = true;
                for question in &query.queries {
                    response.add_query(question.clone());
                }
                match &behavior {
                    Behavior::Answer(records) => {
                        for data in records {
                            response.add_answer(Record::from_rdata(query.queries[0].name().clone(), 60, data.clone()));
                        }
                    }
                    Behavior::Code(code) => response.metadata.response_code = *code,
                    Behavior::Silent => {}
                }
                socket.send_to(&response.to_vec().unwrap(), client).await.unwrap();
            }
        });

        address
    }

    fn target(resolver: SocketAddr, record_type: RecordType, expected: Option<&str>) -> DnsTarget {
        DnsTarget {
            name: "app.example.test".into(),
            record_type,
            expected: expected.map(str::to_string),
            resolver: Some(resolver),
        }
    }

    fn options(timeout: Duration) -> ProbeOptions {
        ProbeOptions::new(timeout, NetworkPolicy::allowing(["127.0.0.0/8".parse().unwrap()]))
    }

    fn a_record(ip: &str) -> RData {
        RData::A(A(ip.parse().unwrap()))
    }

    #[tokio::test]
    async fn expected_value_is_found() {
        let server = fake_server(Behavior::Answer(vec![a_record("203.0.113.7"), a_record("203.0.113.8")])).await;

        let result = check(
            &target(server, RecordType::A, Some("203.0.113.8")),
            &options(Duration::from_secs(2)),
        )
        .await;

        assert_eq!(result.status, Status::Up);
        assert_eq!(result.dns_records, ["203.0.113.7", "203.0.113.8"]);
    }

    #[tokio::test]
    async fn missing_expected_value_is_a_mismatch() {
        let server = fake_server(Behavior::Answer(vec![a_record("203.0.113.7")])).await;

        let result = check(
            &target(server, RecordType::A, Some("198.51.100.1")),
            &options(Duration::from_secs(2)),
        )
        .await;

        assert_eq!(result.status, Status::Down);
        assert_eq!(result.error, Some(ErrorCategory::DnsMismatch));
        assert_eq!(result.dns_records, ["203.0.113.7"]);
    }

    #[tokio::test]
    async fn mx_accepts_exchange_alone_or_full_form() {
        let exchange = hickory_proto::rr::Name::from_ascii("Mail.Example.test.").unwrap();
        let server = fake_server(Behavior::Answer(vec![RData::MX(MX::new(10, exchange))])).await;

        for expected in ["mail.example.test", "10 MAIL.example.test."] {
            let result = check(
                &target(server, RecordType::Mx, Some(expected)),
                &options(Duration::from_secs(2)),
            )
            .await;
            assert_eq!(result.status, Status::Up, "{expected}");
        }
        assert_eq!(
            check(&target(server, RecordType::Mx, None), &options(Duration::from_secs(2)))
                .await
                .dns_records,
            ["10 mail.example.test"]
        );
    }

    #[tokio::test]
    async fn txt_strings_are_concatenated() {
        let server = fake_server(Behavior::Answer(vec![RData::TXT(
            TXT::try_new(["v=spf1 ".as_bytes(), "-all".as_bytes()].into_iter()).unwrap(),
        )]))
        .await;

        let result = check(
            &target(server, RecordType::Txt, Some("v=SPF1 -all")),
            &options(Duration::from_secs(2)),
        )
        .await;

        assert_eq!(result.status, Status::Up);
    }

    #[tokio::test]
    async fn nxdomain_is_reported() {
        let server = fake_server(Behavior::Code(ResponseCode::NXDomain)).await;

        let result = check(&target(server, RecordType::A, None), &options(Duration::from_secs(2))).await;

        assert_eq!(result.error, Some(ErrorCategory::DnsNxDomain));
    }

    #[tokio::test]
    async fn servfail_is_reported() {
        let server = fake_server(Behavior::Code(ResponseCode::ServFail)).await;

        let result = check(&target(server, RecordType::A, None), &options(Duration::from_secs(2))).await;

        assert_eq!(result.error, Some(ErrorCategory::DnsServFail));
    }

    #[tokio::test]
    async fn empty_noerror_answer_is_a_mismatch() {
        let server = fake_server(Behavior::Answer(vec![])).await;

        let result = check(&target(server, RecordType::A, None), &options(Duration::from_secs(2))).await;

        assert_eq!(result.error, Some(ErrorCategory::DnsMismatch));
    }

    #[tokio::test]
    async fn silent_server_times_out() {
        let server = fake_server(Behavior::Silent).await;

        let result = check(
            &target(server, RecordType::A, None),
            &options(Duration::from_millis(300)),
        )
        .await;

        assert_eq!(result.error, Some(ErrorCategory::Timeout));
    }

    #[tokio::test]
    async fn private_resolver_is_forbidden_by_default() {
        let options = ProbeOptions::new(Duration::from_secs(2), NetworkPolicy::default());

        let result = check(&target("10.0.0.53:53".parse().unwrap(), RecordType::A, None), &options).await;

        assert_eq!(result.error, Some(ErrorCategory::ForbiddenTarget));
    }
}
