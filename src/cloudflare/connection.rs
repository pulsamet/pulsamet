//! Test, connexion, remplacement du token et déconnexion.

use laravel::db::Json;
use laravel::model::{create, update};
use laravel::time::Timestamp;
use laravel::validation::InvalidInput;
use pulsamet_cloudflare::{Capabilities, Failure, HostScope, MetricAvailability, SecurityMode, settings_request};
use pulsamet_monitoring::rdap::registered_domain;
use serde::Serialize;

use crate::cloudflare::api::{self, Zone};
use crate::models::{
    CLOUDFLARE, IntegrationConfig, IntegrationDatasets, IntegrationStatus, Site, SiteIntegration, User,
};
use crate::monitoring::now;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ZoneReport {
    pub id: String,
    pub name: String,
    pub plan: Option<String>,
}

/// Ce que le test a lu, montré à l'utilisateur avant d'enregistrer quoi que ce soit.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CheckReport {
    pub zone: ZoneReport,
    pub covered_hosts: Vec<String>,
    pub ignored_hosts: Vec<String>,
    /// Hostnames d'autres sites Pulsamet que le filtre importe aussi (joker sur une zone partagée).
    pub overlapping_hosts: Vec<String>,
    pub metrics: Vec<MetricAvailability>,
    pub history_days: Option<i64>,
    #[serde(skip)]
    pub capabilities: Capabilities,
}

#[derive(Debug)]
pub enum CheckError {
    /// `401` ou `403` : token invalide, révoqué ou sans permission.
    Rejected,
    ZoneNotFound {
        by_id: bool,
    },
    NoHost {
        zone: String,
    },
    NoStatistics,
    Unavailable(String),
    Internal(laravel::Error),
}

impl From<laravel::Error> for CheckError {
    fn from(error: laravel::Error) -> Self {
        Self::Internal(error)
    }
}

impl From<Failure> for CheckError {
    fn from(failure: Failure) -> Self {
        match failure {
            Failure::Unauthorized => Self::Rejected,
            other => Self::Unavailable(other.message()),
        }
    }
}

impl CheckError {
    /// Erreur de validation affichée sous le champ concerné, ou l'erreur interne telle quelle.
    pub fn into_error(self) -> laravel::Error {
        let (field, message) = match self {
            Self::Internal(error) => return error,
            Self::Rejected => (
                "token",
                "Cloudflare refuse ce token. Vérifiez qu'il est valide et qu'il a les permissions en lecture sur la zone."
                    .to_owned(),
            ),
            Self::ZoneNotFound { by_id: false } => (
                "zone_id",
                "Zone introuvable avec ce token. Indiquez son identifiant (Zone ID), visible dans la vue d'ensemble de la zone."
                    .to_owned(),
            ),
            Self::ZoneNotFound { by_id: true } => (
                "zone_id",
                "Cette zone n'existe pas ou le token n'y a pas accès.".to_owned(),
            ),
            Self::NoHost { zone } => (
                "token",
                format!("Aucun domaine de ce site n'appartient à la zone {zone}. Connexion refusée."),
            ),
            Self::NoStatistics => (
                "token",
                "Cette zone ne donne accès à aucune statistique. Ajoutez la permission Analytics en lecture au token."
                    .to_owned(),
            ),
            Self::Unavailable(message) => ("token", message),
        };
        let mut errors = InvalidInput::new();
        errors.add(field, message);

        errors.into()
    }
}

pub struct Candidate<'a> {
    pub token: &'a str,
    pub zone_id: Option<&'a str>,
    pub excluded_hosts: &'a [String],
}

/// Lit la zone et ses capacités sans rien enregistrer.
pub async fn check(site: &Site, candidate: &Candidate<'_>) -> Result<CheckReport, CheckError> {
    let zone = find_zone(site, candidate).await?;
    let domains = site.allowed_hosts().await?;
    let scope = HostScope::new(&zone.name, &domains, candidate.excluded_hosts);
    if scope.is_empty() {
        return Err(CheckError::NoHost { zone: zone.name });
    }

    let body = api::graphql(candidate.token, &settings_request(&zone.id)).await?;
    if body["errors"]
        .as_array()
        .into_iter()
        .flatten()
        .any(|error| pulsamet_cloudflare::error::classify_graphql_error(error) == Failure::Unauthorized)
    {
        return Err(CheckError::Rejected);
    }
    let capabilities = Capabilities::parse(&body["data"]);
    if capabilities.http().is_none() && capabilities.security() == SecurityMode::Unavailable {
        return Err(CheckError::NoStatistics);
    }

    Ok(CheckReport {
        overlapping_hosts: overlapping_hosts(site, &scope).await?,
        covered_hosts: scope.covered().to_vec(),
        ignored_hosts: scope.ignored().to_vec(),
        metrics: capabilities.availability(),
        history_days: capabilities.history_seconds().map(|seconds| seconds / 86_400),
        zone: ZoneReport {
            id: zone.id,
            name: zone.name,
            plan: zone.plan,
        },
        capabilities,
    })
}

async fn find_zone(site: &Site, candidate: &Candidate<'_>) -> Result<Zone, CheckError> {
    let by_id = candidate.zone_id.is_some();
    let zone = match candidate.zone_id {
        Some(id) => api::zone_by_id(candidate.token, id).await?,
        None => match registered_domain(&site.domain) {
            Some(name) => api::zone_by_name(candidate.token, &name).await?,
            None => None,
        },
    };

    zone.ok_or(CheckError::ZoneNotFound { by_id })
}

async fn overlapping_hosts(site: &Site, scope: &HostScope) -> laravel::Result<Vec<String>> {
    let others = Site::query().filter(Site::id.ne(site.id)).get().await?;

    Ok(others
        .into_iter()
        .map(|other| other.domain)
        .filter(|domain| scope.includes(domain))
        .collect())
}

/// Enregistre la connexion, ou remplace le token d'une connexion existante. Le test est refait ici :
/// on n'enregistre jamais ce que le navigateur prétend avoir testé.
pub async fn connect(site: &Site, user: &User, candidate: &Candidate<'_>) -> Result<SiteIntegration, CheckError> {
    let report = check(site, candidate).await?;
    let existing = find(site.id).await?;
    let hint: String = {
        let tail: Vec<char> = candidate.token.chars().rev().take(4).collect();
        tail.into_iter().rev().collect()
    };
    let stamp = now();
    let config = IntegrationConfig {
        zone_id: report.zone.id.clone(),
        zone_name: report.zone.name.clone(),
        plan: report.zone.plan.clone(),
        excluded_hosts: candidate.excluded_hosts.to_vec(),
        hostnames: report.covered_hosts.clone(),
        ignored_hosts: report.ignored_hosts.clone(),
    };

    let integration = match existing {
        Some(mut integration) => {
            let same_zone = integration.config.zone_id == config.zone_id;
            // Les créneaux déjà importés restent valables tant que la zone ne change pas.
            let mut datasets = if same_zone {
                integration.datasets.0.clone()
            } else {
                IntegrationDatasets::default()
            };
            for state in [&mut datasets.http, &mut datasets.security] {
                state.failures = 0;
                state.last_error = None;
                state.unavailable.clear();
            }
            let status = if integration.last_success_at.is_some() && same_zone {
                IntegrationStatus::Active
            } else {
                IntegrationStatus::Syncing
            };
            let generation = integration.generation + 1;
            update!(integration {
                credentials: Some(candidate.token.to_owned()),
                credential_hint: Some(hint),
                generation,
                config: Json(config),
                capabilities: Some(Json(report.capabilities)),
                datasets: Json(datasets),
                status,
                next_sync_at: Some(stamp),
                lease_until: None::<Timestamp>,
                connected_by: Some(user.id),
                credential_changed_at: stamp,
            })
            .await?;

            integration
        }
        None => {
            create!(SiteIntegration {
                site_id: site.id,
                provider: CLOUDFLARE,
                credentials: Some(candidate.token.to_owned()),
                credential_hint: Some(hint),
                config: Json(config),
                capabilities: Some(Json(report.capabilities)),
                status: IntegrationStatus::Syncing,
                next_sync_at: Some(stamp),
                connected_by: Some(user.id),
                connected_at: stamp,
                credential_changed_at: stamp,
            })
            .await?
        }
    };

    Ok(integration)
}

pub async fn find(site_id: i64) -> laravel::Result<Option<SiteIntegration>> {
    SiteIntegration::first_where(SiteIntegration::site_id.eq(site_id) & SiteIntegration::provider.eq(CLOUDFLARE)).await
}

/// Efface le token et arrête la synchronisation, les données importées restent. La génération change :
/// une synchronisation en cours n'écrit plus rien.
pub async fn disconnect(integration: &mut SiteIntegration) -> laravel::Result<()> {
    let generation = integration.generation + 1;
    update!(integration {
        credentials: None::<String>,
        credential_hint: None::<String>,
        generation,
        status: IntegrationStatus::Disconnected,
        next_sync_at: None::<Timestamp>,
        lease_until: None::<Timestamp>,
    })
    .await?;

    Ok(())
}

/// Efface les données importées et repart d'un historique vide.
pub async fn delete_history(
    integration: &mut SiteIntegration,
    clickhouse: &crate::services::clickhouse::Clickhouse,
) -> laravel::Result<()> {
    let generation = integration.generation + 1;
    update!(integration {
        generation,
        datasets: Json(IntegrationDatasets::default()),
        last_success_at: None::<Timestamp>,
        next_sync_at: integration.credentials.as_ref().map(|_| now()),
    })
    .await?;
    pulsamet_cloudflare::delete_site_metrics(clickhouse.client(), integration.site_id as u64).await?;

    Ok(())
}
