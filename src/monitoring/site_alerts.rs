//! Alertes croisées d'un site connecté à Cloudflare : ce que Cloudflare voit et que ni les moniteurs
//! ni Analytics ne signalent seuls. Les fenêtres se terminent à la fin des données importées,
//! pas à l'instant présent, car Cloudflare publie ses statistiques avec du retard.

use std::collections::HashMap;

use laravel::db::{self, Json};
use laravel::model::{create, update};
use pulsamet_analytics::query::visits_per_slot;
use pulsamet_cloudflare::{Total, totals};
use serde_json::{Value, json};

use crate::cloudflare::incident::explanation;
use crate::cloudflare::stats::sum;
use crate::models::{
    CLOUDFLARE, IntegrationStatus, Monitor, MonitorIncident, Site, SiteAlert, SiteAlertKind, SiteIntegration,
};
use crate::monitoring::format::spaced;
use crate::monitoring::notifications::{self, observed_duration};
use crate::monitoring::{maintenance, now};
use crate::services::clickhouse::Clickhouse;

/// Au-delà, les données Cloudflare sont trop anciennes pour juger de l'état actuel du site.
const MAX_LAG_SECONDS: i64 = 30 * 60;
const BASELINE_SECONDS: i64 = 7 * 24 * 3600;

const TRACKING_WINDOW_SECONDS: i64 = 2 * 3600;
const TRACKING_MIN_VISITS: u64 = 50;
const TRACKING_MIN_BASELINE_VISITS: u64 = 500;
const TRACKING_MIN_BASELINE_RATIO: f64 = 0.2;
const TRACKING_OPEN_BELOW: f64 = 0.25;
const TRACKING_RESOLVE_FROM: f64 = 0.5;

const ERRORS_WINDOW_SECONDS: i64 = 15 * 60;
const ERRORS_MIN: u64 = 20;
const ERRORS_MIN_RATE: f64 = 0.05;
const ERRORS_BASELINE_FACTOR: f64 = 3.0;
const ERRORS_RESOLVE_BELOW_COUNT: u64 = 5;
const ERRORS_RESOLVE_BELOW_RATE: f64 = 0.01;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    Open,
    Resolve,
    Hold,
}

#[derive(Debug, Clone, Copy)]
pub struct Traffic {
    pub cloudflare_visits: u64,
    pub pulsamet_visits: u64,
}

impl Traffic {
    /// Part des visites vues par Cloudflare que Pulsamet remonte.
    fn ratio(self) -> Option<f64> {
        (self.cloudflare_visits > 0).then(|| self.pulsamet_visits as f64 / self.cloudflare_visits as f64)
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Errors {
    pub errors: u64,
    pub requests: u64,
}

impl Errors {
    fn rate(self) -> f64 {
        if self.requests == 0 {
            0.0
        } else {
            self.errors as f64 / self.requests as f64
        }
    }
}

pub fn tracking_decision(open: bool, window: Traffic, baseline: Traffic) -> Decision {
    if window.cloudflare_visits < TRACKING_MIN_VISITS {
        return Decision::Hold;
    }
    let (Some(current), Some(usual)) = (window.ratio(), baseline.ratio()) else {
        return Decision::Hold;
    };
    if baseline.cloudflare_visits < TRACKING_MIN_BASELINE_VISITS || usual < TRACKING_MIN_BASELINE_RATIO {
        return Decision::Hold;
    }

    match (open, current) {
        (true, current) if current >= usual * TRACKING_RESOLVE_FROM => Decision::Resolve,
        (false, current) if current < usual * TRACKING_OPEN_BELOW => Decision::Open,
        _ => Decision::Hold,
    }
}

pub fn errors_decision(open: bool, window: Errors, baseline: Errors) -> Decision {
    let rate = window.rate();
    if open {
        return if window.errors < ERRORS_RESOLVE_BELOW_COUNT || rate < ERRORS_RESOLVE_BELOW_RATE {
            Decision::Resolve
        } else {
            Decision::Hold
        };
    }

    if window.errors >= ERRORS_MIN && rate >= ERRORS_MIN_RATE && rate >= baseline.rate() * ERRORS_BASELINE_FACTOR {
        Decision::Open
    } else {
        Decision::Hold
    }
}

/// Évalue chaque site dont l'intégration Cloudflare est active et récemment synchronisée.
pub async fn evaluate_all(clickhouse: &Clickhouse) -> laravel::Result<()> {
    let now = now().as_second();
    let integrations: Vec<SiteIntegration> = SiteIntegration::query()
        .filter(SiteIntegration::provider.eq(CLOUDFLARE) & SiteIntegration::status.eq(IntegrationStatus::Active))
        .get()
        .await?
        .into_iter()
        .filter(|integration| {
            integration
                .datasets
                .http
                .covered_until
                .is_some_and(|covered| now - covered <= MAX_LAG_SECONDS)
        })
        .collect();
    let site_ids: Vec<i64> = integrations.iter().map(|integration| integration.site_id).collect();
    let sites: HashMap<i64, Site> = Site::query()
        .filter(Site::id.is_in(site_ids.clone()))
        .get()
        .await?
        .into_iter()
        .map(|site| (site.id, site))
        .collect();
    let mut monitors: HashMap<i64, Vec<Monitor>> = HashMap::new();
    for monitor in Monitor::query().filter(Monitor::site_id.is_in(site_ids)).get().await? {
        if let Some(site_id) = monitor.site_id {
            monitors.entry(site_id).or_default().push(monitor);
        }
    }

    for integration in integrations {
        let (Some(covered_until), Some(site)) =
            (integration.datasets.http.covered_until, sites.get(&integration.site_id))
        else {
            continue;
        };
        let monitors = monitors.get(&site.id).map_or(&[][..], Vec::as_slice);

        if let Err(error) = evaluate_tracking(clickhouse, site, monitors, covered_until).await {
            tracing::warn!(site = site.id, %error, "tracking alert evaluation failed");
        }
        if let Err(error) = evaluate_errors(clickhouse, site, monitors, covered_until).await {
            tracing::warn!(site = site.id, %error, "visitor errors alert evaluation failed");
        }
    }

    Ok(())
}

async fn evaluate_tracking(
    clickhouse: &Clickhouse,
    site: &Site,
    monitors: &[Monitor],
    covered_until: i64,
) -> laravel::Result<()> {
    let open = open_alert(site, SiteAlertKind::TrackingMissing).await?;
    let (from, to) = (covered_until - TRACKING_WINDOW_SECONDS, covered_until);
    let window = traffic(clickhouse, site, from, to, TRACKING_MIN_VISITS).await?;
    if window.cloudflare_visits < TRACKING_MIN_VISITS {
        return Ok(());
    }
    if has_open_incident(monitors).await? || in_maintenance(monitors).await? {
        return Ok(());
    }

    // Une alerte ouverte garde la référence d'avant la panne : la fenêtre qui glisse l'userait.
    let baseline_end = open
        .as_ref()
        .and_then(|alert| alert.details["window_from"].as_i64())
        .unwrap_or(from);
    let baseline = traffic(
        clickhouse,
        site,
        baseline_end - BASELINE_SECONDS,
        baseline_end,
        TRACKING_MIN_BASELINE_VISITS,
    )
    .await?;

    let usual = baseline.ratio().unwrap_or_default();
    let details = || {
        json!({
            "cloudflare_visits": window.cloudflare_visits,
            "pulsamet_visits": window.pulsamet_visits,
            "usual_ratio": usual,
            "window_from": from,
            "window_to": to,
        })
    };

    match (tracking_decision(open.is_some(), window, baseline), open) {
        (Decision::Open, None) => {
            let lines = vec![
                format!(
                    "Sur les 2 dernières heures, Cloudflare a compté {} visites et Pulsamet seulement {}.",
                    spaced(window.cloudflare_visits),
                    spaced(window.pulsamet_visits)
                ),
                format!(
                    "Habituellement, Pulsamet remonte environ {:.0} % des visites vues par Cloudflare.",
                    usual * 100.0
                ),
                "Vérifiez que le script est toujours présent sur vos pages et qu'aucune règle de sécurité (CSP) ne le bloque."
                    .to_owned(),
            ];
            let title = format!(
                "Pulsamet - {} : le script de suivi ne remonte presque plus de visites",
                site.name
            );
            raise(
                site,
                SiteAlertKind::TrackingMissing,
                "site.tracking_missing",
                title,
                lines,
                details(),
            )
            .await
        }
        (Decision::Resolve, Some(alert)) => {
            let lines = vec![
                format!(
                    "Sur les 2 dernières heures, Pulsamet remonte {} visites pour {} vues par Cloudflare.",
                    spaced(window.pulsamet_visits),
                    spaced(window.cloudflare_visits)
                ),
                format!("Durée de l'alerte : {}.", duration(&alert)),
            ];
            let title = format!("Pulsamet - {} : les visites remontent de nouveau", site.name);
            settle(site, alert, "site.tracking_restored", title, lines, details()).await
        }
        _ => Ok(()),
    }
}

async fn evaluate_errors(
    clickhouse: &Clickhouse,
    site: &Site,
    monitors: &[Monitor],
    covered_until: i64,
) -> laravel::Result<()> {
    let open = open_alert(site, SiteAlertKind::VisitorErrors).await?;
    let (from, to) = (covered_until - ERRORS_WINDOW_SECONDS, covered_until);
    let rows = totals(clickhouse.client(), site.id.cast_unsigned(), from, to).await?;
    let window = errors_of(&rows);
    if open.is_none() && window.errors < ERRORS_MIN {
        return Ok(());
    }

    let baseline_rows = totals(
        clickhouse.client(),
        site.id.cast_unsigned(),
        from - BASELINE_SECONDS,
        from,
    )
    .await?;
    let baseline = errors_of(&baseline_rows);
    let dominant = dominant_code(&rows);
    let details = json!({
        "errors_5xx": window.errors,
        "requests": window.requests,
        "dominant_code": dominant,
        "window_from": from,
        "window_to": to,
    });

    match (errors_decision(open.is_some(), window, baseline), open) {
        (Decision::Open, None) => {
            let mut lines = vec![format!(
                "{} erreurs 5xx sur {} requêtes ({:.0} %) pendant les 15 dernières minutes.",
                spaced(window.errors),
                spaced(window.requests),
                window.rate() * 100.0
            )];
            if let Some(code) = dominant {
                lines.push(format!("Code le plus fréquent : {code} ({}).", explanation(code)));
            }
            let down: Vec<String> = open_incidents(monitors)
                .await?
                .into_iter()
                .map(|monitor| format!("Le moniteur {} est aussi en panne.", monitor.name))
                .collect();
            if down.is_empty() {
                lines.push("Vos moniteurs n'ont rien détecté.".to_owned());
            }
            lines.extend(down);
            let title = format!("Pulsamet - {} : des visiteurs reçoivent des erreurs", site.name);
            raise(site, SiteAlertKind::VisitorErrors, "site.errors", title, lines, details).await
        }
        (Decision::Resolve, Some(alert)) => {
            let lines = vec![
                format!(
                    "Les erreurs 5xx sont revenues à un niveau normal ({} sur {} requêtes).",
                    spaced(window.errors),
                    spaced(window.requests)
                ),
                format!("Durée de l'alerte : {}.", duration(&alert)),
            ];
            let title = format!(
                "Pulsamet - {} : les erreurs vues par les visiteurs ont cessé",
                site.name
            );
            settle(site, alert, "site.errors_resolved", title, lines, details).await
        }
        _ => Ok(()),
    }
}

async fn open_alert(site: &Site, kind: SiteAlertKind) -> laravel::Result<Option<SiteAlert>> {
    SiteAlert::query()
        .filter(SiteAlert::site_id.eq(site.id) & SiteAlert::kind.eq(kind) & SiteAlert::resolved_at.is_null())
        .first()
        .await
}

/// L'alerte et son message partent dans la même transaction : jamais l'un sans l'autre.
async fn raise(
    site: &Site,
    kind: SiteAlertKind,
    event_type: &str,
    title: String,
    lines: Vec<String>,
    details: Value,
) -> laravel::Result<()> {
    db::transaction(async |_| {
        let alert = create!(SiteAlert {
            site_id: site.id,
            kind,
            opened_at: now(),
            details: Json(details.clone()),
        })
        .await?;

        notifications::site_alert(
            site,
            event_type,
            &alert.id.to_string(),
            title,
            lines,
            json!({ "alert": details }),
        )
        .await
    })
    .await
}

async fn settle(
    site: &Site,
    mut alert: SiteAlert,
    event_type: &str,
    title: String,
    lines: Vec<String>,
    details: Value,
) -> laravel::Result<()> {
    let resolved_at = now();
    let subject = format!("{}:resolved", alert.id);
    let details =
        json!({ "alert": details, "duration_seconds": (resolved_at.as_second() - alert.opened_at.as_second()).max(0) });

    db::transaction(async |_| {
        update!(alert {
            resolved_at: Some(resolved_at)
        })
        .await?;

        notifications::site_alert(site, event_type, &subject, title, lines, details).await
    })
    .await
}

fn duration(alert: &SiteAlert) -> String {
    observed_duration(alert.opened_at, now())
}

/// Les visites Pulsamet ne servent qu'à comparer des volumes Cloudflare assez grands : en dessous
/// de `min_cloudflare_visits`, la décision est « garder » quoi qu'elles valent, la requête est évitée.
async fn traffic(
    clickhouse: &Clickhouse,
    site: &Site,
    from: i64,
    to: i64,
    min_cloudflare_visits: u64,
) -> laravel::Result<Traffic> {
    let id = site.id.cast_unsigned();
    let rows = totals(clickhouse.client(), id, from, to).await?;
    let cloudflare_visits = sum(&rows, "visits", |dimension| dimension.is_empty()).unwrap_or(0);
    let pulsamet_visits = if cloudflare_visits < min_cloudflare_visits {
        0
    } else {
        visits_per_slot(clickhouse.client(), id, from * 1000, to * 1000, 86_400)
            .await?
            .iter()
            .map(|slot| slot.visits)
            .sum()
    };

    Ok(Traffic {
        cloudflare_visits,
        pulsamet_visits,
    })
}

fn errors_of(rows: &[Total]) -> Errors {
    Errors {
        errors: sum(rows, "status", |dimension| dimension == "5xx").unwrap_or(0),
        requests: sum(rows, "requests", |dimension| dimension.is_empty()).unwrap_or(0),
    }
}

/// Code 52x le plus fréquent de la fenêtre.
fn dominant_code(rows: &[Total]) -> Option<&'static str> {
    crate::monitoring::alert_context::errors_from(rows, false)?
        .dominant
        .map(|(code, _)| code)
}

/// Moniteurs du site qui ont un incident ouvert.
async fn open_incidents(monitors: &[Monitor]) -> laravel::Result<Vec<&Monitor>> {
    let ids: Vec<_> = monitors.iter().map(|monitor| monitor.id).collect();
    let down = MonitorIncident::query()
        .filter(MonitorIncident::monitor_id.is_in(ids) & MonitorIncident::ended_at.is_null())
        .pluck(MonitorIncident::monitor_id)
        .await?;

    Ok(monitors.iter().filter(|monitor| down.contains(&monitor.id)).collect())
}

async fn has_open_incident(monitors: &[Monitor]) -> laravel::Result<bool> {
    Ok(!open_incidents(monitors).await?.is_empty())
}

async fn in_maintenance(monitors: &[Monitor]) -> laravel::Result<bool> {
    let ids: Vec<_> = monitors.iter().map(|monitor| monitor.id).collect();

    maintenance::any_active(&ids, now()).await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn traffic(cloudflare_visits: u64, pulsamet_visits: u64) -> Traffic {
        Traffic {
            cloudflare_visits,
            pulsamet_visits,
        }
    }

    fn errors(errors: u64, requests: u64) -> Errors {
        Errors { errors, requests }
    }

    #[test]
    fn tracking_opens_when_the_ratio_collapses_against_a_solid_baseline() {
        let usual = traffic(10_000, 6_000);

        assert_eq!(tracking_decision(false, traffic(400, 40), usual), Decision::Open);
        assert_eq!(tracking_decision(false, traffic(400, 80), usual), Decision::Hold);
    }

    #[test]
    fn tracking_stays_quiet_without_a_reliable_baseline_or_enough_traffic() {
        assert_eq!(
            tracking_decision(false, traffic(400, 0), traffic(300, 200)),
            Decision::Hold
        );
        assert_eq!(
            tracking_decision(false, traffic(400, 0), traffic(10_000, 1_000)),
            Decision::Hold
        );
        assert_eq!(
            tracking_decision(false, traffic(30, 0), traffic(10_000, 6_000)),
            Decision::Hold
        );
    }

    #[test]
    fn tracking_resolves_once_the_ratio_is_back_to_half_of_the_usual_one() {
        let usual = traffic(10_000, 6_000);

        assert_eq!(tracking_decision(true, traffic(400, 150), usual), Decision::Resolve);
        assert_eq!(tracking_decision(true, traffic(400, 60), usual), Decision::Hold);
    }

    #[test]
    fn errors_open_only_above_the_floor_the_rate_and_three_times_the_usual_rate() {
        let usual = errors(100, 100_000);

        assert_eq!(errors_decision(false, errors(300, 2_000), usual), Decision::Open);
        assert_eq!(errors_decision(false, errors(15, 100), usual), Decision::Hold);
        assert_eq!(errors_decision(false, errors(40, 2_000), usual), Decision::Hold);
        assert_eq!(
            errors_decision(false, errors(300, 2_000), errors(10_000, 100_000)),
            Decision::Hold
        );
    }

    #[test]
    fn errors_resolve_when_they_fade_out() {
        let usual = errors(100, 100_000);

        assert_eq!(errors_decision(true, errors(15, 5_000), usual), Decision::Resolve);
        assert_eq!(errors_decision(true, errors(3, 20), usual), Decision::Resolve);
        assert_eq!(errors_decision(true, errors(300, 2_000), usual), Decision::Hold);
    }
}
