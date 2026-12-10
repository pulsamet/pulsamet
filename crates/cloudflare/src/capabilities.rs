//! Ce que la zone permet de lire, d'après le nœud `settings` de Cloudflare.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::fields;

pub const SETTINGS_QUERY: &str = "query Settings($zoneTag: string!) {
  viewer {
    zones(filter: {zoneTag: $zoneTag}) {
      settings {
        httpRequestsAdaptiveGroups { enabled availableFields maxDuration notOlderThan maxPageSize }
        firewallEventsAdaptive { enabled availableFields maxDuration notOlderThan maxPageSize }
        firewallEventsAdaptiveGroups { enabled availableFields maxDuration notOlderThan maxPageSize }
      }
    }
  }
}";

/// Réglages d'un dataset. `maxDuration` et `notOlderThan` sont en secondes.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct DatasetSettings {
    pub enabled: bool,
    pub available_fields: Vec<String>,
    pub max_duration: i64,
    pub not_older_than: i64,
    pub max_page_size: i64,
}

impl DatasetSettings {
    /// Les datasets groupés listent leurs champs préfixés (`dimensions_cacheStatus`,
    /// `sum_edgeResponseBytes`, `avg_...`, `quantiles_...`), les événements bruts sans préfixe.
    pub fn has(&self, field: &str) -> bool {
        self.available_fields.iter().any(|available| {
            let name = available
                .strip_prefix("dimensions_")
                .or_else(|| available.strip_prefix("sum_"))
                .or_else(|| available.strip_prefix("avg_"))
                .or_else(|| available.strip_prefix("quantiles_"))
                .unwrap_or(available);
            name == field
        })
    }

    fn time_dimension(&self) -> Option<TimeDimension> {
        [TimeDimension::FiveMinutes, TimeDimension::Hour]
            .into_iter()
            .find(|dimension| self.has(dimension.field()))
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Capabilities {
    pub http: Option<DatasetSettings>,
    pub firewall_events: Option<DatasetSettings>,
    pub firewall_groups: Option<DatasetSettings>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimeDimension {
    FiveMinutes,
    Hour,
}

impl TimeDimension {
    pub fn field(self) -> &'static str {
        match self {
            Self::FiveMinutes => fields::FIVE_MINUTES,
            Self::Hour => fields::HOUR,
        }
    }

    pub fn seconds(self) -> i64 {
        match self {
            Self::FiveMinutes => 300,
            Self::Hour => 3600,
        }
    }
}

/// Comment les événements de sécurité sont lus.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SecurityMode {
    /// `firewallEventsAdaptiveGroups` : déjà agrégé.
    Groups(TimeDimension),
    /// `firewallEventsAdaptive` : événements bruts, comptés en mémoire (forfait Free).
    Raw,
    Unavailable,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Availability {
    Available,
    /// Dataset échantillonné quand le volume est fort.
    Estimated,
    Unavailable,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MetricAvailability {
    pub metric: &'static str,
    pub availability: Availability,
}

impl Capabilities {
    /// Lit la réponse du nœud `settings` ; un dataset absent ou nul reste `None`.
    pub fn parse(data: &Value) -> Self {
        let settings = &data["viewer"]["zones"][0]["settings"];
        let read = |name: &str| serde_json::from_value::<DatasetSettings>(settings[name].clone()).ok();

        Self {
            http: read(fields::HTTP_DATASET),
            firewall_events: read(fields::FIREWALL_EVENTS_DATASET),
            firewall_groups: read(fields::FIREWALL_GROUPS_DATASET),
        }
    }

    /// Le trafic HTTP est lisible s'il peut être filtré par hostname, sans le trafic interne de Cloudflare,
    /// et découpé dans le temps.
    pub fn http(&self) -> Option<(&DatasetSettings, TimeDimension)> {
        let settings = self.http.as_ref().filter(|settings| settings.enabled)?;
        if !settings.has(fields::HOST) || !settings.has(fields::SOURCE) {
            return None;
        }

        Some((settings, settings.time_dimension()?))
    }

    pub fn security(&self) -> SecurityMode {
        if let Some(settings) = self.firewall_groups.as_ref().filter(|settings| settings.enabled)
            && settings.has(fields::HOST)
            && settings.has(fields::ACTION)
            && let Some(dimension) = settings.time_dimension()
        {
            return SecurityMode::Groups(dimension);
        }

        match self.firewall_events.as_ref() {
            Some(settings) if settings.enabled && settings.has(fields::HOST) && settings.has(fields::ACTION) => {
                SecurityMode::Raw
            }
            _ => SecurityMode::Unavailable,
        }
    }

    /// Historique que Cloudflare permet de rattraper, en secondes : le plus court des datasets utilisés.
    pub fn history_seconds(&self) -> Option<i64> {
        let http = self.http().map(|(settings, _)| settings.not_older_than);
        let security = match self.security() {
            SecurityMode::Groups(_) => self.firewall_groups.as_ref().map(|settings| settings.not_older_than),
            SecurityMode::Raw => self.firewall_events.as_ref().map(|settings| settings.not_older_than),
            SecurityMode::Unavailable => None,
        };

        [http, security]
            .into_iter()
            .flatten()
            .filter(|seconds| *seconds > 0)
            .min()
    }

    pub fn availability(&self) -> Vec<MetricAvailability> {
        let http = self.http();
        let field = |name: &str, metric: &'static str| MetricAvailability {
            metric,
            availability: match http {
                Some((settings, _)) if settings.has(name) => Availability::Estimated,
                _ => Availability::Unavailable,
            },
        };
        let traffic = |metric: &'static str| MetricAvailability {
            metric,
            availability: if http.is_some() {
                Availability::Estimated
            } else {
                Availability::Unavailable
            },
        };

        vec![
            traffic("requests"),
            traffic("bytes"),
            field(fields::CACHE_STATUS, "cache"),
            field(fields::EDGE_STATUS, "status"),
            field(fields::COUNTRY, "country"),
            MetricAvailability {
                metric: "action",
                availability: match self.security() {
                    SecurityMode::Groups(_) => Availability::Estimated,
                    SecurityMode::Raw => Availability::Available,
                    SecurityMode::Unavailable => Availability::Unavailable,
                },
            },
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn settings(fields: &[&str]) -> Value {
        json!({
            "enabled": true,
            "availableFields": fields,
            "maxDuration": 86400,
            "notOlderThan": 2678400,
            "maxPageSize": 10000,
        })
    }

    fn data(settings: Value) -> Value {
        json!({ "viewer": { "zones": [{ "settings": settings }] } })
    }

    #[test]
    fn a_free_zone_falls_back_to_raw_security_events() {
        let capabilities = Capabilities::parse(&data(json!({
            "httpRequestsAdaptiveGroups": settings(&["dimensions_clientRequestHTTPHost", "dimensions_requestSource", "dimensions_datetimeFiveMinutes", "dimensions_cacheStatus"]),
            "firewallEventsAdaptive": settings(&["clientRequestHTTPHost", "action", "datetime"]),
            "firewallEventsAdaptiveGroups": null,
        })));

        assert_eq!(capabilities.security(), SecurityMode::Raw);
        assert!(capabilities.http().is_some());
        let availability = capabilities.availability();
        let of = |metric: &str| {
            availability
                .iter()
                .find(|entry| entry.metric == metric)
                .unwrap()
                .availability
        };
        assert_eq!(of("cache"), Availability::Estimated);
        assert_eq!(of("country"), Availability::Unavailable);
        assert_eq!(of("action"), Availability::Available);
        assert_eq!(capabilities.history_seconds(), Some(2_678_400));
    }

    #[test]
    fn http_needs_the_host_filter_and_a_time_dimension() {
        let without_host = Capabilities::parse(&data(json!({
            "httpRequestsAdaptiveGroups": settings(&["dimensions_requestSource", "dimensions_datetimeHour"]),
        })));
        let hourly = Capabilities::parse(&data(json!({
            "httpRequestsAdaptiveGroups": settings(&["dimensions_clientRequestHTTPHost", "dimensions_requestSource", "dimensions_datetimeHour"]),
        })));

        assert!(without_host.http().is_none());
        assert_eq!(hourly.http().unwrap().1, TimeDimension::Hour);
        assert_eq!(hourly.security(), SecurityMode::Unavailable);
    }

    #[test]
    fn a_disabled_dataset_is_unavailable() {
        let mut http = settings(&[
            "dimensions_clientRequestHTTPHost",
            "dimensions_requestSource",
            "dimensions_datetimeFiveMinutes",
        ]);
        http["enabled"] = json!(false);

        assert!(
            Capabilities::parse(&data(json!({ "httpRequestsAdaptiveGroups": http })))
                .http()
                .is_none()
        );
    }
}
