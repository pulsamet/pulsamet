//! État public d'une intégration, partagé par les pages qui la montrent. Le token n'en fait jamais partie.

use laravel::time::Timestamp;
use pulsamet_cloudflare::{Availability, MetricAvailability};
use serde::Serialize;

use crate::cloudflare::connection::find;
use crate::models::{IntegrationStatus, SiteIntegration};
use crate::monitoring::now;

/// Sans synchronisation réussie depuis ce délai, l'intégration est « en retard ».
pub const LATE_AFTER_SECONDS: i64 = 30 * 60;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Coverage {
    /// Début de la période importée (rattrapage compris).
    pub from: Option<Timestamp>,
    /// Fin de la période importée.
    pub until: Option<Timestamp>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IntegrationState {
    /// Un token est enregistré. Faux après « Déconnecter » : les données restent consultables.
    pub connected: bool,
    pub status: IntegrationStatus,
    pub zone_id: String,
    pub zone_name: String,
    pub plan: Option<String>,
    /// Hostnames importés à la dernière synchronisation, ou à la connexion.
    pub hostnames: Vec<String>,
    pub ignored_hosts: Vec<String>,
    pub excluded_hosts: Vec<String>,
    /// Quatre derniers caractères du token.
    pub credential_hint: Option<String>,
    pub last_success_at: Option<Timestamp>,
    pub last_error: Option<String>,
    pub coverage: Coverage,
    /// Jours que Cloudflare permet de rattraper.
    pub history_days: Option<i64>,
    /// Une entrée par métrique : `requests`, `bytes`, `cache`, `status`, `country`, `action`.
    pub metrics: Vec<MetricAvailability>,
    pub connected_at: Timestamp,
}

/// État de l'intégration d'un site, `None` si elle n'a jamais été connectée.
pub async fn state(site_id: i64) -> laravel::Result<Option<IntegrationState>> {
    Ok(find(site_id).await?.map(|integration| describe(&integration)))
}

pub fn effective_status(integration: &SiteIntegration, now: Timestamp) -> IntegrationStatus {
    match integration.status {
        IntegrationStatus::Syncing | IntegrationStatus::Active => {
            let since = integration.last_success_at.unwrap_or(integration.connected_at);
            if now.as_second() - since.as_second() > LATE_AFTER_SECONDS {
                IntegrationStatus::Late
            } else {
                integration.status
            }
        }
        status => status,
    }
}

pub fn describe(integration: &SiteIntegration) -> IntegrationState {
    let datasets = &integration.datasets;
    let stamp = |seconds: i64| Timestamp::from_second(seconds).ok();
    let from = [datasets.http.backfilled_from, datasets.security.backfilled_from]
        .into_iter()
        .flatten()
        .min();
    let until = datasets.http.covered_until.or(datasets.security.covered_until);
    let mut metrics = integration
        .capabilities
        .as_ref()
        .map(|capabilities| capabilities.availability())
        .unwrap_or_default();
    for metric in &mut metrics {
        let refused = match metric.metric {
            "action" => datasets.security.unavailable.iter().any(|name| name == "security_raw"),
            name => {
                let node = if name == "bytes" { "requests" } else { name };
                datasets.http.unavailable.iter().any(|known| known == node)
            }
        };
        if refused {
            metric.availability = Availability::Unavailable;
        }
    }
    let last_error = [&datasets.http, &datasets.security]
        .into_iter()
        .find_map(|state| state.last_error.clone());

    IntegrationState {
        connected: integration.credentials.is_some(),
        status: effective_status(integration, now()),
        zone_id: integration.config.zone_id.clone(),
        zone_name: integration.config.zone_name.clone(),
        plan: integration.config.plan.clone(),
        hostnames: integration.config.hostnames.clone(),
        ignored_hosts: integration.config.ignored_hosts.clone(),
        excluded_hosts: integration.config.excluded_hosts.clone(),
        credential_hint: integration.credential_hint.clone(),
        last_success_at: integration.last_success_at,
        last_error,
        coverage: Coverage {
            from: from.and_then(stamp),
            until: until.and_then(stamp),
        },
        history_days: integration
            .capabilities
            .as_ref()
            .and_then(|capabilities| capabilities.history_seconds())
            .map(|seconds| seconds / 86_400),
        metrics,
        connected_at: integration.connected_at,
    }
}
