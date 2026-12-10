//! Chiffres d'Analytics et de Cloudflare qui complètent les alertes de panne.
//!
//! Une alerte ne dépend jamais d'eux : si ClickHouse échoue, l'erreur est journalisée et le chiffre omis.

use pulsamet_analytics::query::active_visitors as realtime_visitors;
use pulsamet_cloudflare::{Total, totals};
use serde_json::{Value, json};

use crate::cloudflare::connection;
use crate::cloudflare::incident::{CODES, spaced};
use crate::models::{Monitor, MonitorIncident};
use crate::monitoring::{impact, now, to_offset};
use crate::services::clickhouse::Clickhouse;

const BUCKET_SECONDS: i64 = 300;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CloudflareErrors {
    pub errors_5xx: u64,
    /// Code 52x le plus fréquent et son nombre d'erreurs.
    pub dominant: Option<(&'static str, u64)>,
    /// Les données Cloudflare s'arrêtent avant la fin de l'incident : le total est un minimum.
    pub partial: bool,
}

impl CloudflareErrors {
    pub fn line(&self) -> String {
        let count = self.errors_5xx;
        let mut line = format!(
            "Cloudflare a renvoyé {}{} {} 5xx aux visiteurs",
            if self.partial { "au moins " } else { "" },
            spaced(count),
            if count > 1 { "erreurs" } else { "erreur" },
        );
        if let Some((code, occurrences)) = self.dominant {
            line.push_str(&format!(
                ", dont {} {} {code} ({})",
                spaced(occurrences),
                if occurrences > 1 { "erreurs" } else { "erreur" },
                explanation(code)
            ));
        }
        line.push('.');

        line
    }

    pub fn json(&self) -> Value {
        json!({
            "errors_5xx": self.errors_5xx,
            "dominant_code": self.dominant.map(|(code, _)| code),
            "dominant_count": self.dominant.map(|(_, count)| count),
            "partial": self.partial,
        })
    }
}

pub fn explanation(code: &str) -> &'static str {
    CODES
        .iter()
        .find(|(known, _)| *known == code)
        .map_or("", |(_, text)| text)
}

/// Un ClickHouse lent ne doit jamais retarder une alerte : passé ce délai, le chiffre est omis.
const ENRICHMENT_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(3);

pub async fn bounded<T>(lookup: impl Future<Output = Option<T>>) -> Option<T> {
    tokio::time::timeout(ENRICHMENT_TIMEOUT, lookup)
        .await
        .unwrap_or_else(|_| {
            tracing::warn!("alert enrichment timed out");

            None
        })
}

/// Visiteurs actifs sur le site du moniteur, `None` s'il n'y en a aucun ou si la mesure échoue.
pub async fn active_visitors(monitor: &Monitor) -> Option<u64> {
    let site_id = monitor.site_id?;
    let clickhouse = laravel::resolve::<Clickhouse>().await.ok()?;
    let result = realtime_visitors(clickhouse.client(), site_id.cast_unsigned(), to_offset(now())).await;

    match result {
        Ok(visitors) => Some(visitors).filter(|visitors| *visitors > 0),
        Err(error) => {
            tracing::warn!(%error, "active visitors unavailable for alert");

            None
        }
    }
}

/// Visites perdues estimées pendant l'incident, `None` sans estimation ou sans perte.
pub async fn lost_visits(monitor: &Monitor, incident: &MonitorIncident) -> Option<u64> {
    monitor.site_id?;
    let clickhouse = laravel::resolve::<Clickhouse>().await.ok()?;
    let impact = match impact::for_incident(&clickhouse, monitor, incident).await {
        Ok(impact) => impact,
        Err(error) => {
            tracing::warn!(%error, "lost visits unavailable for alert");

            return None;
        }
    };
    let lost = impact["estimate"]["lost"].as_f64()?.round();

    (lost >= 1.0).then_some(lost as u64)
}

/// Erreurs 5xx que Cloudflare a renvoyées aux visiteurs pendant l'incident.
pub async fn cloudflare_errors(monitor: &Monitor, incident: &MonitorIncident) -> Option<CloudflareErrors> {
    monitor.site_id?;
    match try_cloudflare_errors(monitor, incident).await {
        Ok(errors) => errors,
        Err(error) => {
            tracing::warn!(%error, "Cloudflare errors unavailable for alert");

            None
        }
    }
}

async fn try_cloudflare_errors(
    monitor: &Monitor,
    incident: &MonitorIncident,
) -> laravel::Result<Option<CloudflareErrors>> {
    let Some(site_id) = monitor.site_id else {
        return Ok(None);
    };
    let Some(integration) = connection::find(site_id).await? else {
        return Ok(None);
    };
    let Some(covered_until) = integration.datasets.http.covered_until else {
        return Ok(None);
    };

    let start = incident.first_failure_at.as_second();
    let end = incident.ended_at.unwrap_or_else(now).as_second();
    let from = start - start.rem_euclid(BUCKET_SECONDS);
    let wanted_to = end + (BUCKET_SECONDS - end.rem_euclid(BUCKET_SECONDS)) % BUCKET_SECONDS;
    let to = wanted_to.min(covered_until);
    if to <= from {
        return Ok(None);
    }

    let clickhouse = laravel::resolve::<Clickhouse>().await?;
    let totals = totals(clickhouse.client(), site_id.cast_unsigned(), from, to).await?;

    Ok(errors_from(&totals, to < wanted_to))
}

pub fn errors_from(totals: &[Total], partial: bool) -> Option<CloudflareErrors> {
    let errors_5xx = status_total(totals, "5xx");
    if errors_5xx == 0 {
        return None;
    }
    let dominant = CODES
        .iter()
        .map(|(code, _)| (*code, status_total(totals, code)))
        .filter(|(_, count)| *count > 0)
        .max_by_key(|(_, count)| *count);

    Some(CloudflareErrors {
        errors_5xx,
        dominant,
        partial,
    })
}

fn status_total(totals: &[Total], dimension: &str) -> u64 {
    totals
        .iter()
        .find(|total| total.metric == "status" && total.dimension == dimension)
        .map_or(0, |total| total.value)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn total(dimension: &str, value: u64) -> Total {
        Total {
            metric: "status".to_owned(),
            dimension: dimension.to_owned(),
            value,
            estimated: false,
            buckets: 3,
        }
    }

    #[test]
    fn the_dominant_52x_code_is_named_with_its_meaning() {
        let totals = [total("5xx", 1300), total("521", 1240), total("524", 10)];

        let errors = errors_from(&totals, false).unwrap();

        assert_eq!(
            errors.line(),
            "Cloudflare a renvoyé 1\u{a0}300 erreurs 5xx aux visiteurs, dont 1\u{a0}240 erreurs 521 (serveur d'origine injoignable)."
        );
    }

    #[test]
    fn no_5xx_means_nothing_to_report_and_incomplete_data_is_a_minimum() {
        assert_eq!(errors_from(&[total("2xx", 90)], false), None);
        assert!(
            errors_from(&[total("5xx", 1)], true)
                .unwrap()
                .line()
                .starts_with("Cloudflare a renvoyé au moins 1 erreur 5xx")
        );
    }
}
