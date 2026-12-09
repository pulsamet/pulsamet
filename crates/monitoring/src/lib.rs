pub mod assertions;
pub mod config;
pub mod dns;
pub mod headers;
pub mod http;
pub mod icmp;
pub mod impact;
pub mod outcome;
pub mod rdap;
pub mod ssrf;
pub mod stats;
pub mod store;
pub mod tcp;
mod tls;

pub use config::{
    AssertionOperator, Auth, ContentMatch, ContentMode, DnsTarget, HttpTarget, JsonAssertion, Method, ProbeOptions,
    RecordType, Target,
};
pub use outcome::{CheckResult, EXPIRED_CERTIFICATE, ErrorCategory, Status};
pub use reqwest;
pub use ssrf::NetworkPolicy;

/// Lance une tentative avec l'adaptateur du protocole visé.
pub async fn check(target: &Target, options: &ProbeOptions) -> CheckResult {
    match target {
        Target::Http(http) => http::check(http, options).await,
        Target::Tcp { host, port } => tcp::check(host, *port, options).await,
        Target::Icmp { host } => icmp::check(host, options).await,
        Target::Dns(dns) => dns::check(dns, options).await,
    }
}
