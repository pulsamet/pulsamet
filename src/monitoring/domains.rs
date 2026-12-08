//! Expiration des noms de domaine via RDAP, surveillée à part de TLS et de la disponibilité.
//!
//! Seule une date d'expiration explicitement fournie par le registre est retenue ; sans elle,
//! l'état reste inconnu et la dernière valeur fiable est conservée avec sa fraîcheur.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use laravel::db::Json;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::time::Timestamp;
use pulsamet_monitoring::rdap::{self, Bootstrap, DomainExpiry, RdapError};

use crate::jobs::CheckNewDomain;
use crate::models::{Monitor, MonitorDomainState};
use crate::monitoring::notifications;

const DAY_SECONDS: i64 = 86_400;
const BOOTSTRAP_TTL: Duration = Duration::from_secs(24 * 3600);

static BOOTSTRAP: Mutex<Option<(Instant, Bootstrap)>> = Mutex::new(None);

/// Domaine enregistré surveillé pour un moniteur, `None` pour une adresse IP.
pub fn registered_domain_of(monitor: &Monitor) -> Option<String> {
    let host = match (&monitor.url, &monitor.target_host, &monitor.dns) {
        (Some(url), _, _) => url::Url::parse(url).ok()?.host_str()?.to_owned(),
        (None, Some(host), _) => host.clone(),
        (None, None, Some(dns)) => dns.name.clone(),
        _ => return None,
    };

    rdap::registered_domain(&host)
}

/// Crée l'état des domaines des moniteurs qui n'en ont pas encore.
pub async fn track_new_domains(now: Timestamp) -> laravel::Result<()> {
    let domains: Vec<String> = Monitor::query()
        .filter(Monitor::domain_check_enabled.eq(true) & Monitor::registered_domain.is_not_null())
        .pluck(Monitor::registered_domain)
        .await?
        .into_iter()
        .flatten()
        .collect();

    for domain in domains {
        if MonitorDomainState::first_where(MonitorDomainState::domain.eq(&domain))
            .await?
            .is_none()
        {
            create!(MonitorDomainState {
                domain: &domain,
                state: "unknown",
                next_check_at: now,
                notified_thresholds: Json(Vec::<String>::new()),
            })
            .await?;
        }
    }

    Ok(())
}

/// Interroge RDAP pour quelques domaines arrivés à échéance.
pub async fn check_due(limit: u64) -> laravel::Result<()> {
    let now = crate::monitoring::now();
    track_new_domains(now).await?;

    let due = MonitorDomainState::query()
        .filter(MonitorDomainState::next_check_at.le(now))
        .order_by(MonitorDomainState::next_check_at)
        .limit(limit)
        .get()
        .await?;
    check(due).await
}

/// Le contrôle planifié ne passe qu'une fois par quart d'heure : un domaine qui vient d'être ajouté
/// est vérifié tout de suite, en tâche de fond, pour ne pas rester inconnu jusque-là.
pub async fn queue_first_check(monitor: &Monitor) -> laravel::Result<()> {
    let Some(domain) = monitor
        .registered_domain
        .clone()
        .filter(|_| monitor.domain_check_enabled)
    else {
        return Ok(());
    };
    let checked = MonitorDomainState::first_where(MonitorDomainState::domain.eq(&domain))
        .await?
        .is_some_and(|state| state.checked_at.is_some());
    if !checked {
        CheckNewDomain { domain }.dispatch().await?;
    }

    Ok(())
}

pub async fn check_new(domain: &str) -> laravel::Result<()> {
    let state = match MonitorDomainState::first_where(MonitorDomainState::domain.eq(domain)).await? {
        Some(state) if state.checked_at.is_some() => return Ok(()),
        Some(state) => state,
        None => {
            create!(MonitorDomainState {
                domain: domain,
                state: "unknown",
                next_check_at: crate::monitoring::now(),
                notified_thresholds: Json(Vec::<String>::new()),
            })
            .await?
        }
    };

    check(vec![state]).await
}

async fn check(due: Vec<MonitorDomainState>) -> laravel::Result<()> {
    if due.is_empty() {
        return Ok(());
    }

    let client = rdap::client();
    let bootstrap = match bootstrap(&client).await {
        Ok(bootstrap) => bootstrap,
        Err(error) => {
            tracing::warn!(%error, "RDAP bootstrap unavailable");
            return Ok(());
        }
    };

    for state in due {
        let outcome = match bootstrap.base_url(&state.domain) {
            Some(base) => rdap::lookup(&client, base, &state.domain).await,
            None => Err(RdapError::Unsupported),
        };
        apply(state, outcome, crate::monitoring::now()).await?;
    }

    Ok(())
}

async fn bootstrap(client: &pulsamet_monitoring::reqwest::Client) -> Result<Bootstrap, RdapError> {
    if let Ok(cache) = BOOTSTRAP.lock()
        && let Some((fetched_at, bootstrap)) = cache.as_ref()
        && fetched_at.elapsed() < BOOTSTRAP_TTL
    {
        return Ok(bootstrap.clone());
    }

    let bootstrap = rdap::fetch_bootstrap(client).await?;
    if let Ok(mut cache) = BOOTSTRAP.lock() {
        *cache = Some((Instant::now(), bootstrap.clone()));
    }

    Ok(bootstrap)
}

/// Enregistre le résultat d'une interrogation RDAP et envoie les alertes de seuil.
pub async fn apply(
    mut state: MonitorDomainState,
    outcome: Result<DomainExpiry, RdapError>,
    now: Timestamp,
) -> laravel::Result<()> {
    let expiry = match outcome {
        Ok(expiry) => expiry,
        Err(RdapError::RateLimited { retry_after_seconds }) => {
            let wait = retry_after_seconds.unwrap_or(6 * 3600).clamp(60, 86_400);
            update!(state {
                checked_at: Some(now),
                last_error: Some("Limitation du registre RDAP".to_owned()),
                next_check_at: now + i64::try_from(wait).unwrap_or(3600).seconds(),
            })
            .await?;
            return Ok(());
        }
        Err(error) => {
            update!(state {
                checked_at: Some(now),
                state: "unknown",
                last_error: Some(error.to_string()),
                next_check_at: now + 6.hours(),
            })
            .await?;
            return Ok(());
        }
    };

    let Some(expires_at) = expiry
        .expires_at
        .and_then(|seconds| Timestamp::from_second(seconds).ok())
    else {
        update!(state {
            checked_at: Some(now),
            source: Some(expiry.source),
            state: "unknown",
            expires_at: None::<Timestamp>,
            last_error: Some("Le registre ne fournit pas de date d'expiration".to_owned()),
            next_check_at: now + 24.hours(),
        })
        .await?;
        return Ok(());
    };

    let days_left = (expires_at.as_second() - now.as_second()).div_euclid(DAY_SECONDS);
    let renewed = state
        .last_reliable_expires_at
        .is_some_and(|previous| previous != expires_at);
    let mut notified = if renewed {
        Vec::new()
    } else {
        state.notified_thresholds.to_vec()
    };
    notify_thresholds(&state.domain, expires_at, days_left, &mut notified).await?;

    update!(state {
        checked_at: Some(now),
        source: Some(expiry.source),
        expires_at: Some(expires_at),
        last_reliable_expires_at: Some(expires_at),
        last_reliable_at: Some(now),
        state: state_for(days_left),
        last_error: None::<String>,
        next_check_at: now + 24.hours(),
        notified_thresholds: Json(notified),
    })
    .await?;

    Ok(())
}

/// Chaque moniteur a ses propres seuils ; une même alerte n'est envoyée qu'une fois par domaine,
/// date d'expiration, seuil et canal.
async fn notify_thresholds(
    domain: &str,
    expires_at: Timestamp,
    days_left: i64,
    notified: &mut Vec<String>,
) -> laravel::Result<()> {
    let monitors = Monitor::query()
        .filter(Monitor::registered_domain.eq(domain) & Monitor::domain_check_enabled.eq(true))
        .get()
        .await?;

    for monitor in monitors {
        let crossed = monitor
            .domain_thresholds
            .iter()
            .copied()
            .filter(|threshold| days_left <= *threshold)
            .min();
        let Some(threshold) = crossed else {
            continue;
        };
        let key = format!("{}:{threshold}", monitor.id);
        if notified.contains(&key) {
            continue;
        }
        notifications::domain_expiring(&monitor, domain, expires_at, days_left, threshold).await?;
        // Les seuils plus larges sont considérés comme notifiés : pas de rafale au premier relevé.
        for wider in monitor.domain_thresholds.iter().filter(|wider| **wider >= threshold) {
            notified.push(format!("{}:{wider}", monitor.id));
        }
    }

    Ok(())
}

fn state_for(days_left: i64) -> &'static str {
    match days_left {
        ..0 => "expired",
        0..=30 => "expiring",
        _ => "valid",
    }
}
