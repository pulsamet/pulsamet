//! Noms de champs GraphQL de Cloudflare, rassemblés ici : seuls `clientRequestHTTPHost`,
//! `requestSource`, `datetimeHour`, `action` et `edgeResponseBytes` sont confirmés par la
//! documentation. Les autres sont lus dans `availableFields` à l'exécution : un champ absent
//! désactive la métrique au lieu de faire échouer la requête.

pub const HOST: &str = "clientRequestHTTPHost";
pub const SOURCE: &str = "requestSource";
pub const FIVE_MINUTES: &str = "datetimeFiveMinutes";
pub const HOUR: &str = "datetimeHour";
/// À vérifier sur une zone réelle.
pub const CACHE_STATUS: &str = "cacheStatus";
/// À vérifier sur une zone réelle.
pub const EDGE_STATUS: &str = "edgeResponseStatus";
/// À vérifier sur une zone réelle.
pub const COUNTRY: &str = "clientCountryName";
pub const ACTION: &str = "action";
pub const BYTES: &str = "edgeResponseBytes";
pub const VISITS: &str = "visits";
pub const ORIGIN_P50: &str = "originResponseDurationMsP50";
pub const ORIGIN_P95: &str = "originResponseDurationMsP95";
/// Statuts de cache dont la requête est allée jusqu'à l'origine.
pub const ORIGIN_CACHE_STATUSES: &[&str] = &["dynamic", "miss", "expired", "bypass", "revalidated"];

pub const HTTP_DATASET: &str = "httpRequestsAdaptiveGroups";
pub const FIREWALL_GROUPS_DATASET: &str = "firewallEventsAdaptiveGroups";
pub const FIREWALL_EVENTS_DATASET: &str = "firewallEventsAdaptive";
